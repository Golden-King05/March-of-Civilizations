//! Tariffs: a charge on what comes into a country.
//!
//! A tariff is the importing country's rule that goods coming in cost more. It names **what** it falls on (one good,
//! or every good), **whom** (one exporting country, or all of them) and **how much** (a share of the seller's price).
//! Two things follow from it, both in [`crate::trade::settle`]:
//!
//! - **Fewer goods arrive.** What comes in has to still be worth it against the price at home: with the tariff on, it
//!   costs `price × (1 + rate)` landed, and only the share of the order that landed cost leaves room for gets through
//!   ([`wedge`]). A tariff low enough that the goods still undercut the home price costs nothing in volume; a high one
//!   keeps them out, which is what protects a country's own makers.
//! - **The treasury gets the duty**, a share of the price of what does arrive. The people pay it, in the dearer and
//!   scarcer goods; the treasury has it. (Subsidies are the other side of the coin: they help people and cost the
//!   treasury. See [`crate::subsidy`].)
//!
//! Where more than one rule covers a trade, the highest rate counts.

use serde::{Deserialize, Serialize};

use crate::country::CountryTag;
use crate::economy::GoodId;

/// The highest tariff: three times the price.
pub const MOST: f32 = 3.0;

/// What a country-specific tariff costs the opinion of the country it falls on, at once, for a tariff as high as the
/// price (a lower one costs less).
pub const OPINION_HIT: f32 = 6.0;
/// And what it costs a week while it stands, at the same rate.
pub const OPINION_DRAG: f32 = 0.15;

/// One rule: `by` charges `rate` on `good` (or every good) coming in from `on` (or from anywhere).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Tariff {
    pub id: u32,
    /// The importing country that charges it.
    pub by: CountryTag,
    /// The good it falls on; `None` is every good.
    pub good: Option<GoodId>,
    /// The exporting country it falls on; `None` is every country.
    pub on: Option<CountryTag>,
    /// The share of the price charged on top.
    pub rate: f32,
    /// The day of the game it was set.
    pub since: u64,
}

impl Tariff {
    /// Whether it covers a good coming into `by` from `exporter`.
    pub fn covers(&self, importer: CountryTag, exporter: CountryTag, good: GoodId) -> bool {
        self.by == importer
            && self.good.is_none_or(|only| only == good)
            && self.on.is_none_or(|only| only == exporter)
    }
}

/// Every tariff in the world.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TariffBook {
    next: u32,
    tariffs: Vec<Tariff>,
}

impl TariffBook {
    pub fn all(&self) -> &[Tariff] {
        &self.tariffs
    }

    pub fn get(&self, id: u32) -> Option<&Tariff> {
        self.tariffs.iter().find(|tariff| tariff.id == id)
    }

    /// The tariffs a country charges.
    pub fn of(&self, importer: CountryTag) -> impl Iterator<Item = &Tariff> {
        self.tariffs
            .iter()
            .filter(move |tariff| tariff.by == importer)
    }

    /// The tariffs that fall on one country in particular.
    pub fn against(&self, exporter: CountryTag) -> impl Iterator<Item = &Tariff> {
        self.tariffs
            .iter()
            .filter(move |tariff| tariff.on == Some(exporter))
    }

    /// What `importer` charges on `good` from `exporter`: the highest of the rules that cover it, or nothing.
    pub fn rate(&self, importer: CountryTag, exporter: CountryTag, good: GoodId) -> f32 {
        self.tariffs
            .iter()
            .filter(|tariff| tariff.covers(importer, exporter, good))
            .map(|tariff| tariff.rate)
            .fold(0.0, f32::max)
    }

    /// What `importer` charges on `good` from anyone it has not singled out: the highest rule that is not about one
    /// country.
    pub fn rate_from_anywhere(&self, importer: CountryTag, good: GoodId) -> f32 {
        self.tariffs
            .iter()
            .filter(|tariff| {
                tariff.by == importer
                    && tariff.on.is_none()
                    && tariff.good.is_none_or(|only| only == good)
            })
            .map(|tariff| tariff.rate)
            .fold(0.0, f32::max)
    }

