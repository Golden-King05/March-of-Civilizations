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
//!
//! **By law.** A 2016 game starts with every country charging what it really did (`tariffs_2016.csv`): a **schedule**,
//! one general rate for primary goods (food, raw materials, fuels, ores and metals) and one for manufactured goods
//! (ships, building work and iron), the World Bank's figures for the simple mean of its applied tariff; **sector rules**
//! where a country charges much more on one good (Japan's rice, Canada's milk); and **blocs**, the customs unions and
//! free-trade areas whose members charge each other nothing (the EU, NAFTA, ASEAN and the like). These are the country's
//! *statutory* tariffs. Neither the AI nor another country lifts one; the player can change their own.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::country::CountryTag;
use crate::economy::GoodId;
use crate::trade::Direction;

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
    /// Whether it is the country's law from the start of the game (a sector rule), which the country AI does not lift.
    #[serde(default)]
    pub statutory: bool,
}

/// What a country charges in general: one rate for primary goods and one for manufactured goods, as shares of the price.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Schedule {
    pub primary: f32,
    pub manufactured: f32,
}

/// The goods whose general rate is the manufactured one; every other good is primary (see [`Schedule`]).
pub const MANUFACTURED: [&str; 4] = ["wooden_ship", "metal_ship", "construction", "iron"];

/// A country that charges more on one good than its general rate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Special {
    pub country: CountryTag,
    pub good: GoodId,
    pub rate: f32,
}

/// What the catalogue holds of the world's tariff laws: schedules, sector rules and blocs. Loaded from
/// `tariffs_2016.csv`, `tariff_specials.csv` and `trade_blocs.csv`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Statutes {
    pub schedules: BTreeMap<CountryTag, Schedule>,
    pub specials: Vec<Special>,
    /// Each bloc's name and its members.
    pub blocs: Vec<(String, Vec<CountryTag>)>,
    /// The goods whose general rate is the primary one, in order.
    pub primary: Vec<GoodId>,
}

impl Tariff {
    /// Whether it covers a good coming into `by` from `exporter`.
    pub fn covers(&self, importer: CountryTag, exporter: CountryTag, good: GoodId) -> bool {
        self.by == importer
            && self.good.is_none_or(|only| only == good)
            && self.on.is_none_or(|only| only == exporter)
    }
}

/// A good a country will not let cross its border one way: with everybody, or with one country.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Ban {
    pub id: u32,
    /// The country that bans it.
    pub by: CountryTag,
    /// Whether it is the good coming in or going out that is banned.
    pub direction: Direction,
    pub good: GoodId,
    /// The one country the ban is about; `None` is every country.
    pub partner: Option<CountryTag>,
    /// The day of the game it was set.
    pub since: u64,
}

/// Every import and export ban in the world.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Bans {
    next: u32,
    bans: Vec<Ban>,
}

impl Bans {
    pub fn all(&self) -> &[Ban] {
        &self.bans
    }

    /// The bans a country has put on.
    pub fn of(&self, by: CountryTag) -> impl Iterator<Item = &Ban> {
        self.bans.iter().filter(move |ban| ban.by == by)
    }

    /// The bans that name one country.
    pub fn against(&self, partner: CountryTag) -> impl Iterator<Item = &Ban> {
        self.bans
            .iter()
            .filter(move |ban| ban.partner == Some(partner))
    }

    /// Whether `country` has banned `good` that way with everybody.
    pub fn shuts(&self, country: CountryTag, direction: Direction, good: GoodId) -> bool {
        self.bans.iter().any(|ban| {
            ban.by == country
                && ban.direction == direction
                && ban.good == good
                && ban.partner.is_none()
        })
    }

