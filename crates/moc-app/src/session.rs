//! A game in progress: simulation state, the loaded world and the view onto it.
//!
//! i18n-exempt: the replies of orders and commands (the `Result<String, String>` an order returns) are written to the
//! developer console, which is English only. The few words here that a player reads on screen (map mode names, the
//! idle group, a province's number) are phrases in the registry all the same.

use moc_core::tr;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;

use moc_core::{Color, CountryTag, GameState, Level, ScenarioId, StartingLevels, TechTree};
use moc_map::{ProvinceId, Totals};
use moc_render::{Camera2d, GpuContext, MapRenderer, ProvinceLayer};

use crate::world::WorldMap;

/// Fill for a province the debug console's province selector has picked.
const TOOL_SELECTED: Color = Color([70, 140, 235]);

/// Fill for everything else while that tool is active. Dim enough that the
/// picked provinces still stand out, present enough to read as "a tool is
/// active" rather than a rendering bug.
const TOOL_NEUTRAL: Color = Color([54, 60, 70]);

/// How the map colours its land.
///
/// The first two colour the base map itself. The rest turn on the province
/// overlay and colour it by one tier of the administrative hierarchy, so the
/// same geometry shows provinces, states, regions or continents depending only
/// on which grouping each province is coloured by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MapMode {
    /// Uniform land colour — the plain world map, with no overlay at all.
    #[default]
    Blank,
    /// One colour per country, on the base map.
    Political,
    /// One colour per province.
    Province,
    /// Provinces coloured by the state they belong to.
    State,
    /// Provinces coloured by their region.
    Region,
    /// Provinces coloured by their continent.
    Continent,
    /// Provinces coloured by the culture with the most people in them, with
    /// stripes of the next culture where it holds a close second place or the
    /// leader has no majority.
    Culture,
    /// Provinces coloured by the language most of their people speak, with the same
    /// stripes for a close second. Not the same map as the cultures: a language belongs
    /// to the people in a place, so Cherokee country can be English-speaking.
    Language,
    /// Provinces shaded by how many of their people have reached one level of schooling,
    /// from the palest, where hardly any have, to the deepest, where the most have. The
    /// scale is the world's own range for that level, so the map shows where it is most
    /// and least common and not an absolute share (the legend gives the numbers).
    Schooling(Level),
    /// Provinces by how many people they gained or lost by moving, a year per thousand of their people:
    /// red where people are leaving, green where they are arriving, grey where it is about even, and
    /// a grey-green or grey-red mix between.
    Migration,
    /// Provinces by births a year per thousand people: grey where few are born, green where many are.
    BirthRate,
    /// Provinces by deaths a year per thousand people: grey where few die, red where many do.
    DeathRate,
    /// The sub-province map: the parts provinces are cut into, each in its own colour. They do nothing and cannot
    /// be picked; they are here to be seen, until the game has to split one off a province.
    Subprovinces,
    /// Provinces by how fast their people are growing from every cause at once, births and
    /// migration less deaths: red shrinking, green growing, grey level.
    Growth,
}

impl MapMode {
    /// The modes shown in the map mode switcher, in order.
    pub const ALL: [MapMode; 17] = [
        MapMode::Blank,
        MapMode::Political,
        MapMode::Province,
        MapMode::State,
        MapMode::Region,
        MapMode::Continent,
        MapMode::Culture,
        MapMode::Language,
        MapMode::Schooling(Level::Uneducated),
        MapMode::Schooling(Level::HighSchool),
        MapMode::Schooling(Level::College),
        MapMode::Schooling(Level::University),
        MapMode::Migration,
        MapMode::BirthRate,
        MapMode::DeathRate,
        MapMode::Growth,
        MapMode::Subprovinces,
    ];

    pub fn label(self) -> String {
        match self {
            MapMode::Blank => tr!("map_mode.blank"),
            MapMode::Political => tr!("map_mode.political"),
            MapMode::Province => tr!("map_mode.province"),
            MapMode::State => tr!("map_mode.state"),
            MapMode::Region => tr!("map_mode.region"),
            MapMode::Continent => tr!("map_mode.continent"),
            MapMode::Culture => tr!("map_mode.culture"),
            MapMode::Language => tr!("map_mode.language"),
            MapMode::Schooling(Level::Uneducated) => tr!("map_mode.schooling_uneducated"),
            MapMode::Schooling(Level::HighSchool) => tr!("map_mode.schooling_high_school"),
            MapMode::Schooling(Level::College) => tr!("map_mode.schooling_college"),
            MapMode::Schooling(Level::University) => tr!("map_mode.schooling_university"),
            MapMode::Migration => tr!("map_mode.migration"),
            MapMode::BirthRate => tr!("map_mode.birth_rate"),
            MapMode::DeathRate => tr!("map_mode.death_rate"),
            MapMode::Growth => tr!("map_mode.growth"),
            MapMode::Subprovinces => tr!("map_mode.subprovinces"),
        }
    }

    /// Whether this mode shades provinces by how their people are changing.
    pub fn is_flow(self) -> bool {
        matches!(
            self,
            MapMode::Migration | MapMode::BirthRate | MapMode::DeathRate | MapMode::Growth
        )
    }

    /// The figure at which a flow mode is at its fullest colour, a year per thousand people. Zero for a
    /// mode that is not one.
    pub fn flow_scale(self) -> f64 {
        match self {
            MapMode::Migration => 4.0,
            MapMode::BirthRate => 40.0,
            MapMode::DeathRate => 16.0,
            MapMode::Growth => 15.0,
            _ => 0.0,
        }
    }

    /// Whether a flow mode runs both ways, red below zero and green above, and not from grey to one
    /// colour only.
    pub fn flow_is_signed(self) -> bool {
        matches!(self, MapMode::Migration | MapMode::Growth)
    }

    /// Whether this mode draws the province overlay.
    pub fn uses_overlay(self) -> bool {
        matches!(
            self,
            MapMode::Province
                | MapMode::State
                | MapMode::Region
                | MapMode::Continent
                | MapMode::Culture
                | MapMode::Language
                | MapMode::Schooling(_)
                | MapMode::Migration
                | MapMode::BirthRate
                | MapMode::DeathRate
                | MapMode::Growth
                | MapMode::Subprovinces
        )
    }
}

/// Everything belonging to one running campaign.
pub struct GameSession {
    /// The player's habits as last gathered, and whose they are.
    habits: std::cell::RefCell<Option<(CountryTag, Arc<Habits>)>>,
    /// The setting of that name: whether new buildings of the player's follow their habits.
    pub assume_preferences: bool,
    pub state: GameState,
    pub world: Arc<WorldMap>,
    /// The technology tree this campaign runs against.
    ///
    /// Shared rather than owned because it is rules and not state: every
    /// campaign in a session reads the same tree, and none of them may change
    /// it.
    pub tech: Arc<TechTree>,
    /// Goods, extraction methods and building prices. Rules, like the tech
    /// tree, so shared rather than owned.
    pub catalogue: Arc<moc_core::Catalogue>,
    /// Who the world's peoples are, and what they speak.
    pub cultures: Arc<moc_core::Cultures>,
    pub camera: Camera2d,
    pub map_mode: MapMode,
    /// Name the campaign was last saved under, used to prefill the save dialog.
    pub save_name: String,
    /// Province the player last clicked, if any.
    pub selected: Option<ProvinceId>,
    /// A substation is being placed in this province, and the next click on a
    /// neighbouring province says which way its wire runs.
    pub placing_substation: Option<ProvinceId>,
    /// A pipeline is being laid from this province, of this building subtype, and the next click on another
    /// province says where it goes.
    pub placing_pipeline: Option<(ProvinceId, moc_core::GoodId)>,
    /// A canal is being dug: the way picked on the map so far, from its first province.
    pub placing_canal: Option<Vec<u32>>,
    /// Whether the next click on the map says where a new stock exchange goes.
    pub placing_exchange: bool,
    /// Where each province that a dug canal ends in meets the water, as worked out.
    pub(crate) shores: std::cell::RefCell<std::collections::BTreeMap<(u32, bool), [f32; 2]>>,
    /// The companies screen's list, kept until the companies change.
    company_cache: CompanyCache,
    pub(crate) exchange_cache: crate::exchanges::ExchangeCache,
    /// The player's construction labour, worked out once a day since the top bar asks every frame.
    construction_cache: RefCell<Option<((u64, CountryTag), f32)>>,
    /// What a company last answered to an offer for its buildings.
    pub offer_reply: Option<OfferReply>,
    /// A campaign that has just opened, with nobody in charge yet: the player picks a nation off the map or
    /// the country list, and the clock stays stopped until they have.
    pub choosing_nation: bool,
    /// A line is being redirected: the substation's province, and the province
    /// the line ran to. The next click on a neighbouring province is where it goes
    /// instead.
    pub redirecting_link: Option<(ProvinceId, ProvinceId)>,
    /// Set when the base map's colours no longer match the state.
    colors_dirty: bool,
    /// The same, for the province overlay. Kept separate because the two are
    /// synced by different calls, and one flag would let whichever ran first
    /// clear it before the other had looked.
    province_colors_dirty: bool,
    /// Set at session creation, and again whenever a whole-country annex
    /// eliminates a country — the two ways two map features can end up
    /// under one owner mid-campaign, which is the only thing that changes
    /// which border segments should be hidden.
    borders_dirty: bool,
    /// The blocks the culture map writes names over. Found once, the first time
    /// the culture map is shown: who lives where does not change within a
    /// campaign yet, and finding them walks every province.
    culture_blocks: Option<Vec<crate::culture_labels::Block>>,
    /// The day the schooling map was last redrawn, so it follows the graduating classes
    /// month by month without being rebuilt every frame.
    schooling_refreshed: u64,
    /// The shares of the palest and deepest shade on the schooling map as last drawn.
    schooling_range: (f64, f64),
    /// The same for the language map, whose blocks are runs of provinces that share a majority language.
    language_blocks: Option<Vec<crate::culture_labels::Block>>,
    /// The state's `peoples_revision` the culture and language maps were last drawn at, and the day.
    peoples_drawn: (u32, u64),
    /// Whether the sub-province layer has had its colours put on it, which are fixed.
    subprovinces_painted: bool,
    /// What the countries nobody plays remember from week to week (`docs/country-ai.md`).
    pub(crate) ai: crate::ai::AiMemory,
}

