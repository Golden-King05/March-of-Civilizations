//! Start scenarios.
//!
//! A scenario is the set of starting conditions the player picks from the new
//! game screen. Two ship today; the type is an enum rather than data-driven
//! content so that adding a third is a compile-checked change until the
//! content pipeline exists.

use serde::{Deserialize, Serialize};

use crate::date::Date;
use crate::tr;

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

    pub fn title(self) -> String {
        self.definition().title()
    }
}

/// Static description of a start scenario.
pub struct ScenarioDef {
    pub id: ScenarioId,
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
    /// The scenario's name, in the language in use.
    pub fn title(&self) -> String {
        match self.id {
            ScenarioId::GrandCampaign1836 => tr!("scenario.grand_campaign_1836.title"),
            ScenarioId::ModernDay2016 => tr!("scenario.modern_day_2016.title"),
        }
    }

    /// One line for the scenario list: the date it starts on and what is going on.
    pub fn summary(&self) -> String {
        let date = crate::i18n::date_long(self.start_date());
        match self.id {
            ScenarioId::GrandCampaign1836 => {
                tr!("scenario.grand_campaign_1836.summary", date = date)
            }
            ScenarioId::ModernDay2016 => tr!("scenario.modern_day_2016.summary", date = date),
        }
    }

    /// Longer flavour text shown once a scenario is selected.
    pub fn description(&self) -> String {
        match self.id {
            ScenarioId::GrandCampaign1836 => tr!("scenario.grand_campaign_1836.description"),
            ScenarioId::ModernDay2016 => tr!("scenario.modern_day_2016.description"),
        }
    }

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
    start: (1836, 1, 1),
    end: (1936, 1, 1),
};

pub static MODERN_DAY_2016: ScenarioDef = ScenarioDef {
    id: ScenarioId::ModernDay2016,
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
                def.title()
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
