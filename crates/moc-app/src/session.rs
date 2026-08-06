//! A game in progress: simulation state, the loaded world and the view onto it.

use std::collections::BTreeSet;
use std::sync::Arc;

use moc_core::{Color, CountryTag, GameState, ScenarioId, StartingLevels, TechTree};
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
}

impl MapMode {
    /// The modes shown in the map mode switcher, in order.
    pub const ALL: [MapMode; 6] = [
        MapMode::Blank,
        MapMode::Political,
        MapMode::Province,
        MapMode::State,
        MapMode::Region,
        MapMode::Continent,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MapMode::Blank => "Terrain",
            MapMode::Political => "Political",
            MapMode::Province => "Provinces",
            MapMode::State => "States",
            MapMode::Region => "Regions",
            MapMode::Continent => "Continents",
        }
    }

    /// Whether this mode draws the province overlay.
    pub fn uses_overlay(self) -> bool {
        matches!(
            self,
            MapMode::Province | MapMode::State | MapMode::Region | MapMode::Continent
        )
    }
}

/// Everything belonging to one running campaign.
pub struct GameSession {
    pub state: GameState,
    pub world: Arc<WorldMap>,
    /// The technology tree this campaign runs against.
    ///
    /// Shared rather than owned because it is rules and not state: every
    /// campaign in a session reads the same tree, and none of them may change
    /// it.
    pub tech: Arc<TechTree>,
    pub camera: Camera2d,
    pub map_mode: MapMode,
    /// Name the campaign was last saved under, used to prefill the save dialog.
    pub save_name: String,
    /// Province the player last clicked, if any.
    pub selected: Option<ProvinceId>,
    /// Set when the base map's colours no longer match the state.
    colors_dirty: bool,
    /// The same, for the province overlay. Kept separate because the two are
    /// synced by different calls, and one flag would let whichever ran first
    /// clear it before the other had looked.
    province_colors_dirty: bool,
    /// Set once at session creation, then never again: whether disputed
    /// countries are merged does not change mid-campaign, so the border
    /// geometry only ever needs pushing to the renderer the first frame.
    borders_dirty: bool,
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
        levels: &StartingLevels,
        viewport: (u32, u32),
    ) -> Self {
        let mut state = GameState::new(scenario);
        // Set before seeding: the map folds disputed countries into their
        // claimants while seeding, so it must already know which way this
        // campaign wants them.
        state.disputed_countries_enabled = enable_disputed_countries;
        world.seed(&mut state);
        state.seed_technology(&tech, levels);
        state.player = player;
        state.end_date_disabled = disable_end_date;

        let mut session = Self::new(state, world, tech, viewport);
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
        viewport: (u32, u32),
    ) -> Self {
        Self::new(state, world, tech, viewport)
    }

    fn new(
        state: GameState,
        world: Arc<WorldMap>,
        tech: Arc<TechTree>,
        viewport: (u32, u32),
    ) -> Self {
        let camera = Camera2d::new(world.geometry.bounds, viewport.0, viewport.1);
        let save_name = default_save_name(&state_summary(&state));
        Self {
            state,
            world,
            tech,
            camera,
            map_mode: MapMode::default(),
            save_name,
            selected: None,
            colors_dirty: true,
            province_colors_dirty: true,
            borders_dirty: true,
        }
    }

    /// Advances the simulation by the elapsed real time.
    pub fn update(&mut self, delta_seconds: f64) {
        let days = self.state.update(delta_seconds, &self.tech);
        if days > 0 && self.map_mode == MapMode::Political {
            self.province_colors_dirty = true;
            // Political colours will follow border changes once the simulation
            // can change them; re-applying on a day boundary is cheap because
            // the renderer only uploads what actually differs.
            self.colors_dirty = true;
        }
    }

    pub fn set_map_mode(&mut self, mode: MapMode) {
        if self.map_mode != mode {
            self.map_mode = mode;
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

    /// Marks the province overlay for recolouring on the next frame.
    ///
    /// For a caller that changes what should be highlighted without going
    /// through this session's own state, the same way selecting a province or
    /// switching map mode already does internally. The debug console's
    /// province selector is the one example today.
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
        Some(SelectionDetails {
            province: id,
            name: self.province_name(id)?,
            original: self.original_province_name(id)?,
            renamed: self.is_renamed(id),
            state: &state.name,
            country: state.country.as_deref(),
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
        })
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
            country: state
                .and_then(|state| state.country.as_deref())
                .map(|country| totals.country(country)),
            world: self.state.world_population(),
        }
    }

    /// Clears the selection, closing the sidebar.
    pub fn clear_selection(&mut self) {
        if self.selected.is_some() {
            self.selected = None;
            self.province_colors_dirty = true;
        }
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
        if !self.province_colors_dirty || !visible {
            return;
        }
        self.province_colors_dirty = false;
        let Some(provinces) = self.world.provinces.as_ref() else {
            return;
        };
        let hierarchy = &provinces.hierarchy;

        for province in hierarchy.provinces() {
            let color = if let Some(picked) = highlight {
                if picked.contains(&province.id) {
                    TOOL_SELECTED
                } else {
                    TOOL_NEUTRAL
                }
            } else if Some(province.id) == self.selected {
                Color([255, 244, 214])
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
    /// the same country — the seam a merged disputed country leaves behind —
    /// the one time this campaign needs it.
    ///
    /// The renderer already has the map's full, unfiltered border set from
    /// when the world was loaded, which is exactly right when disputed
    /// countries are enabled — so there is nothing to push in that case.
    pub fn sync_borders(&mut self, map: &mut MapRenderer, gpu: &GpuContext) {
        if !self.borders_dirty {
            return;
        }
        self.borders_dirty = false;

        if self.state.disputed_countries_enabled {
            return;
        }

        let hidden = self
            .world
            .hidden_borders(self.state.disputed_countries_enabled);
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
            | MapMode::Continent => map.reset_feature_colors(),
            MapMode::Political => {
                let land = map.style().land;
                let player_country = self.state.player_country();
                for (index, tag) in self.world.feature_tags.iter().enumerate() {
                    // A disputed country not present in `state.countries` was
                    // folded into its claimant at seeding; its territory reads
                    // as the claimant's colour rather than empty land.
                    let country = self.state.country(*tag).or_else(|| {
                        crate::world::claimant_of(*tag)
                            .and_then(|claimant| self.state.country(claimant))
                    });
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
    pub region: &'a str,
    pub continent: &'a str,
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
        assert_eq!(MapMode::ALL.len(), 6);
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
        ] {
            assert!(
                mode.uses_overlay(),
                "{} should use the overlay",
                mode.label()
            );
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
}
