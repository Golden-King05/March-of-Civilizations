//! How a population changes: births, deaths and migration, as yearly figures.
//!
//! The market runs births and deaths a week at a time, and the migration step moves people between
//! provinces; what neither of them kept was a record, so nobody could say whether a province was
//! growing, or why. This module is that record. Every week the state tallies what happened in each
//! province into a [`Week`], and [`Flow`] keeps a running figure of it in people a year, which the
//! province and country screens read.
//!
//! The figures are measured, not set: they are whatever the week's births, deaths and moves came to,
//! so they follow the economy (a province with jobs has more children; one without loses people).
//! A running figure rather than the last week's, because a week's births and deaths are small and
//! lumpy, and a year is the unit anybody thinks of a birth rate in.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Weeks in the year the figures are quoted over.
const WEEKS_PER_YEAR: f32 = 52.0;

/// What happened to one province's people, in people a year.
///
/// Every field is a running figure: the mean of the weeks so far for the first year, and after that
/// a moving average that gives each week one fifty-second of its weight.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Flow {
    /// Children born.
    pub births: f32,
    /// People who died.
    pub deaths: f32,
    /// People who left the country, for another one.
    pub exits: f32,
    /// People who came from another country.
    #[serde(default)]
    pub arrived: f32,
    /// People who came from other provinces of the country.
    pub moved_in: f32,
    /// People who went to other provinces of the country.
    pub moved_out: f32,
}

impl Flow {
    /// Adds another flow to this one, field by field.
    pub fn add(&mut self, other: &Flow) {
        self.births += other.births;
        self.deaths += other.deaths;
        self.exits += other.exits;
        self.arrived += other.arrived;
        self.moved_in += other.moved_in;
        self.moved_out += other.moved_out;
    }

    /// Moves this running figure towards a week's figures, taking `weight` of the difference. The week
    /// is in people that week; the running figure is in people a year.
    fn learn(&mut self, week: &Flow, weight: f32) {
        let toward = |now: &mut f32, week: f32| *now += (week * WEEKS_PER_YEAR - *now) * weight;
        toward(&mut self.births, week.births);
        toward(&mut self.deaths, week.deaths);
        toward(&mut self.exits, week.exits);
        toward(&mut self.arrived, week.arrived);
        toward(&mut self.moved_in, week.moved_in);
        toward(&mut self.moved_out, week.moved_out);
    }
}

/// One week's tally while the week is being run: people, not people a year, province by province.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Week {
    provinces: BTreeMap<u32, Flow>,
}

impl Week {
    pub fn new() -> Self {
        Self::default()
    }

    /// Births, deaths and emigrants in a province this week.
    pub fn grew(&mut self, province: u32, births: f64, deaths: f64, exits: f64) {
        let flow = self.provinces.entry(province).or_default();
        flow.births += births as f32;
        flow.deaths += deaths as f32;
        flow.exits += exits as f32;
    }

    /// People who came into a province from another country this week.
    pub fn arrived(&mut self, province: u32, people: u32) {
        self.provinces.entry(province).or_default().arrived += people as f32;
    }

    /// People who moved from one province to another this week.
    pub fn moved(&mut self, from: u32, to: u32, people: u32) {
        self.provinces.entry(from).or_default().moved_out += people as f32;
        self.provinces.entry(to).or_default().moved_in += people as f32;
    }

    /// Whether anything has been tallied.
    pub fn is_empty(&self) -> bool {
        self.provinces.is_empty()
    }

    /// Folds the week into the running figures: `flows` is every province's, by index, and `weeks` is
    /// how many weeks there have been including this one.
    pub fn fold_into(&self, flows: &mut Vec<Flow>, weeks: u32) {
        if let Some(last) = self.provinces.keys().next_back() {
            if flows.len() <= *last as usize {
                flows.resize(*last as usize + 1, Flow::default());
            }
        }
        // The first year is the mean of the weeks so far, so a figure is right from the first week
        // rather than climbing towards it; after that it is a moving average over about a year.
        let weight = (1.0 / weeks.max(1) as f32).max(1.0 / WEEKS_PER_YEAR);
        let none = Flow::default();
        for (index, flow) in flows.iter_mut().enumerate() {
            flow.learn(self.provinces.get(&(index as u32)).unwrap_or(&none), weight);
        }
    }
}

/// How a people stands, from the model of births and deaths: not what happened last year but what the
/// year's rates are.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct VitalSigns {
    /// Children a woman has over her life, at today's rates.
    pub children_per_woman: f64,
    /// Years a newborn can expect to live, at today's rates.
    pub life_expectancy: f64,
    /// The age half the people are younger than.
    pub median_age: f64,
}

/// A population and how it is changing: what the province and country screens show.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PopulationChange {
    /// How many people.
    pub people: u64,
    /// What happened to them, in people a year.
    pub flow: Flow,
    /// Whether a week has been measured. Before one has, the figures are zero and mean nothing.
    pub measured: bool,
}

impl PopulationChange {
    /// Births less deaths, a year.
    pub fn natural_increase(&self) -> f64 {
        f64::from(self.flow.births) - f64::from(self.flow.deaths)
    }