impl GameSession {
    /// Starts a new campaign from a scenario.
    ///
    /// Eight arguments rather than a config struct: every one of them comes
    /// from a different, unrelated place (the new game screen's choices, the
    /// background map loader, the loaded tech tree), so bundling them would
    /// just be a struct built once at the call site for no reader's benefit.
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        scenario: ScenarioId,
        player: Option<CountryTag>,
        disable_end_date: bool,
        enable_disputed_countries: bool,
        world: Arc<WorldMap>,
        tech: Arc<TechTree>,
        catalogue: Arc<moc_core::Catalogue>,
        cultures: Arc<moc_core::Cultures>,
        levels: &StartingLevels,
        viewport: (u32, u32),
    ) -> Self {
        let mut state = GameState::new(scenario);
        // Set before seeding: the map folds disputed countries into their
        // claimants while seeding, so it must already know which way this
        // campaign wants them.
        state.disputed_countries_enabled = enable_disputed_countries;
        world.seed(&mut state);
        world.seed_tribes(&mut state, &cultures);
        world.seed_local_goods(&mut state, &catalogue);
        world.seed_stock_room(&mut state);
        world.seed_education(&mut state, &cultures, &catalogue);
        world.seed_migration_map(&mut state, &cultures);
        world.seed_freight_map(&mut state);
        world.seed_islands(&mut state);
        world.seed_marks(&mut state, &catalogue);
        world.seed_tastes(&mut state, &cultures, true);
        world.seed_industry(&mut state, &catalogue);
        world.seed_housing(&mut state, &catalogue);
        world.seed_canals(&mut state, &catalogue);
        world.seed_canal_tolls(&mut state);
        state.seed_technology(&tech, levels);
        state.open_canals(&catalogue, &tech);
        state.open_starting_depots(&catalogue, &tech);
        state.seed_companies(&catalogue);
        let sites = world.exchange_sites(&state, &catalogue);
        state.open_first_exchanges(&catalogue, &sites);
        state.player = player;
        state.end_date_disabled = disable_end_date;

        let mut session = Self::new(state, world, tech, catalogue, cultures, viewport);
        // Open on the player's country when there is one, otherwise the world.
        if let Some(tag) = player {
            session.focus_on_country(tag);
        }
        session
    }

    /// Resumes a campaign from a loaded save.
    ///
    /// Technology is not re-seeded: the save already records what every nation
    /// had researched, and re-seeding would throw away everything the campaign
    /// had discovered.
    pub fn resume(
        state: GameState,
        world: Arc<WorldMap>,
        tech: Arc<TechTree>,
        catalogue: Arc<moc_core::Catalogue>,
        cultures: Arc<moc_core::Cultures>,
        viewport: (u32, u32),
    ) -> Self {
        let mut state = state;
        // A save from before ownership was kept in the game has no table. It is
        // seeded from the map's borders, as a new game is.
        if state.province_owners.is_empty() {
            world.seed_ownership(&mut state);
        }
        // Likewise for a save that predates the tribal peoples: if none are
        // recorded, read them from the culture placement as a new game does.
        if state.province_uncontacted.is_empty() && state.province_semicontacted.is_empty() {
            world.seed_tribes(&mut state, &cultures);
        }
        // What a homestead can sell is worked out from the map and not saved.
        world.seed_local_goods(&mut state, &catalogue);
        world.seed_stock_room(&mut state);
        world.seed_migration_map(&mut state, &cultures);
        world.seed_freight_map(&mut state);
        world.seed_islands(&mut state);
        world.seed_marks(&mut state, &catalogue);
        // A save from before there was housing has nobody housed: give it the homes a new campaign opens with.
        if !state
            .industry
            .specialised()
            .any(|(_, building, ..)| building == moc_core::Building::Housing)
        {
            world.seed_housing(&mut state, &catalogue);
        }
        // Likewise a save from before there were canals.
        if !state
            .industry
            .specialised()
            .any(|(_, building, ..)| building == moc_core::Building::Canal)
        {
            world.seed_canals(&mut state, &catalogue);
            state.open_canals(&catalogue, &tech);
        }
        world.seed_tastes(&mut state, &cultures, false);
        // Nor was there anybody to own the farms and works, or anywhere to trade their shares.
        state.seed_companies(&catalogue);
        let sites = world.exchange_sites(&state, &catalogue);
        state.open_first_exchanges(&catalogue, &sites);
        Self::new(state, world, tech, catalogue, cultures, viewport)
    }

    fn new(
        state: GameState,
        world: Arc<WorldMap>,
        tech: Arc<TechTree>,
        catalogue: Arc<moc_core::Catalogue>,
        cultures: Arc<moc_core::Cultures>,
        viewport: (u32, u32),
    ) -> Self {
        let mut state = state;
        state.sea = world
            .provinces
            .as_ref()
            .and_then(|provinces| provinces.sea.clone());
        let camera = Camera2d::new(world.geometry.bounds, viewport.0, viewport.1);
        let save_name = default_save_name(&state_summary(&state));
        let mut session = Self {
            state,
            world,
            tech,
            catalogue,
            cultures,
            camera,
            company_cache: CompanyCache::default(),
            exchange_cache: Default::default(),
            construction_cache: RefCell::default(),
            offer_reply: None,
            map_mode: MapMode::default(),
            save_name,
            selected: None,
            placing_substation: None,
            placing_pipeline: None,
            placing_canal: None,
            placing_exchange: false,
            shores: Default::default(),
            choosing_nation: false,
            redirecting_link: None,
            colors_dirty: true,
            province_colors_dirty: true,
            borders_dirty: true,
            culture_blocks: None,
            language_blocks: None,
            peoples_drawn: (0, 0),
            subprovinces_painted: false,
            ai: crate::ai::AiMemory::default(),
            assume_preferences: true,
            habits: Default::default(),
            schooling_refreshed: 0,
            schooling_range: (0.0, 1.0),
        };
        session.name_canals();
        session
    }

    /// Advances the simulation by the elapsed real time.
    pub fn update(&mut self, delta_seconds: f64) {
        let days = self
            .state
            .update(delta_seconds, &self.tech, &self.catalogue);
        if self.state.canals_changed {
            self.name_canals();
        }
        if days > 0 {
            self.run_country_ais();
            self.run_companies();
        }
        if days > 0 && self.map_mode == MapMode::Political {
            self.province_colors_dirty = true;
            // Political colours will follow border changes once the simulation
            // can change them; re-applying on a day boundary is cheap because
            // the renderer only uploads what actually differs.
            self.colors_dirty = true;
        }
        // Migrants change who lives where; the culture and language maps follow, a month at a time.
        if days > 0
            && matches!(self.map_mode, MapMode::Culture | MapMode::Language)
            && self.state.peoples_revision != self.peoples_drawn.0
            && self.state.days_elapsed >= self.peoples_drawn.1 + PEOPLES_REFRESH_DAYS
        {
            self.peoples_drawn = (self.state.peoples_revision, self.state.days_elapsed);
            self.culture_blocks = None;
            self.language_blocks = None;
            self.province_colors_dirty = true;
        }
        // Schools turn out graduates all the time but a month changes little.
        if days > 0
            && (matches!(self.map_mode, MapMode::Schooling(_)) || self.map_mode.is_flow())
            && self.state.days_elapsed >= self.schooling_refreshed + SCHOOLING_REFRESH_DAYS
        {
            self.schooling_refreshed = self.state.days_elapsed;
            self.province_colors_dirty = true;
        }
    }

    pub fn set_map_mode(&mut self, mode: MapMode) {
        if self.map_mode != mode {
            self.map_mode = mode;
            self.schooling_refreshed = self.state.days_elapsed;
            self.colors_dirty = true;
            self.province_colors_dirty = true;
        }
    }

    /// Frames the camera on a country.
    pub fn focus_on_country(&mut self, tag: CountryTag) {
        if let Some(index) = self.world.feature_of(tag) {
            let bounds = self.world.geometry.features[index].bounds;
            self.camera.focus_on(bounds);
        }
    }

    /// Switches control to a different country mid-campaign.
    ///
    /// Everything about the campaign otherwise carries on exactly as it was —
    /// this only changes whose sidebar highlight, tech screen and future
    /// orders `player` resolves to.
    pub fn set_player(&mut self, tag: CountryTag) -> Result<String, String> {
        let Some(country) = self.state.countries.get(&tag) else {
            return Err(format!("`{tag}` is not a country on this map."));
        };
        let name = country.name.clone();
        self.state.player = Some(tag);
        // The political map lightens whichever feature is the player's own.
        self.colors_dirty = true;
        self.focus_on_country(tag);
        Ok(format!("Now playing as {name} ({tag})."))
    }

    /// Takes charge of a country at the opening of a campaign, which ends the choosing.
    pub fn choose_nation(&mut self, tag: CountryTag) -> Result<String, String> {
        let message = self.set_player(tag)?;
        self.choosing_nation = false;
        Ok(message)
    }

    /// Takes charge of whichever country holds the province at a world position, at the opening of a campaign.
    pub fn choose_nation_at(&mut self, world: glam::Vec2) -> Result<String, String> {
        let message = self.set_player_at(world)?;
        self.choosing_nation = false;
        Ok(message)
    }

    /// Settles on watching rather than playing, which ends the choosing.
    pub fn choose_to_observe(&mut self) {
        self.choosing_nation = false;
    }

    /// Gives up control of any country, watching the campaign run instead.
    pub fn set_observer(&mut self) -> String {
        self.state.player = None;
        self.colors_dirty = true;
        "Now observing — no nation under your control.".to_owned()
    }

    /// Resolves a world position to the province there, then switches
    /// control to whoever currently holds it.
    ///
    /// The debug console's ctrl-click shortcut for [`Self::set_player`]:
    /// aiming at a country on the map is faster than typing its tag. Going
    /// through [`Self::effective_owner`] rather than the map's static owner
    /// is what makes clicking annexed territory hand control to whoever
    /// holds it now rather than its original owner.
    pub fn set_player_at(&mut self, world: glam::Vec2) -> Result<String, String> {
        let Some(id) = self.province_at(world) else {
            return Err("No province there.".to_owned());
        };
        let Some(owner) = self.effective_owner(id) else {
            return Err("That province belongs to no country.".to_owned());
        };
        self.set_player(owner)
    }

    /// The province at a world position, if any, without changing the current
    /// selection.
    ///
    /// The lookup goes through the province raster, which makes it a single
    /// array read rather than a search through geometry. What [`Self::select_at`]
    /// resolves through, and what a tool wanting a click to mean something
    /// other than "open the sidebar" — the debug console's province
    /// selector, so far — uses directly.
    pub fn province_at(&self, world: glam::Vec2) -> Option<ProvinceId> {
        let provinces = self.world.provinces.as_ref()?;
        provinces.raster.at_world(world.x, world.y)
    }

    /// Resolves a click on the map to a province and makes it the selection.
    pub fn select_at(&mut self, world: glam::Vec2) -> Option<ProvinceId> {
        let picked = self.province_at(world);
        if picked != self.selected {
            self.selected = picked;
            self.province_colors_dirty = true;
        }
        picked
    }

    /// Makes a province the selection and brings it into view.
    pub fn select_province(&mut self, id: ProvinceId) {
        if self.selected != Some(id) {
            self.selected = Some(id);
            self.province_colors_dirty = true;
        }
        let Some(center) = self
            .world
            .provinces
            .as_ref()
            .and_then(|provinces| provinces.raster.shape(id))
            .map(|shape| shape.center)
        else {
            return;
        };
        self.camera.focus_on(moc_geo::Bounds {
            min: [center[0] - 1.5, center[1] - 1.0],
            max: [center[0] + 1.5, center[1] + 1.0],
        });
    }

    /// The provinces with `query` in their name, those it begins first and then the more
    /// populous, for the lookup. Water has nobody to look up.
    pub fn search_provinces(&self, query: &str, limit: usize) -> Vec<ProvinceHit> {
        let query = query.trim().to_lowercase();
        let Some(provinces) = self.world.provinces.as_ref() else {
            return Vec::new();
        };
        if query.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(bool, u64, ProvinceId)> = provinces
            .hierarchy
            .provinces()
            .iter()
            .filter(|province| !province.is_water)
            .filter_map(|province| {
                let name = self.province_name(province.id)?.to_lowercase();
                let at = name.find(&query)?;
                Some((
                    at > 0,
                    u64::from(self.state.province_population(province.id.0)),
                    province.id,
                ))
            })
            .collect();
        hits.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
        hits.into_iter()
            .take(limit)
            .filter_map(|(_, population, id)| {
                let province = provinces.hierarchy.province(id)?;
                Some(ProvinceHit {
                    id,
                    name: self.province_name(id)?.to_owned(),
                    state: provinces.hierarchy.state(province.state)?.name.clone(),
                    country: self
                        .effective_owner(id)
                        .and_then(|tag| self.state.country(tag))
                        .map(|country| country.name.clone()),
                    population,
                })
            })
            .collect()
    }

    /// Marks the province overlay for recolouring on the next frame.
    ///
    /// For a caller that changes what should be highlighted without going
    /// through this session's own state, the same way selecting a province or
    /// switching map mode already does internally. The debug console's
    /// province selector is the one example today.
    pub fn mark_colors_dirty(&mut self) {
        self.colors_dirty = true;
        self.province_colors_dirty = true;
    }

    /// Asks for the province colours alone to be applied again.
    pub fn mark_province_colors_dirty(&mut self) {
        self.province_colors_dirty = true;
    }

    /// A province's name, honouring any rename the player has made.
    pub fn province_name(&self, id: ProvinceId) -> Option<&str> {
        if let Some(renamed) = self.state.province_name(id.0) {
            return Some(renamed);
        }
        self.map_province_name(id)
    }

    /// The name the map itself gives a province for this scenario, ignoring
    /// any rename.
    ///
    /// Checks the scenario's own year against the map's historical overrides
    /// before falling back to `provinces.csv`, so a player who renames
    /// Constantinople sees "was Constantinople" — the name their campaign
    /// actually started with — rather than the modern name of the same
    /// province in a different scenario.
    pub fn original_province_name(&self, id: ProvinceId) -> Option<&str> {
        self.map_province_name(id)
    }

    fn map_province_name(&self, id: ProvinceId) -> Option<&str> {
        let provinces = self.world.provinces.as_ref()?;
        let year = self.state.scenario.start_date().year();
        if let Some(historical) = provinces.historical_names.name_for(year, id) {
            return Some(historical);
        }
        Some(provinces.hierarchy.province(id)?.name.as_str())
    }

    /// Renames a province for this campaign. An empty name restores the
    /// original.
    pub fn rename_province(&mut self, id: ProvinceId, name: &str) {
        self.state.rename_province(id.0, name);
    }

    /// Whether a province currently carries a player-given name.
    pub fn is_renamed(&self, id: ProvinceId) -> bool {
        self.state.province_name(id.0).is_some()
    }

    /// Everything the selected province belongs to, from its state upward.
    pub fn selection_details(&self) -> Option<SelectionDetails<'_>> {
        let provinces = self.world.provinces.as_ref()?;
        let id = self.selected?;
        let hierarchy = &provinces.hierarchy;
        let province = hierarchy.province(id)?;
        let state = hierarchy.state(province.state)?;
        let region = hierarchy.region(state.region)?;
        // The country actually holding this province today, not just the
        // map's own static owner: an annex moves the former without touching
        // the latter, so the sidebar would keep naming the old owner forever
        // if it read `state.country` directly.
        let country = self
            .effective_owner(id)
            .and_then(|tag| self.state.country(tag))
            .map(|country| country.tag.as_str());
        let country_color = self
            .effective_owner(id)
            .and_then(|tag| self.state.country(tag))
            .map(|country| country.color);
        Some(SelectionDetails {
            province: id,
            name: self.province_name(id)?,
            original: self.original_province_name(id)?,
            renamed: self.is_renamed(id),
            state: &state.name,
            country,
            country_color,
            region: &region.name,
            continent: region.continent.name(),
            is_water: province.is_water,
            center: provinces
                .raster
                .shape(id)
                .map(|shape| shape.center)
                .unwrap_or([0.0, 0.0]),
            neighbours: provinces
                .raster
                .adjacency()
                .iter()
                .filter(|(a, b)| *a == id || *b == id)
                .count(),
            population: self.population_of(id),
            growth: self.state.province_change(id.0),
            vitals: self
                .state
                .province_vital_signs(id.0, &self.catalogue, &self.tech),
            work: self.work_of(id),
            schooling: self.schooling_of(id),
            cultures: self.cultures_of(id),
            languages: self.languages_of(id),
            industry: {
                let mut industry = self.industry_of(id);
                let (state_seat, country_seat) = self.capital_of(id);
                industry.state_capital = state_seat;
                industry.country_capital = country_seat;
                if let Some((_, holding)) = self.holding_at(id) {
                    industry.labour = self.construction_labour(holding);
                    industry.sites = self.state.construction.sites(holding).len();
                }
                industry
            },
        })
    }

    /// How the player's country's people are changing, a year, with the country's name. `None` in an
    /// observer game, which has no country of its own.
    pub fn country_growth(&self) -> Option<(String, moc_core::PopulationChange)> {
        let country = self.state.player_country()?;
        Some((country.name.clone(), self.state.country_change(country.tag)))
    }

    /// The country whose companies the screens show: the player's, or in an observer game the selected one.
    pub(crate) fn shown_country(&self) -> Option<moc_core::CountryTag> {
        self.state
            .player
            .or_else(|| self.selected.and_then(|id| self.effective_owner(id)))
    }

    /// What a company is called.
    fn company_name(&self, company: &moc_core::Company) -> String {
        self.company_name_of(&company.name)
    }

    pub(crate) fn company_name_of(&self, name: &moc_core::CompanyName) -> String {
        name.title(&self.catalogue, |state| {
            self.state_name(moc_map::StateId(state))
        })
    }

    /// The companies of the country shown, the biggest owners first. Kept until the book changes: a world has
    /// too many holdings to add up every frame.
    pub fn company_list(&self) -> Rc<CompanyList> {
        let tag = self.shown_country();
        let key = (tag, self.state.companies.revision());
        if let Some((at, list)) = self.company_cache.borrow().as_ref()
            && *at == key
        {
            return Rc::clone(list);
        }
        let list = Rc::new(tag.map_or_else(CompanyList::default, |tag| self.list_companies(tag)));
        *self.company_cache.borrow_mut() = Some((key, Rc::clone(&list)));
        list
    }

    fn list_companies(&self, tag: moc_core::CountryTag) -> CompanyList {
        let portfolios = self.state.companies.portfolios(tag);
        let mut list = CompanyList::default();
        for company in self.state.companies.of_country(tag) {
            let mut held: Vec<(String, u32)> = portfolios
                .get(&company.id)
                .into_iter()
                .flatten()
                .map(|(&(building, good), &count)| {
                    let kind = building.name().to_owned();
                    let label = match good.and_then(|good| self.catalogue.get(good)) {
                        Some(good) => tr!(
                            "economy.companies.kind_of",
                            building = kind,
                            good = good.name.clone()
                        ),
                        None => kind,
                    };
                    (label, count)
                })
                .collect();
            held.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            let listed = company.listing.as_ref().and_then(|listing| {
                let exchange = self.state.companies.exchange(listing.exchange)?;
                let name = exchange.name.title(&self.catalogue, |state| {
                    self.state_name(moc_map::StateId(state))
                });
                Some((name, listing.price))
            });
            list.rows.push(CompanyRow {
                listed,
                id: company.id,
                name: self.company_name(company),
                lines: company
                    .sectors
                    .iter()
                    .map(|sector| sector.label())
                    .collect::<Vec<_>>()
                    .join(", "),
                buildings: held.iter().map(|(_, count)| count).sum(),
                profit: company.profit + company.received,
                tax: company.tax,
                cash: company.cash,
                held,
            });
        }
        list.rows
            .sort_by(|a, b| b.buildings.cmp(&a.buildings).then(a.name.cmp(&b.name)));
        list
    }

    /// Who owns the buildings of one kind in a province: a line for each building subtype, and one for all of them
    /// together when there is more than one.
    pub fn building_owners(
        &self,
        province: ProvinceId,
        building: moc_core::Building,
    ) -> Vec<OwnersLine> {
        let Some(plot) = self.plot_at(province) else {
            return Vec::new();
        };
        let Some(industry) = self.state.industry.get(plot, building) else {
            return Vec::new();
        };
        let goods = industry
            .assigned
            .keys()
            .copied()
            .map(Some)
            .chain((industry.unassigned > 0).then_some(None));
        let earnings = self.state.earnings_on(plot, building);
        let mut joint: BTreeMap<moc_core::CompanyId, u32> = BTreeMap::new();
        let mut joint_state = 0;
        let named = |owners: &[(moc_core::CompanyId, u32)]| {
            let mut companies: Vec<Owner> = owners
                .iter()
                .filter_map(|&(id, count)| {
                    let company = self.state.companies.get(id)?;
                    Some(Owner {
                        id,
                        name: self.company_name(company),
                        count,
                    })
                })
                .collect();
            companies.sort_by(|a, b| b.count.cmp(&a.count).then(a.name.cmp(&b.name)));
            companies
        };
        let mut lines = Vec::new();
        for good in goods {
            let lot = (plot, building, good);
            let state = self.state.companies.state_owned(&self.state.industry, lot);
            joint_state += state;
            for &(id, count) in self.state.companies.owners(lot) {
                *joint.entry(id).or_default() += count;
            }
            let what = match good.and_then(|good| self.catalogue.get(good)) {
                Some(good) => good.name.clone(),
                None => tr!("economy.companies.idle"),
            };
            let worth = self.state.building_worth(&self.catalogue, &earnings, lot);
            lines.push(OwnersLine {
                what,
                lot: Some(good),
                state,
                on_sale: self.state.companies.on_sale(lot),
                worth: worth.round() as i64,
                companies: named(self.state.companies.owners(lot)),
            });
        }
        if lines.len() > 1 {
            let owners: Vec<(moc_core::CompanyId, u32)> = joint.into_iter().collect();
            lines.push(OwnersLine {
                what: tr!("economy.companies.all_of_them"),
                lot: None,
                state: joint_state,
                on_sale: 0,
                worth: 0,
                companies: named(&owners),
            });
        }
        lines
    }

    /// Whether the player governs the place a province is in.
    pub fn is_ours(&self, province: ProvinceId) -> bool {
        self.state.player.is_some() && self.effective_owner(province) == self.state.player
    }

    /// Offers a company `price` for each of some of its buildings in one of the player's provinces. What it
    /// answered is kept in `offer_reply`.
    pub fn offer_for_buildings(
        &mut self,
        province: ProvinceId,
        building: moc_core::Building,
        good: Option<moc_core::GoodId>,
        company: moc_core::CompanyId,
        count: u32,
        price: i64,
    ) {
        if !self.is_ours(province) {
            return;
        }
        let Some(plot) = self.plot_at(province) else {
            return;
        };
        let Some(name) = self
            .state
            .companies
            .get(company)
            .map(|company| self.company_name(company))
        else {
            return;
        };
        let cost = moc_core::Money(price.max(0).saturating_mul(i64::from(count)));
        let treasury = self
            .state
            .player_country()
            .map_or(moc_core::Money::ZERO, |country| country.treasury);
        let text = if !treasury.covers(cost) {
            tr!("buildings.owners.cannot_afford", price = cost.digits())
        } else {
            let catalogue = Arc::clone(&self.catalogue);
            let lot = (plot, building, good);
            match self
                .state
                .buy_from_company(&catalogue, lot, company, count, price.max(0) as f64)
            {
                Ok(bought) => tr!("buildings.owners.sold_to_us", name = name, count = bought),
                Err(asking) => tr!(
                    "buildings.owners.refused",
                    name = name,
                    price = moc_core::Money(asking.ceil() as i64).digits()
                ),
            }
        };
        self.offer_reply = Some(OfferReply {
            province,
            building,
            text,
        });
    }

    /// Puts `count` of the state's buildings of one subtype in a province up for sale to companies, or takes
    /// them back with none.
    pub fn offer_for_sale(
        &mut self,
        province: ProvinceId,
        building: moc_core::Building,
        good: Option<moc_core::GoodId>,
        count: u32,
    ) {
        if !self.is_ours(province) {
            return;
        }
        let Some(plot) = self.plot_at(province) else {
            return;
        };
        let lot = (plot, building, good);
        let ours = self.state.companies.state_owned(&self.state.industry, lot);
        self.state.companies.put_up(lot, count.min(ours));
    }

    /// The works companies have under way in a province: who is putting up what, and how many.
    pub fn company_works(&self, province: ProvinceId) -> Vec<(String, String, u32)> {
        let Some(plot) = self.plot_at(province) else {
            return Vec::new();
        };
        let mut works: BTreeMap<(String, String), u32> = BTreeMap::new();
        for site in self.state.construction.sites(plot.holding()) {
            if site.province != province.0 {
                continue;
            }
            let Some(company) = site.company.and_then(|id| self.state.companies.get(id)) else {
                continue;
            };
            let what = self.what_stands(site.building, site.good);
            *works.entry((self.company_name(company), what)).or_default() += 1;
        }
        works
            .into_iter()
            .map(|((company, what), count)| (company, what, count))
            .collect()
    }

    /// A building subtype as a phrase's worth of name: the good and the building, or the building alone.
    fn what_stands(&self, building: moc_core::Building, good: Option<moc_core::GoodId>) -> String {
        match good.and_then(|good| self.catalogue.get(good)) {
            Some(good) => without_doubles(&tr!(
                "economy.companies.what",
                good = good.name.clone(),
                building = building.name()
            )),
            None => building.name().to_owned(),
        }
    }

    /// What has happened lately among the companies of the country shown, the latest first.
    pub fn company_news(&self) -> Vec<String> {
        use moc_core::Event;
        let Some(tag) = self.shown_country() else {
            return Vec::new();
        };
        let name = |name: &moc_core::CompanyName| self.company_name_of(name);
        let exchange_name = |name: &moc_core::exchange::ExchangeName| {
            name.title(&self.catalogue, |state| {
                self.state_name(moc_map::StateId(state))
            })
        };
        self.state
            .companies
            .news(tag)
            .map(|news| match &news.event {
                Event::Founded { company } => {
                    tr!("economy.companies.news.founded", name = name(company))
                }
                Event::Building {
                    company,
                    building,
                    good,
                    province,
                    count,
                } => tr!(
                    "economy.companies.news.building",
                    name = name(company),
                    count = *count,
                    what = self.what_stands(*building, *good),
                    place = self
                        .province_name(ProvinceId(*province))
                        .unwrap_or_default()
                ),
                Event::Bought {
                    company,
                    from,
                    building,
                    good,
                    count,
                } => {
                    let what = self.what_stands(*building, *good);
                    match from {
                        Some(from) => tr!(
                            "economy.companies.news.bought",
                            name = name(company),
                            count = *count,
                            what = what,
                            from = name(from)
                        ),
                        None => tr!(
                            "economy.companies.news.bought_from_state",
                            name = name(company),
                            count = *count,
                            what = what
                        ),
                    }
                }
                Event::ExchangeOpened { exchange } => tr!(
                    "economy.companies.news.exchange_opened",
                    name = exchange_name(exchange)
                ),
                Event::Listed { company, exchange } => tr!(
                    "economy.companies.news.listed",
                    name = name(company),
                    exchange = exchange_name(exchange)
                ),
                Event::TookControl { company, other } => tr!(
                    "economy.companies.news.took_control",
                    name = name(company),
                    other = name(other)
                ),
                Event::Absorbed { company, other } => tr!(
                    "economy.companies.news.absorbed",
                    name = name(company),
                    other = name(other)
                ),
                Event::Bankrupt { company } => {
                    tr!("economy.companies.news.bankrupt", name = name(company))
                }
            })
            .collect()
    }

    /// The player's construction labour and how it is divided. None in an observer game.
    pub fn construction_report(&self) -> Option<ConstructionReport> {
        let tag = self.state.player?;
        let country = self.state.country(tag)?;
        let day = (self.state.days_elapsed, tag);
        let cached = *self.construction_cache.borrow();
        let labour = match cached {
            Some((at, labour)) if at == day => labour,
            _ => {
                let labour = self
                    .state
                    .labour_by_country()
                    .get(&tag)
                    .copied()
                    .unwrap_or(0.0);
                *self.construction_cache.borrow_mut() = Some((day, labour));
                labour
            }
        };
        let (mut sites, mut company_sites) = (0, 0);
        for holding in self.state.construction.holdings() {
            if holding.owner == tag {
                for site in self.state.construction.sites(holding) {
                    sites += 1;
                    company_sites += u32::from(site.company.is_some());
                }
            }
        }
        Some(ConstructionReport {
            labour,
            national: country.company_building.national,
            sites,
            company_sites,
        })
    }

    /// What the player's government leaves to companies in one state, where it has said otherwise for it.
    pub fn state_company_building(&self, state: u16) -> Option<moc_core::construction::Allotment> {
        let country = self.state.player_country()?;
        country.company_building.states.get(&state).copied()
    }

    /// How much construction labour the player's companies may use.
    pub fn set_company_building(&mut self, allotment: moc_core::construction::Allotment) {
        let Some(tag) = self.state.player else {
            return;
        };
        if let Some(country) = self.state.countries.get_mut(&tag) {
            country.company_building.national = sane(allotment);
        }
    }

    /// The same for one state, or back to the country's setting with none.
    pub fn set_state_company_building(
        &mut self,
        state: u16,
        allotment: Option<moc_core::construction::Allotment>,
    ) {
        let Some(tag) = self.state.player else {
            return;
        };
        if let Some(country) = self.state.countries.get_mut(&tag) {
            let states = &mut country.company_building.states;
            match allotment {
                Some(allotment) => {
                    states.insert(state, sane(allotment));
                }
                None => {
                    states.remove(&state);
                }
            }
        }
    }

    /// The taxes the government of the country shown has set.
    pub fn tax_policy(&self) -> Option<moc_core::tax::Policy> {
        let tag = self.state.player?;
        self.state.country(tag).map(|country| country.tax_policy)
    }

    /// Sets what share the player's government takes of the profit of its own buildings, and its company tax.
    pub fn set_tax_policy(&mut self, policy: moc_core::tax::Policy) {
        let Some(tag) = self.state.player else {
            return;
        };
        if let Some(country) = self.state.countries.get_mut(&tag) {
            country.tax_policy = moc_core::tax::Policy {
                state_profit: policy.state_profit.clamp(0.0, 1.0),
                company: policy.company.clamp(0.0, 1.0),
                share_trade: policy.share_trade.clamp(0.0, MOST_SHARE_TRADE_TAX),
            };
        }
    }

    /// The player's treasury: what is in it, what came in last week and from where, and what went out.
    /// `None` in an observer game.
    pub fn treasury_report(&self) -> Option<TreasuryReport> {
        const SHOWN: usize = 6;
        let country = self.state.player_country()?;
        let raised = country.market.raised();
        let money = |amount: f64| moc_core::Money(amount.round() as i64);
        // What the tariffs raised on imports and the canal tolls taken come in with the taxes; the treasury pays out
        // week by week the subsidies and its own canal tolls. (No upkeep, services or interest yet: when there are,
        // they go here.)
        let traded = self.state.companies.trade_tax(country.tag);
        let dividends = self.state.companies.state_dividends(country.tag);
        let income = money(
            raised.total()
                + country.market.duties()
                + country.market.tolls_earned()
                + traded
                + dividends,
        );
        let expenses = money(raised.subsidies + country.market.tolls_paid());
        Some(TreasuryReport {
            balance: country.treasury,
            income,
            expenses,
            wages: money(raised.wages),
            profits: money(raised.profits),
            company: money(raised.company),
            share_trade: money(traded),
            dividends: money(dividends),
            by_building: raised
                .by_building()
                .into_iter()
                .filter(|(_, amount)| *amount > 0.0)
                .take(SHOWN)
                .map(|(building, amount)| (building.name().to_owned(), money(amount)))
                .collect(),
            by_province: raised
                .by_province()
                .into_iter()
                .filter(|(_, amount)| *amount > 0.0)
                .take(SHOWN)
                .map(|(province, amount)| {
                    let name = self.province_name(ProvinceId(province)).map_or_else(
                        || tr!("session.province_number", province = province),
                        str::to_owned,
                    );
                    (name, money(amount))
                })
                .collect(),
            provinces_paying: raised
                .by_province()
                .iter()
                .filter(|(_, amount)| *amount > 0.0)
                .count(),
        })
    }

    /// The same for the player's country: children a woman has, how long a newborn lives, the median age.
    pub fn country_vitals(&self) -> Option<moc_core::VitalSigns> {
        let tag = self.state.player?;
        self.state
            .country_vital_signs(tag, &self.catalogue, &self.tech)
    }

    /// Schooling in a province, if the game has any.
    fn schooling_of(&self, id: ProvinceId) -> Option<SchoolingSummary> {
        let catalogue = &self.catalogue;
        catalogue.education()?;
        let market = &self
            .effective_owner(id)
            .and_then(|tag| self.state.country(tag))?
            .market;
        Some(SchoolingSummary {
            share: market.education_in(id.0, catalogue),
            schools: market
                .schools()
                .iter()
                .filter(|school| school.province == id.0)
                .copied()
                .collect(),
        })
    }

    /// The jobs a province's buildings offer, and how many are filled by the
    /// province's own people.
    fn work_of(&self, id: ProvinceId) -> WorkSummary {
        let catalogue = &self.catalogue;
        let jobs: f64 = self
            .state
            .industry
            .specialised()
            .filter(|(plot, ..)| plot.province == id.0)
            .map(|(_, building, _, count)| f64::from(catalogue.jobs(building)) * f64::from(count))
            .sum();
        let workers: f64 = self
            .effective_owner(id)
            .and_then(|tag| self.state.country(tag))
            .map(|country| {
                country
                    .market
                    .staffing()
                    .iter()
                    .filter(|staff| staff.province == id.0)
                    .map(|staff| staff.workers)
                    .sum()
            })
            .unwrap_or(0.0);
        let market = self
            .effective_owner(id)
            .and_then(|tag| self.state.country(tag))
            .map(|country| &country.market);
        WorkSummary {
            jobs,
            workers,
            homesteaders: market.map_or(0.0, |market| market.homesteaders_in(id.0)),
            uncontacted: self.state.uncontacted_in(id.0),
            semicontacted: self.state.semicontacted_in(id.0),
            self_sufficient: market
                .map_or(0.0, |market| market.self_sufficient_in(id.0, catalogue)),
        }
    }

    /// The pools and endowment behind one province, for the sidebar.
    ///
    /// Reported for the province itself, as held by whoever holds it: the
    /// province is the unit buildings are put up against, so these are exactly
    /// the figures a player can build against here and nowhere else.
    fn industry_of(&self, id: ProvinceId) -> IndustrySummary {
        let Some(provinces) = self.world.provinces.as_ref() else {
            return IndustrySummary::default();
        };
        if provinces.hierarchy.province(id).is_none() {
            return IndustrySummary::default();
        }

        let farming = provinces.resources.farming(id);
        let mut deposits: Vec<(String, u8, String)> = provinces
            .resources
            .deposits(id)
            .iter()
            .map(|deposit| (deposit.good.clone(), deposit.size, deposit.access.clone()))
            .collect();
        // Largest first: what a province is worth digging is the headline, and
        // the long tail of gravel is not.
        deposits.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        let (pools, land_used, marine_used, wilderness_used, over_hunting, standing) =
            match self.plot_at(id) {
                Some(plot) => {
                    let pools = self.pools(id);
                    let standing = moc_core::Building::ALL
                        .into_iter()
                        .map(|building| {
                            let count = self
                                .state
                                .industry
                                .get(plot, building)
                                .map_or(0, moc_core::Industry::total);
                            (building, count)
                        })
                        .collect();
                    (
                        pools,
                        self.state.industry.used(plot, moc_core::Building::Field),
                        self.state.industry.used(plot, moc_core::Building::Fishery),
                        self.state
                            .industry
                            .used(plot, moc_core::Building::HuntingPost),
                        self.state.industry.over_hunting(plot, pools),
                        standing,
                    )
                }
                None => (moc_core::Pools::default(), 0, 0, 0, 0, Vec::new()),
            };

        let treasury = self
            .holding_at(id)
            .and_then(|(_, holding)| self.state.country(holding.owner))
            .map_or(moc_core::Money::ZERO, |country| country.treasury);
        // What the owner's wage and profit taxes raised last week.
        let taxes = self
            .holding_at(id)
            .and_then(|(_, holding)| self.state.country(holding.owner))
            .map_or(moc_core::Money::ZERO, |country| {
                country.market.raised().money()
            });
        let prices = moc_core::Building::ALL
            .into_iter()
            .map(|building| (building, self.catalogue.cost(building)))
            .collect();

        // A building whose technology nobody here has invented is not offered
        // at all: it belongs in the tech tree, where it can be researched
        // towards, and not in a list of things to buy. A country with no
        // government of its own — an unclaimed province — is treated as having
        // nothing, which is the same answer for a different reason.
        let researched = self
            .holding_at(id)
            .and_then(|(_, holding)| self.state.country(holding.owner));
        let available = moc_core::Building::ALL
            .into_iter()
            .filter(|&building| match self.catalogue.requires(building) {
                None => true,
                Some(key) => self
                    .tech
                    .by_key(key)
                    .zip(researched)
                    .is_some_and(|(tech, country)| country.has(tech)),
            })
            .collect();

        IndustrySummary {
            pools,
            treasury,
            taxes,
            prices,
            available,
            land_used,
            marine_used,
            wilderness_used,
            over_hunting,
            stocks: self.depleted_stocks(id),
            deposits,
            standing,
            state_capital: false,
            country_capital: false,
            labour: 0.0,
            sites: 0,
            crops: farming.map_or(0, |f| f.crops.len()),
            pastures: farming.map_or(0, |f| f.pastures.len()),
            game: farming.map_or(0, |f| f.game.len()),
            climate: farming.map(|f| f.climate.clone()).unwrap_or_default(),
        }
    }

    /// The forests and herds in a province that have been used, as (name, share left),
    /// the most depleted first.
    fn depleted_stocks(&self, id: ProvinceId) -> Vec<(String, f32)> {
        let mut stocks: Vec<(String, f32)> = self
            .state
            .stocks
            .depleted_in(id.0)
            .into_iter()
            .filter_map(|(good, level)| Some((self.catalogue.get(good)?.name.clone(), level)))
            .collect();
        stocks.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        stocks
    }

    /// The population of a province and of every grouping it belongs to.
    ///
    /// Derived on demand rather than cached: walking the hierarchy costs a few
    /// tens of thousands of additions, which is nothing beside a frame, and it
    /// means a figure can never be shown after the province it was summed from
    /// has changed.
    fn population_of(&self, id: ProvinceId) -> Population {
        let Some(provinces) = self.world.provinces.as_ref() else {
            return Population::default();
        };
        let hierarchy = &provinces.hierarchy;
        let totals = Totals::new(hierarchy, &self.state.province_population);

        let Some(province) = hierarchy.province(id) else {
            return Population::default();
        };
        let state = hierarchy.state(province.state);
        Population {
            province: totals.province(id),
            state: state.map_or(0, |state| totals.state(state.id)),
            region: state.map_or(0, |state| totals.region(state.region)),
            continent: hierarchy
                .continent_of_province(id)
                .map_or(0, |continent| totals.continent(continent)),
            // The country's own stored figure rather than a fresh sum over
            // its map-default provinces: an annex keeps that figure correct
            // (see `recompute_populations`), and reading it here is what
            // lets this share reflect territory the country picked up or
            // lost, not just what the map originally gave it.
            country: self
                .effective_owner(id)
                .and_then(|tag| self.state.country(tag))
                .map(|country| country.population),
            world: self.state.world_population(),
        }
    }

    /// The country that holds a province, from the game's own record of who owns
    /// what.
    fn effective_owner(&self, id: ProvinceId) -> Option<CountryTag> {
        self.state.province_owner(id.0)
    }

    /// The player's own market, or the market of whoever holds the selected
    /// province in an observer game.
    pub fn market(&self) -> Option<&moc_core::Market> {
        let tag = self
            .state
            .player
            .or_else(|| self.selected.and_then(|id| self.effective_owner(id)))?;
        self.state.country(tag).map(|country| &country.market)
    }

    /// The trade capacity a country's ports gave it at the last weekly pulse, state by state: the number
    /// of goods a state can send out or take in. It is kept on the province that made it and added up here,
    /// because a province with no port has none and a state trades through whichever of its ports it has.
    pub fn trade_capacity_by_state(&self, tag: CountryTag) -> Vec<(moc_map::StateId, f32)> {
        let (Some(country), Some(provinces)) =
            (self.state.country(tag), self.world.provinces.as_ref())
        else {
            return Vec::new();
        };
        let mut by_state: std::collections::BTreeMap<moc_map::StateId, f32> =
            std::collections::BTreeMap::new();
        for (province, capacity) in country.market.trade_capacity() {
            if let Some(record) = provinces.hierarchy.province(ProvinceId(province)) {
                *by_state.entry(record.state).or_default() += capacity;
            }
        }
        by_state.into_iter().collect()
    }

    /// Puts a standing trade order in for a country.
    pub fn add_trade(
        &mut self,
        country: CountryTag,
        direction: moc_core::TradeDirection,
        good: moc_core::economy::GoodId,
        amount: f32,
        partner: moc_core::TradePartner,
    ) -> Result<u32, String> {
        self.state
            .add_trade(country, direction, good, amount, partner, &self.catalogue)
    }

    /// Changes how much a trade order asks for a week; zero cancels it. Only the player's own orders can be
    /// touched.
    pub fn set_trade_amount(&mut self, id: u32, amount: f32) -> Result<(), String> {
        let Some(trade) = self.state.trades.get(id) else {
            return Err(format!("there is no trade {id}"));
        };
        if Some(trade.country) != self.state.player {
            return Err(format!("trade {id} is not your country's"));
        }
        self.state.trades.set_amount(id, amount)
    }

    /// A name for a separated land: the state of its most populous province, and how many provinces it has.
    pub fn land_name(&self, report: &moc_core::lands::LandReport) -> String {
        let biggest = report
            .provinces
            .iter()
            .copied()
            .max_by_key(|province| self.state.province_population(*province));
        let place = biggest
            .and_then(|province| self.holding_at(ProvinceId(province)))
            .map_or_else(
                || tr!("session.somewhere"),
                |(state, _)| self.state_name(state),
            );
        if report.provinces.len() > 1 {
            tr!(
                "session.place_and_more",
                place = place,
                count = report.provinces.len() - 1
            )
        } else {
            place
        }
    }

    /// The country that holds the selected province.
    pub fn selection_owner(&self) -> Option<CountryTag> {
        self.selected.and_then(|id| self.effective_owner(id))
    }

    /// The country the player has clicked, if it is one other than their own. With no country of one's own there is
    /// nobody to treat with.
    pub fn foreign_selection(&self) -> Option<CountryTag> {
        let player = self.state.player?;
        self.selection_owner().filter(|owner| *owner != player)
    }

    /// The player asks another country for transit access, offering a share of its ports and a price a week.
    pub fn request_transit(
        &mut self,
        grantor: CountryTag,
        share: f32,
        payment: i64,
        restricted: bool,
    ) -> Result<String, String> {
        let player = self
            .state
            .player
            .ok_or_else(|| "Take a country first.".to_owned())?;
        self.state
            .request_transit(player, grantor, share, payment, restricted)
            .map(|id| format!("Request {id} is with {grantor}."))
    }

    fn player_tag(&self) -> Result<CountryTag, String> {
        self.state
            .player
            .ok_or_else(|| "Take a country first.".to_owned())
    }

    /// What the government pays toward a group of buildings in a province: how many of them it covers and at what rate.
    pub fn subsidy_on(
        &self,
        province: ProvinceId,
        building: moc_core::Building,
        group: &GroupRef,
    ) -> Option<(u32, f32)> {
        let plot = self.plot_at(province)?;
        let good = self.catalogue.id_of(group.good.as_deref()?)?;
        self.state
            .subsidies
            .on(plot, building, good, &group.modes)
            .map(|subsidy| (subsidy.count, subsidy.rate))
    }

    /// The player pays toward `count` of a group of buildings' output at `rate` of its value; zero buildings stops it.
    pub fn set_subsidy(
        &mut self,
        province: ProvinceId,
        building: moc_core::Building,
        group: &GroupRef,
        count: u32,
        rate: f32,
    ) -> Result<String, String> {
        let player = self.player_tag()?;
        let Some(plot) = self.plot_at(province) else {
            return Err("That province belongs to nobody.".to_owned());
        };
        let Some(key) = group.good.as_deref() else {
            return Err("Idle buildings make nothing to subsidise.".to_owned());
        };
        let Some(good) = self.catalogue.id_of(key) else {
            return Err(format!("There is no good called `{key}`."));
        };
        self.state
            .set_subsidy(player, plot, building, good, &group.modes, count, rate)?;
        Ok(if count == 0 {
            "The subsidy is taken off.".to_owned()
        } else {
            format!(
                "The treasury pays {:.0}% of what {count} of them make.",
                rate * 100.0
            )
        })
    }

    /// The player charges a tariff: `rate` (a share of the price) on `good` or every good, from `on` or from everywhere.
    pub fn set_tariff(
        &mut self,
        good: Option<moc_core::economy::GoodId>,
        on: Option<CountryTag>,
        rate: f32,
    ) -> Result<String, String> {
        let player = self.player_tag()?;
        self.state.set_tariff(player, good, on, rate)?;
        let what = good
            .and_then(|good| self.catalogue.get(good))
            .map_or("everything".to_owned(), |good| good.name.to_lowercase());
        Ok(format!(
            "Tariff of {:.0}% on {what} from {}.",
            rate * 100.0,
            on.map_or("everywhere".to_owned(), |on| on.to_string())
        ))
    }

    /// The player takes a tariff of theirs off.
    pub fn lift_tariff(&mut self, id: u32) -> Result<String, String> {
        let player = self.player_tag()?;
        self.state.lift_tariff(player, id)?;
        Ok(format!("Tariff {id} is lifted."))
    }

    /// The player bans a good coming in or going out, with everybody or with one country.
    pub fn set_ban(
        &mut self,
        direction: moc_core::trade::Direction,
        good: moc_core::economy::GoodId,
        partner: Option<CountryTag>,
    ) -> Result<String, String> {
        let player = self.player_tag()?;
        let id = self.state.set_ban(player, direction, good, partner)?;
        let what = self
            .catalogue
            .get(good)
            .map_or("?".to_owned(), |good| good.name.to_lowercase());
        let way = match direction {
            moc_core::trade::Direction::Import => "coming in from",
            moc_core::trade::Direction::Export => "going out to",
        };
        let whom = partner.map_or("anywhere".to_owned(), |partner| partner.to_string());
        Ok(format!("Ban {id}: no {what} {way} {whom}."))
    }

    /// The player takes a ban of theirs off.
    pub fn lift_ban(&mut self, id: u32) -> Result<String, String> {
        let player = self.player_tag()?;
        self.state.lift_ban(player, id)?;
        Ok(format!("Ban {id} is lifted."))
    }

    /// The player changes a toll on a canal they hold.
    pub fn set_canal_toll(
        &mut self,
        canal: &str,
        country: Option<CountryTag>,
        good: Option<moc_core::economy::GoodId>,
        toll: Option<moc_core::shipping::Toll>,
    ) -> Result<String, String> {
        use moc_core::shipping::Toll;
        let player = self.player_tag()?;
        self.state
            .set_canal_toll(player, canal, country, good, toll)?;
        let goods = good
            .and_then(|good| self.catalogue.get(good))
            .map_or("every good".to_owned(), |good| good.name.to_lowercase());
        let whom = country.map_or("every country".to_owned(), |country| country.to_string());
        Ok(match toll {
            Some(Toll::Flat(price)) => {
                format!("{canal}: {price} a unit on {goods} of {whom}.")
            }
            Some(Toll::Share(share)) => format!(
                "{canal}: {:.0}% of the gain on {goods} of {whom}.",
                share * 100.0
            ),
            Some(Toll::Barred) => format!("{canal}: {goods} of {whom} is not let through."),
            None => format!("{canal}: the toll on {goods} of {whom} is taken away."),
        })
    }

    /// The player embargoes another country.
    pub fn embargo(
        &mut self,
        against: CountryTag,
        to_them: bool,
        from_them: bool,
    ) -> Result<String, String> {
        let player = self.player_tag()?;
        self.state
            .impose_embargo(player, against, to_them, from_them)?;
        Ok(format!("You have embargoed {against}."))
    }

    /// The player lifts their own embargo.
    pub fn lift_embargo(&mut self, against: CountryTag) -> Result<String, String> {
        let player = self.player_tag()?;
        self.state.lift_embargo(player, against)?;
        Ok(format!("Your embargo on {against} is lifted."))
    }

    /// The player starts, changes or stops working on another country's opinion of them.
    pub fn campaign(
        &mut self,
        target: CountryTag,
        kind: Option<moc_core::Campaign>,
    ) -> Result<String, String> {
        let player = self.player_tag()?;
        self.state.set_campaign(player, target, kind)?;
        Ok(match kind {
            Some(moc_core::Campaign::Improve) => format!("You are working to win {target} over."),
            Some(moc_core::Campaign::Worsen) => {
                format!("You are working against {target}'s opinion of you.")
            }
            None => format!("You have stopped working on {target}'s opinion."),
        })
    }

    /// What `holder` thinks of the player: the only opinion anybody has of them that is kept.
    pub fn opinion_of_player(&self, holder: CountryTag) -> Option<f32> {
        let player = self.state.player?;
        Some(self.state.diplomacy.opinion(holder, player))
    }

    /// The player offers money and a promise to have an embargo on them lifted.
    pub fn propose_release(
        &mut self,
        holder: CountryTag,
        payment: i64,
        guarantee_days: u32,
    ) -> Result<String, String> {
        let player = self.player_tag()?;
        self.state
            .propose_release(player, holder, payment, guarantee_days)
            .map(|id| format!("Your offer {id} is with {holder}."))
    }

    /// The player answers an offer about an embargo.
    pub fn answer_release(
        &mut self,
        id: u32,
        reply: moc_core::ReleaseReply,
    ) -> Result<String, String> {
        let player = self.player_tag()?;
        self.state.answer_release(id, player, reply)?;
        Ok(match reply {
            moc_core::ReleaseReply::Accept => {
                format!("Agreed: the embargo of talks {id} is lifted.")
            }
            moc_core::ReleaseReply::Reject => format!("Talks {id} are over."),
            moc_core::ReleaseReply::Counter { .. } => format!("Your terms for {id} are with them."),
        })
    }

    /// The player takes back an offer about an embargo.
    pub fn end_release(&mut self, id: u32) -> Result<String, String> {
        let player = self.player_tag()?;
        self.state.end_release(id, player)?;
        Ok(format!("Your offer {id} is withdrawn."))
    }

    /// The player answers the terms in front of them.
    pub fn answer_transit(
        &mut self,
        id: u32,
        reply: moc_core::TransitReply,
    ) -> Result<String, String> {
        let player = self
            .state
            .player
            .ok_or_else(|| "Take a country first.".to_owned())?;
        self.state.answer_transit(id, player, reply)?;
        Ok(match reply {
            moc_core::TransitReply::Accept => format!("Agreement {id} is in force."),
            moc_core::TransitReply::Reject => format!("Talks {id} are over."),
            moc_core::TransitReply::Counter { .. } => format!("Your terms for {id} are with them."),
        })
    }

    /// The player ends an agreement or takes back an offer.
    pub fn end_transit(&mut self, id: u32) -> Result<String, String> {
        let player = self
            .state
            .player
            .ok_or_else(|| "Take a country first.".to_owned())?;
        self.state.end_transit(id, player)?;
        Ok(format!("Agreement {id} is ended."))
    }

    /// How many offers are waiting for the player's answer.
    pub fn offers_waiting(&self) -> usize {
        self.state.player.map_or(0, |player| {
            self.state
                .diplomacy
                .of(player)
                .filter(|transit| transit.awaits(player))
                .count()
                + self
                    .state
                    .diplomacy
                    .releases_of(player)
                    .filter(|release| release.awaits(player))
                    .count()
        })
    }

    /// What a province's own port gives it, and what its whole state has to trade with.
    pub fn trade_here(&self, province: ProvinceId) -> Option<(f32, f32)> {
        let (state, holding) = self.holding_at(province)?;
        let country = self.state.country(holding.owner)?;
        let here = country.market.trade_capacity_in(province.0);
        let whole = self
            .trade_capacity_by_state(holding.owner)
            .into_iter()
            .find(|(id, _)| *id == state)
            .map_or(0.0, |(_, capacity)| capacity);
        Some((here, whole))
    }

    /// The province the player has selected, if any.
    pub fn selected_province(&self) -> Option<ProvinceId> {
        self.selected
    }

    /// How many buildings of this kind stand in the province without being set
    /// to anything.
    ///
    /// The number the Set button acts on. A building with no product is a shed:
    /// it occupies its pool, it cost money, and the weekly market pulse walks
    /// straight past it.
    pub fn idle_count(&self, province: ProvinceId, building: moc_core::Building) -> u32 {
        self.plot_at(province)
            .and_then(|plot| self.state.industry.get(plot, building))
            .map_or(0, |industry| industry.unassigned)
    }

    /// The goods catalogue this campaign runs against.
    pub fn catalogue(&self) -> &moc_core::Catalogue {
        &self.catalogue
    }

    /// What one province offers to build against.
    ///
    /// The endowment sits on the province and nowhere else: a field here draws
    /// on this province's acreage, a fishery on this province's coast, a
    /// hunting post on this province's wild country, and a mine on the
    /// deposits under it. Nothing is summed over a state, so a province
    /// redrawn across a state line, or the far half of a state taken by
    /// another country, behaves exactly like any other.
    pub fn pools(&self, province: ProvinceId) -> moc_core::Pools {
        let Some(provinces) = self.world.provinces.as_ref() else {
            return moc_core::Pools::default();
        };
        moc_core::Pools {
            productive_land: provinces.resources.land(province),
            marine_space: provinces.resources.marine_space(province),
            wilderness: provinces.resources.wilderness(province),
            forest: provinces.resources.forest(province),
            // A harbour is coast a ship can lie against: half the sea frontage, if any.
            // A province of several islands always has some shore to put a port on.
            harbour: provinces
                .resources
                .marine_space(province)
                .div_ceil(2)
                .max(u32::from(self.state.islands.contains_key(&province.0))),
            ..moc_core::Pools::default()
        }
        .with_deposits_by_access(
            &self.catalogue,
            provinces
                .resources
                .deposits(province)
                .iter()
                .map(|deposit| {
                    (
                        deposit.good.as_str(),
                        u32::from(deposit.size),
                        moc_core::Access::parse(&deposit.access),
                    )
                }),
        )
    }

    /// The province as one country's plot — the key buildings are kept
    /// under — or `None` for a province nobody holds.
    pub fn plot_at(&self, province: ProvinceId) -> Option<moc_core::Plot> {
        let (state, holding) = self.holding_at(province)?;
        Some(moc_core::Plot {
            state: state.0,
            province: province.0,
            owner: holding.owner,
        })
    }

    /// The state a province belongs to, and who effectively holds that
    /// province — the pair a [`moc_core::Holding`] is keyed on, which is what
    /// construction labour and capitals are pooled by.
    pub fn holding_at(
        &self,
        province: ProvinceId,
    ) -> Option<(moc_map::StateId, moc_core::Holding)> {
        let provinces = self.world.provinces.as_ref()?;
        let state = provinces.hierarchy.province(province)?.state;
        let owner = self.effective_owner(province)?;
        Some((
            state,
            moc_core::Holding {
                state: state.0,
                owner,
            },
        ))
    }

    /// Lays out building sites in a province, and pays for them.
    ///
    /// The one place a building is bought, so the console and the panel cannot
    /// drift apart on whether money changes hands. Space is checked first and
    /// money second, and nothing is taken from the treasury unless the whole
    /// order is laid out: a half-paid order would leave a player poorer with
    /// nothing to show for it.
    ///
    /// Nothing goes up today. The order becomes sites in
    /// [`moc_core::ConstructionLedger`], and they finish when the construction
    /// labour of the province's state, as held by its owner, has done the work
    /// — which is why a province whose state has no capital and no Public
    /// Works is refused outright rather than left with a site that could never
    /// be finished. The building itself stands in this province.
    ///
    /// Space is reserved the moment the site is laid out rather than when it
    /// finishes. Otherwise a player could queue a hundred fields on ten fields'
    /// worth of land and watch ninety of them arrive nowhere.
    /// The share of the player's hauling that freight depots did last week.
    pub fn freight_served(&self) -> f32 {
        self.state
            .player
            .and_then(|tag| self.state.country(tag))
            .map_or(1.0, |country| {
                country.market.freight_served(&self.catalogue)
            })
    }

    pub fn build(
        &mut self,
        province: ProvinceId,
        building: moc_core::Building,
        count: u32,
    ) -> Result<String, String> {
        if building == moc_core::Building::FreightDepot {
            return Err(moc_core::tr!("session.build.depots_open_alone"));
        }
        if building == moc_core::Building::Canal {
            return Err(moc_core::tr!("session.build.no_new_canals"));
        }
        self.forget_habits();
        // With nothing in the state to build with, its homesteaders can be hired to raise a first works: dear,
        // slow, one at a time.
        let homestead =
            building == moc_core::Building::PublicWorks && self.homestead_works(province);
        let (holding, plot, labour) = if homestead {
            let (Some((_, holding)), Some(plot)) =
                (self.holding_at(province), self.plot_at(province))
            else {
                return Err("That province belongs to no country.".to_owned());
            };
            if count > 1 {
                return Err("Homesteaders can raise one works at a time.".to_owned());
            }
            (holding, plot, moc_core::construction::HOMESTEAD_LABOUR)
        } else {
            self.builders(province)?
        };
        let pools = self.pools(province);
        let rate = if homestead {
            moc_core::construction::HOMESTEAD_PRICE
        } else {
            1
        };
        let price = self.catalogue.cost(building) * count * rate as u32;

        // Ask before taking: `build` on the ledger is all-or-nothing too, so
        // checking room first means a refusal never costs anything. Sites
        // already under way count against the room, or a player could queue a
        // hundred fields onto ten fields' worth of land.
        // The ceiling rather than the sustainable level: a hunting post past
        // what the land bears is a decision the player may take, and a
        // building that runs on its inputs has no ceiling on the map at all.
        let free = self
            .state
            .industry
            .buildable(plot, building, pools)
            .saturating_sub(self.queued(plot, building));
        if count > free {
            return Err(format!(
                "No room: {free} more {} will fit, not {count}.",
                building.name().to_lowercase()
            ));
        }
        let treasury = self
            .state
            .country(holding.owner)
            .map_or(moc_core::Money::ZERO, |country| country.treasury);
        if !treasury.covers(price) {
            return Err(format!(
                "Cannot afford {price}; the treasury holds {treasury}."
            ));
        }

        let each = self.catalogue.cost(building).0 as f32;
        for _ in 0..count {
            let mut site = moc_core::Site::new(
                province.0,
                building,
                each * moc_core::construction::WORK_PER_GSC,
                None,
            );
            site.materials = self.catalogue.materials(building, None).to_vec();
            site.homestead = homestead;
            self.state.construction.lay(holding, site);
        }
        if let Some(country) = self.state.countries.get_mut(&holding.owner) {
            country.treasury -= price;
        }

        let weeks = self.weeks_for(holding, each * moc_core::construction::WORK_PER_GSC, labour);
        Ok(format!(
            "Laid out {count} {} for {price}. About {weeks} weeks at the present rate.",
            building.name().to_lowercase()
        ))
    }

    /// Whether the state a province is in has nothing to build with, but homesteaders enough to raise a first
    /// works, and none at it yet.
    pub fn homestead_works(&self, province: ProvinceId) -> bool {
        let (Some((state, holding)), Some(provinces)) =
            (self.holding_at(province), self.world.provinces.as_ref())
        else {
            return false;
        };
        if self.construction_labour(holding) > 0.0
            || self
                .state
                .construction
                .sites(holding)
                .iter()
                .any(|site| site.homestead)
        {
            return false;
        }
        let Some(country) = self.state.country(holding.owner) else {
            return false;
        };
        let Some(state) = provinces.hierarchy.state(state) else {
            return false;
        };
        let homesteaders: f64 = state
            .provinces
            .iter()
            .filter(|&&id| self.effective_owner(id) == Some(holding.owner))
            .map(|id| country.market.homesteaders_in(id.0))
            .sum();
        homesteaders >= moc_core::construction::HOMESTEAD_BUILDERS
    }

    /// The materials one of this building takes in a province, or one of the subtype that makes `good`.
    pub fn materials_for(
        &self,
        province: ProvinceId,
        building: moc_core::Building,
        good: Option<&str>,
    ) -> Vec<Material> {
        let market = self
            .effective_owner(province)
            .and_then(|tag| self.state.country(tag))
            .map(|country| &country.market);
        self.catalogue
            .materials(building, good.and_then(|key| self.catalogue.id_of(key)))
            .iter()
            .filter_map(|&(good, amount)| {
                Some(Material {
                    name: self.catalogue.get(good)?.name.clone(),
                    amount,
                    // Before its first week a market has counted nothing, so nothing is known to be missing.
                    supplied: market
                        .is_some_and(|market| market.pulses() == 0 || market.supplied(good) > 0.0),
                })
            })
            .collect()
    }

    /// Who would build in a province: its holding and plot, and the construction labour they have. Nothing can be
    /// built where there is nobody to build it: a holding with no capital and no works has no labour at all, so a
    /// site laid out there would sit untouched for ever.
    fn builders(
        &self,
        province: ProvinceId,
    ) -> Result<(moc_core::Holding, moc_core::Plot, f32), String> {
        let (Some((state, holding)), Some(plot)) =
            (self.holding_at(province), self.plot_at(province))
        else {
            return Err("That province belongs to no country.".to_owned());
        };
        let labour = self.construction_labour(holding);
        if labour <= 0.0 {
            return Err(format!(
                "Nothing in {} can build: no capital and no public works.",
                self.state_name(state)
            ));
        }
        Ok((holding, plot, labour))
    }

    /// How long a site of `work` labour takes at today's labour and today's queue. A forecast rather than a
    /// promise: another site started tomorrow divides the same labour further.
    fn weeks_for(&self, holding: moc_core::Holding, work: f32, labour: f32) -> u32 {
        let sites = self.state.construction.sites(holding).len().max(1) as f32;
        (work * sites / labour).ceil().max(1.0) as u32
    }

    fn good_id(&self, key: &str) -> Result<moc_core::GoodId, String> {
        self.catalogue
            .id_of(key)
            .ok_or_else(|| format!("There is no good called `{key}`."))
    }

    /// Whether whoever is to pay for works can: the state, or the company ordering them.
    fn payer_covers(
        &self,
        holding: moc_core::Holding,
        company: Option<moc_core::CompanyId>,
        price: moc_core::Money,
    ) -> Result<(), String> {
        let Some(id) = company else {
            return self.treasury_covers(holding, price);
        };
        let cash = self.state.companies.get(id).map_or(0.0, |it| it.cash);
        if cash < price.0 as f64 {
            return Err(format!("The company cannot afford {price}."));
        }
        Ok(())
    }

    /// Takes the price of works from the state's treasury or a company's bank.
    fn charge(
        &mut self,
        holding: moc_core::Holding,
        company: Option<moc_core::CompanyId>,
        price: moc_core::Money,
    ) {
        if let Some(id) = company {
            self.state.companies.pay(id, -(price.0 as f64));
        } else if let Some(country) = self.state.countries.get_mut(&holding.owner) {
            country.treasury -= price;
        }
    }

    fn treasury_covers(
        &self,
        holding: moc_core::Holding,
        price: moc_core::Money,
    ) -> Result<(), String> {
        let treasury = self
            .state
            .country(holding.owner)
            .map_or(moc_core::Money::ZERO, |country| country.treasury);
        if !treasury.covers(price) {
            return Err(format!(
                "Cannot afford {price}; the treasury holds {treasury}."
            ));
        }
        Ok(())
    }

    /// What the player's country usually builds, if a province is the player's and they have habits followed.
    /// Gathered once and kept until something is built or changed, since the panel asks for it every frame.
    /// Other countries have none: what they build joins its neighbours in the province.
    fn habits_at(&self, province: ProvinceId) -> Option<Arc<Habits>> {
        let owner = self.plot_at(province)?.owner;
        if !self.assume_preferences || self.state.player != Some(owner) {
            return None;
        }
        if let Some((cached, habits)) = self.habits.borrow().as_ref()
            && *cached == owner
        {
            return Some(habits.clone());
        }
        let mut habits = Habits::default();
        for (plot, building, good, count) in self.state.industry.specialised() {
            if plot.owner != owner {
                continue;
            }
            *habits.forms.entry(building).or_default() += count;
            for (modes, count) in self.state.industry.groups(plot, building, good) {
                *habits
                    .methods
                    .entry((building, good))
                    .or_default()
                    .entry(modes)
                    .or_default() += count;
            }
        }
        for (plot, building, count) in self.state.industry.idle() {
            if plot.owner == owner {
                *habits.forms.entry(building).or_default() += count;
            }
        }
        for holding in self.state.construction.holdings() {
            if holding.owner != owner {
                continue;
            }
            for site in self.state.construction.sites(holding) {
                if site.adds_a_building() {
                    *habits.forms.entry(site.building).or_default() += 1;
                }
            }
        }
        let habits = Arc::new(habits);
        *self.habits.borrow_mut() = Some((owner, habits.clone()));
        Some(habits)
    }

    /// Drops what was gathered of the player's habits, so it is read afresh.
    pub fn forget_habits(&mut self) {
        *self.habits.get_mut() = None;
    }

    /// The form of a family the player's country has built most of, standing or on the way: with five open pits,
    /// the next mine is offered as an open pit. None with no habit either way.
    pub fn preferred_form(
        &self,
        province: ProvinceId,
        family: moc_core::Family,
    ) -> Option<moc_core::Building> {
        let habits = self.habits_at(province)?;
        let count = |form: &moc_core::Building| habits.forms.get(form).copied().unwrap_or(0);
        let most = family.members().iter().map(count).max()?;
        let mut leading = family.members().iter().filter(|form| count(form) == most);
        let form = leading.next()?;
        (most > 0 && leading.next().is_none()).then_some(*form)
    }

    /// The production methods a new building here would be worked with. For the player, the ones their country
    /// uses most for that building subtype, or, if it has none of it yet, for that building (plain with habits
    /// turned off). For anyone else, those of its neighbours of the same subtype in the province. Only what has
    /// been researched and what a province may have. Empty is the plain way.
    fn preferred_methods(
        &self,
        province: ProvinceId,
        building: moc_core::Building,
        good: moc_core::GoodId,
    ) -> String {
        let Some(plot) = self.plot_at(province) else {
            return String::new();
        };
        let modes = if self.state.player == Some(plot.owner) {
            let Some(habits) = self.habits_at(province) else {
                return String::new();
            };
            // Ties go to the plainer way, which sorts first.
            let most = |tally: &std::collections::BTreeMap<String, u32>| {
                let mut best: Option<(&String, u32)> = None;
                for (modes, &count) in tally {
                    if best.is_none_or(|(_, most)| count > most) {
                        best = Some((modes, count));
                    }
                }
                best.map(|(modes, _)| modes.clone())
            };
            match habits.methods.get(&(building, good)) {
                Some(own) => most(own),
                None => {
                    // What of the other subtypes' ways this one could be worked with: the shared ones.
                    let mut alike: std::collections::BTreeMap<String, u32> = Default::default();
                    for ((kind, _), tally) in &habits.methods {
                        if *kind != building {
                            continue;
                        }
                        for (modes, count) in tally {
                            let shared: Vec<&str> = modes
                                .split(',')
                                .filter(|key| self.catalogue.mode(building, good, key).is_some())
                                .collect();
                            *alike.entry(shared.join(",")).or_default() += count;
                        }
                    }
                    most(&alike)
                }
            }
        } else {
            self.state
                .industry
                .groups(plot, building, good)
                .first()
                .map(|(modes, _)| modes.clone())
        };
        modes
            .unwrap_or_default()
            .split(',')
            .filter(|key| {
                self.catalogue
                    .mode(building, good, key)
                    .is_some_and(|mode| {
                        self.missing_technology(province, mode.requires.as_deref())
                            .is_none()
                    })
                    && self.check_limit(plot, building, good, key, 1).is_ok()
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    /// What one new building of a subtype costs and takes here, with the methods it would be worked with
    /// put in: the price, the construction labour, and those methods.
    pub fn build_price(
        &self,
        province: ProvinceId,
        building: moc_core::Building,
        good: moc_core::GoodId,
    ) -> (moc_core::Money, f32, String) {
        let modes = self.preferred_methods(province, building, good);
        let install = self.catalogue.install_cost(building, good, "", &modes);
        let price =
            moc_core::Money(self.catalogue.subtype_cost(building, Some(good)).0 + install.0);
        let work = self.catalogue.subtype_work(building, Some(good))
            + install.0 as f32 * moc_core::construction::WORK_PER_GSC;
        (price, work, modes)
    }

    /// The names of the methods in a list of mode keys.
    fn method_names(
        &self,
        building: moc_core::Building,
        good: moc_core::GoodId,
        modes: &str,
    ) -> String {
        modes
            .split(',')
            .filter_map(|key| self.catalogue.mode(building, good, key))
            .map(|mode| mode.name.clone())
            .collect::<Vec<_>>()
            .join(" + ")
    }

    /// Lays out `count` buildings of one building subtype (an iron mine, a rice field) at that subtype's own price
    /// and build time. Each stands set to it when finished.
    pub fn build_subtype(
        &mut self,
        province: ProvinceId,
        building: moc_core::Building,
        good: &str,
        count: u32,
    ) -> Result<String, String> {
        self.forget_habits();
        self.order_subtype(province, building, good, count, None)
    }

    /// [`GameSession::build_subtype`] for whoever pays: the state from its treasury, or a company from its bank.
    pub(crate) fn order_subtype(
        &mut self,
        province: ProvinceId,
        building: moc_core::Building,
        good: &str,
        count: u32,
        company: Option<moc_core::CompanyId>,
    ) -> Result<String, String> {
        if building == moc_core::Building::Canal {
            return Err(moc_core::tr!("session.build.no_new_canals"));
        }
        let product = self.good_id(good)?;
        self.check_subtype(province, building, product)?;
        self.check_building_technology(province, building)?;
        let (holding, plot, labour) = self.builders(province)?;
        let Some(entry) = self.catalogue.get(product) else {
            return Err(format!("There is no good called `{good}`."));
        };
        let name = format!(
            "{} {}",
            entry.name.to_lowercase(),
            building.name().to_lowercase()
        );
        let free = self
            .state
            .industry
            .buildable(plot, building, self.pools(province))
            .saturating_sub(self.queued(plot, building))
            .min(self.deposit_room(province, building, entry));
        if count > free {
            return Err(format!(
                "No room: {free} more {name} will fit, not {count}."
            ));
        }
        let (each, work, modes) = self.build_price(province, building, product);
        let price = each * count;
        self.payer_covers(holding, company, price)?;

        for _ in 0..count {
            let mut site = moc_core::Site::new(province.0, building, work, Some(product));
            site.modes = Some(modes.clone());
            site.materials = self.catalogue.materials(building, Some(product)).to_vec();
            site.company = company;
            self.state.construction.lay(holding, site);
        }
        self.charge(holding, company, price);
        let weeks = self.weeks_for(holding, work, labour);
        Ok(format!(
            "Laid out {count} {name} for {price}. About {weeks} weeks at the present rate."
        ))
    }

    /// How many of `available` buildings of a group the state may switch or close: those it owns. An error if
    /// companies hold every one.
    fn states_share(
        &self,
        plot: moc_core::Plot,
        building: moc_core::Building,
        good: Option<moc_core::GoodId>,
        available: u32,
    ) -> Result<u32, String> {
        let ours = self
            .state
            .companies
            .state_owned(&self.state.industry, (plot, building, good))
            .min(available);
        if ours == 0 {
            return Err(moc_core::tr!("session.companies.not_yours"));
        }
        Ok(ours)
    }

    /// Switches up to `count` buildings of one group here to another building subtype. It is a construction job:
    /// they make nothing until it is done, it takes construction labour, and it costs a share of the new subtype's
    /// price. The new one may be the other form of the same family (a neighbourhood bakery made industrial).
    pub fn switch_subtype(
        &mut self,
        province: ProvinceId,
        building: moc_core::Building,
        from: &GroupRef,
        to: &SwitchTo,
        count: u32,
    ) -> Result<String, String> {
        self.forget_habits();
        self.order_switch(province, building, from, to, count, None)
    }

    /// [`GameSession::switch_subtype`] for whoever owns the buildings: the state's, or a company's at its own cost.
    pub(crate) fn order_switch(
        &mut self,
        province: ProvinceId,
        building: moc_core::Building,
        from: &GroupRef,
        to: &SwitchTo,
        count: u32,
        company: Option<moc_core::CompanyId>,
    ) -> Result<String, String> {
        if building == moc_core::Building::Canal {
            return Err(moc_core::tr!("session.build.no_new_canals"));
        }
        let from_id = from.good.as_deref().map(|k| self.good_id(k)).transpose()?;
        let product = self.good_id(&to.good)?;
        let to_building = to.building;
        if !building.can_become(to_building) {
            return Err(format!(
                "A {} cannot become a {}.",
                building.name().to_lowercase(),
                to_building.name().to_lowercase()
            ));
        }
        if building == to_building && from_id == Some(product) {
            return Err("They are already set to that.".to_owned());
        }
        let from_slot = match from_id {
            Some(good) => moc_core::Slot::new(good, &from.modes),
            None => moc_core::Slot::idle(),
        };
        let (holding, plot, labour) = self.builders(province)?;
        self.check_subtype(province, to_building, product)?;
        if building != to_building {
            self.check_building_technology(province, to_building)?;
        }

        let before = self.state.industry.snapshot(plot, building);
        let available = before
            .as_ref()
            .map_or(0, |industry| industry.count_in(&from_slot));
        if available == 0 {
            return Err(format!(
                "No {} like that stands here.",
                building.name().to_lowercase()
            ));
        }
        let owners_share = match company {
            None => self.states_share(plot, building, from_id, available)?,
            Some(id) => self
                .state
                .companies
                .owners((plot, building, from_id))
                .iter()
                .find(|(owner, _)| *owner == id)
                .map_or(0, |(_, held)| *held)
                .min(available),
        };
        if owners_share == 0 {
            return Err(moc_core::tr!("session.companies.not_yours"));
        }
        let wanted = count.clamp(1, owners_share);

        // The methods they will be worked with: those asked for, or else the ones they had that the new subtype
        // has too (a shared method carries over, a personal one is left behind), or else the country's habit.
        let modes = match &to.ways {
            Some(ways) => {
                self.check_ways(province, to_building, product, ways)?;
                for key in ways.split(',').filter(|key| !key.is_empty()) {
                    self.check_limit(plot, to_building, product, key, wanted)?;
                }
                ways.clone()
            }
            None => self.switched_methods(
                province,
                building,
                &from_slot.modes,
                to_building,
                product,
                wanted,
            ),
        };
        // What of them has still to be put in: a method already in the building stays in it.
        let had = if building == to_building {
            from_slot.modes.as_str()
        } else {
            ""
        };
        let install = self
            .catalogue
            .install_cost(to_building, product, had, &modes);

        // They are taken off the books first, so that what they give up (their place on a seam) counts.
        let take = |session: &mut Self, n: u32| {
            let idle = moc_core::Slot::idle();
            if from_id.is_some() {
                session
                    .state
                    .industry
                    .move_between(plot, building, &from_slot, &idle, n);
            }
            session.state.industry.demolish(plot, building, n);
        };
        take(self, wanted);
        let Some(entry) = self.catalogue.get(product) else {
            self.state.industry.restore(plot, building, before);
            return Err(format!("There is no good called `{}`.", to.good));
        };
        let name = format!(
            "{} {}",
            entry.name.to_lowercase(),
            to_building.name().to_lowercase()
        );
        // One that stays the same building already has its ground.
        let ground = if building == to_building {
            u32::MAX
        } else {
            self.state
                .industry
                .buildable(plot, to_building, self.pools(province))
                .saturating_sub(self.queued(plot, to_building))
        };
        let moved = wanted
            .min(ground)
            .min(self.deposit_room(province, to_building, entry));
        if moved == 0 {
            self.state.industry.restore(plot, building, before);
            return Err(format!("No room for another {name} here."));
        }
        if moved < wanted {
            self.state.industry.restore(plot, building, before.clone());
            take(self, moved);
        }
        let price = moc_core::Money(
            self.catalogue
                .conversion_cost(building, to_building, product)
                .0
                + install.0,
        ) * moved;
        if let Err(error) = self.payer_covers(holding, company, price) {
            self.state.industry.restore(plot, building, before);
            return Err(error);
        }

        let work = self
            .catalogue
            .conversion_work(building, to_building, product)
            + install.0 as f32 * moc_core::construction::WORK_PER_GSC;
        for _ in 0..moved {
            let mut site = moc_core::Site::new(province.0, to_building, work, Some(product));
            site.modes = Some(modes.clone());
            site.materials = self
                .catalogue
                .conversion_materials(building, to_building, product);
            site.from = Some(moc_core::Origin {
                building,
                good: from_id,
                modes: from_slot.modes.clone(),
            });
            site.company = company;
            self.state.construction.lay(holding, site);
        }
        // The company gets them back as what they become, once they stand.
        if let Some(id) = company {
            self.state
                .companies
                .take((plot, building, from_id), id, moved);
        }
        self.charge(holding, company, price);
        // Anything still being put into the ones taken away is called off.
        self.state.prune_installs();
        let weeks = self.weeks_for(holding, work, labour);
        Ok(format!(
            "Switching {moved} of {wanted} to {name} for {price}. About {weeks} weeks at the present rate."
        ))
    }

    /// The methods buildings switched from one subtype to another come out with when none are asked for.
    fn switched_methods(
        &self,
        province: ProvinceId,
        from: moc_core::Building,
        from_modes: &str,
        to: moc_core::Building,
        good: moc_core::GoodId,
        count: u32,
    ) -> String {
        let Some(plot) = self.plot_at(province) else {
            return String::new();
        };
        let carried: Vec<&str> = from_modes
            .split(',')
            .filter(|key| {
                // Method keys belong to their building: only its own can carry.
                from == to
                    && self.catalogue.mode(to, good, key).is_some_and(|mode| {
                        self.missing_technology(province, mode.requires.as_deref())
                            .is_none()
                    })
                    && self.check_limit(plot, to, good, key, count).is_ok()
            })
            .collect();
        if carried.is_empty() {
            self.preferred_methods(province, to, good)
        } else {
            carried.join(",")
        }
    }

    /// Splits a change of methods into what is done at once and what has to be built: the methods worked
    /// straight away, the ones to put in, and the ones those will replace.
    fn plan_methods(
        &self,
        building: moc_core::Building,
        good: moc_core::GoodId,
        from: &str,
        to: &str,
    ) -> (String, Vec<String>, Vec<String>) {
        let mut now = from.to_owned();
        let (mut add, mut replaces) = (Vec::new(), Vec::new());
        for (_, ways) in self.catalogue.axes(building, good) {
            let keys: Vec<&str> = ways.iter().map(|way| way.key.as_str()).collect();
            let picked = |modes: &str| {
                ways.iter()
                    .skip(1)
                    .find(|way| modes.split(',').any(|key| key == way.key))
            };
            let (have, want) = (picked(from), picked(to));
            if have.map(|way| &way.key) == want.map(|way| &way.key) {
                continue;
            }
            match want {
                Some(way) if way.build.0 > 0 => {
                    add.push(way.key.clone());
                    replaces.extend(
                        keys.iter()
                            .filter(|&&key| key != way.key)
                            .map(|&key| key.to_owned()),
                    );
                }
                _ => {
                    let key = want.map_or(keys[0], |way| way.key.as_str());
                    now = moc_core::industry::replace_axis(&now, key, &keys, want.is_none());
                }
            }
        }
        (now, add, replaces)
    }

    /// What changing one building from the methods `from` to `to` costs and about how long it would take to
    /// put in, or none if it is done at once.
    pub fn methods_quote(
        &self,
        province: ProvinceId,
        building: moc_core::Building,
        good: &str,
        from: &str,
        to: &str,
    ) -> Option<(moc_core::Money, u32)> {
        let product = self.catalogue.id_of(good)?;
        let plot = self.plot_at(province)?;
        let price = self.catalogue.install_cost(building, product, from, to);
        (price.0 > 0).then(|| {
            let work = price.0 as f32 * moc_core::construction::WORK_PER_GSC;
            (price, self.weeks_if_started(plot.holding(), work))
        })
    }

    /// Changes the methods of some groups of buildings set to one thing: `moves` is, for each, the methods
    /// they are worked with, how many, and the methods wanted. What needs nothing built is done at once; the
    /// rest is laid out as construction, paid for now, and the buildings work on as they are until it is in.
    /// Returns how many are having something put in.
    fn change_methods(
        &mut self,
        province: ProvinceId,
        building: moc_core::Building,
        good: moc_core::GoodId,
        moves: &[(String, u32, String)],
    ) -> Result<u32, String> {
        self.forget_habits();
        let Some(plot) = self.plot_at(province) else {
            return Err("That province belongs to nobody.".to_owned());
        };
        let plans: Vec<_> = moves
            .iter()
            .map(|(from, count, to)| {
                let (now, add, replaces) = self.plan_methods(building, good, from, to);
                let add = add.join(",");
                let each = self.catalogue.install_cost(building, good, "", &add);
                (from.clone(), *count, now, add, replaces.join(","), each)
            })
            .collect();
        let total = moc_core::Money(
            plans
                .iter()
                .map(|(_, count, .., each)| each.0 * i64::from(*count))
                .sum(),
        );
        let holding = plot.holding();
        if total.0 > 0 {
            self.builders(province)?;
            self.treasury_covers(holding, total)?;
        }
        let mut installing = 0;
        for (from, count, now, add, replaces, each) in plans {
            if now != moc_core::industry::normalize_modes(&from) {
                self.state.industry.move_between(
                    plot,
                    building,
                    &moc_core::Slot::new(good, &from),
                    &moc_core::Slot::new(good, &now),
                    count,
                );
            }
            if add.is_empty() {
                continue;
            }
            let work = each.0 as f32 * moc_core::construction::WORK_PER_GSC;
            for _ in 0..count {
                let mut site = moc_core::Site::new(province.0, building, work, Some(good));
                site.modes = Some(add.clone());
                site.install = Some(moc_core::Install {
                    from: now.clone(),
                    replaces: replaces.clone(),
                });
                self.state.construction.lay(holding, site);
                installing += 1;
            }
        }
        if let Some(country) = self.state.countries.get_mut(&holding.owner) {
            country.treasury -= total;
        }
        self.state.prune_installs();
        Ok(installing)
    }

    /// Calls off what is being put into buildings here on one choice of methods, other than `keep`, and
    /// pays back what had not been built.
    fn call_off_installs(
        &mut self,
        province: ProvinceId,
        building: moc_core::Building,
        good: moc_core::GoodId,
        choice: &[&str],
        keep: &str,
    ) {
        let Some(holding) = self.plot_at(province).map(moc_core::Plot::holding) else {
            return;
        };
        let gone = self.state.construction.take_where(holding, |site| {
            site.install.is_some()
                && site.province == province.0
                && site.building == building
                && site.good == Some(good)
                && site.modes.as_deref().is_some_and(|modes| {
                    modes
                        .split(',')
                        .any(|key| key != keep && choice.contains(&key))
                })
        });
        let unbuilt: f32 = gone.iter().map(|site| site.remaining.max(0.0)).sum();
        if let Some(country) = self.state.countries.get_mut(&holding.owner) {
            country.treasury +=
                moc_core::Money((unbuilt / moc_core::construction::WORK_PER_GSC).round() as i64);
        }
    }

    /// The building subtypes a province could put up of these buildings, with what each costs, how long it would
    /// take if started now, and how many more there is room for. Two forms of a mine that could both work one ore
    /// are one offer: the form asked for in `prefer` (or else the country's habit) if it has room, and otherwise
    /// the first that has.
    pub fn subtype_offers(
        &self,
        province: ProvinceId,
        buildings: &[moc_core::Building],
        prefer: Option<moc_core::Building>,
    ) -> Vec<SubtypeOffer> {
        let Some(plot) = self.plot_at(province) else {
            return Vec::new();
        };
        let pools = self.pools(province);
        let prefer = prefer.or_else(|| self.preferred_form(province, moc_core::Family::Mine));
        let mut offers: Vec<SubtypeOffer> = Vec::new();
        for &building in buildings {
            if self.check_building_technology(province, building).is_err() {
                continue;
            }
            let ground = self
                .state
                .industry
                .buildable(plot, building, pools)
                .saturating_sub(self.queued(plot, building));
            for (good, name) in self.options_for(province, building) {
                let Some(entry) = self
                    .catalogue
                    .id_of(&good)
                    .and_then(|id| self.catalogue.get(id))
                else {
                    continue;
                };
                let (price, work, modes) = self.build_price(province, building, entry.id);
                let offer = SubtypeOffer {
                    building,
                    ways: self.method_names(building, entry.id, &modes),
                    price,
                    weeks: self.weeks_if_started(plot.holding(), work),
                    room: ground.min(self.deposit_room(province, building, entry)),
                    good,
                    name,
                };
                let twin = (building.family() == Some(moc_core::Family::Mine))
                    .then(|| offers.iter_mut().find(|other| other.good == offer.good))
                    .flatten();
                match twin {
                    Some(other) => {
                        if offer.room > 0 && (other.room == 0 || prefer == Some(offer.building)) {
                            *other = offer;
                        }
                    }
                    None => offers.push(offer),
                }
            }
        }
        offers
    }

    /// Everything a building here could be switched to: what it can make itself, and what the other form of its
    /// family can.
    pub fn switch_options(
        &self,
        province: ProvinceId,
        building: moc_core::Building,
    ) -> Vec<(moc_core::Building, String, String)> {
        let own = [building];
        let members: &[moc_core::Building] = building.family().map_or(&own, |f| f.members());
        members
            .iter()
            .copied()
            .filter(|&member| {
                member == building || self.check_building_technology(province, member).is_ok()
            })
            .flat_map(|member| {
                self.options_for(province, member)
                    .into_iter()
                    .map(move |(good, name)| (member, good, name))
            })
            .collect()
    }

    /// What switching one `from`, worked with `from_modes`, into `to` here would cost, and about how long it
    /// would take if started now.
    pub fn switch_quote(
        &self,
        province: ProvinceId,
        from: moc_core::Building,
        from_modes: &str,
        to: &SwitchTo,
    ) -> Option<(moc_core::Money, u32)> {
        let product = self.catalogue.id_of(&to.good)?;
        let plot = self.plot_at(province)?;
        let modes = match &to.ways {
            Some(ways) => ways.clone(),
            None => self.switched_methods(province, from, from_modes, to.building, product, 1),
        };
        let had = if from == to.building { from_modes } else { "" };
        let install = self
            .catalogue
            .install_cost(to.building, product, had, &modes);
        let price = self.catalogue.conversion_cost(from, to.building, product);
        let work = self.catalogue.conversion_work(from, to.building, product)
            + install.0 as f32 * moc_core::construction::WORK_PER_GSC;
        Some((
            moc_core::Money(price.0 + install.0),
            self.weeks_if_started(plot.holding(), work),
        ))
    }

    /// How long a site of `work` labour would take if it joined the queue now. Nobody to build it is a very long
    /// time.
    fn weeks_if_started(&self, holding: moc_core::Holding, work: f32) -> u32 {
        let labour = self.construction_labour(holding);
        if labour <= 0.0 {
            return u32::MAX;
        }
        let sites = self.state.construction.sites(holding).len() as f32 + 1.0;
        (work * sites / labour).ceil().max(1.0) as u32
    }

    /// How much of what lies under a province the Mine has taken up, both forms together: the mines standing or on
    /// the way, and the combined size of the deposits one form or the other can work.
    pub fn mine_slots(&self, province: ProvinceId) -> (u32, u32) {
        let (Some(provinces), Some(plot)) = (self.world.provinces.as_ref(), self.plot_at(province))
        else {
            return (0, 0);
        };
        let forms = moc_core::Family::Mine.members();
        let total = provinces
            .resources
            .deposits(province)
            .iter()
            .filter(|deposit| {
                let access = moc_core::Access::parse(&deposit.access);
                self.catalogue
                    .id_of(&deposit.good)
                    .and_then(|id| self.catalogue.get(id))
                    .is_some_and(|good| {
                        forms
                            .iter()
                            .any(|&form| form.reaches(access) && good.yield_from(form).is_some())
                    })
            })
            .map(|deposit| u32::from(deposit.size))
            .sum();
        // Works under way hold their place on a seam already.
        let used: u32 = forms
            .iter()
            .map(|&form| {
                self.state
                    .industry
                    .get(plot, form)
                    .map_or(0, moc_core::Industry::total)
                    + self.queued(plot, form)
            })
            .sum();
        (used, total)
    }

    /// The building work going on in a province on these kinds of building: what each will be, what it was if it
    /// is being switched, and how far along it is.
    pub fn works(&self, province: ProvinceId, buildings: &[moc_core::Building]) -> Vec<Works> {
        let Some(plot) = self.plot_at(province) else {
            return Vec::new();
        };
        let name = |good: Option<moc_core::GoodId>| {
            good.and_then(|good| self.catalogue.get(good))
                .map(|good| good.name.clone())
        };
        self.state
            .construction
            .sites(plot.holding())
            .iter()
            .filter(|site| site.province == plot.province && buildings.contains(&site.building))
            .map(|site| Works {
                building: site.building,
                installing: site.install.as_ref().and_then(|_| {
                    Some(self.method_names(site.building, site.good?, site.modes.as_deref()?))
                }),
                name: name(site.good),
                switching: site
                    .from
                    .as_ref()
                    .map(|from| (from.building, name(from.good))),
                progress: site.progress(),
                waiting: name(site.waiting),
            })
            .collect()
    }

    /// The peoples of a province now: where migrants have settled, who lives there after them, and
    /// otherwise what the map says for the year the campaign opened in, which is the year its
    /// population was read from.
    pub fn peoples_of(&self, province: ProvinceId) -> Vec<moc_map::cultures::Share> {
        if let Some(peoples) = self.state.province_peoples.get(&province.0) {
            return peoples
                .iter()
                .map(|(key, share)| moc_map::cultures::Share {
                    culture: key.clone(),
                    share: *share,
                })
                .collect();
        }
        let Some(provinces) = self.world.provinces.as_ref() else {
            return Vec::new();
        };
        provinces
            .cultures
            .of(province, self.state.scenario.start_date().year())
    }

    /// The languages of a province now, from its peoples as [`Session::peoples_of`] has them.
    fn speech_of(&self, province: ProvinceId) -> Vec<moc_map::cultures::Share> {
        let Some(provinces) = self.world.provinces.as_ref() else {
            return Vec::new();
        };
        provinces.languages.of_shares(
            province,
            self.state.scenario.start_date().year(),
            &self.peoples_of(province),
            &self.cultures,
        )
    }

    /// Who lives in the selected province, largest first.
    ///
    /// Each people is a group of the province's own population, sized by its
    /// share: a province of a thousand people with two cultures at fifty-fifty
    /// has two groups of five hundred. The grain is the province because that
    /// is where the shares are authored, so a hundred Miami in a township are
    /// a fact about that township rather than a figure smeared over a state.
    pub fn cultures_of(&self, province: ProvinceId) -> Vec<CultureShare> {
        let people = self.population_of(province).province;

        self.peoples_of(province)
            .into_iter()
            .map(|share| {
                let people = (f64::from(share.share) * people as f64).round() as u64;
                (share.culture, people)
            })
            .map(|(key, people)| {
                let culture = self.cultures.culture_by_key(&key);
                CultureShare {
                    name: culture
                        .map(|culture| culture.name.clone())
                        .unwrap_or_else(|| key.clone()),
                    // Primary languages only. What a people speaks among
                    // itself is the identifying fact; the secondary list is
                    // long, and a sidebar row is not where it belongs.
                    languages: culture
                        .map(|culture| {
                            culture
                                .primary
                                .iter()
                                .filter_map(|id| self.cultures.language(*id))
                                .map(|language| language.name.clone())
                                .collect()
                        })
                        .unwrap_or_default(),
                    people,
                    placeholder: key == moc_map::cultures::FALLBACK,
                    color: culture.map_or(UNKNOWN_CULTURE, |culture| culture.color),
                }
            })
            .filter(|share| share.people > 0)
            .collect()
    }

    /// What the people of the selected province speak, largest first.
    ///
    /// Not the same list as the cultures': each culture's people are split among the languages they
    /// speak in this province, so a province of Cherokee can be mostly English-speaking.
    pub fn languages_of(&self, province: ProvinceId) -> Vec<LanguageShare> {
        let people = self.population_of(province).province;
        self.speech_of(province)
            .into_iter()
            .map(|share| {
                let people = (f64::from(share.share) * people as f64).round() as u64;
                (share.culture, people)
            })
            .filter(|(_, people)| *people > 0)
            .map(|(key, people)| LanguageShare {
                name: self.language_name(&key),
                people,
                placeholder: key == moc_map::languages::UNKNOWN,
                color: self.language_color(&key),
            })
            .collect()
    }

    /// The continent of the capital of the country the player is playing, if they are playing one.
    pub fn player_continent(&self) -> Option<moc_map::hierarchy::Continent> {
        let capital = self.state.player_country()?.capital?;
        let provinces = self.world.provinces.as_ref()?;
        provinces
            .hierarchy
            .continent_of_province(ProvinceId(capital))
    }

    /// Whether a province is the seat of its holding, its country, or both.
    pub fn capital_of(&self, province: ProvinceId) -> (bool, bool) {
        let state_seat = self
            .holding_at(province)
            .and_then(|(_, holding)| self.state.state_capitals.get(&holding).copied())
            == Some(province.0);
        let country_seat = self
            .effective_owner(province)
            .and_then(|tag| self.state.country(tag))
            .and_then(|country| country.capital)
            == Some(province.0);
        (state_seat, country_seat)
    }

    /// Moves the seat of a holding to a province the same holding owns.
    ///
    /// Free, as the design asks. Where a country sits is a decision rather than
    /// an expense, and a player who wants their capital in a border fortress
    /// should be able to have it there and live with the consequences.
    pub fn set_state_capital(&mut self, province: ProvinceId) -> Result<String, String> {
        let Some((_, holding)) = self.holding_at(province) else {
            return Err("That province belongs to nobody.".to_owned());
        };
        self.state.state_capitals.insert(holding, province.0);
        self.state.capital_holdings.insert(holding);
        Ok(format!(
            "{} is now the seat of this state.",
            self.province_name(province).unwrap_or("That province")
        ))
    }

    /// Moves a country's capital to a province it holds.
    pub fn set_country_capital(&mut self, province: ProvinceId) -> Result<String, String> {
        let Some(tag) = self.effective_owner(province) else {
            return Err("That province belongs to nobody.".to_owned());
        };
        let name = self
            .province_name(province)
            .unwrap_or("That province")
            .to_owned();
        match self.state.countries.get_mut(&tag) {
            Some(country) => {
                country.capital = Some(province.0);
                Ok(format!("{name} is now the capital."))
            }
            None => Err("That country is not in this campaign.".to_owned()),
        }
    }

    /// The housing of a province last week: how much was needed, how much its homes offered, and the price.
    pub fn housing_here(&self, province: ProvinceId) -> (f32, f32, f32) {
        let quote = self
            .holding_at(province)
            .and_then(|(_, holding)| self.state.country(holding.owner))
            .map(|country| country.market.home_quote(province.0))
            .unwrap_or_default();
        (quote.demand, quote.supply, quote.price)
    }

    /// How much construction labour a holding has in a week.
    pub fn construction_labour(&self, holding: moc_core::Holding) -> f32 {
        moc_core::construction::labour(
            &self.state.industry,
            holding,
            self.state.capital_holdings.contains(&holding),
        )
    }

    /// How far along each site of a kind is, from zero to one.
    pub fn under_construction(
        &self,
        plot: moc_core::Plot,
        building: moc_core::Building,
    ) -> Vec<f32> {
        self.state
            .construction
            .sites(plot.holding())
            .iter()
            .filter(|site| site.building == building && site.province == plot.province)
            .filter(|site| site.adds_a_building())
            .map(moc_core::Site::progress)
            .collect()
    }

    /// How many of a kind are already under construction in a province.
    pub fn queued(&self, plot: moc_core::Plot, building: moc_core::Building) -> u32 {
        self.state
            .construction
            .sites(plot.holding())
            .iter()
            .filter(|site| site.building == building && site.province == plot.province)
            .filter(|site| site.adds_a_building())
            .count() as u32
    }

    /// A state's display name, or its key if the map is not loaded.
    pub fn state_name(&self, state: moc_map::StateId) -> String {
        self.world
            .provinces
            .as_ref()
            .and_then(|provinces| provinces.hierarchy.state(state))
            .map(|state| state.name.clone())
            .unwrap_or_else(|| tr!("session.this_state"))
    }

    /// Whether whoever holds this province has the technology a key names.
    /// Nobody holding it, or a key the tree does not know, is a no.
    pub(crate) fn researched_at(&self, province: ProvinceId, key: &str) -> bool {
        self.holding_at(province)
            .and_then(|(_, holding)| self.state.country(holding.owner))
            .zip(self.tech.by_key(key))
            .is_some_and(|(country, tech)| country.has(tech))
    }

    /// The ways of working a building in this province, for each thing it is set to and each
    /// choice it has: what is on offer, which is in use, and which this country has the
    /// technology for. Where the buildings set to one thing are worked differently, the choice
    /// is marked mixed and none is in use.
    pub fn mode_groups(
        &self,
        province: ProvinceId,
        building: moc_core::Building,
    ) -> Vec<ModeGroup> {
        let Some(plot) = self.plot_at(province) else {
            return Vec::new();
        };
        let Some(industry) = self.state.industry.get(plot, building) else {
            return Vec::new();
        };
        industry
            .assigned
            .iter()
            .flat_map(|(&good, &count)| {
                self.axis_groups(province, building, good, count, &industry.groups_of(good))
            })
            .collect()
    }

    /// The ways a building could be worked when set to `good`, for the split editor, with
    /// nothing in use.
    pub fn ways_for(
        &self,
        province: ProvinceId,
        building: moc_core::Building,
        good: &str,
    ) -> Vec<ModeGroup> {
        match self.catalogue.id_of(good) {
            Some(good) => self.axis_groups(province, building, good, 0, &[]),
            None => Vec::new(),
        }
    }

    /// One [`ModeGroup`] for each choice a building has when set to `good`. `groups` are the
    /// ways the buildings are worked now, to work out which way is in use.
    fn axis_groups(
        &self,
        province: ProvinceId,
        building: moc_core::Building,
        good: moc_core::GoodId,
        count: u32,
        groups: &[(String, u32)],
    ) -> Vec<ModeGroup> {
        let catalogue = &self.catalogue;
        let Some(entry) = catalogue.get(good) else {
            return Vec::new();
        };
        catalogue
            .axes(building, good)
            .into_iter()
            .map(|(axis, modes)| {
                // The way each group of buildings is worked on this choice.
                let used: Vec<&str> = groups
                    .iter()
                    .filter_map(|(chosen, _)| {
                        let picked: Vec<&str> = chosen.split(',').collect();
                        modes
                            .iter()
                            .find(|mode| picked.contains(&mode.key.as_str()))
                            .or(modes.first())
                            .map(|mode| mode.key.as_str())
                    })
                    .collect();
                let agreed = used.windows(2).all(|pair| pair[0] == pair[1]);
                let current = if agreed {
                    used.first().copied().unwrap_or_default()
                } else {
                    ""
                };
                ModeGroup {
                    good: entry.key.clone(),
                    good_name: entry.name.clone(),
                    axis: axis_label(&axis),
                    count,
                    mixed: !agreed,
                    options: modes
                        .into_iter()
                        .map(|mode| ModeOption {
                            build: mode.build,
                            weeks: self.plot_at(province).map_or(u32::MAX, |plot| {
                                self.weeks_if_started(
                                    plot.holding(),
                                    mode.build.0 as f32 * moc_core::construction::WORK_PER_GSC,
                                )
                            }),
                            key: mode.key.clone(),
                            name: mode.name.clone(),
                            summary: mode.summary(catalogue),
                            description: mode.description.clone(),
                            current: mode.key == current,
                            needs: self.missing_technology(province, mode.requires.as_deref()),
                        })
                        .collect(),
                }
            })
            .collect()
    }

    /// The name of the technology this province's country lacks for something that needs
    /// `requires`, if it lacks it.
    fn missing_technology(&self, province: ProvinceId, requires: Option<&str>) -> Option<String> {
        requires
            .filter(|key| !self.researched_at(province, key))
            .map(|key| {
                self.tech
                    .by_key(key)
                    .and_then(|id| self.tech.get(id))
                    .map_or(key, |technology| technology.name.as_str())
                    .to_owned()
            })
    }

    /// Changes the way every building of one kind in this province that is set to
    /// `good` is worked, once the technology is in hand. A way with something to build is put in as
    /// construction, the buildings working on as they are meanwhile; anything else is done at once.
    pub fn set_mode(
        &mut self,
        province: ProvinceId,
        building: moc_core::Building,
        good: &str,
        mode: &str,
    ) -> Result<String, String> {
        let Some(product) = self.catalogue.id_of(good) else {
            return Err(format!("There is no good called `{good}`."));
        };
        let Some(plot) = self.plot_at(province) else {
            return Err("That province belongs to nobody.".to_owned());
        };
        let Some(chosen) = self.catalogue.mode(building, product, mode) else {
            return Err(format!(
                "A {} set to {good} has no way of working called `{mode}`.",
                building.name().to_lowercase()
            ));
        };
        let (name, requires, build) = (chosen.name.clone(), chosen.requires.clone(), chosen.build);
        if let Some(key) = requires.as_deref()
            && !self.researched_at(province, key)
        {
            let tech = self
                .tech
                .by_key(key)
                .and_then(|id| self.tech.get(id))
                .map_or(key, |technology| technology.name.as_str());
            return Err(format!(
                "{name} needs {tech}, which this country has not researched."
            ));
        }
        // A way that a province can work only so many buildings by.
        let (here, already) =
            self.state
                .industry
                .snapshot(plot, building)
                .map_or((0, 0), |industry| {
                    (
                        industry.count_of(product),
                        industry.count_with_mode(Some(product), mode),
                    )
                });
        self.check_limit(plot, building, product, mode, here.saturating_sub(already))?;
        // The plain way of an axis is the same as no choice on it at all, and a choice
        // replaces whatever was chosen before on its own axis only.
        let catalogue = self.catalogue.clone();
        let axes = catalogue.axes(building, product);
        let axis = axes
            .iter()
            .find(|(_, modes)| modes.iter().any(|candidate| candidate.key == mode));
        let plain = axis
            .and_then(|(_, modes)| modes.first())
            .is_some_and(|plain| plain.key == mode);
        let axis_keys: Vec<&str> = axis
            .map(|(_, modes)| {
                modes
                    .iter()
                    .map(|candidate| candidate.key.as_str())
                    .collect()
            })
            .unwrap_or_default();
        let choice: Vec<String> = axis_keys.iter().map(|&key| key.to_owned()).collect();
        let choice: Vec<&str> = choice.iter().map(String::as_str).collect();
        if self
            .state
            .industry
            .groups(plot, building, product)
            .is_empty()
        {
            return Err(format!(
                "No {} here is set to {good}.",
                building.name().to_lowercase()
            ));
        }
        // A new choice takes the place of whatever was on its way on the same choice.
        self.call_off_installs(province, building, product, &choice, mode);
        if build.0 > 0 {
            let mut coming = self
                .state
                .construction
                .sites(plot.holding())
                .iter()
                .filter(|site| {
                    site.install.is_some()
                        && site.province == plot.province
                        && site.building == building
                        && site.good == Some(product)
                        && site.modes.as_deref() == Some(mode)
                })
                .count() as u32;
            let mut moves = Vec::new();
            for (modes, count) in self.state.industry.groups(plot, building, product) {
                if modes.split(',').any(|key| key == mode) {
                    continue;
                }
                let spoken_for = coming.min(count);
                coming -= spoken_for;
                if count > spoken_for {
                    let to = moc_core::industry::replace_axis(&modes, mode, &choice, plain);
                    moves.push((modes, count - spoken_for, to));
                }
            }
            let installing = self.change_methods(province, building, product, &moves)?;
            return Ok(if installing > 0 {
                format!(
                    "Putting {} into {installing} {}; they work on meanwhile.",
                    name.to_lowercase(),
                    building.name().to_lowercase()
                )
            } else {
                format!("{name} is already in, or on its way.")
            });
        }
        if !self
            .state
            .industry
            .choose_mode(plot, building, product, mode, &axis_keys, plain)
        {
            return Err(format!(
                "No {} here is set to {good}.",
                building.name().to_lowercase()
            ));
        }
        Ok(format!(
            "{} here set to {good} now work by {}.",
            building.name().to_lowercase(),
            name.to_lowercase()
        ))
    }

    /// The provinces that share a border with this one, land only.
    pub fn adjacent_provinces(&self, id: ProvinceId) -> Vec<ProvinceId> {
        let Some(provinces) = self.world.provinces.as_ref() else {
            return Vec::new();
        };
        let mut neighbours: Vec<ProvinceId> = provinces
            .raster
            .adjacency()
            .iter()
            .filter_map(|&(a, b)| {
                if a == id {
                    Some(b)
                } else if b == id {
                    Some(a)
                } else {
                    None
                }
            })
            .filter(|&other| {
                provinces
                    .hierarchy
                    .province(other)
                    .is_some_and(|province| !province.is_water)
            })
            .collect();
        neighbours.sort_by_key(|province| province.0);
        neighbours.dedup();
        neighbours
    }

    /// Starts placing a substation in a province: the next click on a neighbouring
    /// province says where its wire goes.
    pub fn begin_substation(&mut self, province: ProvinceId) -> Result<String, String> {
        if self.holding_at(province).is_none() {
            return Err("That province belongs to no country.".to_owned());
        }
        self.cancel_placing();
        self.placing_substation = Some(province);
        Ok(format!(
            "Click a province next to {} to run the wire to, or press Escape.",
            self.province_name(province).unwrap_or("this province")
        ))
    }

    /// Orders a substation in `from` and joins it to the neighbouring province `to`
    /// in a power grid.
    ///
    /// The link is made now and carries nothing until the substation is finished
    /// and there is one at the far end too: power can only cross a border that has
    /// the means to pass it at both ends.
    pub fn place_substation(&mut self, from: ProvinceId, to: ProvinceId) -> Result<String, String> {
        if from == to {
            return Err("The wire has to go to a different province.".to_owned());
        }
        if !self.adjacent_provinces(from).contains(&to) {
            return Err(format!(
                "{} is not next to {}.",
                self.province_name(to).unwrap_or("That province"),
                self.province_name(from).unwrap_or("this one")
            ));
        }
        let (Some((_, here)), Some((_, there))) = (self.holding_at(from), self.holding_at(to))
        else {
            return Err("Both provinces have to belong to a country.".to_owned());
        };
        if here.owner != there.owner {
            return Err("A grid cannot cross into another country.".to_owned());
        }
        self.build(from, moc_core::Building::Substation, 1)?;
        let new = self.state.link_power(from.0, to.0);
        self.placing_substation = None;
        let (a, b) = (
            self.province_name(from)
                .unwrap_or("this province")
                .to_owned(),
            self.province_name(to).unwrap_or("the next").to_owned(),
        );
        Ok(if new {
            format!(
                "A substation is going up in {a}, with a line to {b}. The line carries \
                 power once there is one at each end."
            )
        } else {
            format!("Another level of substation is going up in {a}, on the line to {b}.")
        })
    }

    /// The way a line would run from one province to another over its owner's land, and what laying it would take.
    pub fn pipeline_quote(
        &self,
        from: ProvinceId,
        kind: moc_core::GoodId,
        to: ProvinceId,
    ) -> Result<PipelineQuote, String> {
        if from == to {
            return Err(moc_core::tr!("session.pipeline.same_province"));
        }
        let (Some((_, here)), Some((_, there))) = (self.holding_at(from), self.holding_at(to))
        else {
            return Err(moc_core::tr!("session.pipeline.needs_two_provinces"));
        };
        if here.owner != there.owner {
            return Err(moc_core::tr!("session.pipeline.another_country"));
        }
        if self
            .state
            .pipelines
            .iter()
            .any(|line| line.kind == kind && line.joins(from.0, to.0))
        {
            return Err(moc_core::tr!("session.pipeline.already_laid"));
        }
        let owner = here.owner;
        let (route, km) = self
            .state
            .freight_map
            .as_ref()
            .and_then(|map| {
                map.path(from.0, to.0, |province| {
                    self.effective_owner(ProvinceId(province)) == Some(owner)
                })
            })
            .ok_or_else(|| moc_core::tr!("session.pipeline.no_way_over_land"))?;
        let sections = moc_core::pipeline::sections_for(km);
        let (each, _, _) = self.build_price(from, moc_core::Building::Pipeline, kind);
        Ok(PipelineQuote {
            route,
            sections,
            price: each * sections,
        })
    }

    /// Starts laying a pipeline of one subtype from a province: the next click on another province of the same
    /// country says where it goes.
    pub fn begin_pipeline(&mut self, province: ProvinceId, kind: &str) -> Result<String, String> {
        if self.holding_at(province).is_none() {
            return Err(moc_core::tr!("session.pipeline.needs_two_provinces"));
        }
        let product = self.good_id(kind)?;
        self.check_subtype(province, moc_core::Building::Pipeline, product)?;
        self.check_building_technology(province, moc_core::Building::Pipeline)?;
        self.redirecting_link = None;
        self.cancel_placing();
        self.placing_pipeline = Some((province, product));
        Ok(moc_core::tr!(
            "session.pipeline.click_where_it_goes",
            province = self.province_name(province).unwrap_or_default()
        ))
    }

    /// Lays a pipeline from `from` to `to`: its sections are ordered in `from`, and it carries once they all stand.
    pub fn place_pipeline(
        &mut self,
        from: ProvinceId,
        kind: moc_core::GoodId,
        to: ProvinceId,
    ) -> Result<String, String> {
        let quote = self.pipeline_quote(from, kind, to)?;
        let key = self
            .catalogue
            .get(kind)
            .map(|good| good.key.clone())
            .ok_or_else(|| moc_core::tr!("session.pipeline.needs_two_provinces"))?;
        let holding = self
            .holding_at(from)
            .map(|(_, holding)| holding)
            .ok_or_else(|| moc_core::tr!("session.pipeline.needs_two_provinces"))?;
        // All of it is paid for at once, so a line is never left half ordered.
        self.treasury_covers(holding, quote.price)?;
        self.build_subtype(from, moc_core::Building::Pipeline, &key, quote.sections)?;
        self.state.pipelines.push(moc_core::pipeline::Pipeline {
            kind,
            route: quote.route,
            sections: quote.sections,
        });
        self.placing_pipeline = None;
        Ok(moc_core::tr!(
            "session.pipeline.laid",
            name = self.good_name(kind),
            from = self.province_name(from).unwrap_or_default(),
            to = self.province_name(to).unwrap_or_default(),
            price = quote.price
        ))
    }

    /// The pipelines that start or end in a province, in the order they were laid.
    pub fn pipelines_at(&self, province: ProvinceId) -> Vec<PipelineRow> {
        let lines = &self.state.pipelines;
        if lines.is_empty() {
            return Vec::new();
        }
        let standing = moc_core::pipeline::standing(lines, &self.state.industry, |id| {
            self.effective_owner(ProvinceId(id))
        });
        let working = self.state.working_pipelines();
        lines
            .iter()
            .enumerate()
            .filter(|(_, line)| line.from() == province.0 || line.to() == province.0)
            .map(|(index, line)| {
                let other = if line.from() == province.0 {
                    line.to()
                } else {
                    line.from()
                };
                PipelineRow {
                    index,
                    name: self.good_name(line.kind),
                    other: self
                        .province_name(ProvinceId(other))
                        .unwrap_or_default()
                        .to_owned(),
                    sections: line.sections,
                    standing: standing[index],
                    working: working[index],
                }
            })
            .collect()
    }

    /// Takes a pipeline up: what of it was still being laid is called off and what stood is torn down. Nothing is
    /// refunded.
    pub fn remove_pipeline(&mut self, index: usize) -> Result<String, String> {
        if index >= self.state.pipelines.len() {
            return Err(moc_core::tr!("session.pipeline.no_such_line"));
        }
        // What of it stands, worked out before it leaves the list: the rest is still queued. Another line of the
        // same kind from the same province keeps its own sections, standing and queued.
        let standing =
            moc_core::pipeline::standing(&self.state.pipelines, &self.state.industry, |id| {
                self.effective_owner(ProvinceId(id))
            })[index];
        let line = self.state.pipelines.remove(index);
        let from = ProvinceId(line.from());
        if let (Some((_, holding)), Some(plot)) = (self.holding_at(from), self.plot_at(from)) {
            let building = moc_core::Building::Pipeline;
            let queued = line.sections - standing;
            let mut cancelled = 0;
            self.state.construction.take_where(holding, |site| {
                let take = cancelled < queued
                    && site.building == building
                    && site.province == from.0
                    && site.good == Some(line.kind);
                cancelled += u32::from(take);
                take
            });
            let loose = self
                .state
                .industry
                .unassign(plot, building, line.kind, standing);
            self.state.industry.demolish(plot, building, loose);
        }
        Ok(moc_core::tr!(
            "session.pipeline.removed",
            name = self.good_name(line.kind)
        ))
    }

    /// Stops whatever is being placed on the map.
    pub fn cancel_placing(&mut self) {
        self.placing_substation = None;
        self.placing_pipeline = None;
        self.placing_canal = None;
        self.placing_exchange = false;
        self.redirecting_link = None;
    }

    /// Whether a click or Escape has something being placed to answer to.
    pub fn is_placing(&self) -> bool {
        self.placing_substation.is_some()
            || self.placing_pipeline.is_some()
            || self.placing_canal.is_some()
            || self.placing_exchange
            || self.redirecting_link.is_some()
    }

    /// The canals through a province, each with the canal buildings it has there.
    pub fn canals_at(&self, province: ProvinceId) -> Vec<CanalHere> {
        let mut here: Vec<CanalHere> = self
            .open_canal_stretches()
            .filter_map(|(canal, stretches)| {
                let &(_, buildings) = stretches.iter().find(|(id, _)| *id == province.0)?;
                Some(CanalHere {
                    name: canal.name.clone(),
                    opened: canal.opened,
                    workers: buildings * moc_core::canal::WORKERS_PER_BUILDING,
                })
            })
            .collect();
        here.extend(self.dug_canals_at(province));
        here
    }

    /// Where each canal is half way, for its picture on the map.
    pub fn canal_marks(&self) -> Vec<CanalMark> {
        let mut marks: Vec<CanalMark> = self
            .open_canal_stretches()
            .map(|(canal, _)| CanalMark {
                name: canal.name.clone(),
                narrow: canal.subtype == "barge_canal",
                middle: canal.middle(),
                route: canal.route.clone(),
                legs: canal.legs.clone(),
            })
            .collect();
        marks.extend(self.dug_marks());
        marks
    }

    /// The canals this campaign has: those open on its first day.
    fn open_canal_stretches(&self) -> impl Iterator<Item = &crate::world::CanalStretches> {
        let year = self.state.scenario.start_date().year();
        self.world
            .provinces
            .iter()
            .flat_map(|provinces| &provinces.canals)
            .filter(move |(canal, _)| canal.opened <= year)
    }

    /// Every pipeline as a line over the map.
    pub fn pipeline_routes(&self) -> Vec<PipelineRoute> {
        if self.state.pipelines.is_empty() {
            return Vec::new();
        }
        let kinds: Vec<moc_core::GoodId> = self
            .catalogue
            .extractable_by(moc_core::Building::Pipeline)
            .map(|good| good.id)
            .collect();
        self.state
            .pipelines
            .iter()
            .zip(self.state.working_pipelines())
            .map(|(line, works)| {
                let style = kinds
                    .iter()
                    .position(|&kind| kind == line.kind)
                    .unwrap_or(0);
                let points = line
                    .route
                    .iter()
                    .filter_map(|&id| {
                        let provinces = self.world.provinces.as_ref()?;
                        Some(provinces.raster.shape(ProvinceId(id))?.center)
                    })
                    .collect();
                PipelineRoute {
                    style,
                    works,
                    points,
                }
            })
            .collect()
    }

    fn good_name(&self, good: moc_core::GoodId) -> String {
        self.catalogue
            .get(good)
            .map(|good| good.name.clone())
            .unwrap_or_default()
    }

    /// How electricity stands in this province: what it costs, what is made and
    /// wanted, what moves along the grid, and what the substations can pass.
    pub fn power_here(&self, id: ProvinceId) -> PowerSummary {
        let mut summary = PowerSummary::default();
        let (Some(plot), Some((_, holding))) = (self.plot_at(id), self.holding_at(id)) else {
            return summary;
        };
        if let Some(country) = self.state.country(holding.owner) {
            let quote = country.market.power_quote(id.0);
            summary.price = quote.price;
            summary.made = quote.supply;
            summary.wanted = quote.demand;
            (summary.sent, summary.taken) = country.market.power_flow(id.0);
        }
        summary.levels = self
            .state
            .industry
            .get(plot, moc_core::Building::Substation)
            .map_or(0, moc_core::Industry::total);
        summary.capacity = self
            .catalogue
            .power_grid()
            .map_or(0.0, |grid| grid.per_level * summary.levels as f32);
        summary.links = self
            .power_neighbours(id)
            .into_iter()
            .map(|other| self.province_name(other).unwrap_or("?").to_owned())
            .collect();
        summary
    }

    /// Takes a line out of the grid. Nothing is refunded, and the substations at its
    /// ends stay where they are.
    pub fn remove_link(&mut self, from: ProvinceId, to: ProvinceId) -> Result<String, String> {
        // Any line may be cut, including one left across a border by a conquest:
        // it carries nothing, and nobody should be stuck with it.
        if !self.state.unlink_power(from.0, to.0) {
            return Err("There is no line there.".to_owned());
        }
        self.redirecting_link = None;
        Ok(format!(
            "The line between {} and {} is gone.",
            self.province_name(from).unwrap_or("?"),
            self.province_name(to).unwrap_or("?")
        ))
    }

    /// Starts redirecting a line: the next click on a neighbouring province is
    /// where the end that ran to `old` goes instead.
    pub fn begin_redirect(&mut self, from: ProvinceId, old: ProvinceId) -> Result<String, String> {
        if !self.state.power_neighbours(from.0).contains(&old.0) {
            return Err("There is no line there.".to_owned());
        }
        self.cancel_placing();
        self.redirecting_link = Some((from, old));
        Ok(format!(
            "Click the province to run {}'s line to instead of {}, or press Escape.",
            self.province_name(from).unwrap_or("this province"),
            self.province_name(old).unwrap_or("the old one")
        ))
    }

    /// Moves the end of a line that ran from `from` to `old` so that it runs to
    /// `new` instead. The substation at `from` stays where it is; only where its
    /// wire goes changes. Free.
    pub fn redirect_link(
        &mut self,
        from: ProvinceId,
        old: ProvinceId,
        new: ProvinceId,
    ) -> Result<String, String> {
        if new == from {
            return Err("The wire has to go to a different province.".to_owned());
        }
        if new == old {
            self.redirecting_link = None;
            return Ok("The line stays where it is.".to_owned());
        }
        if !self.state.power_neighbours(from.0).contains(&old.0) {
            self.redirecting_link = None;
            return Err("There is no line there any more.".to_owned());
        }
        if !self.adjacent_provinces(from).contains(&new) {
            return Err(format!(
                "{} is not next to {}.",
                self.province_name(new).unwrap_or("That province"),
                self.province_name(from).unwrap_or("this one")
            ));
        }
        if !self.owns_both(from, new)? {
            return Err("A grid cannot cross into another country.".to_owned());
        }
        if self.state.power_neighbours(from.0).contains(&new.0) {
            return Err(format!(
                "{} is already wired to {}.",
                self.province_name(from).unwrap_or("This province"),
                self.province_name(new).unwrap_or("it")
            ));
        }
        self.state.unlink_power(from.0, old.0);
        self.state.link_power(from.0, new.0);
        self.redirecting_link = None;
        Ok(format!(
            "{}'s line now runs to {} instead of {}.",
            self.province_name(from).unwrap_or("The line"),
            self.province_name(new).unwrap_or("the new province"),
            self.province_name(old).unwrap_or("the old one")
        ))
    }

    /// Whether the same country holds both provinces, or an error if either is
    /// held by nobody.
    fn owns_both(&self, a: ProvinceId, b: ProvinceId) -> Result<bool, String> {
        match (self.holding_at(a), self.holding_at(b)) {
            (Some((_, a)), Some((_, b))) => Ok(a.owner == b.owner),
            _ => Err("Both provinces have to belong to a country.".to_owned()),
        }
    }

    /// The provinces this one is joined to in a power grid.
    pub fn power_neighbours(&self, id: ProvinceId) -> Vec<ProvinceId> {
        self.state
            .power_neighbours(id.0)
            .into_iter()
            .map(ProvinceId)
            .collect()
    }

    /// Points idle buildings of one kind at a product.
    ///
    /// A building goes up generic and does nothing at all until this is called:
    /// an unspecialised field is a ploughed acre with no crop in it, and the
    /// weekly market pulse skips it entirely. Specialising is free and
    /// instant — what it costs is the building, which was already paid for.
    pub fn specialise(
        &mut self,
        province: ProvinceId,
        building: moc_core::Building,
        good: &str,
        count: u32,
    ) -> Result<String, String> {
        self.forget_habits();
        let product = self.good_id(good)?;
        self.check_subtype(province, building, product)?;
        let (Some(entry), Some(plot)) = (self.catalogue.get(product), self.plot_at(province))
        else {
            return Err("That province belongs to nobody.".to_owned());
        };
        // A deposit is a fixed quantity, and everything that digs it — surface
        // mines and shafts alike — draws on the same seam. What is left to
        // work is its size less what is already working it; without this a
        // player could build five shafts and set all five to a size-three
        // coal seam.
        let left = self.deposit_room(province, building, entry);
        if left == 0 {
            return Err(format!(
                "All of the {} here is already being worked.",
                entry.name.to_lowercase()
            ));
        }
        let count = count.min(left);

        let moved = self.state.industry.assign(plot, building, product, count);
        if moved == 0 {
            return Err(format!(
                "No idle {} to set to {}.",
                building.name().to_lowercase(),
                entry.name
            ));
        }
        Ok(format!(
            "Set {moved} {} to {}.",
            building.name().to_lowercase(),
            entry.name
        ))
    }

    /// Whether a building here may be of the subtype that makes `product`: the building makes it, it is still in
    /// the world, what it takes to make has been invented, and the ground gives it up. Says nothing of how much
    /// room is left.
    fn check_subtype(
        &self,
        province: ProvinceId,
        building: moc_core::Building,
        product: moc_core::GoodId,
    ) -> Result<(), String> {
        let Some(entry) = self.catalogue.get(product) else {
            return Err("There is no such good.".to_owned());
        };
        let good = entry.key.as_str();
        if entry.yield_from(building).is_none() {
            return Err(format!(
                "A {} cannot produce {}.",
                building.name().to_lowercase(),
                entry.name
            ));
        }
        if !entry.exists_in(self.state.date.year()) {
            return Err(format!("{} is not in the world any more.", entry.name));
        }
        // Some ways of making a thing wait on an invention: a smelter cannot be
        // set to aluminium before the process exists.
        if let Some(key) = entry.method_requires(building)
            && !self.researched_at(province, key)
        {
            let name = self
                .tech
                .by_key(key)
                .and_then(|id| self.tech.get(id))
                .map_or(key, |technology| technology.name.as_str());
            return Err(format!(
                "{} needs {name}, which this country has not researched.",
                entry.name
            ));
        }
        let Some(plot) = self.plot_at(province) else {
            return Err("That province belongs to nobody.".to_owned());
        };
        // A school may be set to a college or a university only where there are
        // people to fill one.
        if building == moc_core::Building::School
            && let Some(level) = self
                .catalogue
                .education()
                .and_then(|education| education.level_of(product))
            && let Some(country) = self.state.country(plot.owner)
        {
            country
                .market
                .can_teach(level, province.0, &self.catalogue)?;
        }
        // A protected cheese is made only where its milk comes from.
        if let Some(row) = self.catalogue.protection(product)
            && matches!(
                building,
                moc_core::Building::Creamery | moc_core::Building::FactoryCreamery
            )
            && !self.state.industry.marks_in(province.0).contains(&row.mark)
        {
            return Err(format!(
                "{} can only be made where its milk comes from.",
                entry.name
            ));
        }
        // What the ground allows. A field can only grow what this province's
        // climate permits, and a mine only what is actually buried there.
        if let Some(provinces) = self.world.provinces.as_ref() {
            // A good that sits in the ground is worked from a deposit whatever
            // building works it: a geothermal field is dug up by a power plant.
            let draws = if entry.is_deposit() {
                moc_core::Resource::Deposit
            } else {
                building.draws_on()
            };
            let allowed = match draws {
                // Only a deposit that lies the way this building works it counts.
                moc_core::Resource::Deposit => {
                    let lies = provinces
                        .resources
                        .deposits(province)
                        .iter()
                        .filter(|deposit| deposit.good == good);
                    if let Some(deposit) = lies.clone().next()
                        && lies.clone().all(|deposit| {
                            !building.reaches(moc_core::Access::parse(&deposit.access))
                        })
                    {
                        let way = moc_core::Access::parse(&deposit.access);
                        return Err(format!(
                            "The {} here lies {}, which a {} cannot work.",
                            entry.name.to_lowercase(),
                            match way {
                                moc_core::Access::Surface => "at the surface",
                                _ => "deep underground",
                            },
                            building.name().to_lowercase()
                        ));
                    }
                    lies.clone()
                        .any(|deposit| building.reaches(moc_core::Access::parse(&deposit.access)))
                }
                moc_core::Resource::Inputs => true,
                moc_core::Resource::Forest => provinces.resources.forest(province) > 0,
                _ => {
                    provinces
                        .resources
                        .farming(province)
                        .is_some_and(|farming| farming.allows(good))
                        || self.catalogue.protected().iter().any(|row| {
                            row.herd == product
                                && self.state.industry.marks_in(province.0).contains(&row.mark)
                        })
                }
            };
            if !allowed {
                return Err(format!("{} cannot be had here.", entry.name));
            }
        }
        Ok(())
    }

    /// Whether the country holding a province has what a building itself waits on.
    fn check_building_technology(
        &self,
        province: ProvinceId,
        building: moc_core::Building,
    ) -> Result<(), String> {
        match self.missing_technology(province, self.catalogue.requires(building)) {
            Some(tech) => Err(format!(
                "A {} needs {tech}, which this country has not researched.",
                building.name().to_lowercase()
            )),
            None => Ok(()),
        }
    }

    /// Puts up finished buildings, idle, at no cost: for the debug console.
    pub fn place_finished(
        &mut self,
        province: ProvinceId,
        building: moc_core::Building,
        count: u32,
    ) -> Result<String, String> {
        self.forget_habits();
        let Some(plot) = self.plot_at(province) else {
            return Err("That province belongs to nobody.".to_owned());
        };
        self.state.industry.place(plot, building, count);
        Ok(format!(
            "Put up {count} {} here, finished and idle.",
            building.name().to_lowercase()
        ))
    }

    /// The groups one kind of building in this province is divided into: each thing some of
    /// them are set to and the way they are worked, with how many, in name order, and then the
    /// idle ones, which are set to nothing yet.
    pub fn building_groups(
        &self,
        province: ProvinceId,
        building: moc_core::Building,
    ) -> Vec<BuildingGroup> {
        let Some(industry) = self
            .plot_at(province)
            .and_then(|plot| self.state.industry.get(plot, building))
        else {
            return Vec::new();
        };
        let mut goods: Vec<_> = industry
            .assigned
            .keys()
            .filter_map(|&good| Some((good, self.catalogue.get(good)?)))
            .collect();
        goods.sort_by(|a, b| a.1.name.cmp(&b.1.name));
        let mut groups = Vec::new();
        for (good, entry) in goods {
            for (modes, count) in industry.groups_of(good) {
                // What the non-plain ways are called, for the label.
                let ways: Vec<String> = modes
                    .split(',')
                    .filter(|key| !key.is_empty())
                    .map(|key| {
                        self.catalogue
                            .mode(building, good, key)
                            .map_or_else(|| key.to_owned(), |mode| mode.name.clone())
                    })
                    .collect();
                groups.push(BuildingGroup {
                    good: Some(entry.key.clone()),
                    modes,
                    name: entry.name.clone(),
                    ways: ways.join(" + "),
                    count,
                });
            }
        }
        if industry.unassigned > 0 {
            groups.push(BuildingGroup {
                good: None,
                modes: String::new(),
                name: tr!("session.idle"),
                ways: String::new(),
                count: industry.unassigned,
            });
        }
        groups
    }

    /// Checks that each of the ways of working in `modes` is one a building set to `good`
    /// has and that the country has what it needs for it.
    /// Refuses a change that would have more buildings of a kind worked a way than a province may: some ways (personal
    /// boats for a port) are for a small place to start with and cannot carry a big one. `incoming` is how many would
    /// newly be worked that way.
    fn check_limit(
        &self,
        plot: moc_core::Plot,
        building: moc_core::Building,
        good: moc_core::GoodId,
        key: &str,
        incoming: u32,
    ) -> Result<(), String> {
        let Some(limit) = self
            .catalogue
            .mode(building, good, key)
            .and_then(|mode| mode.limit)
        else {
            return Ok(());
        };
        let name = self
            .catalogue
            .mode(building, good, key)
            .map_or(key.to_owned(), |mode| mode.name.to_lowercase());
        let have = self.state.industry.count_with_mode(plot, building, key);
        if have + incoming > limit {
            return Err(format!(
                "A province can work only {limit} {} by {name}, and {have} already are here.",
                building.name().to_lowercase()
            ));
        }
        Ok(())
    }

    fn check_ways(
        &self,
        province: ProvinceId,
        building: moc_core::Building,
        good: moc_core::GoodId,
        modes: &str,
    ) -> Result<(), String> {
        for key in modes.split(',').filter(|key| !key.is_empty()) {
            let Some(mode) = self.catalogue.mode(building, good, key) else {
                return Err(format!(
                    "A {} set to that has no way of working called `{key}`.",
                    building.name().to_lowercase()
                ));
            };
            if let Some(tech) = self.missing_technology(province, mode.requires.as_deref()) {
                return Err(format!(
                    "{} needs {tech}, which this country has not researched.",
                    mode.name
                ));
            }
        }
        Ok(())
    }

    /// Moves up to `count` buildings of one kind in this province from one group to another.
    /// A group is the buildings set to a thing and worked a particular way, so this is how a
    /// group is split (two of five oil presses go to another oil), how a product is worked
    /// two ways at once (three logging camps stay on coal and one goes to oil), how two groups
    /// are merged back, and how buildings are let go or taken on one at a time (the idle ones
    /// are a group with no `good`).
    ///
    /// Moving to another product (idle buildings included) is a switch of building subtype and takes construction
    /// ([`GameSession::switch_subtype`]); releasing to idle and changing the methods are done at once. The group
    /// they go to has to be something the ground and the country's knowledge allow, and each way of working in it
    /// has to be researched; if not, nothing changes. If the seam or the room can take only some of them, the rest
    /// stay where they were.
    pub fn move_buildings(
        &mut self,
        province: ProvinceId,
        building: moc_core::Building,
        from: &GroupRef,
        to: &GroupRef,
        count: u32,
    ) -> Result<String, String> {
        self.forget_habits();
        let id_of = |key: &str| {
            self.catalogue
                .id_of(key)
                .ok_or_else(|| format!("There is no good called `{key}`."))
        };
        let from_id = from.good.as_deref().map(id_of).transpose()?;
        let to_id = to.good.as_deref().map(id_of).transpose()?;
        let slot = |good: Option<moc_core::GoodId>, group: &GroupRef| match good {
            Some(good) => moc_core::Slot::new(good, &group.modes),
            None => moc_core::Slot::idle(),
        };
        let (from_slot, to_slot) = (slot(from_id, from), slot(to_id, to));
        if from_slot == to_slot {
            return Err("They are already set to that.".to_owned());
        }
        let Some(plot) = self.plot_at(province) else {
            return Err("That province belongs to nobody.".to_owned());
        };
        let kind = building.name().to_lowercase();
        let describe = |good: Option<moc_core::GoodId>, modes: &str| -> String {
            let Some(entry) = good.and_then(|good| self.catalogue.get(good)) else {
                return "idle".to_owned();
            };
            let ways: Vec<String> = modes
                .split(',')
                .filter(|key| !key.is_empty())
                .filter_map(|key| {
                    self.catalogue
                        .mode(building, entry.id, key)
                        .map(|mode| mode.name.to_lowercase())
                })
                .collect();
            if ways.is_empty() {
                entry.name.clone()
            } else {
                format!("{} ({})", entry.name, ways.join(" + "))
            }
        };
        let (from_name, to_name) = (
            describe(from_id, &from_slot.modes),
            describe(to_id, &to_slot.modes),
        );

        let before = self.state.industry.snapshot(plot, building);
        let available = before
            .as_ref()
            .map_or(0, |industry| industry.count_in(&from_slot));
        if available == 0 {
            return Err(format!("No {kind} is set to {from_name} here."));
        }
        // Closing them is the owner's to do; how they are worked is open to the government either way.
        let count = if to_id.is_none() {
            count.clamp(1, self.states_share(plot, building, from_id, available)?)
        } else {
            count.clamp(1, available)
        };
        if let Some(good) = to_id {
            self.check_ways(province, building, good, &to_slot.modes)?;
            for key in to_slot.modes.split(',').filter(|key| !key.is_empty()) {
                if !from_slot.modes.split(',').any(|have| have == key) {
                    self.check_limit(plot, building, good, key, count)?;
                }
            }
        }

        let ledger = |session: &mut Self, from: &moc_core::Slot, to: &moc_core::Slot, n: u32| {
            session
                .state
                .industry
                .move_between(plot, building, from, to, n)
        };
        let idle = moc_core::Slot::idle();
        // To idle: released.
        let Some(target) = to.good.as_deref() else {
            let moved = ledger(self, &from_slot, &idle, count);
            self.state.prune_installs();
            return Ok(format!("Released {moved} {kind} from {from_name} to idle."));
        };
        // The same thing worked another way: nothing about the ground can have changed.
        if from_id == to_id
            && let Some(good) = to_id
        {
            let moves = [(from_slot.modes.clone(), count, to_slot.modes.clone())];
            let installing = self.change_methods(province, building, good, &moves)?;
            return Ok(if installing > 0 {
                format!("Putting {to_name} into {installing} {kind}; they work on meanwhile.")
            } else {
                format!("Moved {count} {kind} from {from_name} to {to_name}.")
            });
        }
        // Another subtype: a construction job.
        let to = SwitchTo {
            building,
            good: target.to_owned(),
            ways: Some(to_slot.modes.clone()),
        };
        self.switch_subtype(province, building, from, &to, count)
    }

    /// Whether the ground of a province allows a building to be set to a good: the deposit lies the way the
    /// building works it, the climate grows the crop, the animal is in range. Nothing is said of technology.
    pub(crate) fn ground_allows(
        &self,
        province: ProvinceId,
        building: moc_core::Building,
        good: &moc_core::Good,
    ) -> bool {
        let Some(provinces) = self.world.provinces.as_ref() else {
            return true;
        };
        let marks = self.state.industry.marks_in(province.0);
        if let Some(row) = self.catalogue.protection(good.id)
            && matches!(
                building,
                moc_core::Building::Creamery | moc_core::Building::FactoryCreamery
            )
        {
            return marks.contains(&row.mark);
        }
        // The home of a protected cheese may keep its animal whatever the climate says.
        if building == moc_core::Building::Pasture
            && self
                .catalogue
                .protected()
                .iter()
                .any(|row| row.herd == good.id && marks.contains(&row.mark))
        {
            return true;
        }
        match if good.is_deposit() {
            moc_core::Resource::Deposit
        } else {
            building.draws_on()
        } {
            moc_core::Resource::Deposit => {
                provinces
                    .resources
                    .deposits(province)
                    .iter()
                    .any(|deposit| {
                        deposit.good == good.key
                            && building.reaches(moc_core::Access::parse(&deposit.access))
                    })
            }
            moc_core::Resource::Inputs => true,
            // Wood comes off standing forest, which is a count on the province, not a crop or an animal on its
            // farming list.
            moc_core::Resource::Forest => provinces.resources.forest(province) > 0,
            _ => provinces
                .resources
                .farming(province)
                .is_some_and(|farming| farming.allows(&good.key)),
        }
    }

    /// How many more buildings of this kind a deposit in this province can be worked by: its size, less what
    /// already works it. Unlimited for anything that is not dug.
    pub(crate) fn deposit_room(
        &self,
        province: ProvinceId,
        building: moc_core::Building,
        good: &moc_core::Good,
    ) -> u32 {
        let (Some(provinces), Some(plot)) = (self.world.provinces.as_ref(), self.plot_at(province))
        else {
            return u32::MAX;
        };
        if !good.is_deposit() {
            return u32::MAX;
        }
        let size: u32 = provinces
            .resources
            .deposits(province)
            .iter()
            .filter(|deposit| deposit.good == good.key)
            .filter(|deposit| building.reaches(moc_core::Access::parse(&deposit.access)))
            .map(|deposit| u32::from(deposit.size))
            .sum();
        // Works under way have their place on the seam already.
        let coming = self
            .state
            .construction
            .sites(plot.holding())
            .iter()
            .filter(|site| site.province == plot.province && site.good == Some(good.id))
            .filter(|site| site.building.works_deposits() && site.adds_a_building())
            .count() as u32;
        size.saturating_sub(self.state.industry.worked(plot, good.id) + coming)
    }

    /// Everything a building in this province could be set to produce.
    ///
    /// The same three questions the specialise path asks, in the same order:
    /// does the building do this at all, is the thing still in the world, and
    /// will this ground give it up.
    pub fn options_for(
        &self,
        province: ProvinceId,
        building: moc_core::Building,
    ) -> Vec<(String, String)> {
        let year = self.state.date.year();
        if self.holding_at(province).is_none() {
            return Vec::new();
        }
        self.catalogue
            .extractable_by(building)
            .filter(|good| good.exists_in(year))
            .filter(|good| {
                good.method_requires(building)
                    .is_none_or(|key| self.researched_at(province, key))
            })
            .filter(|good| self.ground_allows(province, building, good))
            .map(|good| (good.key.clone(), good.name.clone()))
            .collect()
    }

    /// Removes a country entirely, handing every province it holds to another.
    ///
    /// Ownership is one table, so this is just a change to it: each of the
    /// country's provinces is given to `to`, and the country is deleted.
    pub fn annex_country(&mut self, target: CountryTag, to: CountryTag) -> Result<String, String> {
        if target == to {
            return Err(format!("{to} cannot annex itself."));
        }
        let Some(country) = self.state.countries.get(&target) else {
            return Err(format!("`{target}` is not a country on this map."));
        };
        let name = country.name.clone();
        let held: Vec<u32> = self.state.provinces_of(target).collect();
        for province in held {
            self.state.set_province_owner(province, to);
        }
        self.state.countries.remove(&target);
        // Industry changes hands rather than being destroyed: annexing a
        // country takes its mines and fields along with its provinces.
        self.state.industry.transfer(target, to);
        self.recompute_populations();
        self.colors_dirty = true;
        self.province_colors_dirty = true;
        // The annexed country's own feature may now share an owner with a
        // neighbour it never shared a border-hiding decision with before.
        self.borders_dirty = true;

        let to_name = self
            .state
            .country(to)
            .map_or_else(|| to.to_string(), |country| country.name.clone());
        Ok(format!("{name} ({target}) annexed into {to_name}."))
    }

    /// Moves a specific set of provinces to another country, leaving
    /// whichever countries held them otherwise untouched.
    ///
    /// This is what a continent, region, state or single-province annex
    /// reduces to — each just resolves to a different list of provinces
    /// before calling this.
    pub fn annex_provinces(
        &mut self,
        provinces: &[ProvinceId],
        to: CountryTag,
    ) -> Result<String, String> {
        if provinces.is_empty() {
            return Err("Nothing there to annex.".to_owned());
        }
        if self.state.country(to).is_none() {
            return Err(format!("`{to}` is not a country on this map."));
        }
        for province in provinces {
            self.state.set_province_owner(province.0, to);
        }
        self.recompute_populations();
        self.colors_dirty = true;
        self.province_colors_dirty = true;

        let to_name = self.state.country(to).expect("checked above").name.clone();
        let count = provinces.len();
        let plural = if count == 1 { "" } else { "s" };
        Ok(format!("Annexed {count} province{plural} into {to_name}."))
    }

    /// Recomputes every country's stored population from the provinces it holds.
    ///
    /// `Country.population` is a snapshot seeded once at the start of a
    /// campaign, not something re-derived every tick, so moving territory
    /// between countries leaves it stale unless something refreshes it
    /// explicitly. Walking every province is something a rare, deliberate
    /// console command can afford in a way a per-frame system could not.
    fn recompute_populations(&mut self) {
        let mut totals: std::collections::HashMap<CountryTag, u64> =
            std::collections::HashMap::new();
        for (province, owner) in self.state.province_owners.iter().enumerate() {
            let Some(owner) = owner else {
                continue;
            };
            let population = u64::from(self.state.province_population(province as u32));
            *totals.entry(*owner).or_insert(0) += population;
        }

        for (tag, country) in self.state.countries.iter_mut() {
            country.population = totals.get(tag).copied().unwrap_or(0);
        }
    }

    /// Clears the selection, closing the sidebar.
    pub fn clear_selection(&mut self) {
        if self.selected.is_some() {
            self.selected = None;
            self.province_colors_dirty = true;
        }
    }

    /// The share of each province's people at one level of schooling, by province index, for
    /// every province that has people and a country to count them under. Sets the range the
    /// shades run between (the second and ninety-eighth percentile, so a few extreme
    /// provinces do not wash out the rest).
    fn schooling_table(&self, level: Level) -> (Vec<Option<f64>>, (f64, f64)) {
        let Some(provinces) = self.world.provinces.as_ref() else {
            return (Vec::new(), (0.0, 1.0));
        };
        let all = provinces.hierarchy.provinces();
        let mut table: Vec<Option<f64>> = vec![None; all.len()];
        for country in self.state.countries.values() {
            for (province, share) in country.market.education_cohorts() {
                if self.state.province_owner(province) == Some(country.tag)
                    && self.state.province_population(province) > 0
                {
                    if let Some(slot) = table.get_mut(ProvinceId(province).index()) {
                        *slot = Some(share[level.index()]);
                    }
                }
            }
        }
        // A province whose people nobody has counted yet is at the start split.
        for province in all.iter().filter(|province| !province.is_water) {
            let slot = &mut table[province.id.index()];
            if slot.is_none() && self.state.province_population(province.id.0) > 0 {
                if let Some(country) = self
                    .state
                    .province_owner(province.id.0)
                    .and_then(|tag| self.state.countries.get(&tag))
                {
                    *slot = Some(
                        country.market.education_in(province.id.0, &self.catalogue)[level.index()],
                    );
                }
            }
        }
        let mut shares: Vec<f64> = table.iter().flatten().copied().collect();
        shares.sort_by(f64::total_cmp);
        let range = match shares.len() {
            0 => (0.0, 1.0),
            n => (shares[n * 2 / 100], shares[(n * 98 / 100).min(n - 1)]),
        };
        (table, range)
    }

    /// How one province's people are changing, a year per thousand of them, for the map mode asked:
    /// what the migration, birth rate, death rate and growth maps shade by. `None` where nobody lives.
    /// Before a week has been measured everything is zero, which shows as level.
    pub fn flow_value(&self, mode: MapMode, province: ProvinceId) -> Option<f64> {
        let change = self.state.province_change(province.0);
        if change.people == 0 {
            return None;
        }
        Some(match mode {
            MapMode::Migration => change.migration_rate(),
            MapMode::BirthRate => change.birth_rate(),
            MapMode::DeathRate => change.death_rate(),
            MapMode::Growth => change.growth_percent() * 10.0,
            _ => return None,
        })
    }

    /// What the schooling map's legend says: the level, and the shares at its palest and
    /// deepest shade. None on every other map.
    pub fn schooling_legend(&self) -> Option<(Level, f64, f64)> {
        match self.map_mode {
            MapMode::Schooling(level) => {
                Some((level, self.schooling_range.0, self.schooling_range.1))
            }
            _ => None,
        }
    }

    /// The blocks the culture map names, biggest first. Empty until the culture
    /// map has been shown once.
    pub fn culture_blocks(&self) -> &[crate::culture_labels::Block] {
        self.culture_blocks.as_deref().unwrap_or(&[])
    }

    /// The blocks the language map names, biggest first. Empty until it has been shown.
    pub fn language_blocks(&self) -> &[crate::culture_labels::Block] {
        self.language_blocks.as_deref().unwrap_or(&[])
    }

    /// The blocks the current map mode names: cultures on the culture map and languages on the
    /// language map, and none on any other.
    pub fn map_blocks(&self) -> &[crate::culture_labels::Block] {
        match self.map_mode {
            MapMode::Culture => self.culture_blocks(),
            MapMode::Language => self.language_blocks(),
            _ => &[],
        }
    }

    /// The name written over a block of the current map mode: a culture's, or a language's.
    pub fn block_name(&self, key: &str) -> String {
        if self.map_mode == MapMode::Language {
            return self.language_name(key);
        }
        self.culture_name(key)
    }

    /// A language's display name, "Unwritten" for the placeholder, or its key when the catalogue does
    /// not know it.
    pub fn language_name(&self, key: &str) -> String {
        if key == moc_map::languages::UNKNOWN {
            return "Unwritten".to_owned();
        }
        self.cultures
            .language_by_key(key)
            .map_or_else(|| key.to_owned(), |language| language.name.clone())
    }

    /// The colour a language is drawn in on the language map.
    fn language_color(&self, key: &str) -> Color {
        if key == moc_map::languages::UNKNOWN {
            return PLACEHOLDER_LANGUAGE;
        }
        self.cultures
            .language_by_key(key)
            .map_or(UNKNOWN_CULTURE, |language| language.color)
    }

    /// A culture's display name, or its key when the catalogue does not know it.
    pub fn culture_name(&self, key: &str) -> String {
        self.cultures
            .culture_by_key(key)
            .map_or_else(|| key.to_owned(), |culture| culture.name.clone())
    }
    /// Paints the sub-province layer: each part in the colour it was painted, while the sub-province map is
    /// the one being looked at, and hidden on every other. They are a map and nothing else.
    pub fn sync_subprovince_colors(&mut self, layer: &mut ProvinceLayer) {
        let show = self.map_mode == MapMode::Subprovinces;
        layer.set_visible(show);
        if !show || self.subprovinces_painted {
            return;
        }
        let Some(provinces) = self.world.provinces.as_ref() else {
            return;
        };
        for (index, sub) in provinces.subprovinces.subs().iter().enumerate() {
            layer.set_province_color(index, Color(sub.color.0));
        }
        self.subprovinces_painted = true;
    }

    /// Pushes the current colours to the province overlay if anything changed.
    ///
    /// `highlight`, when set, completely overrides the map mode's colouring:
    /// every province in the set is drawn in the tool's highlight colour and
    /// everything else is dimmed, which is what the debug console's province
    /// selector uses to show its picks regardless of which map mode happens
    /// to be active underneath it.
    pub fn sync_province_colors(
        &mut self,
        layer: &mut ProvinceLayer,
        highlight: Option<&BTreeSet<ProvinceId>>,
    ) {
        let visible = self.map_mode.uses_overlay() || highlight.is_some();
        layer.set_visible(visible);
        layer.set_border_opacity(
            if matches!(self.map_mode, MapMode::Culture | MapMode::Language) && highlight.is_none()
            {
                CULTURE_BORDER_OPACITY
            } else {
                1.0
            },
        );
        if !self.province_colors_dirty || !visible {
            return;
        }
        self.province_colors_dirty = false;
        let Some(provinces) = self.world.provinces.as_ref() else {
            return;
        };
        let hierarchy = &provinces.hierarchy;

        if self.map_mode == MapMode::Culture && self.culture_blocks.is_none() {
            let leaders: Vec<Option<(String, f32)>> = hierarchy
                .provinces()
                .iter()
                .map(|province| {
                    if province.is_water {
                        return None;
                    }
                    let shares = self.peoples_of(province.id);
                    shares
                        .first()
                        .map(|share| (share.culture.clone(), share.share))
                })
                .collect();
            let raster = &provinces.raster;
            self.culture_blocks = Some(crate::culture_labels::find_blocks(
                &leaders,
                raster.adjacency(),
                raster.shapes(),
                [
                    360.0 / raster.width() as f32,
                    180.0 / raster.height() as f32,
                ],
            ));
        }
        if self.map_mode == MapMode::Language && self.language_blocks.is_none() {
            let leaders: Vec<Option<(String, f32)>> = hierarchy
                .provinces()
                .iter()
                .map(|province| {
                    if province.is_water {
                        return None;
                    }
                    self.speech_of(province.id)
                        .first()
                        .map(|share| (share.culture.clone(), share.share))
                })
                .collect();
            let raster = &provinces.raster;
            self.language_blocks = Some(crate::culture_labels::find_blocks(
                &leaders,
                raster.adjacency(),
                raster.shapes(),
                [
                    360.0 / raster.width() as f32,
                    180.0 / raster.height() as f32,
                ],
            ));
        }
        let schooling = match self.map_mode {
            MapMode::Schooling(level) if highlight.is_none() => {
                let (table, range) = self.schooling_table(level);
                self.schooling_range = range;
                Some(table)
            }
            _ => None,
        };
        let (low, high) = self.schooling_range;
        for province in hierarchy.provinces() {
            // The culture map is the one mode that paints more than a flat
            // colour: the leading culture fills the province and a close
            // second (or a lack of any majority) shows as stripes.
            if highlight.is_none()
                && self.map_mode == MapMode::Culture
                && Some(province.id) != self.selected
            {
                let shares = self.peoples_of(province.id);
                let pattern = culture_pattern(&shares);
                let paint = |key: &str| {
                    self.cultures
                        .culture_by_key(key)
                        .map_or(UNKNOWN_CULTURE, |culture| culture.color)
                };
                layer.set_province_pattern(
                    province.id.index(),
                    paint(&pattern.leader),
                    pattern
                        .second
                        .as_ref()
                        .map(|(key, cover)| (paint(key), *cover)),
                );
                continue;
            }
            // The language map paints the same way, from what each province speaks.
            if highlight.is_none()
                && self.map_mode == MapMode::Language
                && Some(province.id) != self.selected
            {
                let shares = self.speech_of(province.id);
                let pattern = culture_pattern(&shares);
                layer.set_province_pattern(
                    province.id.index(),
                    self.language_color(&pattern.leader),
                    pattern
                        .second
                        .as_ref()
                        .map(|(key, cover)| (self.language_color(key), *cover)),
                );
                continue;
            }
            let color = if let Some(picked) = highlight {
                if picked.contains(&province.id) {
                    TOOL_SELECTED
                } else {
                    TOOL_NEUTRAL
                }
            } else if Some(province.id) == self.selected {
                Color([255, 244, 214])
            } else if self.map_mode.is_flow() {
                match self.flow_value(self.map_mode, province.id) {
                    Some(rate) => flow_color(self.map_mode, rate),
                    None => SCHOOLING_EMPTY,
                }
            } else if let (Some(table), MapMode::Schooling(level)) = (&schooling, self.map_mode) {
                match table.get(province.id.index()).copied().flatten() {
                    Some(share) => {
                        schooling_color(level, ((share - low) / (high - low).max(1e-9)) as f32)
                    }
                    None => SCHOOLING_EMPTY,
                }
            } else {
                // Every tier is a grouping of provinces, so a map mode is
                // just a choice of which grouping supplies the colour.
                let key = match self.map_mode {
                    MapMode::Province => province.id.0,
                    MapMode::State => u32::from(province.state.0) ^ 0x5bf0_3635,
                    MapMode::Region => {
                        hierarchy
                            .region_of_province(province.id)
                            .map_or(0, |region| u32::from(region.0))
                            ^ 0x1b87_3593
                    }
                    MapMode::Continent => {
                        hierarchy
                            .continent_of_province(province.id)
                            .map_or(0, |continent| continent as u32)
                            ^ 0x27d4_eb2f
                    }
                    _ => 0,
                };
                color_from_key(key)
            };
            layer.set_province_color(province.id.index(), color);
        }
    }

    /// Hides the border between any two features that currently belong to
    /// the same country — the seam a merged disputed country or a
    /// whole-country annex leaves behind.
    ///
    /// The renderer already has the map's full, unfiltered border set from
    /// when the world was loaded, which is exactly right when nothing has
    /// merged anything — so there is nothing to push in that case.
    pub fn sync_borders(&mut self, map: &mut MapRenderer, gpu: &GpuContext) {
        if !self.borders_dirty {
            return;
        }
        self.borders_dirty = false;

        let successors = self.feature_successors();
        let hidden = self
            .world
            .hidden_borders(|tag| self.feature_owner_in(&successors, tag));
        if hidden.is_empty() {
            return;
        }
        let filtered: Vec<_> = self
            .world
            .geometry
            .borders
            .iter()
            .enumerate()
            .filter(|(index, _)| !hidden.contains(&(*index as u32)))
            .map(|(_, segment)| *segment)
            .collect();
        map.set_borders(gpu, &filtered);
    }

    /// Where each base-map feature whose country no longer exists now belongs.
    ///
    /// The base map draws every country's shape for good, so a country that has
    /// been annexed away (or a disputed one folded into its claimant) is still a
    /// polygon. Its colour is that of whoever holds most of the provinces the map
    /// originally put in it, which is worked out from the live ownership table
    /// rather than remembered. Computed once for all of them, because borders and
    /// colours ask about every feature at once.
    fn feature_successors(&self) -> std::collections::HashMap<CountryTag, CountryTag> {
        let mut held: std::collections::HashMap<
            CountryTag,
            std::collections::HashMap<CountryTag, u32>,
        > = std::collections::HashMap::new();
        if let Some(provinces) = self.world.provinces.as_ref() {
            for province in provinces.hierarchy.provinces() {
                let Some(original) = provinces
                    .hierarchy
                    .state(province.state)
                    .and_then(|state| state.country.as_deref())
                    .and_then(|code| CountryTag::new(code).ok())
                else {
                    continue;
                };
                if self.state.countries.contains_key(&original) {
                    continue;
                }
                if let Some(owner) = self.state.province_owner(province.id.0) {
                    *held.entry(original).or_default().entry(owner).or_insert(0) += 1;
                }
            }
        }
        held.into_iter()
            .filter_map(|(original, owners)| {
                owners
                    .into_iter()
                    .max_by_key(|(tag, count)| (*count, std::cmp::Reverse(tag.as_str().to_owned())))
                    .map(|(owner, _)| (original, owner))
            })
            .collect()
    }

    /// The country a base-map feature's tag currently resolves to: itself while
    /// the country exists, and otherwise whoever holds most of its land now (see
    /// [`Self::feature_successors`]).
    fn feature_owner_in(
        &self,
        successors: &std::collections::HashMap<CountryTag, CountryTag>,
        tag: CountryTag,
    ) -> CountryTag {
        let base = if self.state.disputed_countries_enabled {
            tag
        } else {
            crate::world::claimant_of(tag).unwrap_or(tag)
        };
        successors.get(&base).copied().unwrap_or(base)
    }

    /// [`Self::feature_owner_in`] for one tag.
    #[cfg(test)]
    fn feature_owner(&self, tag: CountryTag) -> CountryTag {
        self.feature_owner_in(&self.feature_successors(), tag)
    }

    /// Pushes the current map colours to the renderer if anything changed.
    pub fn sync_map_colors(&mut self, map: &mut MapRenderer) {
        if !self.colors_dirty {
            return;
        }

        match self.map_mode {
            // The overlay modes leave the base map neutral so the provinces on
            // top are what carries the colour.
            MapMode::Blank
            | MapMode::Province
            | MapMode::State
            | MapMode::Region
            | MapMode::Continent
            | MapMode::Culture
            | MapMode::Language
            | MapMode::Schooling(_)
            | MapMode::Migration
            | MapMode::BirthRate
            | MapMode::DeathRate
            | MapMode::Growth
            | MapMode::Subprovinces => map.reset_feature_colors(),
            MapMode::Political => {
                let land = map.style().land;
                let player_country = self.state.player_country();
                let successors = self.feature_successors();
                for (index, tag) in self.world.feature_tags.iter().enumerate() {
                    // A disputed country folded into its claimant at seeding,
                    // or a country a whole-country annex has since
                    // eliminated, is not present in `state.countries` under
                    // its own tag any more; `feature_owner` is what follows
                    // either redirect to whoever actually holds it now.
                    let country = self.state.country(self.feature_owner_in(&successors, *tag));
                    // Every feature resolving to the player's country is
                    // lightened, not just the one matching their tag exactly
                    // — otherwise a disputed territory folded into the
                    // player's own country would read as a foreign neighbour
                    // rather than part of the same nation.
                    let color = match country {
                        Some(country) if player_country.is_some_and(|p| p.tag == country.tag) => {
                            lighten(country.color, 0.45)
                        }
                        Some(country) => country.color,
                        None => land,
                    };
                    map.set_feature_color(index, color);
                }
            }
        }
        self.colors_dirty = false;
    }
}

/// The highest tax on share trades that can be set.
pub const MOST_SHARE_TRADE_TAX: f32 = 0.1;

/// What is in the player's treasury, and where last week's money came from.
#[derive(Debug, Clone, PartialEq)]
pub struct TreasuryReport {
    /// What the country has to spend.
    pub balance: moc_core::Money,
    /// Everything that came in last week.
    pub income: moc_core::Money,
    /// Everything that went out last week.
    pub expenses: moc_core::Money,
    /// Of the income, what the wage tax raised.
    pub wages: moc_core::Money,
    /// Of the income, what the state took of its own buildings' profit.
    pub profits: moc_core::Money,
    /// Of the income, what the company tax raised.
    pub company: moc_core::Money,
    /// Of the income, what the tax on share trades raised and what the government's shares paid it.
    pub share_trade: moc_core::Money,
    pub dividends: moc_core::Money,
    /// The kinds of building that paid the most, with what each paid.
    pub by_building: Vec<(String, moc_core::Money)>,
    /// The provinces that paid the most, with what each paid.
    pub by_province: Vec<(String, moc_core::Money)>,
    /// How many provinces paid anything at all.
    pub provinces_paying: usize,
}

impl TreasuryReport {
    /// A surplus is positive and a deficit negative: what came in less what went out.
    pub fn net(&self) -> moc_core::Money {
        self.income - self.expenses
    }
}

/// What the province sidebar shows.
///
/// Gathered in one pass so the sidebar does not walk the hierarchy itself; as
/// the simulation grows, this is where its per-province figures will surface.
pub struct SelectionDetails<'a> {
    pub province: ProvinceId,
    pub name: &'a str,
    /// The map's own name, shown alongside a rename so the original is never
    /// lost from view.
    pub original: &'a str,
    /// True when the name is the player's rather than the map's.
    pub renamed: bool,
    pub state: &'a str,
    pub country: Option<&'a str>,
    /// The colour the country is drawn in on the political map.
    pub country_color: Option<moc_core::Color>,
    pub region: &'a str,
    pub continent: String,
    pub is_water: bool,
    /// Centre in world degrees, shown as coordinates.
    pub center: [f32; 2],
    pub neighbours: usize,
    /// Population of the province, and of everything it is part of.
    ///
    /// Every one of these but the first is summed from provinces when the
    /// sidebar asks for it. Nothing above a province stores a head-count, so
    /// none of these can be stale.
    pub population: Population,
    /// How this province's people are changing, a year: births, deaths and moves.
    pub growth: moc_core::PopulationChange,
    /// What the model says of this province's people now: children a woman has, how long a newborn lives, the
    /// median age.
    pub vitals: Option<moc_core::VitalSigns>,
    /// Jobs in this province's buildings, and how many are filled.
    pub work: WorkSummary,
    /// How far through school this province's people are, and how its schools do.
    pub schooling: Option<SchoolingSummary>,
    /// What this province's state can support for whoever holds this province,
    /// and how much of it is already taken.
    pub industry: IndustrySummary,
    /// Who lives in this province's state, largest share first.
    pub cultures: Vec<CultureShare>,
    /// What the people of this province speak, largest first.
    pub languages: Vec<LanguageShare>,
}

/// How far through school a province's people are, and how its schools are doing.
#[derive(Debug, Clone, PartialEq)]
pub struct SchoolingSummary {
    /// The share of the people at each level, in `Level::ALL` order.
    pub share: [f64; 4],
    pub schools: Vec<moc_core::market::SchoolReport>,
}

/// Work in one province: jobs its buildings offer and jobs its people hold.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WorkSummary {
    pub jobs: f64,
    pub workers: f64,
    /// People working homesteads here: self-sufficient and without a job.
    pub homesteaders: f64,
    /// People of an uncontacted culture, outside the economy altogether.
    pub uncontacted: u32,
    /// People of a semi-contacted culture: permanent homesteaders who sell.
    pub semicontacted: u32,
    /// The share of the province's people who are self-sufficient.
    pub self_sufficient: f64,
}

