//! The state overlay: every province coloured by the state it belongs to.
//!
//! The raster shows each province in its own identity colour, which says nothing
//! about which state it is in. This draws a second layer over it, one colour per
//! state, so a province in the wrong state, or in none, stands out at a glance.
//! Provinces with no state, or a state key that is not in `states.csv`, are
//! hot pink, because those are the ones that need fixing. Water provinces with
//! no state are left clear: they are not meant to have one.
//!
//! Three views:
//!
//! - **All states**, one colour each.
//! - **Active state only**, which brightens one state and dims everything else, as
//!   a filter to see exactly where it is.
//! - **Unassigned only**, the provinces still needing a state.
//!
//! Colours come from a hash of the state's key, so a state keeps its colour
//! across sessions and between machines without any file saying what it is.
//!
//! The overlay is rendered from the raster and a table of province colours, and
//! painting, filling, undoing or re-assigning a state re-renders only the
//! pixels that changed, so it stays live while editing rather than needing a
//! rebuild.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use eframe::egui;

use crate::content::{self, Province};

/// Provinces that still need a state.
pub const UNASSIGNED: [u8; 4] = [255, 0, 200, 255];
/// Everything that is not the point of the current view.
const DIM: [u8; 4] = [0, 0, 0, 150];
const CLEAR: [u8; 4] = [0, 0, 0, 0];

/// The most batches of reassignments kept for undo.
const MAX_UNDO: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    AllStates,
    ActiveOnly,
    UnassignedOnly,
}

/// A state's colour, stable for its key.
pub fn state_color(key: &str) -> [u8; 3] {
    // FNV-1a, so the colour never depends on the standard library's hasher.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in key.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let hue = (hash % 360) as f32 / 360.0;
    let saturation = 0.50 + ((hash >> 12) % 35) as f32 / 100.0;
    let value = 0.72 + ((hash >> 20) % 24) as f32 / 100.0;
    egui::epaint::Hsva::new(hue, saturation, value, 1.0).to_srgb()
}

fn rgba(color: [u8; 3]) -> [u8; 4] {
    [color[0], color[1], color[2], 255]
}

fn key(rgb: [u8; 3]) -> u32 {
    u32::from(rgb[0]) << 16 | u32::from(rgb[1]) << 8 | u32::from(rgb[2])
}

/// How one province looks in a view.
pub fn province_color(
    province: &Province,
    known: &dyn Fn(&str) -> bool,
    mode: ViewMode,
    active: &str,
) -> [u8; 4] {
    let valid = !province.state.is_empty() && known(&province.state);
    if !valid && province.water && province.state.is_empty() {
        return CLEAR;
    }
    match mode {
        ViewMode::AllStates => {
            if valid {
                rgba(state_color(&province.state))
            } else {
                UNASSIGNED
            }
        }
        ViewMode::ActiveOnly => {
            if valid && province.state == active {
                rgba(state_color(&province.state))
            } else {
                DIM
            }
        }
        ViewMode::UnassignedOnly => {
            if valid {
                DIM
            } else {
                UNASSIGNED
            }
        }
    }
}

/// Province colours by raster colour, plus what a colour nobody defined gets.
#[derive(Default)]
struct Lookup {
    map: HashMap<u32, [u8; 4]>,
    fallback: [u8; 4],
}

fn build_lookup(
    provinces: &[Province],
    known: &dyn Fn(&str) -> bool,
    mode: ViewMode,
    active: &str,
) -> Lookup {
    let mut map = HashMap::with_capacity(provinces.len());
    for province in provinces {
        if let Some(rgb) = content::hex_to_rgb(&province.hex) {
            map.insert(key(rgb), province_color(province, known, mode, active));
        }
    }
    // A colour painted but not yet a province has no state either.
    let fallback = match mode {
        ViewMode::ActiveOnly => DIM,
        _ => UNASSIGNED,
    };
    Lookup { map, fallback }
}

