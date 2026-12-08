//! The complete simulation state — everything a save file must preserve.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::clock::{Clock, Speed};
use crate::country::{Country, CountryTag};
use crate::date::Date;
use crate::scenario::ScenarioId;
use crate::tech::{Research, StartingLevels, TechTree};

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
    /// Set at the new game screen. `false` — the default, and what every
    /// existing save has — means the scenario's own end date applies as
    /// normal; `true` means the campaign runs indefinitely.
    #[serde(default)]
    pub end_date_disabled: bool,
    /// Set at the new game screen. `true` — the default, and what every
    /// existing save has — means Somaliland, Kosovo and Palestine start as
    /// their own countries; `false` folds each into the country that claims
    /// it (Somalia, Serbia and Israel respectively) instead.
    ///
    /// This only decides how the map is seeded, so it lives here rather than
    /// only in the map loader: a save must remember which way its own
    /// campaign started, independent of whatever the new game screen is set
    /// to when the save is later loaded.
    #[serde(default = "default_disputed_countries_enabled")]
    pub disputed_countries_enabled: bool,
    pub countries: BTreeMap<CountryTag, Country>,
    /// Every country's extraction buildings.
    ///
    /// `#[serde(default)]` so that saves written before the economy existed
    /// load with an empty ledger rather than refusing to open.
    #[serde(default)]
    pub industry: crate::industry::IndustryLedger,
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
    /// Provinces this campaign has moved to a different owner than the map's
    /// own data gives them, keyed by province index.
    ///
    /// Same shape as `province_names`: a sparse override that layers a
    /// campaign-level fact over map data without touching the map itself, so
    /// a different campaign on the same map still starts from the map's own
    /// borders. There is no separate "state owner" or "region owner" table —
    /// annexing a whole state or region is expressed as overriding every
    /// province it contains, which keeps "who owns this province" a single
    /// lookup regardless of which tier an annex happened at.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub province_owners: BTreeMap<u32, CountryTag>,
    /// Countries a whole-country annex has removed from `countries`, mapped
    /// to whoever annexed them.
    ///
    /// An annexed-down-to-nothing country is deleted from `countries`
    /// outright rather than kept as an empty shell, but its tag can still
    /// turn up — on the base map, which draws every country's shape
    /// regardless of who currently holds it, and on a province whose only
    /// recorded owner is still the map's own static one. This is what lets
    /// anything resolving ownership follow an eliminated tag to whoever
    /// holds its territory now, without recording that fact on every one of
    /// its former provinces individually.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub country_owner: BTreeMap<CountryTag, CountryTag>,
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
    /// Which country the map gives each province to, indexed by province.
    ///
    /// Seeded once from the map when the world loads, so that this crate can say
    /// which provinces a country holds — and so whose people work in a given
    /// province's buildings — without a map in hand. The campaign's own changes
    /// of owner sit over it in `province_owners` and `country_owner`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub province_base_owner: Vec<Option<CountryTag>>,
    /// Everything under construction, keyed on the holding paying for it.
    #[serde(default)]
    pub construction: crate::construction::ConstructionLedger,
    /// Where each holding is run from, for the holdings whose capital the
    /// player has moved. Anything absent uses the map's own default.
    #[serde(default, with = "crate::serde_pairs")]
    pub state_capitals: std::collections::BTreeMap<crate::industry::Holding, u32>,
    /// Which holdings have a capital at all, seeded when the world loads.
    ///
    /// Held as a set rather than recomputed because whether a holding has a
    /// seat of government decides whether it can build anything, and the answer
    /// must not depend on the map being present.
    #[serde(default)]
    pub capital_holdings: std::collections::BTreeSet<crate::industry::Holding>,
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
            end_date_disabled: false,
            disputed_countries_enabled: true,
            countries: BTreeMap::new(),
            industry: crate::industry::IndustryLedger::default(),
            days_elapsed: 0,
            province_names: BTreeMap::new(),
            province_owners: BTreeMap::new(),
            country_owner: BTreeMap::new(),
            province_population: Vec::new(),
            province_base_owner: Vec::new(),
            construction: crate::construction::ConstructionLedger::default(),
            state_capitals: std::collections::BTreeMap::new(),
            capital_holdings: std::collections::BTreeSet::new(),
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
    ///
    /// Returned regardless of [`GameState::end_date_disabled`] — it is still
    /// the scenario's own definition of where the story ends, and the save
    /// browser and campaign summary want that even for a campaign playing past
    /// it. [`GameState::is_finished`] is what actually enforces it.
    pub fn end_date(&self) -> Date {
        self.scenario.definition().end_date()
    }

    /// Whether the campaign has run past its end date.
    ///
    /// Always `false` when [`GameState::end_date_disabled`] is set, which is
    /// the entire effect of that flag: nothing else in this file treats the
    /// end date as special, so leaving it unenforced here is enough to let a
    /// campaign run forever.
    pub fn is_finished(&self) -> bool {
        !self.end_date_disabled && self.date >= self.end_date()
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

    /// A province's owner, if this campaign has moved it away from the map's
    /// own data.
    pub fn province_owner(&self, province: u32) -> Option<CountryTag> {
        self.province_owners.get(&province).copied()
    }

    /// Records that a province now belongs to a different country than the
    /// map says, for this campaign only.
    pub fn set_province_owner(&mut self, province: u32, tag: CountryTag) {
        self.province_owners.insert(province, tag);
    }

    /// Where an eliminated country's territory ended up, if a whole-country
    /// annex removed it from `countries`. `None` for a country that either
    /// still exists or was never eliminated.
    pub fn annexed_into(&self, tag: CountryTag) -> Option<CountryTag> {
        self.country_owner.get(&tag).copied()
    }

    /// Seeds which country the map gives each province to.
    pub fn set_province_base_owners(&mut self, owners: Vec<Option<CountryTag>>) {
        self.province_base_owner = owners;
    }

    /// The country that holds a province now, once the campaign's own changes
    /// are laid over the map's: a province moved by an annex, and a country
    /// annexed whole. `None` for a province nobody holds, or before the map's
    /// owners have been seeded.
    pub fn province_country(&self, province: u32) -> Option<CountryTag> {
        let base = self.province_owner(province).or_else(|| {
            self.province_base_owner
                .get(province as usize)
                .copied()
                .flatten()
        })?;
        Some(self.annexed_into(base).unwrap_or(base))
    }

    /// Every country's people, province by province.
    ///
    /// Before the map's owners are seeded (a unit test, a save from before there
    /// were any) a country's people are one undivided head-count.
    fn country_populations(&self) -> BTreeMap<CountryTag, crate::market::Population> {
        let mut by_country: BTreeMap<CountryTag, Vec<(u32, u64)>> = BTreeMap::new();
        if self.province_base_owner.is_empty() && self.province_owners.is_empty() {
            return self
                .countries
                .iter()
                .map(|(tag, country)| {
                    (
                        *tag,
                        crate::market::Population::national(country.population),
                    )
                })
                .collect();
        }
        for province in 0..self.province_population.len() as u32 {
            if let Some(owner) = self.province_country(province) {
                by_country
                    .entry(owner)
                    .or_default()
                    .push((province, u64::from(self.province_population(province))));
            }
        }
        by_country
            .into_iter()
            .map(|(tag, provinces)| (tag, crate::market::Population::new(provinces)))
            .collect()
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
    pub fn update(
        &mut self,
        delta_seconds: f64,
        tech: &TechTree,
        catalogue: &crate::economy::Catalogue,
    ) -> u32 {
        if self.is_finished() {
            self.clock.set_speed(Speed::Paused);
            return 0;
        }

        let days = self.clock.advance(delta_seconds, MAX_DAYS_PER_FRAME);
        for _ in 0..days {
            self.tick_day(tech, catalogue);
            if self.is_finished() {
                self.clock.set_speed(Speed::Paused);
                break;
            }
        }
        days
    }

    /// Advances exactly one day. This is the seam every future simulation
    /// system hangs off — economy, population, diplomacy, war.
    ///
    /// The technology tree is passed in rather than stored because it is
    /// rules, not state: it is identical for every campaign, it is loaded from
    /// the assets directory, and putting it in the save would mean a save could
    /// disagree with the game it is loaded into.
    fn tick_day(&mut self, tech: &TechTree, catalogue: &crate::economy::Catalogue) {
        self.date = self.date.add_days(1);
        self.days_elapsed += 1;
        self.tick_research(tech);
        // The economy runs on a slower clock than everything else. A day is too
        // fine to be worth simulating and far too expensive to run over two
        // hundred countries for a century; a week is cheap and still fast
        // enough that a player watching a price sees it move.
        if self.days_elapsed.is_multiple_of(crate::market::PULSE_DAYS) {
            // Construction first: a building that finishes this week should
            // produce in this week's market rather than waiting for the next.
            self.tick_construction();
            self.tick_market(catalogue, tech);
        }
    }

    /// Advances every building site by one week.
    ///
    /// The labour a holding has to spend comes from its Public Works and from
    /// its capital, and the queue divides it: one site gets all of it and five
    /// get a fifth each, which is the whole of the compounding rule.
    fn tick_construction(&mut self) {
        let industry = &self.industry;
        let capitals = &self.capital_holdings;
        let finished = self.construction.tick_week(|holding| {
            crate::construction::labour(industry, holding, capitals.contains(&holding))
        });
        for done in finished {
            // A finished building goes up unspecialised, exactly as one built
            // instantly used to: it is a shed until somebody says what it is.
            // It stands in the province the site was laid out in, not merely
            // somewhere in the holding that paid for it.
            let plot = crate::industry::Plot {
                state: done.holding.state,
                province: done.province,
                owner: done.holding.owner,
            };
            self.industry.place(plot, done.building, 1);
        }
    }

    /// Resolves one week of production and prices, for every country.
    ///
    /// Each country's market is its own: what its buildings make goes in, what
    /// its buildings and its people want comes out, and the price is whatever
    /// settles the difference. Nothing crosses a border yet, so a country that
    /// grows no food starves next to one throwing grain away — which is wrong,
    /// and is what trade is for.
    fn tick_market(&mut self, catalogue: &crate::economy::Catalogue, tech: &TechTree) {
        if catalogue.is_empty() {
            return;
        }
        let tags: Vec<CountryTag> = self.countries.keys().copied().collect();
        let populations = self.country_populations();
        // Everyone's earnings first, at the prices they already had, so that each
        // country can be placed against the middle income of the whole world.
        // That middle is a fact about all of them at once, so it cannot be
        // found one country at a time.
        let mut all_operations = Vec::with_capacity(tags.len());
        let mut earnings = Vec::new();
        for tag in tags {
            let operations = crate::market::operations(&self.industry, tag, catalogue);
            if let (Some(country), Some(population)) =
                (self.countries.get(&tag), populations.get(&tag))
            {
                earnings.extend(country.market.earnings(&operations, population, catalogue));
            }
            all_operations.push((tag, operations));
        }
        let world = crate::market::median(&earnings);
        let world = (world > 0.0).then_some(world);
        for (tag, operations) in all_operations {
            let Some(country) = self.countries.get_mut(&tag) else {
                continue;
            };
            let population = populations.get(&tag).cloned().unwrap_or_default();
            // What a country has learned decides which goods still answer a need.
            let researched = &country.technologies;
            let has = |key: &str| tech.by_key(key).is_some_and(|id| researched.contains(id));
            country
                .market
                .resolve(&operations, population, catalogue, &has, world);
        }
    }

    /// Advances every nation's research by one day.
    ///
    /// A nation with nothing selected picks the next thing up the tree, so a
    /// campaign left to run does visibly progress rather than sitting still.
    /// That is a placeholder for research priorities the player and the AI will
    /// set later, and it is deliberately the same deterministic choice for
    /// everyone: two runs of one save must not diverge.
    fn tick_research(&mut self, tech: &TechTree) {
        if tech.is_empty() {
            return;
        }
        for country in self.countries.values_mut() {
            if let Some(research) = &mut country.research {
                research.days_done += 1;
                if research.is_complete() {
                    country.technologies.insert(research.tech);
                    country.research = None;
                }
            }
            if country.research.is_none()
                && let Some(next) = tech.next_for(&country.technologies)
                && let Some(technology) = tech.get(next)
            {
                country.research = Some(Research::new(technology));
            }
        }
    }

    /// Seeds every nation's technology from how far along the tree it starts.
    ///
    /// Called once when a campaign begins. A nation with no entry in the levels
    /// file falls back to that file's default row.
    pub fn seed_technology(&mut self, tech: &TechTree, levels: &StartingLevels) {
        let scenario_year = self.scenario.start_date().year();
        for country in self.countries.values_mut() {
            let frontier = levels.frontier(scenario_year, country.tag.as_str());
            country.technologies = tech.researched_by(frontier);
            country.research = tech
                .next_for(&country.technologies)
                .and_then(|id| tech.get(id))
                .map(Research::new);
        }
    }

    /// How many technologies a nation holds.
    pub fn technology_count(&self, tag: CountryTag) -> usize {
        self.country(tag).map_or(0, |c| c.technologies.len())
    }
}

/// Serde default for [`GameState::disputed_countries_enabled`] — `bool`'s own
/// default is `false`, but a save written before this field existed started
/// with disputed countries present, so a missing field must deserialize to
/// `true` rather than silently merging countries that save never had merged.
fn default_disputed_countries_enabled() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::country::Country;
    use crate::economy::Catalogue;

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
        let days = state.update(5.0, &TechTree::default(), &Catalogue::default());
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
        state.update(10.0, &TechTree::default(), &Catalogue::default());
        assert_eq!(state.date, state.end_date());
        assert!(state.is_finished());
        assert!(state.clock.is_paused(), "clock must stop at the end date");

        // A finished campaign must not advance further even if resumed.
        state.clock.set_speed(Speed::Speed5);
        assert_eq!(
            state.update(10.0, &TechTree::default(), &Catalogue::default()),
            0
        );
        assert_eq!(state.date, state.end_date());
    }

    #[test]
    fn disabling_the_end_date_lets_the_campaign_run_past_it() {
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        state.end_date_disabled = true;
        state.date = state.end_date().add_days(-1);
        state.clock.set_speed(Speed::Speed5);

        state.update(10.0, &TechTree::default(), &Catalogue::default());
        assert!(
            state.date > state.end_date(),
            "the campaign should have run straight past its end date"
        );
        assert!(!state.is_finished());
        assert!(
            !state.clock.is_paused(),
            "nothing should auto-pause a campaign with no enforced end"
        );

        // And it keeps going indefinitely, not just one tick past the line.
        // Driven a frame at a time because a single `update` call is itself
        // capped at `MAX_DAYS_PER_FRAME`; the point being tested is that
        // nothing about the end date stops repeated frames from accumulating.
        run_days(&mut state, &TechTree::default(), 3000);
        assert!(state.date > state.end_date().add_days(3000));
        assert!(!state.is_finished());
    }

    #[test]
    fn end_date_still_reports_the_scenarios_own_date_when_disabled() {
        // The flag turns off enforcement, not the underlying fact. The save
        // browser and campaign summary still want to know where the story was
        // originally meant to end.
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        let original_end = state.end_date();
        state.end_date_disabled = true;
        assert_eq!(state.end_date(), original_end);
    }

    #[test]
    fn the_end_date_toggle_survives_a_save() {
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        state.end_date_disabled = true;
        let bytes = crate::save::encode("No End", &state).unwrap();
        let (_, restored) = crate::save::decode(&bytes, std::path::Path::new("test")).unwrap();
        assert!(restored.end_date_disabled);
    }

    #[test]
    fn saves_written_before_the_toggle_existed_default_to_enforced() {
        let state = GameState::new(ScenarioId::GrandCampaign1836);
        let mut json: serde_json::Value =
            serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
        json.as_object_mut().unwrap().remove("end_date_disabled");
        let restored: GameState = serde_json::from_value(json).unwrap();
        assert!(
            !restored.end_date_disabled,
            "an old save with no opinion on the toggle must keep the end date enforced"
        );
    }

    #[test]
    fn disputed_countries_are_enabled_by_default() {
        let state = GameState::new(ScenarioId::GrandCampaign1836);
        assert!(state.disputed_countries_enabled);
    }

    #[test]
    fn the_disputed_countries_toggle_survives_a_save() {
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        state.disputed_countries_enabled = false;
        let bytes = crate::save::encode("Merged", &state).unwrap();
        let (_, restored) = crate::save::decode(&bytes, std::path::Path::new("test")).unwrap();
        assert!(!restored.disputed_countries_enabled);
    }

    #[test]
    fn saves_written_before_the_disputed_toggle_existed_default_to_enabled() {
        let state = GameState::new(ScenarioId::GrandCampaign1836);
        let mut json: serde_json::Value =
            serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
        json.as_object_mut()
            .unwrap()
            .remove("disputed_countries_enabled");
        let restored: GameState = serde_json::from_value(json).unwrap();
        assert!(
            restored.disputed_countries_enabled,
            "an old save with no opinion on the toggle must keep disputed countries as they were"
        );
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
    fn a_province_with_no_annex_reports_no_owner() {
        let state = GameState::new(ScenarioId::GrandCampaign1836);
        assert_eq!(state.province_owner(7), None);
    }

    #[test]
    fn an_annexed_province_reports_its_new_owner() {
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        state.set_province_owner(7, tag("USA"));
        assert_eq!(state.province_owner(7), Some(tag("USA")));
    }

    #[test]
    fn a_second_annex_of_the_same_province_replaces_the_first() {
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        state.set_province_owner(7, tag("USA"));
        state.set_province_owner(7, tag("FRA"));
        assert_eq!(state.province_owner(7), Some(tag("FRA")));
    }

    #[test]
    fn province_ownership_survives_a_save() {
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        state.set_province_owner(42, tag("USA"));

        let bytes = crate::save::encode("Annexed", &state).unwrap();
        let (_, restored) = crate::save::decode(&bytes, std::path::Path::new("test")).unwrap();
        assert_eq!(restored.province_owner(42), Some(tag("USA")));
    }

    #[test]
    fn saves_written_before_province_ownership_existed_still_load() {
        let state = GameState::new(ScenarioId::GrandCampaign1836);
        let json = serde_json::to_string(&state).unwrap();
        assert!(
            !json.contains("province_owners"),
            "an empty override map should not be written at all"
        );
        let restored: GameState = serde_json::from_str(&json).unwrap();
        assert!(restored.province_owners.is_empty());
    }

    #[test]
    fn a_country_that_was_never_annexed_reports_no_redirect() {
        let state = GameState::new(ScenarioId::GrandCampaign1836);
        assert_eq!(state.annexed_into(tag("SOM")), None);
    }

    #[test]
    fn an_eliminated_country_reports_who_holds_its_territory_now() {
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        state.country_owner.insert(tag("SOM"), tag("USA"));
        assert_eq!(state.annexed_into(tag("SOM")), Some(tag("USA")));
    }

    #[test]
    fn country_ownership_survives_a_save() {
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        state.country_owner.insert(tag("SOM"), tag("USA"));

        let bytes = crate::save::encode("Eliminated", &state).unwrap();
        let (_, restored) = crate::save::decode(&bytes, std::path::Path::new("test")).unwrap();
        assert_eq!(restored.annexed_into(tag("SOM")), Some(tag("USA")));
    }

    #[test]
    fn saves_written_before_country_ownership_existed_still_load() {
        let state = GameState::new(ScenarioId::GrandCampaign1836);
        let json = serde_json::to_string(&state).unwrap();
        assert!(
            !json.contains("country_owner"),
            "an empty override map should not be written at all"
        );
        let restored: GameState = serde_json::from_str(&json).unwrap();
        assert!(restored.country_owner.is_empty());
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

    /// A three-technology tree: one root, then two that need it.
    fn sample_tree() -> TechTree {
        let path = std::env::temp_dir().join(format!(
            "moc-state-tech-{}-{:?}.csv",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::write(
            &path,
            "key,name,category,year,months,requires,description\n\
             steam,Steam,industry,1800,6,,A root.\n\
             rail,Rail,industry,1836,6,steam,Needs steam.\n\
             rifle,Rifling,military,1840,6,steam,Also needs steam.\n",
        )
        .unwrap();
        let tree = TechTree::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        tree
    }

    /// Runs the clock for a number of days.
    ///
    /// A single `update` is capped at [`MAX_DAYS_PER_FRAME`], so anything
    /// longer has to be driven a frame at a time — which is what the app does
    /// too.
    fn run_days(state: &mut GameState, tree: &TechTree, days: u32) {
        state.clock.set_speed(Speed::Speed1); // one day per second
        let mut remaining = days;
        while remaining > 0 {
            let chunk = remaining.min(MAX_DAYS_PER_FRAME);
            let advanced = state.update(f64::from(chunk), tree, &Catalogue::default());
            assert_eq!(advanced, chunk, "the clock did not advance as asked");
            remaining -= chunk;
        }
    }

    fn sample_levels(rows: &str) -> StartingLevels {
        let path = std::env::temp_dir().join(format!(
            "moc-state-levels-{}-{:?}.csv",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::write(&path, rows).unwrap();
        let levels = StartingLevels::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        levels
    }

    #[test]
    fn nations_are_seeded_at_different_points_on_the_same_tree() {
        // The whole point of the levels file: one tree, and nations that are
        // not equally far along it.
        let tree = sample_tree();
        let levels = sample_levels(
            "country,tech_1836\n\
             USA,1836\n\
             SOM,1700\n\
             *,1800\n",
        );

        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        for name in ["USA", "SOM", "FRA"] {
            state.insert_country(Country::new(tag(name), name));
        }
        state.seed_technology(&tree, &levels);

        // The frontier has everything dated 1836 or earlier.
        assert_eq!(state.technology_count(tag("USA")), 2);
        // Somalia predates the whole tree.
        assert_eq!(state.technology_count(tag("SOM")), 0);
        // France is unlisted and takes the default row.
        assert_eq!(state.technology_count(tag("FRA")), 1);

        let steam = tree.by_key("steam").unwrap();
        assert!(state.country(tag("USA")).unwrap().has(steam));
        assert!(!state.country(tag("SOM")).unwrap().has(steam));
    }

    #[test]
    fn a_seeded_nation_starts_researching_and_finishes_on_schedule() {
        let tree = sample_tree();
        let levels = sample_levels("country,tech_1836\n*,1800\n");

        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        state.insert_country(Country::new(tag("USA"), "USA"));
        state.seed_technology(&tree, &levels);

        // Holding only the root, the earliest thing above it is next.
        let rail = tree.by_key("rail").unwrap();
        let research = state.country(tag("USA")).unwrap().research.clone().unwrap();
        assert_eq!(research.tech, rail);
        assert_eq!(research.days_required, 180);
        assert_eq!(state.technology_count(tag("USA")), 1);

        // A day short of six months it is still not done.
        run_days(&mut state, &tree, 179);
        assert!(!state.country(tag("USA")).unwrap().has(rail));

        // The next day it completes and the nation moves on to the other branch.
        run_days(&mut state, &tree, 1);
        assert!(state.country(tag("USA")).unwrap().has(rail));
        assert_eq!(state.technology_count(tag("USA")), 2);
        assert_eq!(
            state
                .country(tag("USA"))
                .unwrap()
                .research
                .as_ref()
                .unwrap()
                .tech,
            tree.by_key("rifle").unwrap()
        );
    }

    #[test]
    fn research_stops_when_the_tree_is_exhausted() {
        let tree = sample_tree();
        let levels = sample_levels("country,tech_1836\n*,1900\n");

        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        state.insert_country(Country::new(tag("USA"), "USA"));
        state.seed_technology(&tree, &levels);

        assert_eq!(state.technology_count(tag("USA")), 3);
        assert!(state.country(tag("USA")).unwrap().research.is_none());

        // Running the clock must not panic or invent anything to research.
        run_days(&mut state, &tree, 400);
        assert_eq!(state.technology_count(tag("USA")), 3);
        assert!(state.country(tag("USA")).unwrap().research.is_none());
    }

    #[test]
    fn ticking_with_an_empty_tree_is_harmless() {
        // The tech files are content and can be missing; a campaign must still
        // run rather than refusing to start or panicking each day.
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        state.insert_country(Country::new(tag("USA"), "USA"));
        run_days(&mut state, &TechTree::default(), 10);
        assert_eq!(state.days_elapsed, 10);
        assert_eq!(state.technology_count(tag("USA")), 0);
    }

    #[test]
    fn technology_survives_a_save() {
        let tree = sample_tree();
        let levels = sample_levels("country,tech_1836\n*,1836\n");

        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        state.insert_country(Country::new(tag("USA"), "USA"));
        state.seed_technology(&tree, &levels);
        run_days(&mut state, &tree, 30);

        let bytes = crate::save::encode("Researching", &state).unwrap();
        let (_, restored) = crate::save::decode(&bytes, std::path::Path::new("test")).unwrap();
        assert_eq!(restored, state);

        let before = state.country(tag("USA")).unwrap();
        let after = restored.country(tag("USA")).unwrap();
        assert_eq!(after.technologies, before.technologies);
        assert_eq!(after.research, before.research);
        assert_eq!(after.research.as_ref().unwrap().days_done, 30);
    }

    #[test]
    fn saves_written_before_technology_existed_still_load() {
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        state.insert_country(Country::new(tag("USA"), "USA"));
        let json = serde_json::to_string(&state).unwrap();
        assert!(
            !json.contains("technologies"),
            "an empty technology set should not be written at all"
        );
        let restored: GameState = serde_json::from_str(&json).unwrap();
        assert!(
            restored
                .country(tag("USA"))
                .unwrap()
                .technologies
                .is_empty()
        );
        assert!(restored.country(tag("USA")).unwrap().research.is_none());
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