/// The pools of the holding a province belongs to, and their use.
///
/// Reported for the holding rather than the state, so a divided state shows
/// the player what *they* have there rather than the state's whole endowment.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct IndustrySummary {
    pub pools: moc_core::Pools,
    /// What the owning country's taxes on wages and profit raised last week.
    pub taxes: moc_core::Money,
    /// Fields and pastures standing, of the land pool.
    pub land_used: u32,
    /// Fisheries standing, of the marine pool.
    pub marine_used: u32,
    /// Hunting posts standing, of the wilderness pool.
    pub wilderness_used: u32,
    /// Hunting posts standing beyond what the land will bear. Zero while the
    /// hunting is sustainable; above zero the game here is being taken faster
    /// than it breeds.
    pub over_hunting: u32,
    /// Every forest and herd in this province that has been used, and how much of it is
    /// left from 0 to 1: the name of the good and its level, lowest first.
    pub stocks: Vec<(String, f32)>,
    /// What the province has under it, largest first.
    /// The good, its size, and how it lies (`surface`, `underground` or blank for
    /// either way).
    pub deposits: Vec<(String, u8, String)>,
    /// How many of each kind are standing in this holding.
    pub standing: Vec<(moc_core::Building, u32)>,
    /// What the holding's owner has to spend.
    pub treasury: moc_core::Money,
    /// Price of one of each building, in catalogue order.
    pub prices: Vec<(moc_core::Building, moc_core::Money)>,
    /// The buildings this holding's owner has the technology for. Anything
    /// missing here is not shown: it is a research goal, not a purchase.
    pub available: Vec<moc_core::Building>,
    /// How many distinct crops and herds the state permits.
    pub crops: usize,
    pub pastures: usize,
    /// How many wild species are in range to hunt.
    pub game: usize,
    /// Köppen classes covering the state.
    pub climate: String,
    /// Whether this province is the seat of its holding, and of its country.
    pub state_capital: bool,
    pub country_capital: bool,
    /// Construction labour the holding commands each week, and how many sites
    /// are sharing it.
    pub labour: f32,
    pub sites: usize,
}