    /// Whether `good` may not go from `seller` to `buyer`: the one will not send it, or the other will not take it.
    pub fn stops(&self, seller: CountryTag, buyer: CountryTag, good: GoodId) -> bool {
        self.bans.iter().any(|ban| {
            let (other, way) = if ban.by == seller {
                (buyer, Direction::Export)
            } else if ban.by == buyer {
                (seller, Direction::Import)
            } else {
                return false;
            };
            ban.good == good
                && ban.direction == way
                && ban.partner.is_none_or(|named| named == other)
        })
    }

    /// Puts a ban on. The same one twice is refused. Returns its id.
    pub fn set(
        &mut self,
        by: CountryTag,
        direction: Direction,
        good: GoodId,
        partner: Option<CountryTag>,
        day: u64,
    ) -> Result<u32, String> {
        if partner == Some(by) {
            return Err("a country does not ban trade with itself".to_owned());
        }
        if self.bans.iter().any(|ban| {
            ban.by == by && ban.direction == direction && ban.good == good && ban.partner == partner
        }) {
            return Err("that is banned already".to_owned());
        }
        self.next += 1;
        self.bans.push(Ban {
            id: self.next,
            by,
            direction,
            good,
            partner,
            since: day,
        });
        Ok(self.next)
    }

    /// Takes a ban off. Only the country that set it can.
    pub fn lift(&mut self, id: u32, by: CountryTag) -> Result<Ban, String> {
        let index = self
            .bans
            .iter()
            .position(|ban| ban.id == id)
            .ok_or_else(|| "there is no such ban".to_owned())?;
        if self.bans[index].by != by {
            return Err("that is another country's ban".to_owned());
        }
        Ok(self.bans.remove(index))
    }
}

