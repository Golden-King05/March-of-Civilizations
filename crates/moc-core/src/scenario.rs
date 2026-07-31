//! Start scenarios.
//!
//! A scenario is the set of starting conditions the player picks from the new
//! game screen. Two ship today; the type is an enum rather than data-driven
//! content so that adding a third is a compile-checked change until the
//! content pipeline exists.

use serde::{Deserialize, Serialize};

use crate::date::Date;

/// Identifies a start scenario. Stored in saves so a loaded game knows which
/// starting conditions it was built from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ScenarioId {
    /// The classic 1836 start, matching the grand campaign's opening day.
    #[default]
    GrandCampaign1836,
    /// A modern start on 1 January 2016.
    ModernDay2016,
}

impl ScenarioId {
    /// Every scenario, in the order the new game screen lists them.
    pub const ALL: [ScenarioId; 2] = [ScenarioId::GrandCampaign1836, ScenarioId::ModernDay2016];

    pub fn definition(self) -> &'static ScenarioDef {
        match self {
            ScenarioId::GrandCampaign1836 => &GRAND_CAMPAIGN_1836,
            ScenarioId::ModernDay2016 => &MODERN_DAY_2016,
        }
    }

    pub fn start_date(self) -> Date {
        self.definition().start_date()
    }

    pub fn title(self) -> &'static str {
        self.definition().title
    }
}

/// Static description of a start scenario.
pub struct ScenarioDef {
    pub id: ScenarioId,
    pub title: &'static str,
    /// One-line summary for the scenario list.
    pub summary: &'static str,
    /// Longer flavour text shown once a scenario is selected.
    pub description: &'static str,
    /// Start date as `(year, month, day)`.
    ///
    /// Kept as raw fields because [`Date`] construction is not a `const fn`;
    /// [`ScenarioDef::start_date`] validates them on access, and the scenario
    /// tests below assert every shipped scenario converts cleanly.
    pub start: (i32, u32, u32),
    /// Last day the scenario runs to, after which the campaign ends.
    pub end: (i32, u32, u32),
}

impl ScenarioDef {
    #[track_caller]
    pub fn start_date(&self) -> Date {
        Date::ymd(self.start.0, self.start.1, self.start.2)
    }

    #[track_caller]
    pub fn end_date(&self) -> Date {
        Date::ymd(self.end.0, self.end.1, self.end.2)
    }
}

pub static GRAND_CAMPAIGN_1836: ScenarioDef = ScenarioDef {
    id: ScenarioId::GrandCampaign1836,
    title: "The Grand Campaign",
    summary: "1 January 1836 - the dawn of the industrial age.",
    description: "Steam and steel are remaking the world. Empires stand at their height, \
                  revolutions simmer beneath them, and the factory is about to overturn an \
                  order that has stood for centuries. Guide your nation from the age of sail \
                  to the modern world.",
    start: (1836, 1, 1),
    end: (1936, 1, 1),
};

pub static MODERN_DAY_2016: ScenarioDef = ScenarioDef {
    id: ScenarioId::ModernDay2016,
    title: "Modern Day",
    summary: "1 January 2016 - a world on the edge of upheaval.",
    description: "The post-war order is fraying. Populist movements are gathering across the \
                  democracies, great power rivalry has returned, and a decade of shocks lies \
                  just over the horizon. History from here is unwritten.",
    start: (2016, 1, 1),
    end: (2116, 1, 1),
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scenario_has_valid_dates_that_run_forward() {
        for id in ScenarioId::ALL {
            let def = id.definition();
            // Panics here would mean a bad hardcoded literal, which is exactly
            // what this test exists to catch before it reaches a player.
            let start = def.start_date();
            let end = def.end_date();
            assert!(
                start < end,
                "{} starts at {start} but ends at {end}",
                def.title
            );
        }
    }

    #[test]
    fn definition_lookup_is_self_consistent() {
        // A copy-paste error in `definition` would return another scenario's
        // data under the wrong id, which nothing else would catch.
        for id in ScenarioId::ALL {
            assert_eq!(id.definition().id, id);
        }
    }

    #[test]
    fn start_dates_match_the_advertised_scenarios() {
        assert_eq!(
            ScenarioId::GrandCampaign1836.start_date(),
            Date::ymd(1836, 1, 1)
        );
        assert_eq!(
            ScenarioId::ModernDay2016.start_date(),
            Date::ymd(2016, 1, 1)
        );
    }
}
