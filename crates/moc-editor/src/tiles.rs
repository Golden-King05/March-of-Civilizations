//! Live map tiles fetched over the network, for the Satellite and Labelled
//! map base maps.
//!
//! Esri serves both from the same key-free ArcGIS REST tile endpoint every
//! JavaScript map library calls this same way — `World_Imagery` for aerial
//! photography, `World_Street_Map` for a labelled reference map with
//! English-first place names worldwide. Esri's endpoint is used for the
//! labelled map too, rather than OpenStreetMap's own tile servers, because
//! OSM's tile usage policy explicitly excludes this kind of embedded, bulk
//! use from a distributed application.
//!
//! A tile is a 256px square in Web Mercator, not this editor's plain
//! equirectangular projection — but Mercator's x depends only on longitude
//! and its y only on latitude, so a tile's fixed x/y edges land on an
//! axis-aligned longitude/latitude rectangle too. That rectangle is exactly
//! as axis-aligned in equirectangular pixels, so each tile can be drawn as
//! one stretched quad with `egui::Painter::image` — the same call every
//! other base map layer already uses to place itself, just once per visible
//! tile instead of once for the whole world.
//!
//! Fetches happen off the UI thread (`ehttp` spawns one thread per request
//! natively) and land in a shared cache; nothing here blocks painting. The
//! cache has no eviction — a single editing session is not going to pan
//! across the whole world at maximum zoom, so an unbounded cache is simpler
//! than an LRU for a problem that does not come up in practice.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use eframe::egui;

/// Every slippy-map tile provider, Esri included, serves 256px tiles.
const TILE_SIZE: f64 = 256.0;

/// A generous but real ceiling: Esri's own imagery runs out of resolution
/// well before this almost everywhere, and it keeps a runaway zoom from
/// computing an ever-larger tile grid.
const MAX_ZOOM: i32 = 19;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TileSource {
    /// Esri World Imagery: satellite and aerial photography.
    Satellite,
    /// Esri World Street Map: a labelled reference map.
    Labelled,
    /// Esri World Shaded Relief: the land's mountains and valleys shaded in grey, to see where the ridges and
    /// valleys run when drawing a province along them.
    Relief,
    /// Esri World Topographic Map: the relief, the rivers, the forests and the names together.
    Topographic,
}

