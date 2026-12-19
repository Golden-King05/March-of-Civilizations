//! Reference layers drawn under the province raster, to trace against.
//!
//! Four sources, one active at a time:
//!   Countries        — real-world coastlines and borders, rasterised once
//!                       from the same GeoJSON the game itself loads, in the
//!                       same equirectangular pixel space as `provinces.png`
//!                       — so it lines up with no scale or offset to guess at.
//!   State boundaries — this map's *own* state borders, traced from whatever
//!                       is currently painted and assigned in `states.csv`.
//!                       Nothing else makes these visible: two neighbouring
//!                       provinces get unrelated colours regardless of which
//!                       state either belongs to, so without this layer a
//!                       state line is invisible on the canvas.
//!   Satellite,       — live map tiles fetched from Esri over the network
//!   Labelled map       (see `crate::tiles`), so quality keeps up with zoom
//!                       the way a photo or a fixed-resolution rasterisation
//!                       cannot. These are drawn as many small quads rather
//!                       than the one `Layer` texture every other kind here
//!                       uses, so `EditorApp::canvas` handles them directly
//!                       rather than through `active_layer` below.
//!   Custom           — an arbitrary image, loaded from disk, with its own
//!                       scale and offset for whatever isn't already aligned.
//!
//! Countries and State boundaries line up with the province raster's own
//! width and height with no scale or offset needed, because both are
//! rasterised at that exact size. Custom is the only kind here that needs a
//! scale and offset control, since an arbitrary reference image is not
//! guaranteed to already be aligned.

use std::collections::HashMap;
use std::path::Path;

use eframe::egui;

use crate::content::{self, Content};
use crate::tiles::{TileCache, TileSource};

const TRANSPARENT: image::Rgba<u8> = image::Rgba([0, 0, 0, 0]);
const COUNTRY_LINE: image::Rgba<u8> = image::Rgba([255, 0, 220, 255]);
const STATE_LINE: image::Rgba<u8> = image::Rgba([0, 210, 255, 255]);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BaseMapKind {
    #[default]
    None,
    Countries,
    StateBoundaries,
    Satellite,
    Labelled,
    /// Shaded relief: mountains and valleys.
    Relief,
    /// A topographic map: relief, rivers, forests and names.
    Topographic,
    Custom,
}

impl BaseMapKind {
    /// The live tile service this base map reads, if it is one of those.
    pub fn tile_source(self) -> Option<TileSource> {
        match self {
            BaseMapKind::Satellite => Some(TileSource::Satellite),
            BaseMapKind::Labelled => Some(TileSource::Labelled),
            BaseMapKind::Relief => Some(TileSource::Relief),
            BaseMapKind::Topographic => Some(TileSource::Topographic),
            _ => None,
        }
    }
}

pub struct Layer {
    pub texture: egui::TextureHandle,
    pub opacity: f32,
}

pub struct BaseMaps {
    pub active: BaseMapKind,
    pub countries: Option<Layer>,
    /// Set on a failed load, so a missing or unparsable GeoJSON file is
    /// reported once rather than re-read and re-reported every frame the
    /// Countries layer stays selected.
    pub countries_error: Option<String>,
    pub state_boundaries: Option<Layer>,
    /// Shared by both live tile layers — `TileId` already carries which
    /// source a tile came from, so one cache safely serves both without
    /// their tiles colliding.
    pub tiles: TileCache,
    pub tile_opacity: f32,
    pub custom: Option<Layer>,
    pub custom_offset: egui::Vec2,
    pub custom_scale: f32,
}

impl Default for BaseMaps {
    fn default() -> Self {
        BaseMaps {
            active: BaseMapKind::None,
            countries: None,
            countries_error: None,
            state_boundaries: None,
            tiles: TileCache::default(),
            tile_opacity: 0.85,
            custom: None,
            custom_offset: egui::Vec2::ZERO,
            custom_scale: 1.0,
        }
    }
}