    /// Sets a tariff, replacing the rule of the same kind (same country, good and target) if there is one. Returns its
    /// id and the rate it replaced.
    pub fn set(
        &mut self,
        by: CountryTag,
        good: Option<GoodId>,
        on: Option<CountryTag>,
        rate: f32,
        day: u64,
    ) -> Result<(u32, f32), String> {
        if on == Some(by) {
            return Err("a country does not put a tariff on itself".to_owned());
        }
        if !rate.is_finite() || rate <= 0.0 {
            return Err("a tariff has to be more than nothing".to_owned());
        }
        if rate > MOST {
            return Err(format!(
                "a tariff is at most {:.0}% of the price",
                MOST * 100.0
            ));
        }
        if let Some(old) = self
            .tariffs
            .iter_mut()
            .find(|tariff| tariff.by == by && tariff.good == good && tariff.on == on)
        {
            let was = old.rate;
            old.rate = rate;
            return Ok((old.id, was));
        }
        self.next += 1;
        self.tariffs.push(Tariff {
            id: self.next,
            by,
            good,
            on,
            rate,
            since: day,
        });
        Ok((self.next, 0.0))
    }

    /// Takes a tariff off. Only the country that set it can.
    pub fn remove(&mut self, id: u32, by: CountryTag) -> Result<Tariff, String> {
        let index = self
            .tariffs
            .iter()
            .position(|tariff| tariff.id == id)
            .ok_or_else(|| "there is no such tariff".to_owned())?;
        if self.tariffs[index].by != by {
            return Err("that is another country's tariff".to_owned());
        }
        Ok(self.tariffs.remove(index))
    }

    /// Forgets the tariffs of countries that are gone.
    pub fn retain_countries(&mut self, keep: impl Fn(CountryTag) -> bool) {
        self.tariffs
            .retain(|tariff| keep(tariff.by) && tariff.on.is_none_or(&keep));
    }
}