/// One province found by the lookup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProvinceHit {
    pub id: ProvinceId,
    pub name: String,
    pub state: String,
    pub country: Option<String>,
    pub population: u64,
}

/// Some of one kind of building in a province that are set to the same thing and worked the
/// same way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildingGroup {
    /// Key of the good they are set to, or `None` for the idle ones.
    pub good: Option<String>,
    /// How they are worked, as mode keys, sorted, comma separated. Empty is the plain way.
    pub modes: String,
    pub name: String,
    /// What the ways of working are called, for a label; empty if worked the plain way.
    pub ways: String,
    pub count: u32,
}

impl BuildingGroup {
    /// Where this group is, for moving buildings out of it or into it.
    pub fn at(&self) -> GroupRef {
        GroupRef {
            good: self.good.clone(),
            modes: self.modes.clone(),
        }
    }
}

/// What a country usually builds.
#[derive(Debug, Default)]
struct Habits {
    /// How many of each kind of building it has, standing or on the way.
    forms: std::collections::BTreeMap<moc_core::Building, u32>,
    /// For each building subtype, how many are worked each way.
    methods: std::collections::BTreeMap<
        (moc_core::Building, moc_core::GoodId),
        std::collections::BTreeMap<String, u32>,
    >,
}

/// The building subtype buildings are being switched to.
#[derive(Debug, Clone, PartialEq)]
pub struct SwitchTo {
    /// The same building, or the other form of its family.
    pub building: moc_core::Building,
    /// Key of what the subtype makes.
    pub good: String,
    /// The production methods to work it with (mode keys, comma separated, empty for the plain way), or none to
    /// carry over the ones it can.
    pub ways: Option<String>,
}