/// RGBA bytes for a rectangle of the raster, both corners inclusive. Pure black
/// is "no province" and stays clear.
fn render_region(
    raster: &image::RgbImage,
    lookup: &Lookup,
    x_min: u32,
    y_min: u32,
    x_max: u32,
    y_max: u32,
) -> Vec<u8> {
    let width = (x_max - x_min + 1) as usize;
    let height = (y_max - y_min + 1) as usize;
    let mut bytes = Vec::with_capacity(width * height * 4);
    // Neighbouring pixels are nearly always one province, so remember the last.
    let mut last: Option<(u32, [u8; 4])> = None;
    for y in y_min..=y_max {
        for x in x_min..=x_max {
            let rgb = raster.get_pixel(x, y).0;
            let packed = key(rgb);
            let color = match last {
                Some((previous, color)) if previous == packed => color,
                _ => {
                    let color = if packed == 0 {
                        CLEAR
                    } else {
                        lookup.map.get(&packed).copied().unwrap_or(lookup.fallback)
                    };
                    last = Some((packed, color));
                    color
                }
            };
            bytes.extend_from_slice(&color);
        }
    }
    bytes
}

/// The smallest rectangle holding every pixel of a colour, as
/// `(x_min, y_min, x_max, y_max)`.
pub fn province_bbox(raster: &image::RgbImage, rgb: [u8; 3]) -> Option<(u32, u32, u32, u32)> {
    let mut bounds: Option<(u32, u32, u32, u32)> = None;
    for (x, y, pixel) in raster.enumerate_pixels() {
        if pixel.0 == rgb {
            bounds = Some(match bounds {
                None => (x, y, x, y),
                Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
            });
        }
    }
    bounds
}

/// A fingerprint of everything the overlay depends on in the province list.
pub fn signature(provinces: &[Province]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for province in provinces {
        province.hex.hash(&mut hasher);
        province.state.hash(&mut hasher);
        province.water.hash(&mut hasher);
    }
    hasher.finish()
}

/// Everything the editor keeps for the overlay.
pub struct StateView {
    pub enabled: bool,
    pub mode: ViewMode,
    pub opacity: f32,
    /// The state the active-only view shows, and the one the Set state tool
    /// assigns.
    pub active: String,
    pub search: String,
    /// Batches of reassignments, `(province index, state before)`, newest last.
    pub undo: Vec<Vec<(usize, String)>>,
    texture: Option<egui::TextureHandle>,
    lookup: Lookup,
    signature: u64,
    /// The lookup no longer matches the view settings; rebuild everything.
    pub dirty: bool,
}

impl Default for StateView {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: ViewMode::AllStates,
            opacity: 0.65,
            active: String::new(),
            search: String::new(),
            undo: Vec::new(),
            texture: None,
            lookup: Lookup::default(),
            signature: 0,
            dirty: true,
        }
    }
}

impl StateView {
    pub fn texture(&self) -> Option<&egui::TextureHandle> {
        self.texture.as_ref()
    }

    pub fn push_undo(&mut self, batch: Vec<(usize, String)>) {
        if batch.is_empty() {
            return;
        }
        self.undo.push(batch);
        if self.undo.len() > MAX_UNDO {
            self.undo.remove(0);
        }
    }

