//! The complete simulation state — everything a save file must preserve.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::clock::{Clock, Speed};
use crate::country::{Country, CountryTag};
use crate::date::Date;
use crate::scenario::ScenarioId;

/// Upper bound on days simulated in a single frame, so a stall cannot turn
/// into a burst of ticks that stalls the game further.
const MAX_DAYS_PER_FRAME: u32 = 32;

/// The authoritative game state.
///
/// Countries live in a [`BTreeMap`] rather than a `HashMap` because iteration
/// order feeds the simulation: with a hash map, two runs of the same save could
/// process countries in different orders and diverge. Ordered iteration keeps
/// ticks deterministic, which is what makes saves reproducible and will make
/// multiplayer desync debuggable later.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameState {
    pub scenario: ScenarioId,
    pub date: Date,
    pub clock: Clock,
    /// The country the player controls. `None` is an observer game.
    pub player: Option<CountryTag>,
    pub countries: BTreeMap<CountryTag, Country>,
    /// Days simulated since the scenario start. Redundant with `date`, but
    /// stored so the save browser can show play length without doing calendar
    /// arithmetic against a scenario table that may have shifted.
    pub days_elapsed: u64,
}

impl GameState {
    /// Creates a state at a scenario's opening day, with no countries yet.
    ///
    /// Countries are populated separately from the map data, which keeps this
    /// crate free of any dependency on geometry or file formats.
    pub fn new(scenario: ScenarioId) -> Self {
        Self {
            scenario,
            date: scenario.start_date(),
            clock: Clock::new(),
            player: None,
            countries: BTreeMap::new(),
            days_elapsed: 0,
        }
    }

    pub fn insert_country(&mut self, country: Country) {
        self.countries.insert(country.tag, country);
    }

    pub fn country(&self, tag: CountryTag) -> Option<&Country> {
        self.countries.get(&tag)
    }

    /// The player's country, if a playable one is set.
    pub fn player_country(&self) -> Option<&Country> {
        self.player.and_then(|tag| self.countries.get(&tag))
    }

    /// The last day this scenario runs to.
    pub fn end_date(&self) -> Date {
        self.scenario.definition().end_date()
    }

    /// Whether the campaign has run past its end date.
    pub fn is_finished(&self) -> bool {
        self.date >= self.end_date()
    }

    /// Advances real time and runs one simulation tick per elapsed day.
    ///
    /// Returns the number of days simulated. The clock is paused automatically
    /// when the campaign reaches its end date so it cannot run past it.
    pub fn update(&mut self, delta_seconds: f64) -> u32 {
        if self.is_finished() {
            self.clock.set_speed(Speed::Paused);
            return 0;
        }

        let days = self.clock.advance(delta_seconds, MAX_DAYS_PER_FRAME);
        for _ in 0..days {
            self.tick_day();
            if self.is_finished() {
                self.clock.set_speed(Speed::Paused);
                break;
            }
        }
        days
    }

    /// Advances exactly one day. This is the seam every future simulation
    /// system hangs off — economy, population, diplomacy, war.
    fn tick_day(&mut self) {
        self.date = self.date.add_days(1);
        self.days_elapsed += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::country::Country;

    fn tag(text: &str) -> CountryTag {
        CountryTag::new(text).unwrap()
    }

    #[test]
    fn new_state_starts_on_the_scenario_date_and_paused() {
        let state = GameState::new(ScenarioId::ModernDay2016);
        assert_eq!(state.date, Date::ymd(2016, 1, 1));
        assert!(state.clock.is_paused());
        assert_eq!(state.days_elapsed, 0);
    }

    #[test]
    fn ticking_advances_the_calendar_by_the_days_elapsed() {
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        state.clock.set_speed(Speed::Speed1); // one day per real second
        let days = state.update(5.0);
        assert_eq!(days, 5);
        assert_eq!(state.date, Date::ymd(1836, 1, 6));
        assert_eq!(state.days_elapsed, 5);
    }

    #[test]
    fn simulation_stops_and_pauses_at_the_scenario_end() {
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        // Jump to the day before the end so the boundary is reached in one tick.
        state.date = state.end_date().add_days(-1);
        state.clock.set_speed(Speed::Speed5);
        state.update(10.0);
        assert_eq!(state.date, state.end_date());
        assert!(state.is_finished());
        assert!(state.clock.is_paused(), "clock must stop at the end date");

        // A finished campaign must not advance further even if resumed.
        state.clock.set_speed(Speed::Speed5);
        assert_eq!(state.update(10.0), 0);
        assert_eq!(state.date, state.end_date());
    }

    #[test]
    fn country_iteration_order_is_deterministic() {
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        for name in ["ZAF", "USA", "FRA", "ENG"] {
            state.insert_country(Country::new(tag(name), name));
        }
        let order: Vec<_> = state.countries.keys().map(|t| t.to_string()).collect();
        assert_eq!(order, ["ENG", "FRA", "USA", "ZAF"]);
    }

    #[test]
    fn player_country_resolves_through_the_tag() {
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        state.insert_country(Country::new(tag("USA"), "United States of America"));
        state.player = Some(tag("USA"));
        assert_eq!(
            state.player_country().map(|c| c.name.as_str()),
            Some("United States of America")
        );

        // A tag with no matching country is not a panic, just no country.
        state.player = Some(tag("XXX"));
        assert!(state.player_country().is_none());
    }
}
