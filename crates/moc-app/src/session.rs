//! A game in progress: simulation state, the loaded world and the view onto it.

use std::sync::Arc;

use moc_core::{Color, CountryTag, GameState, ScenarioId};
use moc_render::{Camera2d, MapRenderer};

use crate::world::WorldMap;

/// How the map colours its land.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MapMode {
    /// Uniform land colour — the plain world map, with no gameplay overlay.
    #[default]
    Blank,
    /// One colour per country.
    Political,
}

impl MapMode {
    pub fn label(self) -> &'static str {
        match self {
            MapMode::Blank => "Terrain",
            MapMode::Political => "Political",
        }
    }
}

/// Everything belonging to one running campaign.
pub struct GameSession {
    pub state: GameState,
    pub world: Arc<WorldMap>,
    pub camera: Camera2d,
    pub map_mode: MapMode,
    /// Name the campaign was last saved under, used to prefill the save dialog.
    pub save_name: String,
    /// Set when the map's colours no longer match the state.
    colors_dirty: bool,
}

impl GameSession {
    /// Starts a new campaign from a scenario.
    pub fn start(
        scenario: ScenarioId,
        player: Option<CountryTag>,
        world: Arc<WorldMap>,
        viewport: (u32, u32),
    ) -> Self {
        let mut state = GameState::new(scenario);
        world.seed(&mut state);

        if scenario == ScenarioId::GrandCampaign1836 {
            // The map's population figures are present-day estimates. Carrying
            // them into 1836 would be worse than having no figure at all, so
            // they are cleared until historical data exists.
            for country in state.countries.values_mut() {
                country.population = 0;
            }
        }

        state.player = player;

        let mut session = Self::new(state, world, viewport);
        // Open on the player's country when there is one, otherwise the world.
        if let Some(tag) = player {
            session.focus_on_country(tag);
        }
        session
    }

    /// Resumes a campaign from a loaded save.
    pub fn resume(state: GameState, world: Arc<WorldMap>, viewport: (u32, u32)) -> Self {
        Self::new(state, world, viewport)
    }

    fn new(state: GameState, world: Arc<WorldMap>, viewport: (u32, u32)) -> Self {
        let camera = Camera2d::new(world.geometry.bounds, viewport.0, viewport.1);
        let save_name = default_save_name(&state_summary(&state));
        Self {
            state,
            world,
            camera,
            map_mode: MapMode::default(),
            save_name,
            colors_dirty: true,
        }
    }

    /// Advances the simulation by the elapsed real time.
    pub fn update(&mut self, delta_seconds: f64) {
        let days = self.state.update(delta_seconds);
        if days > 0 && self.map_mode == MapMode::Political {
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
        }
    }

    /// Frames the camera on a country.
    pub fn focus_on_country(&mut self, tag: CountryTag) {
        if let Some(index) = self.world.feature_of(tag) {
            let bounds = self.world.geometry.features[index].bounds;
            self.camera.focus_on(bounds);
        }
    }

    /// Pushes the current map colours to the renderer if anything changed.
    pub fn sync_map_colors(&mut self, map: &mut MapRenderer) {
        if !self.colors_dirty {
            return;
        }

        match self.map_mode {
            MapMode::Blank => map.reset_feature_colors(),
            MapMode::Political => {
                let land = map.style().land;
                for (index, tag) in self.world.feature_tags.iter().enumerate() {
                    let color = self
                        .state
                        .country(*tag)
                        .map_or(land, |country| country.color);
                    map.set_feature_color(index, color);
                }
                // The player's own country is lightened so it stands out from
                // its neighbours without needing a separate highlight pass.
                if let Some(tag) = self.state.player
                    && let Some(index) = self.world.feature_of(tag)
                    && let Some(country) = self.state.country(tag)
                {
                    map.set_feature_color(index, lighten(country.color, 0.45));
                }
            }
        }
        self.colors_dirty = false;
    }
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
    }
}