    /// Brings the overlay up to date: a full rebuild when the settings or the
    /// province list changed, which waits while a text field is being typed in
    /// so a state key being edited does not rebuild on every keystroke.
    pub fn sync(
        &mut self,
        ctx: &egui::Context,
        raster: &image::RgbImage,
        provinces: &[Province],
        known: &dyn Fn(&str) -> bool,
    ) {
        if !self.enabled {
            return;
        }
        let current = signature(provinces);
        let stale = self.dirty || self.texture.is_none();
        let edited = current != self.signature && !ctx.egui_wants_keyboard_input();
        if !(stale || edited) {
            return;
        }
        self.lookup = build_lookup(provinces, known, self.mode, &self.active);
        self.signature = current;
        self.dirty = false;
        let bytes = render_region(
            raster,
            &self.lookup,
            0,
            0,
            raster.width() - 1,
            raster.height() - 1,
        );
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [raster.width() as usize, raster.height() as usize],
            &bytes,
        );
        match &mut self.texture {
            Some(texture) => texture.set(image, egui::TextureOptions::NEAREST),
            None => {
                self.texture =
                    Some(ctx.load_texture("state-overlay", image, egui::TextureOptions::NEAREST));
            }
        }
    }

    /// Re-renders a rectangle after the raster changed under it.
    pub fn refresh_region(&mut self, raster: &image::RgbImage, bounds: (u32, u32, u32, u32)) {
        let Some(texture) = &mut self.texture else {
            return;
        };
        let (x_min, y_min, x_max, y_max) = bounds;
        let bytes = render_region(raster, &self.lookup, x_min, y_min, x_max, y_max);
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [(x_max - x_min + 1) as usize, (y_max - y_min + 1) as usize],
            &bytes,
        );
        texture.set_partial(
            [x_min as usize, y_min as usize],
            image,
            egui::TextureOptions::NEAREST,
        );
    }

    /// Recolours one province after its state changed, touching only its pixels.
    pub fn update_province(
        &mut self,
        province: &Province,
        known: &dyn Fn(&str) -> bool,
        raster: &image::RgbImage,
        provinces: &[Province],
    ) {
        let Some(rgb) = content::hex_to_rgb(&province.hex) else {
            return;
        };
        self.lookup.map.insert(
            key(rgb),
            province_color(province, known, self.mode, &self.active),
        );
        self.signature = signature(provinces);
        if let Some(bounds) = province_bbox(raster, rgb) {
            self.refresh_region(raster, bounds);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn province(hex: &str, state: &str, water: bool) -> Province {
        Province {
            state: state.to_owned(),
            water,
            ..Province::blank(hex.to_owned())
        }
    }

    fn known(key: &str) -> bool {
        key.starts_with("usa_")
    }

    #[test]
    fn a_state_keeps_its_colour_and_states_differ() {
        assert_eq!(state_color("usa_ohio"), state_color("usa_ohio"));
        assert_ne!(state_color("usa_ohio"), state_color("usa_texas"));
        let keys = ["usa_ohio", "usa_texas", "usa_maine", "usa_utah", "usa_iowa"];
        let colors: std::collections::HashSet<_> =
            keys.iter().map(|key| state_color(key)).collect();
        assert_eq!(colors.len(), keys.len());
        // Hot pink is reserved for the provinces that need fixing.
        for key in keys {
            let [r, g, b] = state_color(key);
            assert!(!(r > 240 && g < 30 && b > 170), "{key} looks unassigned");
        }
    }

    #[test]
    fn provinces_with_no_valid_state_are_flagged_but_stateless_water_is_not() {
        let all = ViewMode::AllStates;
        let ok = province("000001", "usa_ohio", false);
        assert_eq!(
            province_color(&ok, &known, all, ""),
            rgba(state_color("usa_ohio"))
        );
        assert_eq!(
            province_color(&province("000002", "", false), &known, all, ""),
            UNASSIGNED
        );
        assert_eq!(
            province_color(&province("000003", "mars_olympus", false), &known, all, ""),
            UNASSIGNED,
            "a key states.csv does not have is as bad as none"
        );
        assert_eq!(
            province_color(&province("000004", "", true), &known, all, ""),
            CLEAR,
            "open water is not meant to have a state"
        );
    }

    #[test]
    fn the_filters_dim_everything_but_their_subject() {
        let ohio = province("000001", "usa_ohio", false);
        let texas = province("000002", "usa_texas", false);
        let none = province("000003", "", false);
        let only = ViewMode::ActiveOnly;
        assert_eq!(
            province_color(&ohio, &known, only, "usa_ohio"),
            rgba(state_color("usa_ohio"))
        );
        assert_eq!(province_color(&texas, &known, only, "usa_ohio"), DIM);
        assert_eq!(province_color(&none, &known, only, "usa_ohio"), DIM);
        let unassigned = ViewMode::UnassignedOnly;
        assert_eq!(province_color(&none, &known, unassigned, ""), UNASSIGNED);
        assert_eq!(province_color(&ohio, &known, unassigned, ""), DIM);
    }

    #[test]
    fn rendering_colours_provinces_clears_black_and_flags_undefined_colours() {
        let mut raster = image::RgbImage::new(3, 1);
        raster.put_pixel(0, 0, image::Rgb([0, 0, 1]));
        raster.put_pixel(1, 0, image::Rgb([0, 0, 0]));
        raster.put_pixel(2, 0, image::Rgb([9, 9, 9]));
        let provinces = [province("000001", "usa_ohio", false)];
        let lookup = build_lookup(&provinces, &known, ViewMode::AllStates, "");
        let bytes = render_region(&raster, &lookup, 0, 0, 2, 0);
        assert_eq!(&bytes[0..4], &rgba(state_color("usa_ohio")));
        assert_eq!(&bytes[4..8], &CLEAR, "pure black is no province");
        assert_eq!(
            &bytes[8..12],
            &UNASSIGNED,
            "a colour with no province has no state"
        );
        // A sub-rectangle renders the same pixels.
        assert_eq!(render_region(&raster, &lookup, 2, 0, 2, 0), &bytes[8..12]);
    }

    #[test]
    fn a_provinces_bbox_covers_all_its_pixels() {
        let mut raster = image::RgbImage::new(6, 5);
        for (x, y) in [(1, 1), (4, 3), (2, 4)] {
            raster.put_pixel(x, y, image::Rgb([7, 7, 7]));
        }
        assert_eq!(province_bbox(&raster, [7, 7, 7]), Some((1, 1, 4, 4)));
        assert_eq!(province_bbox(&raster, [8, 8, 8]), None);
    }

    #[test]
    fn the_signature_notices_a_state_change_and_nothing_else() {
        let mut provinces = vec![province("000001", "usa_ohio", false)];
        let before = signature(&provinces);
        provinces[0].name = "Renamed".to_owned();
        assert_eq!(
            signature(&provinces),
            before,
            "a name does not affect the overlay"
        );
        provinces[0].state = "usa_texas".to_owned();
        assert_ne!(signature(&provinces), before);
    }

    #[test]
    fn updating_one_province_changes_only_its_colour_in_the_lookup() {
        let mut view = StateView::default();
        let mut provinces = vec![
            province("000001", "usa_ohio", false),
            province("000002", "usa_ohio", false),
        ];
        view.lookup = build_lookup(&provinces, &known, ViewMode::AllStates, "");
        let mut raster = image::RgbImage::new(2, 1);
        raster.put_pixel(0, 0, image::Rgb([0, 0, 1]));
        raster.put_pixel(1, 0, image::Rgb([0, 0, 2]));
        provinces[0].state = "usa_texas".to_owned();
        let changed = provinces[0].clone();
        view.update_province(&changed, &known, &raster, &provinces);
        let bytes = render_region(&raster, &view.lookup, 0, 0, 1, 0);
        assert_eq!(&bytes[0..4], &rgba(state_color("usa_texas")));
        assert_eq!(
            &bytes[4..8],
            &rgba(state_color("usa_ohio")),
            "the neighbour is untouched"
        );
        assert_eq!(
            view.signature,
            signature(&provinces),
            "no full rebuild is wanted next"
        );
    }

    #[test]
    fn undo_batches_are_capped_and_empty_ones_ignored() {
        let mut view = StateView::default();
        view.push_undo(Vec::new());
        assert!(view.undo.is_empty());
        for index in 0..MAX_UNDO + 5 {
            view.push_undo(vec![(index, "usa_ohio".to_owned())]);
        }
        assert_eq!(view.undo.len(), MAX_UNDO);
        assert_eq!(view.undo[0][0].0, 5, "the oldest were dropped");
    }
}