impl TileSource {
    fn service_name(self) -> &'static str {
        match self {
            TileSource::Satellite => "World_Imagery",
            TileSource::Labelled => "World_Street_Map",
            TileSource::Relief => "World_Shaded_Relief",
            TileSource::Topographic => "World_Topo_Map",
        }
    }

    fn url(self, z: i32, x: i64, y: i64) -> String {
        format!(
            "https://server.arcgisonline.com/ArcGIS/rest/services/{}/MapServer/tile/{z}/{y}/{x}",
            self.service_name()
        )
    }

    /// Esri's required attribution for this basemap, shown on the canvas
    /// whenever the corresponding layer is active.
    pub fn attribution(self) -> &'static str {
        match self {
            TileSource::Satellite => "Esri, Maxar, Earthstar Geographics, and the GIS community",
            TileSource::Labelled | TileSource::Topographic => "Esri and its data providers",
            TileSource::Relief => "Esri, USGS, NOAA",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct TileId {
    source: TileSource,
    z: i32,
    x: i64,
    y: i64,
}

enum TileState {
    Loading,
    /// Downloaded and decoded, but not yet turned into a GPU texture —
    /// uploading has to happen on the UI thread, so it waits here until
    /// `TileCache::get` is next called from there.
    Ready(image::RgbaImage),
    Uploaded(egui::TextureHandle),
    Failed,
}

/// A cache of fetched tiles, shared with the background threads that fill it
/// in. Cheap to clone — cloning shares the same underlying cache, which is
/// how a fetch's callback, running on its own thread, hands a finished tile
/// back to whichever `TileCache` the UI thread is holding.
#[derive(Default, Clone)]
pub struct TileCache {
    tiles: Arc<Mutex<HashMap<TileId, TileState>>>,
}

impl TileCache {
    /// Returns the tile's texture if one is ready, uploading a freshly
    /// downloaded image to the GPU if that is what's waiting, or kicking off
    /// a fetch if this tile has never been asked for before. Never blocks:
    /// a tile that isn't ready yet is simply not drawn this frame, the same
    /// way any other tiled map lets tiles pop in as they arrive.
    pub fn get(
        &self,
        ctx: &egui::Context,
        source: TileSource,
        z: i32,
        x: i64,
        y: i64,
    ) -> Option<egui::TextureHandle> {
        let id = TileId { source, z, x, y };
        let mut tiles = self.tiles.lock().unwrap();
        match tiles.remove(&id) {
            Some(TileState::Uploaded(texture)) => {
                tiles.insert(id, TileState::Uploaded(texture.clone()));
                Some(texture)
            }
            Some(TileState::Ready(image)) => {
                drop(tiles);
                let size = [image.width() as usize, image.height() as usize];
                let color_image = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
                let texture = ctx.load_texture(
                    format!("tile-{source:?}-{z}-{x}-{y}"),
                    color_image,
                    egui::TextureOptions::LINEAR,
                );
                self.tiles
                    .lock()
                    .unwrap()
                    .insert(id, TileState::Uploaded(texture.clone()));
                Some(texture)
            }
            Some(state @ (TileState::Loading | TileState::Failed)) => {
                tiles.insert(id, state);
                None
            }
            None => {
                tiles.insert(id, TileState::Loading);
                drop(tiles);
                self.request(ctx, id);
                None
            }
        }
    }

    fn request(&self, ctx: &egui::Context, id: TileId) {
        let url = id.source.url(id.z, id.x, id.y);
        let cache = self.tiles.clone();
        let ctx = ctx.clone();
        ehttp::fetch(ehttp::Request::get(url), move |result| {
            let state = match result {
                Ok(response) if response.ok => match image::load_from_memory(&response.bytes) {
                    Ok(decoded) => TileState::Ready(decoded.to_rgba8()),
                    Err(_) => TileState::Failed,
                },
                _ => TileState::Failed,
            };
            cache.lock().unwrap().insert(id, state);
            // The fetch landed after this frame was already painted, so
            // nothing would show the new tile until the next redraw an
            // interaction happens to cause — ask for one explicitly.
            ctx.request_repaint();
        });
    }

    /// Drops every cached and in-flight tile, so the next frame re-fetches
    /// everything currently visible from scratch.
    pub fn clear(&self) {
        self.tiles.lock().unwrap().clear();
    }
}

/// The tile containing a longitude/latitude point, at a given zoom —
/// standard slippy-map tile math.
pub fn tile_at(z: i32, lon_deg: f64, lat_deg: f64) -> (i64, i64) {
    let n = 2f64.powi(z);
    let x = ((lon_deg + 180.0) / 360.0 * n).floor();
    let lat_rad = lat_deg.to_radians();
    let y = ((1.0 - lat_rad.tan().asinh() / std::f64::consts::PI) / 2.0 * n).floor();
    let max = n as i64 - 1;
    (
        (x as i64).clamp(0, max.max(0)),
        (y as i64).clamp(0, max.max(0)),
    )
}

/// The longitude/latitude of a tile's north-west corner. Passing `x + 1` and
/// `y + 1` gives the south-east corner instead, which is all a tile's
/// rectangle in longitude/latitude space needs.
pub fn tile_corner(z: i32, x: i64, y: i64) -> (f64, f64) {
    let n = 2f64.powi(z);
    let lon = x as f64 / n * 360.0 - 180.0;
    let lat = (std::f64::consts::PI * (1.0 - 2.0 * y as f64 / n))
        .sinh()
        .atan()
        .to_degrees();
    (lon, lat)
}

/// A zoom level whose tiles are roughly as fine as `pixels_per_degree` on
/// screen — matching Esri's own resolution to however far the province
/// raster is currently zoomed, rather than fetching far more or less detail
/// than the view can actually show.
pub fn zoom_for_pixels_per_degree(pixels_per_degree: f64) -> i32 {
    let raw = (pixels_per_degree * 360.0 / TILE_SIZE).log2();
    if !raw.is_finite() {
        return 0;
    }
    (raw.round() as i32).clamp(0, MAX_ZOOM)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_equator_and_prime_meridian_land_in_the_middle_tiles() {
        // At zoom 1 there are 2x2 tiles; (0,0) is the northwest quadrant.
        assert_eq!(tile_at(1, 0.0, 0.0), (1, 1));
        assert_eq!(tile_at(1, -179.0, 89.0), (0, 0));
        assert_eq!(tile_at(1, 179.0, -89.0), (1, 1));
    }

    #[test]
    fn tile_corners_round_trip_back_to_the_same_tile() {
        for z in [0, 3, 8, 14] {
            let (x, y) = (
                3i64.min(2i64.pow(z as u32) - 1),
                2i64.min(2i64.pow(z as u32) - 1),
            );
            let (lon, lat) = tile_corner(z, x, y);
            // Nudge inward so rounding at the exact edge doesn't land in the
            // neighbouring tile.
            let epsilon = 1e-6;
            assert_eq!(tile_at(z, lon + epsilon, lat - epsilon), (x, y));
        }
    }

    #[test]
    fn zoom_tracks_screen_resolution() {
        // 256 tile pixels per degree at zoom Z means Z itself.
        assert_eq!(zoom_for_pixels_per_degree(256.0 / 360.0), 0);
        assert_eq!(zoom_for_pixels_per_degree(256.0 * 8.0 / 360.0), 3);
    }

    #[test]
    fn zoom_never_goes_negative_or_past_the_ceiling() {
        assert_eq!(zoom_for_pixels_per_degree(0.0), 0);
        assert_eq!(zoom_for_pixels_per_degree(1e12), MAX_ZOOM);
    }
}