/// Every tariff in the world.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TariffBook {
    next: u32,
    tariffs: Vec<Tariff>,
    /// What each country charges in general, by law.
    #[serde(default)]
    schedules: BTreeMap<CountryTag, Schedule>,
    /// The goods the schedules' primary rate applies to (sorted); every other good takes the manufactured rate.
    #[serde(default)]
    primary: Vec<GoodId>,
    /// The blocs whose members charge each other nothing.
    #[serde(default)]
    blocs: Vec<(String, Vec<CountryTag>)>,
    /// The goods countries will not let in or out at all.
    #[serde(default)]
    pub bans: Bans,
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

    /// What `importer` charges on `good` from `exporter`: the highest of its general rate by law (nothing from a fellow
    /// member of a bloc) and the rules that cover it, or nothing.
    pub fn rate(&self, importer: CountryTag, exporter: CountryTag, good: GoodId) -> f32 {
        let together = self.in_bloc(importer, exporter);
        let general = if together {
            0.0
        } else {
            self.general_rate(importer, good)
        };
        self.tariffs
            .iter()
            .filter(|tariff| tariff.covers(importer, exporter, good))
            // What is charged on everybody does not fall on a fellow member of a bloc; a tariff aimed at one does.
            .filter(|tariff| !(together && tariff.on.is_none()))
            .map(|tariff| tariff.rate)
            .fold(general, f32::max)
    }

    /// What `importer` charges on `good` from anyone it has not singled out: its general rate and its highest rule that is
    /// not about one country. (It cannot know about blocs: it does not say who sells.)
    pub fn rate_from_anywhere(&self, importer: CountryTag, good: GoodId) -> f32 {
        self.tariffs
            .iter()
            .filter(|tariff| {
                tariff.by == importer
                    && tariff.on.is_none()
                    && tariff.good.is_none_or(|only| only == good)
            })
            .map(|tariff| tariff.rate)
            .fold(self.general_rate(importer, good), f32::max)
    }

    /// A country's general rate by law on a good: its schedule's primary or manufactured rate.
    pub fn general_rate(&self, importer: CountryTag, good: GoodId) -> f32 {
        let Some(schedule) = self.schedules.get(&importer) else {
            return 0.0;
        };
        if self.primary.binary_search(&good).is_ok() {
            schedule.primary
        } else {
            schedule.manufactured
        }
    }

    /// What a country charges in general, by law, if it has a schedule.
    pub fn schedule_of(&self, importer: CountryTag) -> Option<Schedule> {
        self.schedules.get(&importer).copied()
    }

    /// Whether two countries are in one bloc, and charge each other nothing.
    pub fn in_bloc(&self, a: CountryTag, b: CountryTag) -> bool {
        a != b
            && self
                .blocs
                .iter()
                .any(|(_, members)| members.contains(&a) && members.contains(&b))
    }

    /// The name of the bloc a country is in, if it is in one.
    pub fn bloc_of(&self, country: CountryTag) -> Option<&str> {
        self.blocs
            .iter()
            .find(|(_, members)| members.contains(&country))
            .map(|(name, _)| name.as_str())
    }

    /// Sets down the laws a 2016 game begins with: every country's schedule, the blocs, and the sector rules (as
    /// statutory tariffs). Replaces whatever was there.
    pub fn adopt(&mut self, statutes: &Statutes, day: u64) {
        self.schedules = statutes.schedules.clone();
        self.primary = statutes.primary.clone();
        self.primary.sort();
        self.blocs = statutes.blocs.clone();
        self.tariffs.retain(|tariff| !tariff.statutory);
        for special in &statutes.specials {
            self.next += 1;
            self.tariffs.push(Tariff {
                id: self.next,
                by: special.country,
                good: Some(special.good),
                on: None,
                rate: special.rate.min(MOST),
                since: day,
                statutory: true,
            });
        }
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
            statutory: false,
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
        self.schedules.retain(|tag, _| keep(*tag));
        self.bans
            .bans
            .retain(|ban| keep(ban.by) && ban.partner.is_none_or(&keep));
        for (_, members) in &mut self.blocs {
            members.retain(|tag| keep(*tag));
        }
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
    fn a_ban_stops_the_good_the_way_it_was_banned_and_no_other() {
        let (usa, chn, can) = (tag("USA"), tag("CHN"), tag("CAN"));
        let mut bans = Bans::default();
        let id = bans
            .set(usa, Direction::Import, SHIPS, Some(chn), 0)
            .unwrap();
        assert!(bans.stops(chn, usa, SHIPS));
        assert!(!bans.stops(usa, chn, SHIPS), "its own ships still go there");
        assert!(!bans.stops(can, usa, SHIPS));
        assert!(!bans.stops(chn, usa, WHEAT));
        assert!(!bans.shuts(usa, Direction::Import, SHIPS), "only China's");
        assert!(
            bans.set(usa, Direction::Import, SHIPS, Some(chn), 0)
                .is_err()
        );
        assert!(
            bans.set(usa, Direction::Export, SHIPS, Some(usa), 0)
                .is_err()
        );
        bans.set(usa, Direction::Export, WHEAT, None, 0).unwrap();
        assert!(bans.shuts(usa, Direction::Export, WHEAT));
        assert!(bans.stops(usa, can, WHEAT) && bans.stops(usa, chn, WHEAT));
        assert!(!bans.stops(can, usa, WHEAT), "wheat still comes in");
        assert!(bans.lift(id, chn).is_err());
        bans.lift(id, usa).unwrap();
        assert!(!bans.stops(chn, usa, SHIPS));
    }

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
    fn statutes() -> Statutes {
        Statutes {
            schedules: [
                (
                    tag("USA"),
                    Schedule {
                        primary: 0.03,
                        manufactured: 0.02,
                    },
                ),
                (
                    tag("DEU"),
                    Schedule {
                        primary: 0.05,
                        manufactured: 0.02,
                    },
                ),
                (
                    tag("FRA"),
                    Schedule {
                        primary: 0.05,
                        manufactured: 0.02,
                    },
                ),
                (
                    tag("JPN"),
                    Schedule {
                        primary: 0.10,
                        manufactured: 0.02,
                    },
                ),
            ]
            .into_iter()
            .collect(),
            specials: vec![Special {
                country: tag("JPN"),
                good: WHEAT,
                rate: 3.0,
            }],
            blocs: vec![("EU".to_owned(), vec![tag("DEU"), tag("FRA")])],
            // Ships are manufactured; wheat is primary.
            primary: vec![WHEAT],
        }
    }

    #[test]
    fn a_country_charges_its_general_rate_by_law_by_the_kind_of_good() {
        let mut book = TariffBook::default();
        book.adopt(&statutes(), 0);
        let (usa, jpn, chn) = (tag("USA"), tag("JPN"), tag("CHN"));
        // Primary and manufactured.
        assert_eq!(book.rate(usa, chn, WHEAT), 0.03);
        assert_eq!(book.rate(usa, chn, SHIPS), 0.02);
        // A sector rule is higher than the general rate, and replaces it for that good.
        assert_eq!(book.rate(jpn, chn, WHEAT), 3.0);
        assert_eq!(book.rate(jpn, chn, SHIPS), 0.02);
        // A country with no schedule charges nothing, and another's schedule is its own.
        assert_eq!(book.rate(chn, usa, WHEAT), 0.0);
        assert_eq!(book.schedule_of(chn), None);
        assert_eq!(book.schedule_of(usa).unwrap().primary, 0.03);
        // A rule of the country's own on top is the highest that counts.
        book.set(usa, Some(WHEAT), None, 0.2, 5).unwrap();
        assert_eq!(book.rate(usa, chn, WHEAT), 0.2);
        assert_eq!(book.rate_from_anywhere(usa, WHEAT), 0.2);
        assert_eq!(book.rate_from_anywhere(usa, SHIPS), 0.02);
    }

    #[test]
    fn members_of_a_bloc_charge_each_other_nothing_unless_one_is_singled_out() {
        let mut book = TariffBook::default();
        book.adopt(&statutes(), 0);
        let (deu, fra, usa) = (tag("DEU"), tag("FRA"), tag("USA"));
        assert_eq!(book.rate(deu, fra, WHEAT), 0.0);
        assert_eq!(book.rate(deu, usa, WHEAT), 0.05);
        assert_eq!(book.rate(fra, deu, SHIPS), 0.0);
        assert!(book.in_bloc(deu, fra));
        assert!(!book.in_bloc(deu, usa));
        assert!(!book.in_bloc(deu, deu));
        assert_eq!(book.bloc_of(deu), Some("EU"));
        assert_eq!(book.bloc_of(usa), None);
        // A tariff for everybody does not fall on a fellow member; one aimed at it does.
        book.set(deu, Some(WHEAT), None, 0.5, 1).unwrap();
        assert_eq!(book.rate(deu, fra, WHEAT), 0.0);
        assert_eq!(book.rate(deu, usa, WHEAT), 0.5);
        book.set(deu, None, Some(fra), 0.3, 2).unwrap();
        assert_eq!(book.rate(deu, fra, WHEAT), 0.3);
    }

    #[test]
    fn the_laws_are_a_countrys_own_and_adopting_them_again_replaces_them() {
        let mut book = TariffBook::default();
        book.adopt(&statutes(), 0);
        let jpn = tag("JPN");
        let law = *book.of(jpn).next().unwrap();
        assert!(law.statutory);
        // Raising a law is the country's own rule, which keeps its standing as law.
        let (id, _) = book.set(jpn, Some(WHEAT), None, 3.0, 9).unwrap();
        assert_eq!(id, law.id);
        assert!(book.get(id).unwrap().statutory);
        // A rule the country adds is not law.
        let (other, _) = book.set(jpn, Some(SHIPS), None, 0.4, 9).unwrap();
        assert!(!book.get(other).unwrap().statutory);
        // Adopting again replaces the laws and leaves what the country added.
        book.adopt(&statutes(), 10);
        assert_eq!(book.of(jpn).filter(|rule| rule.statutory).count(), 1);
        assert!(book.get(other).is_some());
    }
}
