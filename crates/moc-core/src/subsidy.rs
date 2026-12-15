//! Subsidies: the government pays toward what its buildings make.
//!
//! A subsidy is the other side of the coin from a tariff (see [`crate::tariff`]). A tariff keeps foreign goods out and
//! fills the treasury at the people's cost; a subsidy props up the country's own makers and empties the treasury for the
//! people's benefit. Both protect an industry; they hurt different people.
//!
//! A subsidy names a **group of buildings**: the buildings of one kind, in one province, set to one product and worked
//! one way (the groups the Building panel lists), and says **how many** of them it covers and **at what rate**. A
//! province with five fields of wheat can have all five subsidised, or four; one whose fields are worked two ways can
//! have either way subsidised, or some of each, because each way is its own group.
//!
//! What it does: every week, the government pays each covered building `rate` of the value of what it makes, at
//! today's prices. That is added to what the building adds to the economy ([`crate::market::Market::value_added`]), so
//! it pays the workers more, shows as more profit (and is taxed like it), and can make a building worth staffing that
//! was not. The money comes out of the treasury; when it is empty the subsidies stop.

use serde::{Deserialize, Serialize};

use crate::country::CountryTag;
use crate::economy::{Building, GoodId};
use crate::industry::Plot;

/// The most a subsidy can be: the whole value of what is made.
pub const MOST_RATE: f32 = 1.0;

/// One subsidy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Subsidy {
    pub plot: Plot,
    pub building: Building,
    pub good: GoodId,
    /// How the group is worked, as the ledger records it (mode keys, sorted, comma separated; blank for the plain way).
    pub modes: String,
    /// How many of the group's buildings are covered.
    pub count: u32,
    /// The share of the value of what they make that the treasury pays.
    pub rate: f32,
}

/// Every subsidy in the world.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SubsidyBook {
    entries: Vec<Subsidy>,
}

impl SubsidyBook {
    pub fn all(&self) -> &[Subsidy] {
        &self.entries
    }

    /// The subsidies a country pays.
    pub fn of(&self, owner: CountryTag) -> impl Iterator<Item = &Subsidy> {
        self.entries
            .iter()
            .filter(move |entry| entry.plot.owner == owner)
    }

    /// The subsidy on one group, if there is one.
    pub fn on(
        &self,
        plot: Plot,
        building: Building,
        good: GoodId,
        modes: &str,
    ) -> Option<&Subsidy> {
        self.entries.iter().find(|entry| {
            entry.plot == plot
                && entry.building == building
                && entry.good == good
                && entry.modes == modes
        })
    }

    /// Covers `count` of a group's buildings at `rate`, replacing what covered it. Zero buildings takes it off.
    pub fn set(
        &mut self,
        plot: Plot,
        building: Building,
        good: GoodId,
        modes: &str,
        count: u32,
        rate: f32,
    ) -> Result<(), String> {
        self.entries.retain(|entry| {
            !(entry.plot == plot
                && entry.building == building
                && entry.good == good
                && entry.modes == modes)
        });
        if count == 0 {
            return Ok(());
        }
        if !rate.is_finite() || rate <= 0.0 || rate > MOST_RATE {
            return Err(format!(
                "a subsidy is between nothing and {:.0}% of the value of what is made",
                MOST_RATE * 100.0
            ));
        }
        self.entries.push(Subsidy {
            plot,
            building,
            good,
            modes: modes.to_owned(),
            count,
            rate,
        });
        Ok(())
    }

    /// Takes off what covers buildings that are not there any more or are not the country's: keeps only the entries
    /// `valid` says still have `n` buildings to cover, and trims their counts to it.
    pub fn trim(&mut self, available: impl Fn(&Subsidy) -> u32) {
        for entry in &mut self.entries {
            entry.count = entry.count.min(available(entry));
        }
        self.entries.retain(|entry| entry.count > 0);
    }

    /// Forgets the subsidies of countries that are gone.
    pub fn retain_countries(&mut self, keep: impl Fn(CountryTag) -> bool) {
        self.entries.retain(|entry| keep(entry.plot.owner));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plot(province: u32) -> Plot {
        Plot {
            state: 1,
            province,
            owner: CountryTag::new("USA").unwrap(),
        }
    }

    const WHEAT: GoodId = GoodId(3);

    #[test]
    fn a_group_is_covered_in_part_and_the_cover_is_changed_in_place() {
        let mut book = SubsidyBook::default();
        book.set(plot(1), Building::Field, WHEAT, "", 4, 0.25)
            .unwrap();
        assert_eq!(book.all().len(), 1);
        assert_eq!(
            book.on(plot(1), Building::Field, WHEAT, "").unwrap().count,
            4
        );
        book.set(plot(1), Building::Field, WHEAT, "", 5, 0.5)
            .unwrap();
        assert_eq!(book.all().len(), 1);
        let entry = book.on(plot(1), Building::Field, WHEAT, "").unwrap();
        assert_eq!((entry.count, entry.rate), (5, 0.5));
        // Each way of working is its own group.
        book.set(plot(1), Building::Field, WHEAT, "irrigated", 2, 0.25)
            .unwrap();
        assert_eq!(book.all().len(), 2);
        // None takes it off.
        book.set(plot(1), Building::Field, WHEAT, "", 0, 0.5)
            .unwrap();
        assert_eq!(book.all().len(), 1);
        assert_eq!(book.of(CountryTag::new("USA").unwrap()).count(), 1);
        assert_eq!(book.of(CountryTag::new("CAN").unwrap()).count(), 0);
    }

    #[test]
    fn silly_rates_are_refused() {
        let mut book = SubsidyBook::default();
        for rate in [0.0, -0.1, 1.5, f32::NAN] {
            assert!(
                book.set(plot(1), Building::Field, WHEAT, "", 1, rate)
                    .is_err()
            );
        }
        assert!(book.all().is_empty());
    }

    #[test]
    fn what_covers_buildings_that_are_gone_is_trimmed() {
        let mut book = SubsidyBook::default();
        book.set(plot(1), Building::Field, WHEAT, "", 5, 0.25)
            .unwrap();
        book.set(plot(2), Building::Field, WHEAT, "", 3, 0.25)
            .unwrap();
        // Province 1 has only two fields left; province 2 has none.
        book.trim(|entry| if entry.plot.province == 1 { 2 } else { 0 });
        assert_eq!(book.all().len(), 1);
        assert_eq!(book.all()[0].count, 2);
    }
}