/// The share of an order that gets through a tariff of `rate`, for goods that cost `price` and fetch `home` at home.
///
/// They have to be worth their landed cost, `price × (1 + rate)`, against the dearer of the two prices (a buyer who
/// was paying over the home price for them was doing it for reasons a tariff does not undo). With no tariff, all of
/// it; with one the goods still undercut, all of it; past that, the share the home price leaves room for.
pub fn wedge(rate: f32, price: f32, home: f32) -> f32 {
    if rate <= 0.0 || price <= 0.0 {
        return 1.0;
    }
    (home.max(price) / (price * (1.0 + rate))).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(code: &str) -> CountryTag {
        CountryTag::new(code).unwrap()
    }

    const SHIPS: GoodId = GoodId(7);
    const WHEAT: GoodId = GoodId(8);

    #[test]
    fn the_highest_rule_that_covers_a_trade_counts() {
        let (usa, chn, can) = (tag("USA"), tag("CHN"), tag("CAN"));
        let mut book = TariffBook::default();
        assert_eq!(book.rate(usa, chn, SHIPS), 0.0);
        // Ships from anyone.
        book.set(usa, Some(SHIPS), None, 0.2, 0).unwrap();
        assert_eq!(book.rate(usa, chn, SHIPS), 0.2);
        assert_eq!(book.rate(usa, can, SHIPS), 0.2);
        assert_eq!(book.rate(usa, chn, WHEAT), 0.0);
        // Everything from China.
        book.set(usa, None, Some(chn), 0.5, 0).unwrap();
        assert_eq!(book.rate(usa, chn, SHIPS), 0.5);
        assert_eq!(book.rate(usa, chn, WHEAT), 0.5);
        assert_eq!(book.rate(usa, can, SHIPS), 0.2);
        // Everything from everyone, lower than the rest.
        book.set(usa, None, None, 0.05, 0).unwrap();
        assert_eq!(book.rate(usa, can, WHEAT), 0.05);
        assert_eq!(book.rate(usa, can, SHIPS), 0.2);
        // Another country's tariffs are its own.
        assert_eq!(book.rate(chn, usa, SHIPS), 0.0);
        // What falls on nobody in particular.
        assert_eq!(book.rate_from_anywhere(usa, SHIPS), 0.2);
        assert_eq!(book.rate_from_anywhere(usa, WHEAT), 0.05);
    }

    #[test]
    fn a_rule_is_set_once_and_changed_in_place() {
        let (usa, chn) = (tag("USA"), tag("CHN"));
        let mut book = TariffBook::default();
        let (id, was) = book.set(usa, Some(SHIPS), Some(chn), 0.2, 0).unwrap();
        assert_eq!(was, 0.0);
        let (again, was) = book.set(usa, Some(SHIPS), Some(chn), 0.4, 5).unwrap();
        assert_eq!((again, was), (id, 0.2));
        assert_eq!(book.all().len(), 1);
        assert_eq!(book.rate(usa, chn, SHIPS), 0.4);
        // Not the same rule if the good or the target differs.
        book.set(usa, None, Some(chn), 0.1, 6).unwrap();
        assert_eq!(book.all().len(), 2);
    }

    #[test]
    fn nonsense_tariffs_are_refused_and_only_the_setter_removes_one() {
        let (usa, chn) = (tag("USA"), tag("CHN"));
        let mut book = TariffBook::default();
        assert!(book.set(usa, None, Some(usa), 0.1, 0).is_err());
        assert!(book.set(usa, None, None, 0.0, 0).is_err());
        assert!(book.set(usa, None, None, -0.1, 0).is_err());
        assert!(book.set(usa, None, None, f32::NAN, 0).is_err());
        assert!(book.set(usa, None, None, MOST + 0.1, 0).is_err());
        let (id, _) = book.set(usa, None, Some(chn), 0.3, 0).unwrap();
        assert!(book.remove(id, chn).is_err(), "another country's tariff");
        assert!(book.remove(id, usa).is_ok());
        assert!(book.remove(id, usa).is_err());
        assert!(book.all().is_empty());
    }

    #[test]
    fn a_tariff_keeps_out_what_it_makes_dearer_than_home_and_nothing_else() {
        // No tariff, or one the goods still undercut: all of it.
        assert_eq!(wedge(0.0, 10.0, 12.0), 1.0);
        assert_eq!(wedge(0.1, 10.0, 12.0), 1.0);
        // Landed at 15 against 12 at home: four fifths.
        assert!((wedge(0.5, 10.0, 12.0) - 0.8).abs() < 1e-6);
        // Goods dearer than home were bought for other reasons: the tariff costs its own share of them.
        assert!((wedge(0.25, 20.0, 12.0) - 0.8).abs() < 1e-6);
        // The higher the tariff, the less gets through; never negative.
        assert!(wedge(1.0, 10.0, 12.0) < wedge(0.5, 10.0, 12.0));
        assert!(wedge(3.0, 10.0, 12.0) > 0.0);
        // A good with no price is unaffected.
        assert_eq!(wedge(1.0, 0.0, 12.0), 1.0);
    }

    #[test]
    fn countries_that_are_gone_take_their_tariffs_with_them() {
        let (usa, chn, can) = (tag("USA"), tag("CHN"), tag("CAN"));
        let mut book = TariffBook::default();
        book.set(usa, None, Some(chn), 0.3, 0).unwrap();
        book.set(can, None, None, 0.1, 0).unwrap();
        book.retain_countries(|tag| tag != chn);
        assert_eq!(book.all().len(), 1);
        assert_eq!(book.all()[0].by, can);
        assert_eq!(book.against(chn).count(), 0);
    }
}