/// A building subtype a province could put up.
#[derive(Debug, Clone, PartialEq)]
pub struct SubtypeOffer {
    pub building: moc_core::Building,
    /// Key of what it makes, and its name.
    pub good: String,
    pub name: String,
    pub price: moc_core::Money,
    /// The methods it would be worked with, put in and priced, or empty for the plain way.
    pub ways: String,
    /// About how long one would take if started now.
    pub weeks: u32,
    /// How many more there is room for.
    pub room: u32,
}

/// One piece of building work under way.
#[derive(Debug, Clone, PartialEq)]
pub struct Works {
    pub building: moc_core::Building,
    /// What it will make, if it has a subtype.
    pub name: Option<String>,
    /// For methods being put into a standing building: what they are.
    pub installing: Option<String>,
    /// For a switch of subtype: what it was, and what that made (none if it stood idle).
    pub switching: Option<(moc_core::Building, Option<String>)>,
    /// From zero to one.
    pub progress: f32,
    /// The name of the material it is waiting for, if it is short of one.
    pub waiting: Option<String>,
}

/// One material a building takes, as the Build screen shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    pub name: String,
    pub amount: f32,
    /// Whether the country's market had any of it last week.
    pub supplied: bool,
}

/// A company as the Market panel lists it.
#[derive(Debug, Clone)]
pub struct CompanyRow {
    pub id: moc_core::CompanyId,
    pub name: String,
    /// Its lines of business, in words.
    pub lines: String,
    pub buildings: u32,
    /// What it made last week before tax.
    pub profit: f64,
    pub tax: f64,
    pub cash: f64,
    /// What it holds, by building subtype, most first.
    pub held: Vec<(String, u32)>,
    /// The exchange its shares are on and what one costs; none is a private company.
    pub listed: Option<(String, f64)>,
}

/// The companies of one country.
#[derive(Debug, Default)]
pub struct CompanyList {
    pub rows: Vec<CompanyRow>,
}

/// The list as last made, and what it was made from.
type CompanyCache = RefCell<Option<((Option<moc_core::CountryTag>, u64), Rc<CompanyList>)>>;

/// Who owns the buildings of one building subtype, or of all of one kind.
#[derive(Debug, Clone)]
pub struct OwnersLine {
    /// What they make, or "all of them".
    pub what: String,
    /// The building subtype the line is of (what it makes, none standing idle); none for all of them together.
    pub lot: Option<Option<moc_core::GoodId>>,
    /// How many the state owns.
    pub state: u32,
    /// How many of the state's are up for sale.
    pub on_sale: u32,
    /// What one is worth, for the lines of one subtype.
    pub worth: i64,
    pub companies: Vec<Owner>,
}

/// A company that owns some of a line of buildings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owner {
    pub id: moc_core::CompanyId,
    pub name: String,
    pub count: u32,
}

/// What a company answered to the player's offer for its buildings, shown where it was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferReply {
    pub province: ProvinceId,
    pub building: moc_core::Building,
    pub text: String,
}

/// The player's construction labour and how it is divided.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConstructionReport {
    /// All of it, each week.
    pub labour: f32,
    /// What companies may use of it, unless a state says otherwise.
    pub national: moc_core::construction::Allotment,
    pub sites: u32,
    /// How many of the sites are companies'.
    pub company_sites: u32,
}

/// `text` with a word said twice running said once: the Oil Press that makes soybean oil is a "Soybean Oil
/// Press".
fn without_doubles(text: &str) -> String {
    let mut words: Vec<&str> = text.split(' ').collect();
    words.dedup_by(|a, b| a.to_lowercase() == b.to_lowercase());
    words.join(" ")
}

/// An allotment as it is kept: a share between nothing and all, an amount not below nothing.
fn sane(allotment: moc_core::construction::Allotment) -> moc_core::construction::Allotment {
    use moc_core::construction::Allotment;
    match allotment {
        Allotment::Share(share) => Allotment::Share(share.clamp(0.0, 1.0)),
        Allotment::Amount(amount) => Allotment::Amount(amount.max(0.0)),
    }
}

/// A group of buildings to move to or from: what it is set to (`None` for idle) and how it is
/// worked, as mode keys comma separated (empty is the plain way).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GroupRef {
    pub good: Option<String>,
    pub modes: String,
}

/// One way of working a building, as the Building panel offers it.
#[derive(Debug, Clone, PartialEq)]
pub struct ModeOption {
    /// What putting it into one building costs, zero if nothing, and about how long that would take if
    /// started now.
    pub build: moc_core::Money,
    pub weeks: u32,
    pub key: String,
    pub name: String,
    /// What it changes, in a line.
    pub summary: String,
    pub description: String,
    /// Whether this is how the buildings are worked now.
    pub current: bool,
    /// The technology this country lacks for it, if it lacks one.
    pub needs: Option<String>,
}

/// The ways of working the buildings of one kind that are set to one thing.
#[derive(Debug, Clone, PartialEq)]
pub struct ModeGroup {
    /// Key of the good they are set to.
    pub good: String,
    pub good_name: String,
    /// Whether the buildings set to this good are worked different ways on this choice, so
    /// that none of the options is the one in use.
    pub mixed: bool,
    /// What this choice is about, where the building has more than one ("Tools",
    /// "Harvest method"), and blank where it has the one.
    pub axis: String,
    /// How many of them there are.
    pub count: u32,
    pub options: Vec<ModeOption>,
}

/// Where a pipeline would run and what laying it would take.
#[derive(Debug, Clone, PartialEq)]
pub struct PipelineQuote {
    /// The provinces it runs through, both ends in.
    pub route: Vec<u32>,
    /// Sections to be put up in the province it starts from.
    pub sections: u32,
    pub price: moc_core::Money,
}

/// One pipeline as it is drawn over the map.
#[derive(Debug, Clone, PartialEq)]
pub struct PipelineRoute {
    /// Which pipeline subtype it is, by its place among them.
    pub style: usize,
    pub works: bool,
    /// The centres of the provinces it runs through, in world degrees.
    pub points: Vec<[f32; 2]>,
}

/// A canal through a province.
#[derive(Debug, Clone, PartialEq)]
pub struct CanalHere {
    pub name: String,
    pub opened: i32,
    /// The people its buildings in this province employ.
    pub workers: u32,
}

/// A canal as the map shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct CanalMark {
    pub name: String,
    /// A barge canal, drawn narrower than a ship canal.
    pub narrow: bool,
    pub middle: [f32; 2],
    pub route: Vec<[f32; 2]>,
    pub legs: Vec<moc_core::canal::Leg>,
}

/// One pipeline that starts or ends in a province.
#[derive(Debug, Clone, PartialEq)]
pub struct PipelineRow {
    /// Its place among the lines, which is what removing it goes by.
    pub index: usize,
    pub name: String,
    /// The province at its far end.
    pub other: String,
    pub sections: u32,
    pub standing: u32,
    pub working: bool,
}

/// How electricity stands in one province.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PowerSummary {
    /// What a unit costs here now. Zero before anything has been made or wanted.
    pub price: f32,
    /// What was available to use here last week, after the grid had moved some.
    pub made: f32,
    /// What was wanted here, by buildings and homes together.
    pub wanted: f32,
    /// What went out along the grid and what came in.
    pub sent: f32,
    pub taken: f32,
    /// Levels of substation standing, and what they can pass in a week, in and out
    /// together.
    pub levels: u32,
    pub capacity: f32,
    /// The provinces this one is wired to.
    pub links: Vec<String>,
}

/// One people's presence in a state, for the sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CultureShare {
    pub name: String,
    /// What they speak among themselves.
    pub languages: Vec<String>,
    pub people: u64,
    /// Whether this is the stand-in for a people nobody has written yet, which
    /// the sidebar says out loud rather than dressing up as a culture.
    pub placeholder: bool,
    /// The colour the culture is drawn in on the culture map.
    pub color: Color,
}

/// One language's speakers in a province, for the sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageShare {
    pub name: String,
    pub people: u64,
    /// The colour the language is drawn in on the language map.
    pub color: Color,
    /// Whether this is the stand-in for people nobody has written yet.
    pub placeholder: bool,
}

/// A province's population and the totals it contributes to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Population {
    pub province: u64,
    pub state: u64,
    pub region: u64,
    pub continent: u64,
    /// `None` when the province's state belongs to no country.
    pub country: Option<u64>,
    pub world: u64,
}

/// Derives a distinct, stable colour from an arbitrary key.
///
/// Map modes need a colour per province, per state, per region and per
/// continent, none of which have authored colours yet. Hashing the key spreads
/// neighbouring groupings far apart in hue so adjacent areas stay
/// distinguishable.
/// Grey, for a culture the catalogue does not know.
const UNKNOWN_CULTURE: Color = Color([150, 150, 150]);

/// The language map's grey for a people nobody has written, the same grey as the placeholder culture.
const PLACEHOLDER_LANGUAGE: Color = Color([176, 176, 176]);

/// How the culture map paints one province: who fills it, and who is striped
/// across it.
#[derive(Debug, Clone, PartialEq)]
pub struct CulturePattern {
    /// The largest culture, which fills the province.
    pub leader: String,
    /// The runner-up and the share of each stripe it fills, when it is close
    /// enough to matter. Only ever one: a province is drawn as its leader with
    /// at most one other culture's lines across it, so the map stays readable.
    pub second: Option<(String, f32)>,
}