impl BaseMaps {
    /// Builds the country-outline layer if it is not already loaded, and has
    /// not already failed to load this session.
    ///
    /// The countries file sits right beside `provinces.png` — it is the same
    /// `assets/map/ne_10m_admin_0_countries.geojson` the game loads at
    /// startup, so no separate download or reference image is needed.
    pub fn ensure_countries(
        &mut self,
        ctx: &egui::Context,
        map_dir: &Path,
        width: u32,
        height: u32,
    ) {
        if self.countries.is_some() || self.countries_error.is_some() {
            return;
        }
        let path = map_dir.join("ne_10m_admin_0_countries.geojson");
        let source = moc_geo::GeoJsonSource::natural_earth_countries(&path);
        match moc_geo::FeatureSource::load(&source) {
            Ok(features) => {
                let image = rasterize_country_lines(&features, width, height);
                let texture = ctx.load_texture(
                    "basemap-countries",
                    to_color_image(&image),
                    egui::TextureOptions::LINEAR,
                );
                self.countries = Some(Layer {
                    texture,
                    opacity: 0.6,
                });
            }
            Err(error) => self.countries_error = Some(error.to_string()),
        }
    }

    /// (Re)builds the state-boundary layer from whatever is currently
    /// painted and assigned. Not automatic — repainting the map is exactly
    /// what makes this layer go stale, so rebuilding it is a deliberate,
    /// on-demand action rather than something to redo on every stroke.
    pub fn rebuild_state_boundaries(
        &mut self,
        ctx: &egui::Context,
        content: &Content,
        raster: &image::RgbImage,
    ) {
        let opacity = self
            .state_boundaries
            .as_ref()
            .map_or(0.8, |layer| layer.opacity);
        let image = rasterize_state_boundaries(content, raster);
        let texture = ctx.load_texture(
            "basemap-states",
            to_color_image(&image),
            egui::TextureOptions::LINEAR,
        );
        self.state_boundaries = Some(Layer { texture, opacity });
    }

    pub fn load_custom(&mut self, ctx: &egui::Context, path: &Path) -> anyhow::Result<()> {
        let rgba = image::open(path)?.to_rgba8();
        let texture = ctx.load_texture(
            "basemap-custom",
            to_color_image(&rgba),
            egui::TextureOptions::LINEAR,
        );
        self.custom = Some(Layer {
            texture,
            opacity: 0.5,
        });
        self.custom_offset = egui::Vec2::ZERO;
        self.custom_scale = 1.0;
        Ok(())
    }

    /// The single stretched-texture layers only — `Satellite` and
    /// `Labelled` are drawn tile-by-tile instead, straight from `self.tiles`
    /// in `EditorApp::canvas`, since a live tile layer has no one texture to
    /// return here.
    pub fn active_layer(&self) -> Option<&Layer> {
        match self.active {
            BaseMapKind::None
            | BaseMapKind::Satellite
            | BaseMapKind::Labelled
            | BaseMapKind::Relief
            | BaseMapKind::Topographic => None,
            BaseMapKind::Countries => self.countries.as_ref(),
            BaseMapKind::StateBoundaries => self.state_boundaries.as_ref(),
            BaseMapKind::Custom => self.custom.as_ref(),
        }
    }
}

/// Longitude/latitude, equirectangular, straight onto a raster the same
/// shape as `provinces.png` — `moc_geo::Equirectangular` is exactly the
/// identity on degrees, so this is that same mapping written out in pixels
/// rather than pulled in through the trait, since only this one conversion
/// is needed here.
fn project_to_pixel(lon: f64, lat: f64, width: u32, height: u32) -> (f32, f32) {
    let x = ((lon + 180.0) / 360.0 * width as f64) as f32;
    let y = ((90.0 - lat) / 180.0 * height as f64) as f32;
    (x, y)
}

fn rasterize_country_lines(
    features: &[moc_geo::Feature],
    width: u32,
    height: u32,
) -> image::RgbaImage {
    let mut image = image::RgbaImage::from_pixel(width, height, TRANSPARENT);
    for feature in features {
        for polygon in &feature.polygons {
            draw_ring(&mut image, &polygon.exterior, COUNTRY_LINE);
            for hole in &polygon.holes {
                draw_ring(&mut image, hole, COUNTRY_LINE);
            }
        }
    }
    image
}

