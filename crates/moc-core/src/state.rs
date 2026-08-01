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
    /// Provinces the player has renamed, keyed by province index.
    ///
    /// Renaming is a campaign-level act, not an edit to the map: the artwork
    /// and its definition files are untouched, and a different campaign on the
    /// same map sees the original names. Keeping the overrides here rather than
    /// in the view layer is what makes them survive a save.
    ///
    /// Keyed by a raw index rather than a province type because this crate
    /// deliberately knows nothing about the map layer; the index is an opaque
    /// handle it stores and hands back.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub province_names: BTreeMap<u32, String>,
    /// Population of every province, indexed by province.
    ///
    /// A dense vector rather than a map because every province has a figure and
    /// every figure will change once population is simulated — this is the
    /// array the demographic tick will walk each month.
    ///
    /// It lives in the state rather than beside the map because it is the one
    /// thing here that a campaign changes: the map's `population.csv` says what
    /// the world looked like on the scenario's opening day, and from the first
    /// tick onwards this is the truth. Every total above a province — state,
    /// region, continent, country — is summed from it rather than stored, so
    /// none of them can drift out of agreement with it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub province_population: Vec<u32>,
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
            province_names: BTreeMap::new(),
            province_population: Vec::new(),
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

    /// The player's name for a province, if they have renamed it.
    pub fn province_name(&self, province: u32) -> Option<&str> {
        self.province_names.get(&province).map(String::as_str)
    }

    /// Renames a province for this campaign.
    ///
    /// An empty or whitespace-only name clears the override, restoring the
    /// map's own name rather than leaving the province nameless.
    pub fn rename_province(&mut self, province: u32, name: &str) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            self.province_names.remove(&province);
        } else {
            self.province_names.insert(province, trimmed.to_owned());
        }
    }

    /// Seeds every province's population at the start of a campaign.
    pub fn set_province_populations(&mut self, populations: Vec<u32>) {
        self.province_population = populations;
    }

    /// A province's population, or zero for one the map has no figure for.
    pub fn province_population(&self, province: u32) -> u32 {
        self.province_population
            .get(province as usize)
            .copied()
            .unwrap_or(0)
    }

    /// Sets a province's population, growing the table if it has to.
    pub fn set_province_population(&mut self, province: u32, people: u32) {
        let index = province as usize;
        if index >= self.province_population.len() {
            self.province_population.resize(index + 1, 0);
        }
        self.province_population[index] = people;
    }

    /// Everyone alive in the world.
    ///
    /// Summed rather than tracked, for the same reason a state's population is:
    /// a running total maintained alongside the provinces is a total that can
    /// come to disagree with them.
    pub fn world_population(&self) -> u64 {
        self.province_population
            .iter()
            .map(|&count| u64::from(count))
            .sum()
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
    fn renaming_a_province_survives_a_save() {
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        state.rename_province(42, "Königsberg");
        assert_eq!(state.province_name(42), Some("Königsberg"));

        let bytes = crate::save::encode("Renamed", &state).unwrap();
        let (_, restored) = crate::save::decode(&bytes, std::path::Path::new("test")).unwrap();
        assert_eq!(restored.province_name(42), Some("Königsberg"));
    }

    #[test]
    fn an_empty_rename_restores_the_map_name() {
        // Clearing the field should give the province its original name back,
        // not leave it blank.
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        state.rename_province(7, "Somewhere");
        state.rename_province(7, "   ");
        assert_eq!(state.province_name(7), None);
        assert!(state.province_names.is_empty());
    }

    #[test]
    fn renames_are_trimmed_and_only_stored_when_set() {
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        assert_eq!(state.province_name(1), None);
        state.rename_province(1, "  Vienna  ");
        assert_eq!(state.province_name(1), Some("Vienna"));
    }

    #[test]
    fn saves_written_before_renames_existed_still_load() {
        // The field is skipped when empty, so an older save has no key for it
        // at all; deserialising must not fail on that.
        let state = GameState::new(ScenarioId::GrandCampaign1836);
        let json = serde_json::to_string(&state).unwrap();
        assert!(
            !json.contains("province_names"),
            "an empty override map should not be written at all"
        );
        let restored: GameState = serde_json::from_str(&json).unwrap();
        assert!(restored.province_names.is_empty());
    }

    #[test]
    fn province_populations_survive_a_save() {
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        state.set_province_populations(vec![1200, 0, 43_000]);
        assert_eq!(state.province_population(2), 43_000);
        assert_eq!(state.world_population(), 44_200);

        let bytes = crate::save::encode("Peopled", &state).unwrap();
        let (_, restored) = crate::save::decode(&bytes, std::path::Path::new("test")).unwrap();
        assert_eq!(restored.province_population, state.province_population);
    }

    #[test]
    fn a_province_beyond_the_table_reads_as_zero_and_writes_by_growing() {
        // The table is sized by the map, so a province the map added after a
        // save was written must not panic on read.
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        state.set_province_populations(vec![10, 20]);
        assert_eq!(state.province_population(99), 0);

        state.set_province_population(4, 500);
        assert_eq!(state.province_population(4), 500);
        assert_eq!(state.province_population(3), 0);
        assert_eq!(state.world_population(), 530);
    }

    #[test]
    fn saves_written_before_population_existed_still_load() {
        let state = GameState::new(ScenarioId::GrandCampaign1836);
        let json = serde_json::to_string(&state).unwrap();
        assert!(
            !json.contains("province_population"),
            "an empty population table should not be written at all"
        );
        let restored: GameState = serde_json::from_str(&json).unwrap();
        assert!(restored.province_population.is_empty());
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