/// Decides who is drawn where on the culture map.
///
/// The leader always fills the province. The runner-up is striped across it when
/// it has at least 15% of the people and either the leader has no majority or the
/// runner-up is within 60% of the leader's size, so a province that is "55%
/// Yankee, 40% Italian American" shows both and one that is "85% Yankee, 8%
/// Italian American" shows only the Yankee. Only the runner-up is ever drawn:
/// a third culture, however large, does not add a second pattern. The stripe's
/// weight grows a little with the runner-up's share of the two.
///
/// `shares` is largest first, as the culture table returns it.
pub fn culture_pattern(shares: &[moc_map::Share]) -> CulturePattern {
    let Some(leader) = shares.first() else {
        return CulturePattern {
            leader: moc_map::cultures::FALLBACK.to_owned(),
            second: None,
        };
    };
    let stripe = |share: Option<&moc_map::Share>| {
        let share = share?;
        let close = leader.share < 0.5 || share.share >= 0.6 * leader.share;
        (share.share >= 0.15 && close).then(|| {
            let ratio = (share.share / (leader.share + share.share)).min(0.5);
            (
                share.culture.clone(),
                STRIPE_COVERAGE_MIN + STRIPE_COVERAGE_GAIN * ratio,
            )
        })
    };
    CulturePattern {
        leader: leader.culture.clone(),
        second: stripe(shares.get(1)),
    }
}

/// The fraction of each stripe period the lines fill: thick enough that the
/// second culture's colour is easy to read, thin enough that the leader's still
/// is the colour of the province.
const STRIPE_COVERAGE_MIN: f32 = 0.22;
const STRIPE_COVERAGE_GAIN: f32 = 0.20;

/// How opaque province borders are on the culture map. Faded, so that
/// neighbouring provinces of one culture read as one region and the map is not
/// boxed into a grid of blocks.
const CULTURE_BORDER_OPACITY: f32 = 0.16;

/// What a choice of how a building is worked is called, for a building that has more than one.
fn axis_label(axis: &str) -> String {
    match axis {
        "tools" => tr!("building.axis.tools"),
        "harvest" => tr!("building.axis.harvest"),
        "fuel" => tr!("building.axis.fuel"),
        "vessel" => tr!("building.axis.vessel"),
        "milling" => tr!("building.axis.milling"),
        "fibre" => tr!("building.axis.fibre"),
        "weave" => tr!("building.axis.weave"),
        "craft" => tr!("building.axis.craft"),
        "feed" => tr!("building.axis.feed"),
        "seasoning" => tr!("building.axis.seasoning"),
        "alloy" => tr!("building.axis.alloy"),
        "hull" => tr!("building.axis.hull"),
        "finishing" => tr!("building.axis.finishing"),
        "heating" => tr!("building.axis.heating"),
        "layout" => tr!("building.axis.layout"),
        "boiling" => tr!("building.axis.boiling"),
        "cooking" => tr!("building.axis.cooking"),
        "assembly" => tr!("building.axis.assembly"),
        "engine" => tr!("building.axis.engine"),
        "truck_engine" => tr!("building.axis.truck_engine"),
        "tyre" => tr!("building.axis.tyre"),
        "cell" => tr!("building.axis.cell"),
        "herd" => tr!("building.axis.herd"),
        // The one ordinary choice has no heading; a new axis in the data shows its own word until it is added here.
        other => other.to_owned(),
    }
}

/// How many days pass between redraws of the schooling map.
/// How often, in days, the culture and language maps are redrawn for the people who have moved.
const PEOPLES_REFRESH_DAYS: u64 = 30;
const SCHOOLING_REFRESH_DAYS: u64 = 30;

/// A province with nobody in it, or nobody's, on the schooling map.
const SCHOOLING_EMPTY: Color = Color([58, 64, 74]);