fn draw_ring(image: &mut image::RgbaImage, ring: &[[f64; 2]], color: image::Rgba<u8>) {
    if ring.len() < 2 {
        return;
    }
    let (width, height) = (image.width(), image.height());
    let to_pixel = |[lon, lat]: [f64; 2]| project_to_pixel(lon, lat, width, height);

    let mut previous = to_pixel(ring[0]);
    for &point in ring.iter().skip(1).chain(std::iter::once(&ring[0])) {
        let current = to_pixel(point);
        // A ring that jumps more than half the world in one step crossed the
        // antimeridian in the source data rather than actually running across
        // the Pacific, so it is a seam to skip rather than a line to draw.
        if (current.0 - previous.0).abs() < width as f32 / 2.0 {
            draw_line(image, previous, current, color);
        }
        previous = current;
    }
}

/// Bresenham's line algorithm, clipped to the image bounds as it goes rather
/// than requiring the caller to clip first.
fn draw_line(
    image: &mut image::RgbaImage,
    (x0, y0): (f32, f32),
    (x1, y1): (f32, f32),
    color: image::Rgba<u8>,
) {
    let (width, height) = (image.width() as i64, image.height() as i64);
    let (mut x0, mut y0, x1, y1) = (
        x0.round() as i64,
        y0.round() as i64,
        x1.round() as i64,
        y1.round() as i64,
    );
    let dx = (x1 - x0).abs();
    let dy = -(y1 - y0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut error = dx + dy;
    loop {
        if x0 >= 0 && x0 < width && y0 >= 0 && y0 < height {
            image.put_pixel(x0 as u32, y0 as u32, color);
        }
        if x0 == x1 && y0 == y1 {
            break;
        }
        let doubled = 2 * error;
        if doubled >= dy {
            error += dy;
            x0 += sx;
        }
        if doubled <= dx {
            error += dx;
            y0 += sy;
        }
    }
}

/// One state id per province colour, then a boundary wherever two
/// horizontally or vertically adjacent pixels resolve to different ids.
/// A 24-bit lookup table rather than a hashmap keyed by hex string, the same
/// trick `moc_map::bitmap` uses, because this runs once per pixel of an
/// 8192x4096 raster and a string allocation per pixel would make "rebuild"
/// noticeably slow.
fn rasterize_state_boundaries(content: &Content, raster: &image::RgbImage) -> image::RgbaImage {
    const UNKNOWN: u32 = u32::MAX;
    let (width, height) = (raster.width(), raster.height());

    let mut state_ids: HashMap<&str, u32> = HashMap::new();
    let mut color_to_state = vec![UNKNOWN; 1 << 24];
    for province in &content.provinces {
        let Some(rgb) = content::hex_to_rgb(&province.hex) else {
            continue;
        };
        let next_id = state_ids.len() as u32;
        let id = *state_ids.entry(province.state.as_str()).or_insert(next_id);
        color_to_state[content::color_key(rgb) as usize] = id;
    }

    let ids: Vec<u32> = raster
        .pixels()
        .map(|pixel| color_to_state[content::color_key(pixel.0) as usize])
        .collect();

    let mut image = image::RgbaImage::from_pixel(width, height, TRANSPARENT);
    for y in 0..height {
        let row = (y * width) as usize;
        for x in 0..width {
            let here = ids[row + x as usize];
            if here == UNKNOWN {
                continue;
            }
            if x + 1 < width {
                let right = ids[row + x as usize + 1];
                if right != UNKNOWN && right != here {
                    image.put_pixel(x, y, STATE_LINE);
                    image.put_pixel(x + 1, y, STATE_LINE);
                }
            }
            if y + 1 < height {
                let below = ids[row + width as usize + x as usize];
                if below != UNKNOWN && below != here {
                    image.put_pixel(x, y, STATE_LINE);
                    image.put_pixel(x, y + 1, STATE_LINE);
                }
            }
        }
    }
    image
}

fn to_color_image(image: &image::RgbaImage) -> egui::ColorImage {
    let size = [image.width() as usize, image.height() as usize];
    egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::Province;

    fn province(hex: &str, state: &str) -> Province {
        Province {
            hex: hex.to_owned(),
            name: String::new(),
            state: state.to_owned(),
            water: false,
            pop_1836: 0,
            pop_2016: 0,
            land: 0,
            coast_km: 0,
            marine: 0,
            wilderness: 0,
            deposits: Vec::new(),
            peoples: Vec::new(),
            climate: String::new(),
            arable: 0.0,
            crops: String::new(),
            pastures: String::new(),
            game: String::new(),
        }
    }

    #[test]
    fn a_state_boundary_is_drawn_between_provinces_in_different_states() {
        let mut content = Content::default();
        content.provinces.push(province("FF0000", "alpha"));
        content.provinces.push(province("00FF00", "beta"));
        let mut raster = image::RgbImage::new(2, 1);
        raster.put_pixel(0, 0, image::Rgb([0xFF, 0, 0]));
        raster.put_pixel(1, 0, image::Rgb([0, 0xFF, 0]));

        let boundaries = rasterize_state_boundaries(&content, &raster);
        assert_eq!(*boundaries.get_pixel(0, 0), STATE_LINE);
        assert_eq!(*boundaries.get_pixel(1, 0), STATE_LINE);
    }

    #[test]
    fn no_boundary_between_two_provinces_in_the_same_state() {
        let mut content = Content::default();
        content.provinces.push(province("FF0000", "alpha"));
        content.provinces.push(province("00FF00", "alpha"));
        let mut raster = image::RgbImage::new(2, 1);
        raster.put_pixel(0, 0, image::Rgb([0xFF, 0, 0]));
        raster.put_pixel(1, 0, image::Rgb([0, 0xFF, 0]));

        let boundaries = rasterize_state_boundaries(&content, &raster);
        assert_eq!(*boundaries.get_pixel(0, 0), TRANSPARENT);
        assert_eq!(*boundaries.get_pixel(1, 0), TRANSPARENT);
    }

    #[test]
    fn two_unassigned_provinces_draw_no_boundary_between_them() {
        // Neither has a state yet, which must read as "the same as each
        // other" rather than each getting its own unique non-boundary.
        let mut content = Content::default();
        content.provinces.push(province("FF0000", ""));
        content.provinces.push(province("00FF00", ""));
        let mut raster = image::RgbImage::new(2, 1);
        raster.put_pixel(0, 0, image::Rgb([0xFF, 0, 0]));
        raster.put_pixel(1, 0, image::Rgb([0, 0xFF, 0]));

        let boundaries = rasterize_state_boundaries(&content, &raster);
        assert_eq!(*boundaries.get_pixel(0, 0), TRANSPARENT);
    }

    #[test]
    fn a_ring_that_jumps_the_antimeridian_is_not_joined_across_the_map() {
        let mut image = image::RgbaImage::from_pixel(360, 180, TRANSPARENT);
        // 179°E to -179°E is a one-degree hop across the seam, not a
        // 358-degree line drawn straight across the whole world.
        draw_ring(&mut image, &[[179.0, 0.0], [-179.0, 0.0]], COUNTRY_LINE);
        assert_eq!(*image.get_pixel(180, 90), TRANSPARENT);
    }

    #[test]
    fn a_ring_within_one_hemisphere_is_drawn() {
        let mut image = image::RgbaImage::from_pixel(360, 180, TRANSPARENT);
        draw_ring(&mut image, &[[-10.0, 0.0], [10.0, 0.0]], COUNTRY_LINE);
        // The equator at 0°E projects to the horizontal centre of the image.
        assert_eq!(*image.get_pixel(180, 90), COUNTRY_LINE);
    }
}