    /// People coming in from other provinces and from abroad, less those going to other provinces and
    /// abroad. For a country the moves between its provinces cancel, so this is what it gains from
    /// abroad less what it loses.
    pub fn net_migration(&self) -> f64 {
        f64::from(self.flow.moved_in) + f64::from(self.flow.arrived)
            - f64::from(self.flow.moved_out)
            - f64::from(self.flow.exits)
    }

    /// The change in people a year, from every cause.
    pub fn net(&self) -> f64 {
        self.natural_increase() + self.net_migration()
    }

    /// The same as a share of the people, in per cent.
    pub fn growth_percent(&self) -> f64 {
        self.per_hundred(self.net())
    }

    /// Births a year per thousand people.
    pub fn birth_rate(&self) -> f64 {
        self.per_thousand(f64::from(self.flow.births))
    }

    /// Deaths a year per thousand people.
    pub fn death_rate(&self) -> f64 {
        self.per_thousand(f64::from(self.flow.deaths))
    }

    /// Net migration a year per thousand people.
    pub fn migration_rate(&self) -> f64 {
        self.per_thousand(self.net_migration())
    }

    fn per_thousand(&self, people: f64) -> f64 {
        if self.people == 0 {
            0.0
        } else {
            people / self.people as f64 * 1000.0
        }
    }

    fn per_hundred(&self, people: f64) -> f64 {
        self.per_thousand(people) / 10.0
    }

    /// Adds another place's people and flows to this one, for the total of several provinces.
    pub fn add(&mut self, other: &PopulationChange) {
        self.people += other.people;
        self.flow.add(&other.flow);
        self.measured |= other.measured;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn week(province: u32, births: f64, deaths: f64) -> Week {
        let mut week = Week::new();
        week.grew(province, births, deaths, 0.0);
        week
    }

    #[test]
    fn a_week_is_quoted_as_a_year_from_the_first_week() {
        let mut flows = Vec::new();
        week(2, 10.0, 4.0).fold_into(&mut flows, 1);
        assert_eq!(flows.len(), 3);
        assert!((flows[2].births - 520.0).abs() < 1e-3);
        assert!((flows[2].deaths - 208.0).abs() < 1e-3);
        // Provinces that had nothing that week are zero, not missing.
        assert_eq!(flows[0], Flow::default());
    }

    #[test]
    fn the_first_year_is_a_plain_mean() {
        let mut flows = Vec::new();
        week(0, 10.0, 0.0).fold_into(&mut flows, 1);
        week(0, 20.0, 0.0).fold_into(&mut flows, 2);
        // Ten the first week and twenty the second: fifteen a week, 780 a year.
        assert!(
            (flows[0].births - 780.0).abs() < 1e-2,
            "{}",
            flows[0].births
        );
    }

    #[test]
    fn after_a_year_the_figure_follows_a_change_slowly() {
        let mut flows = Vec::new();
        for weeks in 1..=104 {
            week(0, 10.0, 0.0).fold_into(&mut flows, weeks);
        }
        assert!((flows[0].births - 520.0).abs() < 1.0);
        // The births double, and a year on the figure has covered about 63% of the way, 851, and not
        // all of it: it is an average over about a year, not the last week.
        for weeks in 105..=156 {
            week(0, 20.0, 0.0).fold_into(&mut flows, weeks);
        }
        assert!(
            flows[0].births > 800.0 && flows[0].births < 900.0,
            "{}",
            flows[0].births
        );
    }

    #[test]
    fn a_move_leaves_one_province_and_arrives_in_another() {
        let mut tally = Week::new();
        tally.moved(1, 3, 40);
        let mut flows = Vec::new();
        tally.fold_into(&mut flows, 1);
        assert!((flows[1].moved_out - 40.0 * 52.0).abs() < 1e-2);
        assert!((flows[3].moved_in - 40.0 * 52.0).abs() < 1e-2);
        let mut country = PopulationChange::default();
        for flow in &flows {
            country.add(&PopulationChange {
                people: 1000,
                flow: *flow,
                measured: true,
            });
        }
        // Inside one country the moves cancel.
        assert!(country.net_migration().abs() < 1e-2);
    }

    #[test]
    fn rates_are_per_thousand_and_growth_is_per_cent() {
        let change = PopulationChange {
            people: 100_000,
            flow: Flow {
                births: 1200.0,
                deaths: 1000.0,
                exits: 100.0,
                arrived: 20.0,
                moved_in: 50.0,
                moved_out: 30.0,
            },
            measured: true,
        };
        assert!((change.birth_rate() - 12.0).abs() < 1e-9);
        assert!((change.death_rate() - 10.0).abs() < 1e-9);
        assert!((change.natural_increase() - 200.0).abs() < 1e-9);
        assert!((change.net_migration() + 60.0).abs() < 1e-9);
        assert!((change.net() - 140.0).abs() < 1e-9);
        assert!((change.growth_percent() - 0.14).abs() < 1e-9);
        assert_eq!(PopulationChange::default().birth_rate(), 0.0);
    }
}