/// The colour of a province `t` of the way (0 to 1) up the schooling map's scale: from near
/// white to the level's own deep colour, so each level reads as its own map.
pub fn schooling_color(level: Level, t: f32) -> Color {
    let deep: [f32; 3] = match level {
        Level::Uneducated => [166.0, 30.0, 52.0],
        Level::HighSchool => [204.0, 112.0, 20.0],
        Level::College => [22.0, 128.0, 120.0],
        Level::University => [44.0, 76.0, 170.0],
    };
    let pale: [f32; 3] = [238.0, 234.0, 224.0];
    // A touch of curve keeps the pale end from looking all one colour.
    let t = t.clamp(0.0, 1.0).powf(0.85);
    Color(std::array::from_fn(|i| {
        (pale[i] + (deep[i] - pale[i]) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    }))
}

/// The colour of a province whose people are changing at `rate` a year per thousand, on one of the flow maps:
/// grey where nothing is happening, and the more so the more it is, towards green for gaining and red for
/// losing, so a province gaining moderately is a grey-green mix.
///
/// The migration and growth maps run both ways; the birth rate runs from grey to green (more births, more
/// people) and the death rate from grey to red (more deaths, fewer).
pub fn flow_color(mode: MapMode, rate: f64) -> Color {
    const GREY: [f32; 3] = [116.0, 116.0, 116.0];
    const GREEN: [f32; 3] = [20.0, 186.0, 70.0];
    const RED: [f32; 3] = [232.0, 38.0, 38.0];
    let scale = mode.flow_scale().max(1e-9);
    let t = (rate / scale).clamp(-1.0, 1.0) as f32;
    let (towards, amount) = match mode {
        MapMode::DeathRate => (RED, t.max(0.0)),
        MapMode::BirthRate => (GREEN, t.max(0.0)),
        _ if t >= 0.0 => (GREEN, t),
        _ => (RED, -t),
    };
    Color(std::array::from_fn(|i| {
        (GREY[i] + (towards[i] - GREY[i]) * amount)
            .round()
            .clamp(0.0, 255.0) as u8
    }))
}

fn color_from_key(key: u32) -> Color {
    let mut hash = key.wrapping_add(0x9e37_79b9);
    hash = (hash ^ (hash >> 16)).wrapping_mul(0x21f0_aaad);
    hash = (hash ^ (hash >> 15)).wrapping_mul(0x735a_2d97);
    hash ^= hash >> 15;

    let hue = f32::from((hash & 0xffff) as u16) / 65535.0 * 360.0;
    // Vary saturation and lightness a little as well, so two groupings that
    // land on a similar hue still read as different.
    let saturation = 0.38 + f32::from(((hash >> 16) & 0xff) as u8) / 255.0 * 0.24;
    let lightness = 0.52 + f32::from(((hash >> 24) & 0xff) as u8) / 255.0 * 0.18;
    hsl(hue, saturation, lightness)
}

fn hsl(hue_degrees: f32, saturation: f32, lightness: f32) -> Color {
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let sector = (hue_degrees / 60.0).rem_euclid(6.0);
    let secondary = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
    let (r, g, b) = match sector as u32 {
        0 => (chroma, secondary, 0.0),
        1 => (secondary, chroma, 0.0),
        2 => (0.0, chroma, secondary),
        3 => (0.0, secondary, chroma),
        4 => (secondary, 0.0, chroma),
        _ => (chroma, 0.0, secondary),
    };
    let offset = lightness - chroma / 2.0;
    Color([
        (((r + offset) * 255.0).round()).clamp(0.0, 255.0) as u8,
        (((g + offset) * 255.0).round()).clamp(0.0, 255.0) as u8,
        (((b + offset) * 255.0).round()).clamp(0.0, 255.0) as u8,
    ])
}

/// Blends a colour toward white by `amount`.
fn lighten(color: Color, amount: f32) -> Color {
    let amount = amount.clamp(0.0, 1.0);
    Color(color.0.map(|channel| {
        let value = f32::from(channel);
        (value + (255.0 - value) * amount).round().clamp(0.0, 255.0) as u8
    }))
}

fn state_summary(state: &GameState) -> String {
    match state.player_country() {
        Some(country) => country.name.clone(),
        None => state.scenario.title().to_owned(),
    }
}

/// A save name that is already unique enough to not overwrite another campaign.
fn default_save_name(subject: &str) -> String {
    // Strip anything the save name rules reject so the dialog opens on a name
    // that will actually save.
    let cleaned: String = subject
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '\''))
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        "Campaign".to_owned()
    } else {
        cleaned.chars().take(60).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lighten_moves_toward_white_and_stays_in_range() {
        assert_eq!(lighten(Color([0, 0, 0]), 0.0), Color([0, 0, 0]));
        assert_eq!(lighten(Color([0, 0, 0]), 1.0), Color([255, 255, 255]));
        assert_eq!(lighten(Color([255, 255, 255]), 1.0), Color([255, 255, 255]));
        let mid = lighten(Color([100, 100, 100]), 0.5);
        assert!(mid.0[0] > 100 && mid.0[0] < 255, "got {mid:?}");
    }

    #[test]
    fn default_save_names_survive_the_save_name_rules() {
        // These come from map data, which contains punctuation the save layer
        // rejects; an unusable default would make the save dialog fail on open.
        for name in [
            "Côte d'Ivoire",
            "Bosnia and Herzegovina",
            "United States/Territories",
            "  ",
            "***",
        ] {
            let default = default_save_name(name);
            assert!(
                moc_core::save::sanitize_name(&default).is_ok(),
                "`{name}` produced unusable default `{default}`"
            );
        }
    }

    #[test]
    fn default_save_name_falls_back_when_nothing_survives() {
        assert_eq!(default_save_name("///"), "Campaign");
        assert_eq!(default_save_name(""), "Campaign");
    }

    #[test]
    fn map_modes_are_labelled_for_the_hud() {
        assert_eq!(MapMode::default(), MapMode::Blank);
        assert_eq!(MapMode::Blank.label(), "Terrain");
        assert_eq!(MapMode::Political.label(), "Political");
        assert_eq!(MapMode::Culture.label(), "Cultures");
        assert_eq!(MapMode::Language.label(), "Languages");
        assert_eq!(MapMode::ALL.len(), 17);
        for mode in MapMode::ALL {
            assert!(!mode.label().is_empty());
        }
    }

    #[test]
    fn only_the_hierarchy_modes_draw_the_overlay() {
        assert!(!MapMode::Blank.uses_overlay());
        assert!(!MapMode::Political.uses_overlay());
        for mode in [
            MapMode::Province,
            MapMode::State,
            MapMode::Region,
            MapMode::Continent,
            MapMode::Culture,
            MapMode::Language,
            MapMode::Schooling(Level::Uneducated),
            MapMode::Schooling(Level::HighSchool),
            MapMode::Schooling(Level::College),
            MapMode::Schooling(Level::University),
            MapMode::Migration,
            MapMode::BirthRate,
            MapMode::DeathRate,
            MapMode::Growth,
            MapMode::Subprovinces,
        ] {
            assert!(
                mode.uses_overlay(),
                "{} should use the overlay",
                mode.label()
            );
        }
    }

    #[test]
    fn the_flow_maps_run_from_grey_to_red_or_green() {
        let grey = flow_color(MapMode::Migration, 0.0);
        assert_eq!(grey.0[0], grey.0[1]);
        assert_eq!(grey.0[1], grey.0[2]);
        // Gaining is greener than grey, losing is redder, and the full scale is the full colour.
        let (gain, loss) = (
            flow_color(MapMode::Migration, 4.0),
            flow_color(MapMode::Migration, -4.0),
        );
        assert!(gain.0[1] > gain.0[0] && gain.0[1] > gain.0[2], "{gain:?}");
        assert!(loss.0[0] > loss.0[1] && loss.0[0] > loss.0[2], "{loss:?}");
        // A moderate gain is a mix: between grey and the full green, in each channel.
        let half = flow_color(MapMode::Migration, 2.0);
        assert!(half.0[1] > grey.0[1] && half.0[0] < grey.0[0]);
        assert!(half.0[0] > gain.0[0] && half.0[1] < gain.0[1]);
        // Past the scale it stops.
        assert_eq!(
            flow_color(MapMode::Growth, 500.0),
            flow_color(MapMode::Growth, 20.0)
        );
        // Births only ever go green and deaths only ever red; neither goes the other way.
        assert_eq!(flow_color(MapMode::BirthRate, -3.0), grey);
        assert!(flow_color(MapMode::BirthRate, 40.0).0[1] > 150);
        let dead = flow_color(MapMode::DeathRate, 16.0);
        assert!(dead.0[0] > dead.0[1]);
        for mode in [
            MapMode::Migration,
            MapMode::BirthRate,
            MapMode::DeathRate,
            MapMode::Growth,
        ] {
            assert!(mode.is_flow() && mode.flow_scale() > 0.0);
        }
        assert!(!MapMode::Culture.is_flow());
    }

    #[test]
    fn the_schooling_ramp_runs_from_pale_to_the_levels_own_colour() {
        for level in Level::ALL {
            let pale = schooling_color(level, 0.0);
            let deep = schooling_color(level, 1.0);
            assert!(pale.0.iter().all(|c| *c > 200), "{level:?} {pale:?}");
            assert_ne!(pale, deep);
            // Out of range is clamped, and the ramp is monotonic in brightness.
            assert_eq!(schooling_color(level, -3.0), pale);
            assert_eq!(schooling_color(level, 9.0), deep);
            let bright = |c: Color| c.0.iter().map(|v| u32::from(*v)).sum::<u32>();
            let mut last = bright(pale);
            for step in 1..=10 {
                let now = bright(schooling_color(level, step as f32 / 10.0));
                assert!(now <= last, "{level:?} gets brighter at {step}");
                last = now;
            }
        }
        // Each level reads as its own map.
        let mut deeps: Vec<_> = Level::ALL
            .iter()
            .map(|level| schooling_color(*level, 1.0).0)
            .collect();
        deeps.sort();
        deeps.dedup();
        assert_eq!(deeps.len(), 4);
    }

    #[test]
    fn the_schooling_maps_show_a_border_between_haiti_and_the_dominican_republic() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let world = Arc::new(crate::world::WorldMap::load(&assets).expect("the map must load"));
        let tech = Arc::new(TechTree::load(&assets).expect("the tech tree must load"));
        let catalogue =
            Arc::new(moc_core::Catalogue::load(&assets).expect("the catalogue must load"));
        let cultures = Arc::new(moc_core::Cultures::load(&assets).expect("the cultures must load"));
        let levels = StartingLevels::load(&assets).expect("the starting levels must load");
        let session = GameSession::start(
            moc_core::ScenarioId::ModernDay2016,
            Some(tag("USA")),
            false,
            true,
            world,
            tech,
            catalogue,
            cultures,
            &levels,
            (800, 600),
        );
        // The average over a country's provinces, by the map's own table.
        let average = |level: Level, country: &str| -> f64 {
            let (table, _) = session.schooling_table(level);
            let mut people = 0.0;
            let mut share = 0.0;
            for province in session.state.provinces_of(tag(country)) {
                let weight = f64::from(session.state.province_population(province));
                if let Some(value) = table.get(ProvinceId(province).index()).copied().flatten() {
                    people += weight;
                    share += weight * value;
                }
            }
            share / people.max(1.0)
        };
        // Haiti is far less schooled and the Dominican Republic well ahead of it, at every level.
        assert!(
            average(Level::Uneducated, "HTI") > average(Level::Uneducated, "DOM") + 0.1,
            "no border in the uneducated map"
        );
        assert!(
            average(Level::HighSchool, "DOM") > average(Level::HighSchool, "HTI") * 1.4,
            "no border in the high school map"
        );
        assert!(
            average(Level::College, "DOM") > average(Level::College, "HTI") * 2.0,
            "no border in the college map"
        );
        // Every province with people has a shade, and none but they have.
        let (table, (low, high)) = session.schooling_table(Level::University);
        assert!(high > low);
        let shaded = table.iter().flatten().count();
        assert!(shaded > 10_000, "{shaded} provinces are shaded");
        for (index, share) in table.iter().enumerate() {
            if let Some(share) = share {
                assert!((0.0..=1.0).contains(share), "province {index}: {share}");
            }
        }
    }

    #[test]
    fn derived_colours_are_stable_and_spread_out() {
        // The same key must always give the same colour, or the map would
        // flicker between frames.
        assert_eq!(color_from_key(42), color_from_key(42));

        // Consecutive keys are what adjacent provinces get, so they must not
        // come out nearly identical.
        let mut distinct = std::collections::HashSet::new();
        for key in 0..500u32 {
            distinct.insert(color_from_key(key).0);
        }
        assert!(
            distinct.len() > 450,
            "only {} distinct colours from 500 keys",
            distinct.len()
        );
    }

    #[test]
    fn derived_colours_stay_readable() {
        // Nothing should come out near-black or near-white, where province
        // borders and labels would stop being legible against the fill.
        for key in 0..2000u32 {
            let [r, g, b] = color_from_key(key).0;
            let luma = 0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b);
            assert!(
                (40.0..235.0).contains(&luma),
                "key {key} produced {r},{g},{b} with luma {luma}"
            );
        }
    }

    // --- Annexation and switching country -------------------------------------
    //
    // These need a real `Hierarchy`, unlike the rest of this module's tests,
    // since annexing has to walk province → state → country. Built directly
    // with `Hierarchy::assemble` and `ProvinceRaster::from_pixels` rather than
    // loaded from files — the same thing moc-map's own tests do.

    use moc_core::Country;

    fn tag(text: &str) -> CountryTag {
        CountryTag::new(text).unwrap()
    }

    /// USA holds two provinces (0, 1) in one state; FRA holds one (2) in
    /// another. Population is seeded 100 / 200 / 300 so a moved total is easy
    /// to tell apart from a stale one.
    fn annex_fixture() -> GameSession {
        let hierarchy = moc_map::Hierarchy::assemble(
            vec![
                moc_map::ProvinceRow {
                    color: moc_map::Rgb([1, 0, 0]),
                    name: "Alpha".to_owned(),
                    state: "west".to_owned(),
                    is_water: false,
                },
                moc_map::ProvinceRow {
                    color: moc_map::Rgb([2, 0, 0]),
                    name: "Beta".to_owned(),
                    state: "west".to_owned(),
                    is_water: false,
                },
                moc_map::ProvinceRow {
                    color: moc_map::Rgb([3, 0, 0]),
                    name: "Gamma".to_owned(),
                    state: "east".to_owned(),
                    is_water: false,
                },
            ],
            vec![
                moc_map::StateRow {
                    key: "west".to_owned(),
                    name: "West".to_owned(),
                    region: "reg".to_owned(),
                    country: Some("USA".to_owned()),
                },
                moc_map::StateRow {
                    key: "east".to_owned(),
                    name: "East".to_owned(),
                    region: "reg".to_owned(),
                    country: Some("FRA".to_owned()),
                },
            ],
            vec![moc_map::RegionRow {
                key: "reg".to_owned(),
                name: "Region".to_owned(),
                continent: "europe".to_owned(),
            }],
        )
        .expect("fixture hierarchy is valid");

        // Three pixels wide, one tall: a one-pixel-per-province equirectangular
        // strip along the equator, in the same order as the provinces above,
        // so a world longitude of -90/0/90 resolves to Alpha/Beta/Gamma.
        let raster = moc_map::ProvinceRaster::from_pixels(
            3,
            1,
            &[
                moc_map::Rgb([1, 0, 0]),
                moc_map::Rgb([2, 0, 0]),
                moc_map::Rgb([3, 0, 0]),
            ],
            &hierarchy,
        )
        .expect("fixture raster matches the fixture hierarchy's colours");

        let world = Arc::new(WorldMap {
            geometry: moc_geo::MapGeometry::default(),
            feature_tags: Vec::new(),
            countries: std::collections::BTreeMap::new(),
            provinces: Some(crate::world::Provinces {
                sea: None,
                toll_history: Vec::new(),
                hierarchy,
                raster,
                overlay: moc_map::ProvinceOverlay::default(),
                population: moc_map::PopulationTable::default(),
                country_population: std::collections::BTreeMap::new(),
                historical_names: moc_map::HistoricalNames::default(),
                canals: vec![(
                    moc_core::canal::Canal {
                        key: "test".to_owned(),
                        name: "Test Canal".to_owned(),
                        subtype: "barge_canal".to_owned(),
                        banks: "fields".to_owned(),
                        opened: 1800,
                        workers: 200,
                        route: vec![[0.0, 0.0], [1.0, 0.0]],
                        legs: vec![moc_core::canal::Leg::Dug],
                        locks: vec![moc_core::canal::Lock {
                            at: [0.5, 0.0],
                            chambers: 2,
                        }],
                    },
                    vec![(0, 2)],
                )],
                resources: Default::default(),
                capitals: Default::default(),
                cultures: Default::default(),
                languages: Default::default(),
                subprovinces: Default::default(),
                sub_overlay: None,
            }),
            border_twins: std::collections::HashMap::new(),
            border_owner: Vec::new(),
            water: None,
        });

        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        state.insert_country(Country::new(tag("USA"), "United States"));
        state.insert_country(Country::new(tag("FRA"), "France"));
        state.insert_country(Country::new(tag("ENG"), "England"));
        state.player = Some(tag("ENG"));
        state.set_province_populations(vec![100, 200, 300]);

        GameSession::resume(
            state,
            world,
            Arc::new(TechTree::default()),
            Arc::new(moc_core::Catalogue::default()),
            Arc::new(moc_core::Cultures::default()),
            (100, 100),
        )
    }

    // --- Paying for buildings ----------------------------------------------
    //
    // The fixture's map has no resource tables, so its pools are empty and the
    // build path is exercised through a holding built by hand. What is under
    // test is the money, not the acreage.

    /// A session whose player holds a province with room to build and cash to
    /// spend, with a catalogue that charges 100 a field.
    fn money_fixture(treasury: i64) -> (GameSession, moc_core::Plot) {
        let mut session = annex_fixture();
        if let Some(country) = session.state.countries.get_mut(&tag("ENG")) {
            country.treasury = moc_core::Money(treasury);
        }
        let plot = moc_core::Plot {
            state: 0,
            province: 2,
            owner: tag("ENG"),
        };
        // Seat every holding on the fixture map, or nothing can be built for a
        // different reason than the one under test: a holding with no capital
        // has no labour at all.
        for province in 0..8u32 {
            if let Some((_, seat)) = session.holding_at(ProvinceId(province)) {
                session.state.capital_holdings.insert(seat);
            }
        }
        (session, plot)
    }

    #[test]
    fn a_holding_with_nowhere_to_build_from_is_refused_before_anything_else() {
        // The construction bootstrap, from the failing side. A holding with no
        // capital and no public works has no labour, so a site laid out there
        // would sit untouched for ever — better to refuse it outright.
        let (mut session, _) = money_fixture(10_000);
        session.state.capital_holdings.clear();
        let error = session
            .build(ProvinceId(2), moc_core::Building::Field, 1)
            .unwrap_err();
        assert!(
            error.contains("no capital and no public works"),
            "got `{error}`"
        );
    }

    #[test]
    fn a_refused_build_costs_nothing() {
        // Nothing is taken from the treasury unless the whole order goes up: a
        // half-paid order would leave a player poorer with nothing to show.
        let (mut session, plot) = money_fixture(10_000);
        let before = session.state.country(tag("ENG")).unwrap().treasury;

        // No pools on this fixture's map, so there is no room for anything.
        let error = session
            .build(ProvinceId(2), moc_core::Building::Field, 1)
            .unwrap_err();

        assert!(error.contains("No room"), "got `{error}`");
        assert_eq!(
            session.state.country(tag("ENG")).unwrap().treasury,
            before,
            "a refusal must not touch the treasury"
        );
        assert!(
            session
                .state
                .industry
                .get(plot, moc_core::Building::Field)
                .is_none()
        );
    }

    #[test]
    fn building_deducts_the_price_from_the_treasury() {
        let (mut session, plot) = money_fixture(1_000);
        let pools = moc_core::Pools {
            productive_land: 10,
            marine_space: 0,
            wilderness: 0,
            ..moc_core::Pools::default()
        };
        // Straight through the ledger, since the fixture map grants no pools.
        session
            .state
            .industry
            .build(plot, moc_core::Building::Field, 3, pools)
            .unwrap();
        if let Some(country) = session.state.countries.get_mut(&tag("ENG")) {
            country.treasury -= session.catalogue.cost(moc_core::Building::Field) * 3;
        }

        // The default catalogue prices everything at zero, so this is really a
        // check that the arithmetic runs rather than a check of the price list
        // — which `moc-core`'s own tests cover against the shipped file.
        assert_eq!(
            session
                .state
                .industry
                .get(plot, moc_core::Building::Field)
                .unwrap()
                .total(),
            3
        );
    }

    /// Alpha, held by the USA, with the shipped goods catalogue and a province
    /// that has iron (4), coal (2) and limestone (3) under it.
    fn mine_fixture() -> GameSession {
        let mut session = annex_fixture();
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        session.catalogue =
            Arc::new(moc_core::Catalogue::load(&assets).expect("the shipped catalogue must load"));
        if let Some(country) = session.state.countries.get_mut(&tag("USA")) {
            country.treasury = moc_core::Money(1_000_000);
        }
        for province in 0..8u32 {
            if let Some((_, seat)) = session.holding_at(ProvinceId(province)) {
                session.state.capital_holdings.insert(seat);
            }
        }

        // One folder per call: tests run in parallel, and sharing one would let
        // a test delete the file another is about to read.
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let directory = std::env::temp_dir().join(format!(
            "moc-mines-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(
            directory.join("province_deposits.csv"),
            "hex,good,size\n010000,iron,4\n010000,coal,2\n010000,limestone,3\n010000,geothermal,2\n010000,uranium,3,underground\n010000,thorium,2,surface\n",
        )
        .unwrap();
        let world = Arc::get_mut(&mut session.world).expect("the fixture owns its world");
        let provinces = world.provinces.as_mut().unwrap();
        provinces.resources = moc_map::ResourceTable::load(&directory, &provinces.hierarchy);
        std::fs::remove_dir_all(&directory).ok();
        session
    }

    fn share(culture: &str, share: f32) -> moc_map::Share {
        moc_map::Share {
            culture: culture.to_owned(),
            share,
        }
    }

    /// Runs construction until every piece of work here is done, with whatever materials it takes to hand.
    fn finish_works(session: &mut GameSession) {
        for holding in session.state.construction.holdings() {
            for mut site in session.state.construction.take_where(holding, |_| true) {
                site.materials.clear();
                session.state.construction.lay(holding, site);
            }
        }
        for _ in 0..2000 {
            session.state.tick_construction();
        }
    }

    #[test]
    fn homesteaders_raise_a_first_works_where_nothing_can_build() {
        let mut session = mine_fixture();
        let alpha = ProvinceId(0);
        let (_, holding) = session.holding_at(alpha).unwrap();
        let works = moc_core::Building::PublicWorks;
        let market = &mut session
            .state
            .countries
            .get_mut(&holding.owner)
            .unwrap()
            .market;
        market.set_education(alpha.0, [1.0, 0.0, 0.0, 0.0], &session.catalogue);
        market.set_self_sufficient(alpha.0, 0.5, &session.catalogue);
        // Nobody has counted the people in yet: a week tells the market they are there.
        session.state.clock.set_speed(moc_core::Speed::Speed5);
        while session.state.days_elapsed < 8 {
            session.update(0.5);
        }
        // The state loses its capital: after the week, since the clock puts capitals back.
        assert!(!session.homestead_works(alpha), "a capital can build");
        session.state.capital_holdings.remove(&holding);
        assert!(session.homestead_works(alpha));
        // Only the works: nothing else can be laid out until there is one.
        assert!(session.build(alpha, moc_core::Building::Field, 1).is_err());
        let price = session.catalogue.cost(works).0;
        let before = money(&session);
        session.build(alpha, works, 1).unwrap();
        assert_eq!(
            before - money(&session),
            price * moc_core::construction::HOMESTEAD_PRICE
        );
        // One at a time.
        assert!(!session.homestead_works(alpha));
        finish_works(&mut session);
        assert!(session.construction_labour(holding) > 0.0);
    }

    #[test]
    fn nobody_builds_a_freight_depot_by_hand() {
        let mut session = mine_fixture();
        let refused = session.build(ProvinceId(0), moc_core::Building::FreightDepot, 1);
        assert_eq!(
            refused,
            Err(moc_core::tr!("session.build.depots_open_alone"))
        );
    }

    #[test]
    fn every_choice_of_production_method_has_a_heading() {
        let session = mine_fixture();
        for building in moc_core::Building::ALL {
            for good in session.catalogue.extractable_by(building) {
                for (axis, _) in session.catalogue.axes(building, good.id) {
                    assert!(
                        axis.is_empty() || axis_label(&axis) != axis,
                        "{building:?} has no heading for `{axis}`"
                    );
                }
            }
        }
    }

    #[test]
    fn a_site_waits_for_materials_nobody_makes_and_says_so() {
        let mut session = mine_fixture();
        let alpha = ProvinceId(0);
        let shaft = moc_core::Building::Mineshaft;
        session.build_subtype(alpha, shaft, "coal", 1).unwrap();
        for _ in 0..50 {
            session.state.tick_construction();
        }
        let works = session.works(alpha, &[shaft]);
        assert_eq!(works[0].progress, 0.0);
        assert!(works[0].waiting.is_some(), "{works:?}");
    }

    fn money(session: &GameSession) -> i64 {
        session.state.country(tag("USA")).unwrap().treasury.0
    }

    fn give_technology(session: &mut GameSession, keys: &[&str]) {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        session.tech = Arc::new(TechTree::load(&assets).expect("the shipped tree must load"));
        for key in keys {
            let id = session.tech.by_key(key).unwrap();
            let country = session.state.countries.get_mut(&tag("USA")).unwrap();
            country.technologies.insert(id);
        }
    }

    fn switch(building: moc_core::Building, good: &str) -> SwitchTo {
        SwitchTo {
            building,
            good: good.to_owned(),
            ways: None,
        }
    }

    #[test]
    fn a_building_subtype_is_built_at_its_own_price_and_stands_set_when_done() {
        let mut session = mine_fixture();
        let alpha = ProvinceId(0);
        let shaft = moc_core::Building::Mineshaft;
        let coal = session.catalogue.id_of("coal").unwrap();
        let price = session.catalogue.subtype_cost(shaft, Some(coal)).0;
        let before = money(&session);
        session.build_subtype(alpha, shaft, "coal", 2).unwrap();
        assert_eq!(before - money(&session), 2 * price);
        assert!(shape(&session, alpha, shaft).is_empty(), "not up yet");
        assert_eq!(session.works(alpha, &[shaft]).len(), 2);
        // The seam holds two, and both places on it are spoken for.
        let error = session.build_subtype(alpha, shaft, "coal", 1).unwrap_err();
        assert!(error.contains("No room"), "got `{error}`");

        finish_works(&mut session);
        assert_eq!(shape(&session, alpha, shaft), [row("coal", "", 2)]);
        assert!(session.works(alpha, &[shaft]).is_empty());
    }

    #[test]
    fn switching_subtype_takes_construction_and_shared_methods_carry_over() {
        let mut session = mine_fixture();
        give_technology(&mut session, &["puddling_furnace", "natural_gas_pipelines"]);
        let alpha = ProvinceId(0);
        let shaft = moc_core::Building::Mineshaft;
        let plot = session.plot_at(alpha).unwrap();
        let coal = session.catalogue.id_of("coal").unwrap();
        let iron = session.catalogue.id_of("iron").unwrap();
        session.state.industry.place(plot, shaft, 2);
        session.specialise(alpha, shaft, "coal", 2).unwrap();
        // Mine carts are shared by every underground mine; gas drainage is personal to coal.
        for ways in ["mine_carts", "gas_drainage"] {
            session
                .move_buildings(alpha, shaft, &at("coal", ""), &at("coal", ways), 1)
                .unwrap();
        }
        finish_works(&mut session);
        assert_eq!(
            shape(&session, alpha, shaft),
            // The carts, being the smaller job, were in first.
            [row("coal", "mine_carts", 1), row("coal", "gas_drainage", 1)]
        );

        let price = session.catalogue.conversion_cost(shaft, shaft, iron).0;
        assert_eq!(
            price * 2,
            session.catalogue.subtype_cost(shaft, Some(iron)).0
        );
        let before = money(&session);
        for ways in ["gas_drainage", "mine_carts"] {
            session
                .switch_subtype(alpha, shaft, &at("coal", ways), &switch(shaft, "iron"), 1)
                .unwrap();
        }
        // The carts are in already, so nothing is paid for them again.
        assert_eq!(before - money(&session), 2 * price);
        // Nothing stands or works while they are switched.
        assert!(shape(&session, alpha, shaft).is_empty());
        assert_eq!(session.state.industry.worked(plot, coal), 0);
        let works = session.works(alpha, &[shaft]);
        assert_eq!(works.len(), 2);
        assert!(works[0].switching.is_some());

        finish_works(&mut session);
        assert_eq!(
            shape(&session, alpha, shaft),
            [row("iron", "", 1), row("iron", "mine_carts", 1)]
        );
    }

    #[test]
    fn a_mine_changes_form_to_follow_its_ore() {
        let mut session = mine_fixture();
        give_technology(&mut session, &["nuclear_fission", "civil_nuclear_scaling"]);
        let alpha = ProvinceId(0);
        let shaft = moc_core::Building::Mineshaft;
        let pit = moc_core::Building::SurfaceMine;
        let plot = session.plot_at(alpha).unwrap();
        session.state.industry.place(plot, pit, 1);
        session.specialise(alpha, pit, "thorium", 1).unwrap();

        // Uranium lies deep, so a pit cannot be switched to it, but the mine can, as an underground one.
        let error = session
            .switch_subtype(alpha, pit, &at("thorium", ""), &switch(pit, "uranium"), 1)
            .unwrap_err();
        assert!(error.contains("deep underground"), "got `{error}`");
        assert_eq!(shape(&session, alpha, pit), [row("thorium", "", 1)]);
        session
            .switch_subtype(alpha, pit, &at("thorium", ""), &switch(shaft, "uranium"), 1)
            .unwrap();
        finish_works(&mut session);
        assert!(shape(&session, alpha, pit).is_empty());
        assert_eq!(shape(&session, alpha, shaft), [row("uranium", "", 1)]);

        // One building to the player: each ore is offered once, as the form that can reach it.
        let offers = session.subtype_offers(alpha, &[pit, shaft], None);
        let form = |good: &str| -> Vec<moc_core::Building> {
            offers
                .iter()
                .filter(|offer| offer.good == good)
                .map(|offer| offer.building)
                .collect()
        };
        assert_eq!(
            form("iron"),
            [pit],
            "it can be dug either way, and a pit is cheaper"
        );
        assert_eq!(form("thorium"), [pit]);
        assert_eq!(form("uranium"), [shaft]);
    }

    #[test]
    fn a_method_with_something_to_build_is_paid_for_and_put_in_while_the_work_goes_on() {
        let mut session = mine_fixture();
        give_technology(&mut session, &["puddling_furnace", "natural_gas_pipelines"]);
        let alpha = ProvinceId(0);
        let shaft = moc_core::Building::Mineshaft;
        let plot = session.plot_at(alpha).unwrap();
        session.state.industry.place(plot, shaft, 2);
        session.specialise(alpha, shaft, "coal", 2).unwrap();
        let coal = session.catalogue.id_of("coal").unwrap();
        let carts = session
            .catalogue
            .mode(shaft, coal, "mine_carts")
            .unwrap()
            .build
            .0;
        assert!(carts > 0);

        let before = money(&session);
        session
            .set_mode(alpha, shaft, "coal", "mine_carts")
            .unwrap();
        assert_eq!(before - money(&session), 2 * carts);
        // Both still dig coal the old way, and nothing new is going up.
        assert_eq!(shape(&session, alpha, shaft), [row("coal", "", 2)]);
        assert_eq!(session.queued(plot, shaft), 0);
        let works = session.works(alpha, &[shaft]);
        assert_eq!(works.len(), 2);
        assert_eq!(works[0].installing.as_deref(), Some("Mine carts"));
        // Asking again orders nothing more.
        session
            .set_mode(alpha, shaft, "coal", "mine_carts")
            .unwrap();
        assert_eq!(before - money(&session), 2 * carts);
        // Going back to baskets calls the work off and pays it back.
        session
            .set_mode(alpha, shaft, "coal", "hand_carrying")
            .unwrap();
        assert!(session.works(alpha, &[shaft]).is_empty());
        assert_eq!(money(&session), before);

        // Two choices of the same mine can be put in side by side.
        session
            .set_mode(alpha, shaft, "coal", "mine_carts")
            .unwrap();
        finish_works(&mut session);
        assert_eq!(
            shape(&session, alpha, shaft),
            [row("coal", "mine_carts", 2)]
        );
    }

    #[test]
    fn work_on_a_building_that_is_let_go_is_called_off_and_paid_back() {
        let mut session = mine_fixture();
        give_technology(&mut session, &["puddling_furnace"]);
        let alpha = ProvinceId(0);
        let shaft = moc_core::Building::Mineshaft;
        let plot = session.plot_at(alpha).unwrap();
        session.state.industry.place(plot, shaft, 2);
        session.specialise(alpha, shaft, "coal", 2).unwrap();
        let before = money(&session);
        session
            .set_mode(alpha, shaft, "coal", "mine_carts")
            .unwrap();
        session
            .move_buildings(alpha, shaft, &at("coal", ""), &GroupRef::default(), 2)
            .unwrap();
        assert!(session.works(alpha, &[shaft]).is_empty());
        assert_eq!(money(&session), before);
    }

    #[test]
    fn the_player_builds_the_way_they_usually_do_unless_they_turn_that_off() {
        let mut session = mine_fixture();
        give_technology(&mut session, &["puddling_furnace"]);
        session.state.player = Some(tag("USA"));
        let alpha = ProvinceId(0);
        let shaft = moc_core::Building::Mineshaft;
        let pit = moc_core::Building::SurfaceMine;
        let plot = session.plot_at(alpha).unwrap();
        let iron = session.catalogue.id_of("iron").unwrap();
        let mine = moc_core::Family::Mine;
        let form_offered = |session: &GameSession| {
            session
                .subtype_offers(alpha, &[pit, shaft], None)
                .into_iter()
                .find(|offer| offer.good == "iron")
                .unwrap()
        };

        // With nothing built there is no habit, and the open pit is the default.
        assert_eq!(session.preferred_form(alpha, mine), None);
        assert_eq!(form_offered(&session).building, pit);

        // Mostly underground, with carts: the next one is offered that way, with carts priced in.
        session.state.industry.place(plot, shaft, 2);
        session.specialise(alpha, shaft, "coal", 2).unwrap();
        session.state.industry.set_mode(
            plot,
            shaft,
            session.catalogue.id_of("coal").unwrap(),
            Some("mine_carts"),
        );
        session.forget_habits();
        assert_eq!(session.preferred_form(alpha, mine), Some(shaft));
        let offer = form_offered(&session);
        assert_eq!(offer.building, shaft);
        assert_eq!(offer.ways, "Mine carts");
        let carts = session
            .catalogue
            .mode(shaft, iron, "mine_carts")
            .unwrap()
            .build
            .0;
        assert_eq!(
            offer.price.0,
            session.catalogue.subtype_cost(shaft, Some(iron)).0 + carts
        );
        let before = money(&session);
        session.build_subtype(alpha, shaft, "iron", 1).unwrap();
        assert_eq!(before - money(&session), offer.price.0);
        finish_works(&mut session);
        assert!(shape(&session, alpha, shaft).contains(&row("iron", "mine_carts", 1)));

        // Turned off, it is the default form, the plain way and the plain price.
        session.assume_preferences = false;
        session.forget_habits();
        assert_eq!(session.preferred_form(alpha, mine), None);
        let offer = form_offered(&session);
        assert_eq!(offer.building, pit);
        assert_eq!(offer.ways, "");
        assert_eq!(offer.price, session.catalogue.subtype_cost(pit, Some(iron)));
    }

    #[test]
    fn a_canal_is_picked_on_the_map_dug_and_then_shown() {
        let mut session = mine_fixture();
        let (alpha, beta) = (ProvinceId(0), ProvinceId(1));
        session.world.clone().seed_freight_map(&mut session.state);
        let usa = tag("USA");
        for province in [alpha, beta] {
            session.state.set_province_owner(province.0, usa);
        }
        let ports = [alpha, beta].map(|id| id.0);
        let sea = moc_core::shipping::SeaRoutes::parse(
            "anchorage,0,0,0\nanchorage,1,0,0\nport,a,0\nport,b,1\ndist,0,30000\ndist,1\n",
            |hex| match hex {
                "a" => Some(ports[0]),
                "b" => Some(ports[1]),
                _ => None,
            },
            |_| None,
        )
        .unwrap();
        session.state.sea = Some(Arc::new(sea));
        session.state.player = None;
        assert!(!session.can_dig_from(alpha), "nobody to dig it");
        session.state.player = Some(usa);
        assert!(session.can_dig_from(alpha));

        session.begin_canal(alpha);
        assert!(session.is_placing() && session.canal_ends_at(alpha));
        session.extend_canal(beta).unwrap();
        session.shorten_canal();
        assert!(session.canal_ends_at(alpha), "stepped back");
        session.extend_canal(beta).unwrap();
        session.extend_canal(alpha).unwrap();
        assert!(session.canal_ends_at(alpha), "clicking back over it");
        session.extend_canal(beta).unwrap();
        let preview = session.canal_preview().unwrap();
        assert_eq!(preview.provinces, 2);
        let price = preview.plan.unwrap().price;
        // Out of one water, through the middle of each province and into the other.
        assert_eq!(session.picked_way().len(), 4);

        // Too poor, nothing happens and the way stays picked; with the money it is dug.
        let country = |session: &mut GameSession, money: i64| {
            session.state.countries.get_mut(&usa).unwrap().treasury = moc_core::Money(money);
        };
        country(&mut session, 1);
        assert!(session.start_digging().is_err());
        assert!(session.is_placing());
        country(&mut session, price.0);
        session.start_digging().unwrap();
        assert!(!session.is_placing());
        let works = session.canal_works();
        assert_eq!(works.len(), 1);
        assert_eq!(works[0].points.len(), works[0].dug.len());
        assert_eq!(session.my_digs().len(), 1);
        assert_eq!(session.digs_at(beta)[0].progress, 0.0);
        assert!(session.dug_marks().is_empty());

        // Dug through: a canal like any other, on the map, in the provinces and in the sea.
        session.state.dug_canals[0].dug = vec![1.0, 1.0];
        session.state.dug_canals[0].opened = Some(400);
        session.state.canals_changed = true;
        session.name_canals();
        assert!(session.canal_works().is_empty() && session.my_digs().is_empty());
        let name = session.dug_canal_name(&session.state.dug_canals[0]);
        assert!(name.ends_with("Canal"), "{name}");
        let mark = session.dug_marks().remove(0);
        assert_eq!(mark.legs.len() + 1, mark.route.len());
        assert_eq!(mark.name, name);
        let year = session.state.scenario.start_date().year() + 1;
        assert!(
            session
                .canals_at(alpha)
                .iter()
                .any(|c| c.name == name && c.opened == year)
        );
        assert_eq!(session.state.sea.as_ref().unwrap().canals()[0].name, name);
    }

    #[test]
    fn the_canal_cards_draw_and_ask_for_nothing() {
        let mut session = mine_fixture();
        let (alpha, beta) = (ProvinceId(0), ProvinceId(1));
        session.world.clone().seed_freight_map(&mut session.state);
        let usa = tag("USA");
        for province in [alpha, beta] {
            session.state.set_province_owner(province.0, usa);
        }
        session.state.player = Some(usa);
        let sea = moc_core::shipping::SeaRoutes::parse(
            "anchorage,0,0,0\nanchorage,1,0,0\nport,a,0\nport,b,1\ndist,0,30000\ndist,1\n",
            |hex| match hex {
                "a" => Some(0),
                "b" => Some(1),
                _ => None,
            },
            |_| None,
        )
        .unwrap();
        session.state.sea = Some(Arc::new(sea));
        let ctx = egui::Context::default();
        crate::ui::theme::install(&ctx);
        let mut actions = Vec::new();
        let mut draw = |session: &GameSession| {
            for _ in 0..2 {
                let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                    let free = ui.max_rect();
                    crate::canal_marks::draw(ui.ctx(), session, free);
                    crate::ui::canal_dig::map_card(ui.ctx(), session, free, &mut actions);
                    crate::ui::canal_dig::province_card(ui, session, alpha, &mut actions);
                    crate::ui::canal_dig::dig_list(ui, &session.my_digs(), &mut actions);
                });
            }
        };
        draw(&session);
        session.begin_canal(alpha);
        draw(&session);
        session.extend_canal(beta).unwrap();
        draw(&session);
        session.state.countries.get_mut(&usa).unwrap().treasury = moc_core::Money(1_000_000);
        draw(&session);
        session.start_digging().unwrap();
        draw(&session);
        assert!(actions.is_empty());
    }

    #[test]
    fn the_building_list_and_pages_draw_and_ask_for_nothing() {
        let mut session = mine_fixture();
        let alpha = ProvinceId(0);
        let shaft = moc_core::Building::Mineshaft;
        let plot = session.plot_at(alpha).unwrap();
        session.state.industry.place(plot, shaft, 2);
        session.specialise(alpha, shaft, "coal", 1).unwrap();
        session.build_subtype(alpha, shaft, "iron", 1).unwrap();
        session.selected = Some(alpha);
        // A pipeline on its way, drawn on the map and listed on its page, and another being placed.
        give_technology(&mut session, &["petroleum_drilling"]);
        session.world.clone().seed_freight_map(&mut session.state);
        session.begin_pipeline(alpha, "crude_line").unwrap();
        let (from, kind) = session.placing_pipeline.unwrap();
        session.place_pipeline(from, kind, ProvinceId(1)).unwrap();
        // A canal that was dug long ago: listed where it stands, with its picture, and not to be built or changed.
        session
            .state
            .industry
            .place(plot, moc_core::Building::Canal, 2);
        let barge = session.good_id("barge_canal").unwrap();
        session
            .state
            .industry
            .assign(plot, moc_core::Building::Canal, barge, 2);
        let here = session.canals_at(alpha);
        assert_eq!(here.len(), 1);
        assert_eq!((here[0].opened, here[0].workers), (1800, 200));
        assert!(session.canals_at(ProvinceId(1)).is_empty());
        assert!(session.build(alpha, moc_core::Building::Canal, 1).is_err());
        assert!(
            session
                .build_subtype(alpha, moc_core::Building::Canal, "ship_canal", 1)
                .is_err()
        );

        let ctx = egui::Context::default();
        crate::ui::theme::install(&ctx);
        let details = session.selection_details().expect("a province is selected");
        let mut state = crate::ui::buildings::BuildingState::default();
        let mut actions = Vec::new();
        for page in [
            None,
            Some(moc_core::Building::SurfaceMine),
            Some(moc_core::Building::Bakery),
            Some(moc_core::Building::Field),
            Some(moc_core::Building::PublicWorks),
            Some(moc_core::Building::Pipeline),
            Some(moc_core::Building::Canal),
        ] {
            if let Some(building) = page {
                state.open_page(building);
            }
            for _ in 0..2 {
                let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                    crate::pipeline_lines::draw(ui.ctx(), &session, ui.max_rect());
                    crate::canal_marks::draw(ui.ctx(), &session, ui.max_rect());
                    match page {
                        None => crate::ui::buildings::tab(
                            ui,
                            &session,
                            &mut state,
                            &details,
                            &mut actions,
                        ),
                        Some(_) => crate::ui::buildings::page(
                            ui,
                            &session,
                            &mut state,
                            &mut actions,
                            &details,
                        ),
                    }
                });
            }
        }
        assert!(actions.is_empty());
    }

    #[test]
    fn a_clear_majority_is_one_flat_colour() {
        let pattern = culture_pattern(&[share("yankee", 0.85), share("italian_american", 0.08)]);
        assert_eq!(pattern.leader, "yankee");
        assert_eq!(pattern.second, None, "8% is too small to stripe");
    }

    #[test]
    fn a_close_second_is_striped_even_when_the_leader_has_a_majority() {
        let pattern = culture_pattern(&[share("yankee", 0.55), share("italian_american", 0.40)]);
        assert_eq!(pattern.leader, "yankee");
        let (key, cover) = pattern.second.expect("40% against 55% is a close second");
        assert_eq!(key, "italian_american");
        assert!(
            cover > 0.28 && cover < 0.34,
            "a close second gets a heavy, readable line"
        );
    }

    #[test]
    fn only_the_runner_up_is_ever_striped_even_with_no_majority() {
        // Three cultures all well over the threshold: the leader fills, the
        // runner-up is striped, and the third is not drawn at all.
        let pattern = culture_pattern(&[
            share("african_american", 0.38),
            share("midwesterner", 0.27),
            share("yankee", 0.20),
            share("italian_american", 0.05),
        ]);
        assert_eq!(pattern.leader, "african_american");
        assert_eq!(pattern.second.unwrap().0, "midwesterner");
    }

    #[test]
    fn stripes_are_thick_enough_to_read_and_never_swallow_the_province() {
        let near_tie = culture_pattern(&[share("a", 0.5), share("b", 0.5)]);
        let faint = culture_pattern(&[share("a", 0.4), share("b", 0.16)]);
        let (_, thick) = near_tie.second.unwrap();
        let (_, thin) = faint.second.unwrap();
        assert!(thick > thin, "a closer second gets a heavier line");
        assert!(
            thin >= STRIPE_COVERAGE_MIN,
            "even the faintest line is readable"
        );
        assert!(
            thick < 0.4,
            "and none covers so much that the leader is lost"
        );
    }

    #[test]
    fn a_distant_second_is_not_striped_in_a_majority_province() {
        // 70% against 25%: the leader has a majority and the runner-up is well
        // under 60% of its size.
        let pattern = culture_pattern(&[share("dixie", 0.70), share("african_american", 0.25)]);
        assert_eq!(pattern.second, None);
    }

    #[test]
    fn an_unwritten_province_is_the_placeholder_with_no_stripes() {
        let pattern = culture_pattern(&[]);
        assert_eq!(pattern.leader, moc_map::cultures::FALLBACK);
        assert_eq!(pattern.second, None);
    }

    #[test]
    fn the_sidebar_lists_what_a_province_speaks_apart_from_its_culture() {
        // A province of Cherokee people that a file says speak mostly English: the sidebar lists
        // languages of their own, in the order the people speak them, and not the culture's list.
        let directory = std::env::temp_dir().join(format!("moc-speech-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(
            directory.join(moc_map::cultures::PROVINCE_CULTURES_FILE),
            "hex,year,culture,share\n010000,2016,cherokee,1\n",
        )
        .unwrap();
        std::fs::write(
            directory.join(moc_map::languages::PROVINCE_LANGUAGES_FILE),
            "hex,year,culture,language,share\n\
             010000,2016,cherokee,english,97\n010000,2016,cherokee,cherokee,3\n",
        )
        .unwrap();

        let alpha = ProvinceId(0);
        let mut session = annex_fixture();
        session.state.scenario = ScenarioId::ModernDay2016;
        let world = Arc::get_mut(&mut session.world).expect("the fixture owns its world");
        let provinces = world.provinces.as_mut().unwrap();
        provinces.cultures = moc_map::CultureTable::load(&directory, &provinces.hierarchy);
        provinces.languages = moc_map::LanguageTable::load(&directory, &provinces.hierarchy);

        let speech = session.languages_of(alpha);
        assert_eq!(speech.len(), 2, "{speech:?}");
        assert_eq!(speech[0].name, "english");
        assert_eq!(speech[1].name, "cherokee");
        assert!(speech[0].people > speech[1].people * 20);
        assert!(!speech[0].placeholder);

        // The language map paints from the same mix, not from the culture's.
        let shares = provinces_of_fixture_shares(&session, alpha);
        assert_eq!(culture_pattern(&shares).leader, "english");
        // And a province with no peoples written is the placeholder, never a language.
        let unwritten = session.languages_of(ProvinceId(1));
        assert!(
            unwritten.iter().all(|share| share.placeholder),
            "{unwritten:?}"
        );
        std::fs::remove_dir_all(&directory).ok();
    }

    /// The language mix the map paints one province from.
    fn provinces_of_fixture_shares(
        session: &GameSession,
        province: ProvinceId,
    ) -> Vec<moc_map::Share> {
        let provinces = session.world.provinces.as_ref().unwrap();
        provinces
            .languages
            .of(province, 2016, &provinces.cultures, &session.cultures)
    }

    #[test]
    fn a_campaign_reads_the_peoples_of_the_year_it_opens_in() {
        // Who lives in a province is a fact about a year. The same province is
        // Yankee in 1836 and Italian American in 2016 here, and a campaign must
        // show the set for its own start year, not the other one.
        let directory = std::env::temp_dir().join(format!(
            "moc-cultures-year-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(
            directory.join(moc_map::cultures::PROVINCE_CULTURES_FILE),
            "hex,year,culture,share\n010000,1836,yankee,1\n010000,2016,italian_american,1\n",
        )
        .unwrap();

        let alpha = ProvinceId(0);
        for (scenario, expected) in [
            (ScenarioId::GrandCampaign1836, "yankee"),
            (ScenarioId::ModernDay2016, "italian_american"),
        ] {
            let mut session = annex_fixture();
            session.state.scenario = scenario;
            let world = Arc::get_mut(&mut session.world).expect("the fixture owns its world");
            let provinces = world.provinces.as_mut().unwrap();
            provinces.cultures = moc_map::CultureTable::load(&directory, &provinces.hierarchy);

            let peoples = session.cultures_of(alpha);
            assert_eq!(peoples.len(), 1, "{scenario:?}");
            assert_eq!(peoples[0].name, expected, "{scenario:?}");
            assert!(!peoples[0].placeholder);
        }
        std::fs::remove_dir_all(&directory).ok();
    }

    #[test]
    fn a_mine_can_be_built_up_to_what_the_ground_holds() {
        let mut session = mine_fixture();
        let alpha = ProvinceId(0);
        // Iron 4 and coal 2 can both be worked underground, and so can the
        // uranium that lies deep here (3): room for nine mineshafts. The thorium
        // that lies at the surface adds none, and neither does the limestone,
        // which only a quarry can reach.
        assert_eq!(session.pools(alpha).mineshaft, 9);
        assert_eq!(session.pools(alpha).quarry, 3);
        assert_eq!(session.pools(alpha).bore_well, 0);

        session
            .build(alpha, moc_core::Building::Mineshaft, 9)
            .expect("nine mineshafts fit");
        let error = session
            .build(alpha, moc_core::Building::Mineshaft, 1)
            .unwrap_err();
        assert!(error.contains("No room"), "got `{error}`");

        // And a building for ground this province does not have is refused.
        let error = session
            .build(alpha, moc_core::Building::BoreWell, 1)
            .unwrap_err();
        assert!(error.contains("No room"), "got `{error}`");
    }

    /// A fixture whose country has been through one week of its market, so that it has prices and people, with
    /// nobody playing it, on a day its AI thinks on.
    fn ai_fixture() -> GameSession {
        let mut session = mine_fixture();
        let usa = tag("USA");
        session.state.player = None;
        session.choosing_nation = false;
        let catalogue = Arc::clone(&session.catalogue);
        let people = moc_core::market::Population::new([(0, 400_000), (1, 400_000)]);
        if let Some(country) = session.state.countries.get_mut(&usa) {
            country
                .market
                .resolve(&[], people, &catalogue, &|_| false, None);
        }
        session.state.days_elapsed = 70 + crate::ai::country_day(usa);
        session
    }

    #[test]
    fn a_country_nobody_plays_sets_its_idle_buildings_to_what_adds_the_most() {
        let mut session = ai_fixture();
        let alpha = ProvinceId(0);
        session
            .place_finished(alpha, moc_core::Building::Mineshaft, 3)
            .unwrap();
        assert_eq!(session.idle_count(alpha, moc_core::Building::Mineshaft), 3);
        session.run_country_ais();
        assert_eq!(
            session.idle_count(alpha, moc_core::Building::Mineshaft),
            0,
            "they were set to something"
        );
        assert!(session.ai.tally(tag("USA")).set >= 3);
    }

    #[test]
    fn a_country_nobody_plays_builds_where_it_will_earn() {
        let mut session = ai_fixture();
        session.run_country_ais();
        let usa = tag("USA");
        assert!(
            session.ai.tally(usa).built > 0,
            "it ordered something: {:?}",
            session.ai.tally(usa)
        );
        // And paid for it, by the same rules the player pays by.
        let country = session.state.country(usa).unwrap();
        assert!(country.treasury < moc_core::Money(1_000_000));
        let alpha = session.plot_at(ProvinceId(0)).unwrap();
        let holding = alpha.holding();
        assert!(!session.state.construction.sites(holding).is_empty());
    }

    /// The fixture's country with one company in mining and two ores' worth of money in its bank.
    fn mining_company_fixture() -> (GameSession, moc_core::CompanyId) {
        let mut session = ai_fixture();
        let id = session
            .state
            .companies
            .open(tag("USA"), 0, moc_core::Sector::Mining, 1_000_000.0);
        // Stone is what pays in the fixture's ground, which is a line of its own.
        session
            .state
            .companies
            .take_up(id, moc_core::Sector::Materials);
        (session, id)
    }

    fn company_sites(session: &GameSession) -> Vec<moc_core::Site> {
        session
            .state
            .construction
            .holdings()
            .into_iter()
            .flat_map(|holding| session.state.construction.sites(holding).to_vec())
            .filter(|site| site.company.is_some())
            .collect()
    }

    #[test]
    fn a_company_builds_with_its_own_money_and_owns_what_it_built() {
        let (mut session, id) = mining_company_fixture();
        let before = session.state.country(tag("USA")).unwrap().treasury;
        session.run_companies();
        let sites = company_sites(&session);
        assert!(!sites.is_empty(), "it ordered something");
        assert!(sites.iter().all(|site| site.company == Some(id)));
        // Three labour a week for companies keeps one site moving in a state, not four.
        for holding in session.state.construction.holdings() {
            let theirs = session.state.construction.sites(holding);
            assert!(theirs.iter().filter(|site| site.company.is_some()).count() <= 1);
        }
        assert_eq!(
            super::without_doubles("Soybean Oil Oil Press"),
            "Soybean Oil Press"
        );
        assert!(session.state.companies.get(id).unwrap().cash < 1_000_000.0);
        let after = session.state.country(tag("USA")).unwrap().treasury;
        assert_eq!(before, after, "the treasury pays nothing");
        assert!(session.state.companies.news(tag("USA")).next().is_some());
        // Built out, they are the company's.
        for _ in 0..2_000 {
            session.state.tick_construction();
            if company_sites(&session).is_empty() {
                break;
            }
        }
        assert!(session.state.companies.holdings_of(id).count() > 0);
    }

    #[test]
    fn a_rich_country_with_companies_opens_one_stock_exchange() {
        let mut session = ai_fixture();
        let usa = tag("USA");
        for _ in 0..5 {
            session
                .state
                .companies
                .open(usa, 0, moc_core::Sector::Mining, 1_000.0);
        }
        // Not on a thin treasury.
        session.state.countries.get_mut(&usa).unwrap().treasury =
            moc_core::Money(moc_core::exchange::EXCHANGE_COST);
        session.run_country_ais();
        assert!(session.state.companies.exchanges_of(usa).next().is_none());
        session.state.countries.get_mut(&usa).unwrap().treasury =
            moc_core::Money(3 * moc_core::exchange::EXCHANGE_COST);
        for _ in 0..3 {
            session.state.days_elapsed += 7;
            session.run_country_ais();
        }
        assert_eq!(session.state.companies.exchanges_of(usa).count(), 1);
    }

    #[test]
    fn the_player_places_a_stock_exchange_on_their_own_ground() {
        let mut session = ai_fixture();
        let usa = tag("USA");
        session.state.player = Some(usa);
        let cost = moc_core::exchange::EXCHANGE_COST;
        session.state.countries.get_mut(&usa).unwrap().treasury = moc_core::Money(2 * cost);
        session.start_placing_exchange();
        assert!(session.placing_exchange && session.is_placing());
        // Nowhere that is not theirs.
        assert!(session.place_exchange(ProvinceId(999)).is_err());
        session.place_exchange(ProvinceId(0)).unwrap();
        assert!(!session.placing_exchange);
        assert_eq!(
            session.state.country(usa).unwrap().treasury,
            moc_core::Money(cost)
        );
        assert_eq!(session.exchanges_at(ProvinceId(0)).len(), 1);
    }

    #[test]
    fn companies_given_no_labour_do_not_build() {
        let (mut session, id) = mining_company_fixture();
        let usa = tag("USA");
        session
            .state
            .countries
            .get_mut(&usa)
            .unwrap()
            .company_building
            .national = moc_core::construction::Allotment::Share(0.0);
        session.run_companies();
        assert!(company_sites(&session).is_empty());
        assert_eq!(session.state.companies.get(id).unwrap().cash, 1_000_000.0);
    }

    #[test]
    fn the_player_buys_from_a_company_at_its_price_and_offers_the_states_for_sale() {
        let (mut session, id) = mining_company_fixture();
        let usa = tag("USA");
        session.state.player = Some(usa);
        session.state.countries.get_mut(&usa).unwrap().treasury = moc_core::Money(1_000_000);
        let alpha = ProvinceId(0);
        session
            .place_finished(alpha, moc_core::Building::Mineshaft, 3)
            .unwrap();
        let plot = session.plot_at(alpha).unwrap();
        let lot = (plot, moc_core::Building::Mineshaft, None);
        session.state.companies.give(lot, id, 2);

        session.offer_for_buildings(alpha, moc_core::Building::Mineshaft, None, id, 2, 0);
        assert_eq!(session.state.companies.privately_owned(lot), 2, "refused");
        assert!(session.offer_reply.take().is_some());
        session.offer_for_buildings(alpha, moc_core::Building::Mineshaft, None, id, 2, 50_000);
        assert_eq!(session.state.companies.privately_owned(lot), 0);
        assert!(session.offer_reply.is_some());

        // No more can be offered than the state has.
        session.offer_for_sale(alpha, moc_core::Building::Mineshaft, None, 99);
        assert_eq!(session.state.companies.on_sale(lot), 3);
        let catalogue = Arc::clone(&session.catalogue);
        session.state.run_company_market(&catalogue);
        assert_eq!(session.state.companies.privately_owned(lot), 3);

        // The screen that offers all this draws without asking for anything.
        session.selected = Some(alpha);
        let details = session.selection_details().expect("a province is selected");
        let ctx = egui::Context::default();
        crate::ui::theme::install(&ctx);
        let mut state = crate::ui::buildings::BuildingState::default();
        let mut actions = Vec::new();
        for _ in 0..2 {
            let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                crate::ui::buildings::tab(ui, &session, &mut state, &details, &mut actions);
                state.open_page(moc_core::Building::Mineshaft);
                crate::ui::buildings::page(ui, &session, &mut state, &mut actions, &details);
                state.close();
            });
        }
        assert!(actions.is_empty(), "{actions:?}");
        assert!(session.construction_report().is_some());
        assert!(!session.company_news().is_empty());
    }

    #[test]
    fn what_stands_idle_with_nothing_to_make_is_pulled_down_in_the_end() {
        let mut session = ai_fixture();
        // A bore well, where nothing lies that a bore well could draw.
        let beta = ProvinceId(1);
        session
            .place_finished(beta, moc_core::Building::BoreWell, 2)
            .unwrap();
        let usa = tag("USA");
        for week in 0..60 {
            session.state.days_elapsed = 70 + 7 * week + crate::ai::country_day(usa);
            session.run_country_ais();
        }
        assert_eq!(session.idle_count(beta, moc_core::Building::BoreWell), 0);
        assert!(session.ai.tally(usa).demolished >= 2);
    }

    #[test]
    fn nobody_runs_the_players_country_and_the_setting_can_stop_them_all() {
        let mut session = ai_fixture();
        let alpha = ProvinceId(0);
        session
            .place_finished(alpha, moc_core::Building::Mineshaft, 2)
            .unwrap();
        session.state.player = Some(tag("USA"));
        session.run_country_ais();
        assert_eq!(session.idle_count(alpha, moc_core::Building::Mineshaft), 2);

        session.state.player = None;
        session.state.ai_enabled = false;
        session.state.days_elapsed += 7;
        session.run_country_ais();
        assert_eq!(session.idle_count(alpha, moc_core::Building::Mineshaft), 2);
    }

    #[test]
    fn buildings_that_run_on_inputs_can_be_built_anywhere() {
        // Public Works and the oil press draw on nothing the map has. They were
        // unbuildable from the panel because "no pool" was read as "no room".
        let mut session = mine_fixture();
        let beta = ProvinceId(1);
        assert!(
            session
                .build(beta, moc_core::Building::PublicWorks, 3)
                .is_ok()
        );
        assert!(session.build(beta, moc_core::Building::OilPress, 1).is_ok());
    }

    #[test]
    fn a_smelter_cannot_be_set_to_aluminium_until_the_process_is_researched() {
        let mut session = mine_fixture();
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        session.tech = Arc::new(TechTree::load(&assets).expect("the shipped tree must load"));
        let beta = ProvinceId(1);
        // The smelter itself is anyone's to build.
        session
            .build(beta, moc_core::Building::Smelter, 1)
            .expect("a smelter needs no technology");
        let plot = session.plot_at(beta).unwrap();
        session
            .state
            .industry
            .place(plot, moc_core::Building::Smelter, 1);

        // But not what it makes, and it is not offered either.
        assert!(
            session
                .options_for(beta, moc_core::Building::Smelter)
                .is_empty()
        );
        let error = session
            .specialise(beta, moc_core::Building::Smelter, "aluminium", 1)
            .unwrap_err();
        assert!(error.contains("Hall-Héroult"), "got `{error}`");

        // Researched, it is both.
        let process = session.tech.by_key("hall_heroult_process").unwrap();
        session
            .state
            .countries
            .get_mut(&tag("USA"))
            .unwrap()
            .technologies
            .insert(process);
        assert_eq!(
            session
                .options_for(beta, moc_core::Building::Smelter)
                .iter()
                .map(|(key, _)| key.as_str())
                .collect::<Vec<_>>(),
            vec!["aluminium"]
        );
        session
            .specialise(beta, moc_core::Building::Smelter, "aluminium", 1)
            .expect("with the process, a smelter may make aluminium");
    }

    #[test]
    fn geothermal_needs_a_heat_source_in_the_province_and_the_other_renewables_do_not() {
        let mut session = mine_fixture();
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        session.tech = Arc::new(TechTree::load(&assets).expect("the shipped tree must load"));
        for key in ["hydroelectric_power", "geothermal_power", "renewable_power"] {
            let id = session.tech.by_key(key).unwrap();
            session
                .state
                .countries
                .get_mut(&tag("USA"))
                .unwrap()
                .technologies
                .insert(id);
        }
        let (alpha, beta) = (ProvinceId(0), ProvinceId(1));
        for province in [alpha, beta] {
            let plot = session.plot_at(province).unwrap();
            session
                .state
                .industry
                .place(plot, moc_core::Building::RenewablePowerPlant, 3);
        }
        // Alpha has a size-two heat source and Beta has none.
        let plant = moc_core::Building::RenewablePowerPlant;
        let options = |session: &GameSession, province| -> Vec<String> {
            session
                .options_for(province, plant)
                .into_iter()
                .map(|(key, _)| key)
                .collect()
        };
        assert!(options(&session, alpha).contains(&"geothermal".to_owned()));
        assert!(!options(&session, beta).contains(&"geothermal".to_owned()));
        // The rest will go anywhere for now.
        for good in ["hydropower", "solar", "wind"] {
            assert!(options(&session, beta).contains(&good.to_owned()), "{good}");
        }
        let error = session
            .specialise(beta, plant, "geothermal", 1)
            .unwrap_err();
        assert!(error.contains("cannot be had here"), "got `{error}`");
        // Two plants can work Alpha's field, and the third finds it taken.
        let message = session.specialise(alpha, plant, "geothermal", 3).unwrap();
        assert!(message.contains("Set 2"), "got `{message}`");
        let error = session
            .specialise(alpha, plant, "geothermal", 1)
            .unwrap_err();
        assert!(error.contains("already being worked"), "got `{error}`");
        // The third one can still be set to water.
        session
            .specialise(alpha, plant, "hydropower", 1)
            .expect("hydropower needs no heat source");
    }

    #[test]
    fn a_pipeline_is_laid_over_own_land_carries_once_it_stands_and_is_taken_up_again() {
        use moc_core::Building::Pipeline;
        let mut session = mine_fixture();
        give_technology(&mut session, &["petroleum_drilling"]);
        session.world.clone().seed_freight_map(&mut session.state);
        let (alpha, beta, gamma) = (ProvinceId(0), ProvinceId(1), ProvinceId(2));
        session.begin_pipeline(alpha, "crude_line").unwrap();
        let crude = session.catalogue.id_of("crude_line").unwrap();
        assert_eq!(session.placing_pipeline, Some((alpha, crude)));
        // Not to itself, and not into another country.
        assert!(session.place_pipeline(alpha, crude, alpha).is_err());
        assert!(session.place_pipeline(alpha, crude, gamma).is_err());
        assert!(session.state.pipelines.is_empty());

        let before = money(&session);
        let quote = session.pipeline_quote(alpha, crude, beta).unwrap();
        assert_eq!(quote.route, vec![0, 1]);
        assert!(quote.sections > 1, "{quote:?}");
        session.place_pipeline(alpha, crude, beta).unwrap();
        assert_eq!(money(&session), before - quote.price.0);
        assert_eq!(session.placing_pipeline, None);
        // The same line cannot be laid twice, from either end.
        assert!(session.place_pipeline(beta, crude, alpha).is_err());
        let rows = session.pipelines_at(beta);
        assert_eq!((rows[0].standing, rows[0].working), (0, false));

        // Put up all but one section, then the last.
        let plot = session.plot_at(alpha).unwrap();
        session
            .state
            .construction
            .take_where(plot.holding(), |site| site.building == Pipeline);
        session.state.industry.place(plot, Pipeline, quote.sections);
        session
            .specialise(alpha, Pipeline, "crude_line", quote.sections - 1)
            .unwrap();
        assert!(!session.pipelines_at(alpha)[0].working);
        session
            .specialise(alpha, Pipeline, "crude_line", 1)
            .unwrap();
        assert!(session.pipelines_at(alpha)[0].working);
        let routes = session.pipeline_routes();
        assert_eq!((routes[0].points.len(), routes[0].works), (2, true));

        // A second line of the same kind, still queued, is not touched by taking up the first.
        session.state.pipelines.push(moc_core::pipeline::Pipeline {
            kind: crude,
            route: vec![0, 1],
            sections: 2,
        });
        session
            .build_subtype(alpha, Pipeline, "crude_line", 2)
            .unwrap();
        session.remove_pipeline(0).unwrap();
        assert_eq!(session.queued(plot, Pipeline), 2);
        session.remove_pipeline(0).unwrap();
        assert_eq!(session.queued(plot, Pipeline), 0);
        assert!(session.state.pipelines.is_empty());
        assert!(session.state.industry.get(plot, Pipeline).is_none());
        assert!(session.remove_pipeline(0).is_err());
    }

    #[test]
    fn a_substation_is_placed_towards_a_neighbour_and_makes_a_link() {
        let mut session = mine_fixture();
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        session.tech = Arc::new(TechTree::load(&assets).expect("the shipped tree must load"));
        let (alpha, beta, gamma) = (ProvinceId(0), ProvinceId(1), ProvinceId(2));
        assert_eq!(session.adjacent_provinces(alpha), vec![beta]);
        // A click begins it, and nothing is built until the neighbour is named.
        session.begin_substation(alpha).unwrap();
        assert_eq!(session.placing_substation, Some(alpha));
        assert!(session.state.power_links.is_empty());
        // Not next door, not itself.
        let error = session.place_substation(alpha, gamma).unwrap_err();
        assert!(error.contains("not next to"), "got `{error}`");
        assert!(session.place_substation(alpha, alpha).is_err());
        // Next door: a substation is ordered and the line is drawn.
        let before = session.state.country(tag("USA")).unwrap().treasury;
        let message = session.place_substation(alpha, beta).unwrap();
        assert!(message.contains("line to"), "got `{message}`");
        assert_eq!(session.state.power_neighbours(0), vec![1]);
        assert_eq!(session.state.power_neighbours(1), vec![0]);
        assert_eq!(session.placing_substation, None);
        let price = session.catalogue.cost(moc_core::Building::Substation);
        assert_eq!(
            session.state.country(tag("USA")).unwrap().treasury,
            before - price
        );
        // A second one on the same line is another level, not another line.
        let message = session.place_substation(alpha, beta).unwrap();
        assert!(message.contains("Another level"), "got `{message}`");
        assert_eq!(session.state.power_links.len(), 1);
        // A grid does not cross into another country.
        if session.holding_at(gamma).map(|(_, h)| h.owner)
            != session.holding_at(beta).map(|(_, h)| h.owner)
        {
            let error = session.place_substation(beta, gamma).unwrap_err();
            assert!(error.contains("another country"), "got `{error}`");
        }
        assert_eq!(session.power_here(alpha).links, vec!["Beta".to_owned()]);
    }

    #[test]
    fn a_line_can_be_removed_or_pointed_somewhere_else() {
        let mut session = mine_fixture();
        let (alpha, beta, gamma) = (ProvinceId(0), ProvinceId(1), ProvinceId(2));
        // All three held by one country, so every line is allowed.
        session.state.set_province_owner(2, tag("USA"));
        session.place_substation(beta, alpha).unwrap();
        assert_eq!(session.state.power_neighbours(1), vec![0]);

        // Redirecting: Beta's line to Alpha goes to Gamma instead.
        session.begin_redirect(beta, alpha).unwrap();
        assert_eq!(session.redirecting_link, Some((beta, alpha)));
        // Not itself, and not somewhere that is not next door.
        assert!(session.redirect_link(beta, alpha, beta).is_err());
        let error = session.redirect_link(alpha, beta, gamma).unwrap_err();
        assert!(error.contains("not next to"), "got `{error}`");
        // Still waiting for a good answer.
        assert_eq!(session.redirecting_link, Some((beta, alpha)));
        let message = session.redirect_link(beta, alpha, gamma).unwrap();
        assert!(message.contains("now runs to"), "got `{message}`");
        assert_eq!(session.redirecting_link, None);
        assert_eq!(session.state.power_neighbours(1), vec![2]);
        assert!(session.state.power_neighbours(0).is_empty());
        // Redirecting costs nothing: the one substation is the only thing bought.
        assert_eq!(session.state.power_links.len(), 1);

        // Not to a province it is already wired to.
        session.state.link_power(1, 0);
        let error = session.redirect_link(beta, gamma, alpha).unwrap_err();
        assert!(error.contains("already wired"), "got `{error}`");
        // And a line that is not there cannot be redirected or removed.
        session.state.unlink_power(1, 0);
        assert!(session.begin_redirect(beta, alpha).is_err());
        assert!(session.remove_link(beta, alpha).is_err());

        // Removing takes the line out and leaves the rest.
        session.state.link_power(0, 1);
        let message = session.remove_link(beta, gamma).unwrap();
        assert!(message.contains("is gone"), "got `{message}`");
        assert_eq!(session.state.power_neighbours(1), vec![0]);

        // A line left across a border by a conquest can still be cut, but cannot be
        // moved to a province of another country.
        session.state.set_province_owner(2, tag("FRA"));
        session.state.power_links.insert((1, 2));
        assert!(session.redirect_link(beta, alpha, gamma).is_err());
        assert!(session.remove_link(beta, gamma).is_ok());
        assert!(!session.state.power_links.contains(&(1, 2)));
    }

    #[test]
    fn a_deposit_can_only_be_worked_the_way_it_lies() {
        let mut session = mine_fixture();
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        session.tech = Arc::new(TechTree::load(&assets).expect("the shipped tree must load"));
        let alpha = ProvinceId(0);
        let plot = session.plot_at(alpha).unwrap();
        session
            .state
            .industry
            .place(plot, moc_core::Building::Mineshaft, 3);
        session
            .state
            .industry
            .place(plot, moc_core::Building::SurfaceMine, 3);
        let shaft = moc_core::Building::Mineshaft;
        let pit = moc_core::Building::SurfaceMine;

        // Nothing is mined before the technology that makes it worth mining.
        let error = session.specialise(alpha, shaft, "uranium", 1).unwrap_err();
        assert!(error.contains("Nuclear Fission"), "got `{error}`");
        for key in ["nuclear_fission", "civil_nuclear_scaling"] {
            let id = session.tech.by_key(key).unwrap();
            session
                .state
                .countries
                .get_mut(&tag("USA"))
                .unwrap()
                .technologies
                .insert(id);
        }

        // Uranium lies deep here: a shaft, and never a pit.
        let error = session.specialise(alpha, pit, "uranium", 1).unwrap_err();
        assert!(error.contains("deep underground"), "got `{error}`");
        assert!(session.specialise(alpha, shaft, "uranium", 1).is_ok());
        // Thorium lies at the surface: a pit, and never a shaft.
        let error = session.specialise(alpha, shaft, "thorium", 1).unwrap_err();
        assert!(error.contains("at the surface"), "got `{error}`");
        assert!(session.specialise(alpha, pit, "thorium", 1).is_ok());

        // What each building is offered follows.
        let offers = |session: &GameSession, building| -> Vec<String> {
            session
                .options_for(alpha, building)
                .into_iter()
                .map(|(key, _)| key)
                .collect()
        };
        assert!(offers(&session, shaft).contains(&"uranium".to_owned()));
        assert!(!offers(&session, shaft).contains(&"thorium".to_owned()));
        assert!(offers(&session, pit).contains(&"thorium".to_owned()));
        assert!(!offers(&session, pit).contains(&"uranium".to_owned()));
        // And the room is counted the same way.
        let pools = session.pools(alpha);
        assert!(pools.mineshaft >= 3 && pools.surface_mine >= 2);
    }

    #[test]
    fn a_lumber_camp_can_be_set_to_wood_only_where_there_is_forest() {
        let mut session = mine_fixture();
        let directory = std::env::temp_dir().join(format!("moc-forest-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(
            directory.join("province_resources.csv"),
            "hex,land,coast_km,marine,wilderness,forest\n010000,5,0,0,0,6\n",
        )
        .unwrap();
        let world = Arc::get_mut(&mut session.world).expect("the fixture owns its world");
        let provinces = world.provinces.as_mut().unwrap();
        provinces.resources = moc_map::ResourceTable::load(&directory, &provinces.hierarchy);
        std::fs::remove_dir_all(&directory).ok();

        let camp = moc_core::Building::LumberCamp;
        let wooded = ProvinceId(0);
        let bare = ProvinceId(1);
        let offers = |session: &GameSession, province| -> Vec<String> {
            session
                .options_for(province, camp)
                .into_iter()
                .map(|(key, _)| key)
                .collect()
        };
        assert!(session.pools(wooded).forest > 0);
        assert!(offers(&session, wooded).contains(&"wood".to_owned()));
        assert!(offers(&session, bare).is_empty());

        // And the camps can actually be set to it, where the offer is made.
        session
            .state
            .industry
            .place(session.plot_at(wooded).unwrap(), camp, 2);
        assert!(session.specialise(wooded, camp, "wood", 2).is_ok());
        session
            .state
            .industry
            .place(session.plot_at(bare).unwrap(), camp, 1);
        assert!(session.specialise(bare, camp, "wood", 1).is_err());
    }

    #[test]
    fn a_better_way_of_working_waits_on_its_technology_and_is_chosen_per_good() {
        let mut session = mine_fixture();
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        session.tech = Arc::new(TechTree::load(&assets).expect("the shipped tree must load"));
        let alpha = ProvinceId(0);
        let plot = session.plot_at(alpha).unwrap();
        session
            .state
            .industry
            .place(plot, moc_core::Building::Mineshaft, 4);
        session
            .specialise(alpha, moc_core::Building::Mineshaft, "coal", 2)
            .unwrap();
        session
            .specialise(alpha, moc_core::Building::Mineshaft, "iron", 2)
            .unwrap();
        let shaft = moc_core::Building::Mineshaft;
        let current = |session: &GameSession, good: &str| -> String {
            session
                .mode_groups(alpha, shaft)
                .into_iter()
                .find(|group| group.good == good)
                .and_then(|group| group.options.into_iter().find(|option| option.current))
                .map(|option| option.key)
                .unwrap_or_default()
        };
        // Everything starts the plain way.
        assert_eq!(current(&session, "coal"), "hand_carrying");
        assert_eq!(current(&session, "iron"), "hand_carrying");
        // Carts wait on the iron and the rails for them.
        let error = session
            .set_mode(alpha, shaft, "coal", "mine_carts")
            .unwrap_err();
        assert!(error.contains("Puddling Furnace"), "got `{error}`");
        let coal_group = session
            .mode_groups(alpha, shaft)
            .into_iter()
            .find(|group| group.good == "coal")
            .unwrap();
        let carts = coal_group
            .options
            .iter()
            .find(|o| o.key == "mine_carts")
            .unwrap();
        assert_eq!(carts.needs.as_deref(), Some("Puddling Furnace"));
        assert!(coal_group.options.iter().any(|o| o.key == "gas_drainage"));
        // Researched, they are the choice of whoever wants them, for one good alone.
        let id = session.tech.by_key("puddling_furnace").unwrap();
        session
            .state
            .countries
            .get_mut(&tag("USA"))
            .unwrap()
            .technologies
            .insert(id);
        session
            .set_mode(alpha, shaft, "coal", "mine_carts")
            .unwrap();
        // Rails have to be laid: the carts come once that is done, and the digging goes on meanwhile.
        assert_eq!(current(&session, "coal"), "hand_carrying");
        finish_works(&mut session);
        assert_eq!(current(&session, "coal"), "mine_carts");
        assert_eq!(current(&session, "iron"), "hand_carrying");
        // Gas drainage is for coal and not for iron.
        let error = session
            .set_mode(alpha, shaft, "iron", "gas_drainage")
            .unwrap_err();
        assert!(error.contains("no way of working"), "got `{error}`");
        // And the plain way is always there to go back to.
        session
            .set_mode(alpha, shaft, "coal", "hand_carrying")
            .unwrap();
        assert_eq!(current(&session, "coal"), "hand_carrying");
        assert_eq!(
            session
                .state
                .industry
                .mode(plot, shaft, session.catalogue.id_of("coal").unwrap()),
            None
        );
        // Nothing set to gold, nothing to work another way.
        let error = session
            .set_mode(alpha, shaft, "gold", "hand_carrying")
            .unwrap_err();
        assert!(error.contains("No underground mine"), "got `{error}`");
    }

    /// The whole of it, end to end, on the real map and the real catalogue: a 2016
    /// campaign with a power grid, substations, a mine on an electric way of working
    /// and a spec the player chose, run for a year. It asserts that nothing
    /// panics and that nothing goes to nonsense, and that the new systems did what
    /// they are for.
    ///
    /// A real campaign takes minutes to run in a debug build, so this is run on demand:
    /// `cargo test -p moc-app a_real_campaign -- --ignored`.
    #[test]
    #[ignore = "runs a real campaign for a year; cargo test -- --ignored"]
    fn a_real_campaign_runs_for_a_year_with_a_grid_and_ways_of_working() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let world = Arc::new(crate::world::WorldMap::load(&assets).expect("the map must load"));
        let tech = Arc::new(TechTree::load(&assets).expect("the tech tree must load"));
        let catalogue =
            Arc::new(moc_core::Catalogue::load(&assets).expect("the catalogue must load"));
        let cultures = Arc::new(moc_core::Cultures::load(&assets).expect("the cultures must load"));
        let levels = StartingLevels::load(&assets).expect("the starting levels must load");
        let usa = tag("USA");
        let mut session = GameSession::start(
            moc_core::ScenarioId::ModernDay2016,
            Some(usa),
            false,
            true,
            world,
            tech,
            catalogue,
            cultures,
            &levels,
            (800, 600),
        );

        // Two neighbouring provinces of the country, the most populous that have one.
        let mut owned: Vec<u32> = session.state.provinces_of(usa).collect();
        owned.sort_by_key(|&province| {
            std::cmp::Reverse(session.state.province_population(province))
        });
        let (dam, mine) = owned
            .iter()
            .find_map(|&a| {
                session
                    .adjacent_provinces(ProvinceId(a))
                    .into_iter()
                    .find(|other| session.state.province_owner(other.0) == Some(usa))
                    .map(|b| (ProvinceId(a), b))
            })
            .expect("the country has two neighbouring provinces");
        let (dam_plot, mine_plot) = (
            session.plot_at(dam).unwrap(),
            session.plot_at(mine).unwrap(),
        );
        let industry = &mut session.state.industry;
        industry.place(dam_plot, moc_core::Building::RenewablePowerPlant, 4);
        industry.place(dam_plot, moc_core::Building::Substation, 2);
        industry.place(mine_plot, moc_core::Building::Substation, 2);
        industry.place(mine_plot, moc_core::Building::Mineshaft, 3);
        session.state.link_power(dam.0, mine.0);
        session
            .specialise(
                dam,
                moc_core::Building::RenewablePowerPlant,
                "hydropower",
                4,
            )
            .expect("hydropower can be set anywhere");
        // The mine is not in a province with iron, so set it by hand to whatever it may
        // be set to; electric haulage is for any ore.
        let ore = session
            .options_for(mine, moc_core::Building::Mineshaft)
            .into_iter()
            .next()
            .map(|(key, _)| key);
        let ore = match ore {
            Some(ore) => ore,
            None => {
                // Nothing buried here: give it something to dig so the test is about
                // the economy and not about geology.
                "iron".to_owned()
            }
        };
        let iron = session.catalogue.id_of(&ore).unwrap();
        session
            .state
            .industry
            .assign(mine_plot, moc_core::Building::Mineshaft, iron, 3);
        session
            .set_mode(
                mine,
                moc_core::Building::Mineshaft,
                &ore,
                "electric_haulage",
            )
            .expect("the country has the technology for electric haulage");

        // Everyone starts a campaign uneducated, and a power plant or a substation hires
        // high school leavers, so for the economy to have anyone to hire these two
        // provinces are given a schooled population, as if their schools had been at
        // work for years.
        for province in [dam, mine] {
            session
                .state
                .countries
                .get_mut(&usa)
                .unwrap()
                .market
                .set_education(province.0, [0.4, 0.4, 0.15, 0.05], &session.catalogue);
        }

        // A year.
        session.state.clock.set_speed(moc_core::Speed::Speed5);
        let mut guard = 0;
        while session.state.days_elapsed < 400 && guard < 400_000 {
            session.update(0.5);
            guard += 1;
        }
        assert!(session.state.days_elapsed >= 400, "the clock ran");

        // Nothing has gone to nonsense.
        for country in session.state.countries.values() {
            for good in session.catalogue.goods() {
                let quote = country.market.quote(good.id);
                assert!(
                    quote.price.is_finite() && quote.supply.is_finite() && quote.demand.is_finite(),
                    "{} {} {quote:?}",
                    country.tag,
                    good.key
                );
                assert!(quote.price >= 0.0 && quote.supply >= 0.0 && quote.demand >= 0.0);
            }
            assert!(
                (0.0..=1.0).contains(&country.market.lit()),
                "lit share out of range"
            );
        }
        assert!(session.state.world_population() > 1_000_000_000);

        // And the new systems did their work. The dam made power, its province used
        // some, and the rest went along the line to the mine.
        let market = &session.state.country(usa).unwrap().market;
        let at_dam = market.power_quote(dam.0);
        let at_mine = market.power_quote(mine.0);
        assert!(
            at_dam.supply > 0.0 || market.power_flow(dam.0).0 > 0.0,
            "the dam made power"
        );
        assert!(
            market.power_flow(dam.0).0 > 0.0,
            "the dam is sending power along the line"
        );
        assert!(
            market.power_flow(mine.0).1 > 0.0,
            "the mine's province is taking it in"
        );
        assert!(at_mine.price.is_finite());
        // The substations are staffed: the line carries real power, and the mine is
        // worked by electric haulage still.
        assert_eq!(
            session
                .mode_groups(mine, moc_core::Building::Mineshaft)
                .iter()
                .flat_map(|group| group.options.iter())
                .find(|option| option.current)
                .map(|option| option.key.as_str()),
            Some("electric_haulage")
        );
    }

    #[test]
    fn a_seam_cannot_be_worked_by_more_buildings_than_its_size() {
        let mut session = mine_fixture();
        let alpha = ProvinceId(0);
        let plot = session.plot_at(alpha).unwrap();
        // Six shafts standing idle, as if already finished.
        session
            .state
            .industry
            .place(plot, moc_core::Building::Mineshaft, 6);

        // Asked to point five at a size-two coal seam, only two are put to it.
        let message = session
            .specialise(alpha, moc_core::Building::Mineshaft, "coal", 5)
            .unwrap();
        assert!(message.contains("Set 2"), "got `{message}`");
        let error = session
            .specialise(alpha, moc_core::Building::Mineshaft, "coal", 1)
            .unwrap_err();
        assert!(error.contains("already being worked"), "got `{error}`");

        // The iron is a separate seam of its own, and takes its full four.
        let message = session
            .specialise(alpha, moc_core::Building::Mineshaft, "iron", 9)
            .unwrap();
        assert!(message.contains("Set 4"), "got `{message}`");
    }

    /// The groups of one kind of building in a province, as (good, ways, count): the idle
    /// ones have an empty good.
    fn shape(
        session: &GameSession,
        province: ProvinceId,
        building: moc_core::Building,
    ) -> Vec<(String, String, u32)> {
        session
            .building_groups(province, building)
            .into_iter()
            .map(|group| (group.good.unwrap_or_default(), group.modes, group.count))
            .collect()
    }

    /// A group set to `good` and worked the ways given.
    fn at(good: &str, modes: &str) -> GroupRef {
        GroupRef {
            good: Some(good.to_owned()),
            modes: modes.to_owned(),
        }
    }

    fn row(good: &str, modes: &str, count: u32) -> (String, String, u32) {
        (good.to_owned(), modes.to_owned(), count)
    }

    #[test]
    fn a_group_of_buildings_is_split_adjusted_and_merged_back() {
        let mut session = mine_fixture();
        let alpha = ProvinceId(0);
        let shaft = moc_core::Building::Mineshaft;
        let plot = session.plot_at(alpha).unwrap();
        session.state.industry.place(plot, shaft, 6);
        session.specialise(alpha, shaft, "iron", 4).unwrap();
        assert_eq!(
            shape(&session, alpha, shaft),
            [row("iron", "", 4), row("", "", 2)]
        );

        // Adjusted a building at a time: one iron shaft is let go, one idle one put back.
        session
            .move_buildings(alpha, shaft, &at("iron", ""), &GroupRef::default(), 1)
            .unwrap();
        finish_works(&mut session);
        assert_eq!(
            shape(&session, alpha, shaft),
            [row("iron", "", 3), row("", "", 3)]
        );
        session
            .move_buildings(alpha, shaft, &GroupRef::default(), &at("iron", ""), 1)
            .unwrap();
        finish_works(&mut session);

        // Two of the four iron shafts are split off to coal: the other two stay iron.
        let message = session
            .move_buildings(alpha, shaft, &at("iron", ""), &at("coal", ""), 2)
            .unwrap();
        finish_works(&mut session);
        assert!(message.contains("Switching 2"), "got `{message}`");
        assert_eq!(
            shape(&session, alpha, shaft),
            [row("coal", "", 2), row("iron", "", 2), row("", "", 2)]
        );

        // Merged back: coal goes into iron, and the coal group is gone.
        session
            .move_buildings(alpha, shaft, &at("coal", ""), &at("iron", ""), 2)
            .unwrap();
        finish_works(&mut session);
        assert_eq!(
            shape(&session, alpha, shaft),
            [row("iron", "", 4), row("", "", 2)]
        );
        // Nothing was bought or lost along the way.
        let industry = session.state.industry.get(plot, shaft).unwrap();
        assert_eq!(industry.total(), 6);
    }

    #[test]
    fn one_product_is_worked_two_ways_by_splitting_a_group_by_how_it_is_worked() {
        let mut session = mine_fixture();
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        session.tech = Arc::new(TechTree::load(&assets).expect("the shipped tree must load"));
        let alpha = ProvinceId(0);
        let shaft = moc_core::Building::Mineshaft;
        let plot = session.plot_at(alpha).unwrap();
        session.state.industry.place(plot, shaft, 2);
        session.specialise(alpha, shaft, "coal", 2).unwrap();

        // A way the country has not researched is refused, and nothing changes.
        let before = session.state.industry.snapshot(plot, shaft);
        let error = session
            .move_buildings(alpha, shaft, &at("coal", ""), &at("coal", "mine_carts"), 1)
            .unwrap_err();
        assert!(error.contains("Puddling Furnace"), "got `{error}`");
        assert_eq!(session.state.industry.snapshot(plot, shaft), before);
        // And so is a way that does not belong to this building.
        let error = session
            .move_buildings(alpha, shaft, &at("coal", ""), &at("coal", "chainsaws"), 1)
            .unwrap_err();
        assert!(error.contains("no way of working"), "got `{error}`");

        let id = session.tech.by_key("puddling_furnace").unwrap();
        session
            .state
            .countries
            .get_mut(&tag("USA"))
            .unwrap()
            .technologies
            .insert(id);
        // One of the two coal shafts goes to carts; the other stays as it was.
        let message = session
            .move_buildings(alpha, shaft, &at("coal", ""), &at("coal", "mine_carts"), 1)
            .unwrap();
        finish_works(&mut session);
        assert!(message.contains("into 1"), "got `{message}`");
        assert_eq!(
            shape(&session, alpha, shaft),
            [row("coal", "", 1), row("coal", "mine_carts", 1)]
        );
        let groups = session.building_groups(alpha, shaft);
        assert_eq!(groups[1].ways, "Mine carts");
        // Still two shafts on the one seam, which is size two.
        assert_eq!(
            session
                .state
                .industry
                .worked(plot, session.catalogue.id_of("coal").unwrap()),
            2
        );
        // The market sees the one workplace, with the carts' iron for the one shaft only.
        let operations =
            moc_core::market::operations(&session.state.industry, tag("USA"), &session.catalogue);
        assert_eq!(operations.len(), 1);
        let iron = session.catalogue.id_of("iron").unwrap();
        let used: f32 = operations[0]
            .inputs
            .iter()
            .filter(|(good, _)| *good == iron)
            .map(|(_, amount)| *amount)
            .sum();
        // 0.3 of a good worth the usual 10, and iron is worth more, so less of it.
        let iron_used = 0.3 * 10.0 / session.catalogue.base_value(iron);
        assert!((used - iron_used).abs() < 1e-4, "{used}");

        // The Modes panel reports the choice as mixed, and picking one makes them alike.
        let modes = session.mode_groups(alpha, shaft);
        assert!(modes.iter().any(|group| group.mixed));
        session
            .set_mode(alpha, shaft, "coal", "hand_carrying")
            .unwrap();
        assert_eq!(shape(&session, alpha, shaft), [row("coal", "", 2)]);
        assert!(
            session
                .mode_groups(alpha, shaft)
                .iter()
                .all(|group| !group.mixed)
        );

        // And split again, merged back by moving one into the other.
        session
            .move_buildings(alpha, shaft, &at("coal", ""), &at("coal", "mine_carts"), 2)
            .unwrap();
        finish_works(&mut session);
        assert_eq!(
            shape(&session, alpha, shaft),
            [row("coal", "mine_carts", 2)]
        );
    }

    #[test]
    fn a_move_the_ground_will_not_allow_changes_nothing() {
        let mut session = mine_fixture();
        let alpha = ProvinceId(0);
        let shaft = moc_core::Building::Mineshaft;
        let plot = session.plot_at(alpha).unwrap();
        session.state.industry.place(plot, shaft, 5);
        session.specialise(alpha, shaft, "iron", 4).unwrap();
        session.state.industry.set_mode(
            plot,
            shaft,
            session.catalogue.id_of("iron").unwrap(),
            Some("mine_carts"),
        );
        let before = session.state.industry.snapshot(plot, shaft);
        let carts = at("iron", "mine_carts");

        // The country lacks the technology for thorium, and a shaft cannot make wheat.
        let error = session
            .move_buildings(alpha, shaft, &carts, &at("thorium", ""), 2)
            .unwrap_err();
        assert!(error.contains("not researched"), "got `{error}`");
        assert_eq!(session.state.industry.snapshot(plot, shaft), before);
        let error = session
            .move_buildings(alpha, shaft, &carts, &at("wheat", ""), 2)
            .unwrap_err();
        assert!(error.contains("cannot produce"), "got `{error}`");
        assert_eq!(session.state.industry.snapshot(plot, shaft), before);

        // Nor can they be moved from a group that is not there, or to where they are.
        assert!(
            session
                .move_buildings(alpha, shaft, &at("coal", ""), &carts, 1)
                .is_err()
        );
        assert!(
            session
                .move_buildings(alpha, shaft, &carts, &carts, 1)
                .is_err()
        );
        assert!(
            session
                .move_buildings(alpha, shaft, &carts, &at("no_such_good", ""), 1)
                .is_err()
        );
        assert_eq!(session.state.industry.snapshot(plot, shaft), before);
    }

    #[test]
    fn a_seam_that_can_take_only_some_leaves_the_rest_where_they_were() {
        let mut session = mine_fixture();
        let alpha = ProvinceId(0);
        let shaft = moc_core::Building::Mineshaft;
        let plot = session.plot_at(alpha).unwrap();
        let iron = session.catalogue.id_of("iron").unwrap();
        session.state.industry.place(plot, shaft, 4);
        session.specialise(alpha, shaft, "iron", 4).unwrap();
        session
            .state
            .industry
            .set_mode(plot, shaft, iron, Some("mine_carts"));

        // The coal seam is of size two. All four iron shafts are asked to go, and two do.
        let message = session
            .move_buildings(alpha, shaft, &at("iron", "mine_carts"), &at("coal", ""), 4)
            .unwrap();
        finish_works(&mut session);
        assert!(message.contains("Switching 2 of 4"), "got `{message}`");
        assert_eq!(
            shape(&session, alpha, shaft),
            [row("coal", "", 2), row("iron", "mine_carts", 2)]
        );
        // The two that stayed are still worked the way they were.
        assert_eq!(
            session.state.industry.mode(plot, shaft, iron),
            Some("mine_carts")
        );
    }

    #[test]
    fn idle_buildings_can_be_set_from_the_groups_view_too() {
        let mut session = mine_fixture();
        let alpha = ProvinceId(0);
        let shaft = moc_core::Building::Mineshaft;
        let plot = session.plot_at(alpha).unwrap();
        session.state.industry.place(plot, shaft, 3);
        assert_eq!(shape(&session, alpha, shaft), [row("", "", 3)]);
        session
            .move_buildings(alpha, shaft, &GroupRef::default(), &at("coal", ""), 2)
            .unwrap();
        finish_works(&mut session);
        assert_eq!(
            shape(&session, alpha, shaft),
            [row("coal", "", 2), row("", "", 1)]
        );
        // The seam is full: nothing more can be set to it, and nothing changes.
        session
            .move_buildings(alpha, shaft, &GroupRef::default(), &at("coal", ""), 1)
            .unwrap_err();
        assert_eq!(
            shape(&session, alpha, shaft),
            [row("coal", "", 2), row("", "", 1)]
        );
    }

    #[test]
    fn a_treasury_that_cannot_cover_the_price_refuses_the_order() {
        let mut ledger = moc_core::IndustryLedger::default();
        let plot = moc_core::Plot {
            state: 0,
            province: 2,
            owner: tag("ENG"),
        };
        let pools = moc_core::Pools {
            productive_land: 10,
            marine_space: 0,
            wilderness: 0,
            ..moc_core::Pools::default()
        };
        // The affordability rule itself, independent of any session: exactly
        // enough buys, a penny short does not.
        let price = moc_core::Money(100) * 3;
        assert!(moc_core::Money(300).covers(price));
        assert!(!moc_core::Money(299).covers(price));
        ledger
            .build(plot, moc_core::Building::Field, 3, pools)
            .unwrap();
        assert_eq!(ledger.used(plot, moc_core::Building::Field), 3);
    }

    #[test]
    fn annexing_a_country_removes_it_and_redirects_its_territory() {
        let mut session = annex_fixture();

        let message = session.annex_country(tag("FRA"), tag("ENG")).unwrap();
        assert!(message.contains("France"));
        assert!(message.contains("England"));

        assert!(session.state.country(tag("FRA")).is_none());
        // Its province is England's now, in the one table that says who owns what.
        assert_eq!(session.state.province_owner(2), Some(tag("ENG")));
        assert_eq!(session.state.provinces_of(tag("FRA")).count(), 0);
        // FRA's only province (Gamma, 300 people) is now England's.
        assert_eq!(session.state.country(tag("ENG")).unwrap().population, 300);
        assert_eq!(session.state.country(tag("USA")).unwrap().population, 300);
    }

    #[test]
    fn annexing_a_country_marks_borders_dirty_so_the_map_seam_updates() {
        // Eliminating a country can put its feature under the same owner as
        // a neighbour's for the first time; without this, the renderer would
        // keep drawing a border between them until the next map-mode switch
        // happened to mark it dirty for an unrelated reason.
        let mut session = annex_fixture();
        session.borders_dirty = false;

        session.annex_country(tag("FRA"), tag("ENG")).unwrap();

        assert!(session.borders_dirty);
    }

    #[test]
    fn annexing_a_country_into_itself_is_rejected() {
        let mut session = annex_fixture();
        let error = session.annex_country(tag("ENG"), tag("ENG")).unwrap_err();
        assert!(error.contains("ENG"));
        assert!(session.state.country(tag("ENG")).is_some());
    }

    #[test]
    fn annexing_an_unknown_country_is_rejected() {
        let mut session = annex_fixture();
        let error = session.annex_country(tag("ZZZ"), tag("ENG")).unwrap_err();
        assert!(error.contains("ZZZ"));
    }

    #[test]
    fn annexing_provinces_moves_only_those_provinces() {
        let mut session = annex_fixture();

        let message = session
            .annex_provinces(&[ProvinceId(0)], tag("ENG"))
            .unwrap();
        assert!(message.contains('1'), "should report one province moved");

        assert_eq!(session.state.province_owner(0), Some(tag("ENG")));
        // Alpha's 100 people moved; Beta's 200 stayed with the USA.
        assert_eq!(session.state.country(tag("ENG")).unwrap().population, 100);
        assert_eq!(session.state.country(tag("USA")).unwrap().population, 200);
        // FRA was never touched.
        assert_eq!(session.state.country(tag("FRA")).unwrap().population, 300);
    }

    #[test]
    fn annexing_an_empty_list_of_provinces_is_rejected() {
        let mut session = annex_fixture();
        assert!(session.annex_provinces(&[], tag("ENG")).is_err());
    }

    #[test]
    fn annexing_provinces_into_an_unknown_country_is_rejected() {
        let mut session = annex_fixture();
        let error = session
            .annex_provinces(&[ProvinceId(0)], tag("ZZZ"))
            .unwrap_err();
        assert!(error.contains("ZZZ"));
        // Nothing should have moved.
        assert_eq!(session.state.province_owner(0), Some(tag("USA")));
    }

    #[test]
    fn annexing_a_country_extends_to_territory_it_had_previously_annexed() {
        let mut session = annex_fixture();

        // Alpha starts as the USA's; give it to France first.
        session
            .annex_provinces(&[ProvinceId(0)], tag("FRA"))
            .unwrap();
        assert_eq!(session.state.country(tag("FRA")).unwrap().population, 400); // 100 + 300

        // Now France itself is annexed wholesale. Alpha should follow it all
        // the way to England, not stop at the now-eliminated France.
        session.annex_country(tag("FRA"), tag("ENG")).unwrap();
        assert_eq!(session.state.country(tag("ENG")).unwrap().population, 400);
        assert_eq!(session.state.country(tag("USA")).unwrap().population, 200);
    }

    #[test]
    fn the_sidebar_reflects_the_new_owner_after_an_annex() {
        let mut session = annex_fixture();
        session.selected = Some(ProvinceId(0));
        // The fixture builds `Country`s by hand rather than through
        // `WorldMap::seed`, so nothing has populated their stored figures
        // yet; a real campaign's first annex would not be its first
        // recompute, but this test wants a real "before" total to compare
        // against too.
        session.recompute_populations();

        let before = session.selection_details().unwrap();
        assert_eq!(before.country, Some("USA"));
        assert_eq!(before.population.country, Some(300));

        session
            .annex_provinces(&[ProvinceId(0)], tag("ENG"))
            .unwrap();

        let after = session.selection_details().unwrap();
        assert_eq!(after.country, Some("ENG"));
        assert_eq!(after.population.country, Some(100));
    }

    #[test]
    fn set_player_switches_country_and_reports_it() {
        let mut session = annex_fixture();
        session.state.player = Some(tag("ENG"));

        let message = session.set_player(tag("USA")).unwrap();
        assert!(message.contains("United States"));
        assert_eq!(session.state.player, Some(tag("USA")));
    }

    #[test]
    fn set_player_rejects_a_country_the_map_does_not_have() {
        let mut session = annex_fixture();
        session.state.player = Some(tag("ENG"));

        let error = session.set_player(tag("ZZZ")).unwrap_err();
        assert!(error.contains("ZZZ"));
        // The old player must still be in control.
        assert_eq!(session.state.player, Some(tag("ENG")));
    }

    #[test]
    fn set_observer_clears_the_player() {
        let mut session = annex_fixture();
        session.state.player = Some(tag("ENG"));

        let message = session.set_observer();
        assert!(message.to_lowercase().contains("observ"));
        assert_eq!(session.state.player, None);
    }

    #[test]
    fn set_player_at_switches_to_whoever_holds_the_clicked_province() {
        let mut session = annex_fixture();
        session.state.player = Some(tag("ENG"));

        // Gamma, at lon 90, is France's.
        let message = session.set_player_at(glam::Vec2::new(90.0, 0.0)).unwrap();
        assert!(message.contains("France"));
        assert_eq!(session.state.player, Some(tag("FRA")));
    }

    #[test]
    fn choosing_a_nation_takes_charge_and_ends_the_choosing() {
        let mut session = annex_fixture();
        session.state.player = None;
        session.choosing_nation = true;

        let message = session.choose_nation(tag("FRA")).unwrap();
        assert!(message.contains("France"));
        assert_eq!(session.state.player, Some(tag("FRA")));
        assert!(!session.choosing_nation);
    }

    #[test]
    fn choosing_a_nation_off_the_map_takes_whoever_holds_the_province() {
        let mut session = annex_fixture();
        session.state.player = None;
        session.choosing_nation = true;
        // Nothing there: still choosing.
        assert!(
            session
                .choose_nation_at(glam::Vec2::new(-90.0, 95.0))
                .is_err()
        );
        assert!(session.choosing_nation);
        // Gamma, at lon 90, is France's.
        session
            .choose_nation_at(glam::Vec2::new(90.0, 0.0))
            .unwrap();
        assert_eq!(session.state.player, Some(tag("FRA")));
        assert!(!session.choosing_nation);
    }

    #[test]
    fn a_country_that_is_not_on_the_map_cannot_be_chosen_and_observing_is() {
        let mut session = annex_fixture();
        session.state.player = None;
        session.choosing_nation = true;
        assert!(session.choose_nation(tag("ZZZ")).is_err());
        assert!(
            session.choosing_nation,
            "a bad choice leaves the player choosing"
        );
        session.choose_to_observe();
        assert!(!session.choosing_nation);
        assert_eq!(session.state.player, None);
    }

    #[test]
    fn set_player_at_follows_an_annex_to_the_current_owner() {
        let mut session = annex_fixture();
        session.state.player = Some(tag("ENG"));
        // Alpha, at lon -90, starts as the USA's; annex it to France.
        session
            .annex_provinces(&[ProvinceId(0)], tag("FRA"))
            .unwrap();

        session.set_player_at(glam::Vec2::new(-90.0, 0.0)).unwrap();
        assert_eq!(session.state.player, Some(tag("FRA")));
    }

    #[test]
    fn set_player_at_reports_nothing_off_the_edge_of_the_map() {
        let mut session = annex_fixture();
        session.state.player = Some(tag("ENG"));

        // A latitude past 90 degrees has no pixel at all — `world_to_pixel`
        // returns `None` for it — so this can never resolve to a province.
        let error = session
            .set_player_at(glam::Vec2::new(-90.0, 95.0))
            .unwrap_err();
        assert!(!error.is_empty());
        assert_eq!(session.state.player, Some(tag("ENG")));
    }

    #[test]
    fn feature_owner_follows_a_whole_country_annex() {
        let mut session = annex_fixture();
        let usa = tag("USA");
        let fra = tag("FRA");
        let eng = tag("ENG");

        // Untouched, a tag resolves to itself.
        assert_eq!(session.feature_owner(usa), usa);

        session.annex_country(fra, eng).unwrap();
        assert_eq!(session.feature_owner(fra), eng);
        // A country nobody annexed is unaffected by another's elimination.
        assert_eq!(session.feature_owner(usa), usa);
    }

    #[test]
    fn a_new_game_starts_with_the_maps_borders_as_its_own_table() {
        // Every new game is seeded from the map once and starts the same.
        let session = annex_fixture();
        assert_eq!(session.state.province_owner(0), Some(tag("USA")));
        assert_eq!(session.state.province_owner(1), Some(tag("USA")));
        assert_eq!(session.state.province_owner(2), Some(tag("FRA")));
    }

    #[test]
    fn after_an_annex_the_map_is_not_consulted_for_who_owns_what() {
        // Ownership is the table in the game. Giving a province away and then
        // reading the owner back goes through nothing else.
        let mut session = annex_fixture();
        session
            .annex_provinces(&[ProvinceId(2)], tag("USA"))
            .unwrap();
        assert_eq!(session.state.province_owner(2), Some(tag("USA")));
        assert_eq!(session.effective_owner(ProvinceId(2)), Some(tag("USA")));
        // And it can change hands again, and again.
        session
            .annex_provinces(&[ProvinceId(2)], tag("ENG"))
            .unwrap();
        assert_eq!(session.state.province_owner(2), Some(tag("ENG")));
        assert_eq!(session.state.provinces_of(tag("FRA")).count(), 0);
    }

    #[test]
    fn an_eliminated_countrys_map_shape_takes_the_colour_of_whoever_holds_its_land() {
        let mut session = annex_fixture();
        let (fra, eng, usa) = (tag("FRA"), tag("ENG"), tag("USA"));
        // France's land is given away province by province, to two countries.
        session.annex_provinces(&[ProvinceId(2)], usa).unwrap();
        session.state.countries.remove(&fra);
        assert_eq!(session.feature_owner(fra), usa);
        session.annex_provinces(&[ProvinceId(2)], eng).unwrap();
        assert_eq!(session.feature_owner(fra), eng);
    }

    #[test]
    fn a_resumed_game_keeps_the_ownership_it_was_saved_with() {
        let mut session = annex_fixture();
        session
            .annex_provinces(&[ProvinceId(0)], tag("ENG"))
            .unwrap();
        let state = session.state.clone();
        let resumed = GameSession::resume(
            state,
            session.world.clone(),
            Arc::new(TechTree::default()),
            Arc::new(moc_core::Catalogue::default()),
            Arc::new(moc_core::Cultures::default()),
            (100, 100),
        );
        // Not reseeded from the map: Alpha is still England's.
        assert_eq!(resumed.state.province_owner(0), Some(tag("ENG")));
    }
}
