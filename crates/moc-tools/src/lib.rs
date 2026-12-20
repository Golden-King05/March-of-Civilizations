//! Support shared by the offline map-content generators.
//!
//! `generate-population` and `generate-names` both need to resolve a real-world
//! settlement to the province it falls in, so that logic lives here once rather
//! than twice. [`fill_polygon`] is here for the same reason: `generate-map`
//! burns admin-1 boundaries into the province raster with it, and
//! `generate-water` burns sea and lake outlines into a raster of their own.

pub mod deposits;
pub mod i18n;
pub mod split_guide;

use std::path::Path;

use anyhow::{Context, Result};
use moc_map::{Hierarchy, ProvinceId, ProvinceRaster};

/// A settlement from Natural Earth's populated-places layer.
pub struct City {
    pub name: String,
    pub country: String,
    pub lon: f32,
    pub lat: f32,
    pub population: f64,
}

/// How far, in pixels, a city may be nudged to land in a province of its own
/// country.
///
/// Natural Earth's coastlines and its city coordinates come from different
/// compilations, so a port sometimes falls a pixel or two out to sea, or over a
/// border. Snapping is bounded so a genuinely mislocated city is dropped rather
/// than dragged into the wrong country.
pub const SNAP_RADIUS: i32 = 12;

/// Reads the populated-places layer.
///
/// `POP_MAX` is the metropolitan figure and `POP_MIN` the city-proper one. The
/// larger is used because a province is a region rather than a municipality, so
/// the suburbs belong in it too.
pub fn read_cities(path: &Path) -> Result<Vec<City>> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("reading the populated places layer {}", path.display()))?;
    let document: serde_json::Value = serde_json::from_str(&text)?;
    let features = document["features"]
        .as_array()
        .context("the populated places file has no `features` array")?;

    let mut cities = Vec::with_capacity(features.len());
    for feature in features {
        let properties = &feature["properties"];
        let population = properties["POP_MAX"]
            .as_f64()
            .or_else(|| properties["POP_MIN"].as_f64())
            .unwrap_or(0.0);
        if population <= 0.0 {
            continue;
        }
        let coordinates = &feature["geometry"]["coordinates"];
        let (Some(lon), Some(lat)) = (coordinates[0].as_f64(), coordinates[1].as_f64()) else {
            continue;
        };
        let name = properties["NAME"].as_str().unwrap_or("").trim();
        if name.is_empty() {
            continue;
        }
        cities.push(City {
            name: name.to_owned(),
            country: properties["ADM0_A3"].as_str().unwrap_or("").to_owned(),
            lon: lon as f32,
            lat: lat as f32,
            population,
        });
    }
    Ok(cities)
}

/// Resolves a city to a province, preferring one in the city's own country.
///
/// Tried directly first; if the raster's pixel at the city's coordinates
/// belongs to a different country (a coastline mismatch, or the city sitting
/// just outside the border), a spiral search outward finds the nearest
/// province of the right country instead, bounded by [`SNAP_RADIUS`].
pub fn place(city: &City, raster: &ProvinceRaster, hierarchy: &Hierarchy) -> Option<ProvinceId> {
    let country_of = |id: ProvinceId| -> Option<&str> {
        let province = hierarchy.province(id)?;
        if province.is_water {
            return None;
        }
        hierarchy.state(province.state)?.country.as_deref()
    };

    let direct = raster.at_world(city.lon, city.lat);
    if let Some(id) = direct
        && country_of(id) == Some(city.country.as_str())
    {
        return Some(id);
    }

    let (x, y) = raster.world_to_pixel(city.lon, city.lat)?;
    let mut fallback = direct.filter(|&id| country_of(id).is_some());
    for radius in 1..=SNAP_RADIUS {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                // Only the ring just added, not the filled square again.
                if dx.abs() != radius && dy.abs() != radius {
                    continue;
                }
                let (Ok(sx), Ok(sy)) = (u32::try_from(x as i32 + dx), u32::try_from(y as i32 + dy))
                else {
                    continue;
                };
                let Some(id) = raster.at_pixel(sx, sy) else {
                    continue;
                };
                match country_of(id) {
                    Some(country) if country == city.country => return Some(id),
                    Some(_) => fallback = fallback.or(Some(id)),
                    None => {}
                }
            }
        }
    }
    // Better in a neighbouring country than nowhere: the alternative is losing
    // the city entirely.
    fallback
}

/// Scanline fill of a polygon and its holes, using the even-odd rule.
///
/// Sampling at pixel centres is what keeps adjacent polygons from both claiming
/// a shared edge, so borders come out one pixel wide rather than two.
pub fn fill_polygon(rings: &[Vec<[f64; 2]>], width: u32, height: u32, ids: &mut [u16], id: u16) {
    let (mut min_y, mut max_y) = (f64::INFINITY, f64::NEG_INFINITY);
    for ring in rings {
        for point in ring {
            min_y = min_y.min(point[1]);
            max_y = max_y.max(point[1]);
        }
    }
    if !min_y.is_finite() || !max_y.is_finite() {
        return;
    }

    // Latitude runs north to south down the image.
    let to_row = |lat: f64| (90.0 - lat) / 180.0 * f64::from(height);
    let first_row = to_row(max_y).floor().max(0.0) as u32;
    let last_row = to_row(min_y).ceil().min(f64::from(height)) as u32;

    let mut crossings: Vec<f64> = Vec::new();
    for row in first_row..last_row.min(height) {
        // Latitude at the centre of this row of pixels.
        let lat = 90.0 - (f64::from(row) + 0.5) / f64::from(height) * 180.0;
        crossings.clear();

        for ring in rings {
            for index in 0..ring.len() {
                let a = ring[index];
                let b = ring[(index + 1) % ring.len()];
                // Half-open test: a vertex counts for the edge below it only,
                // so a scanline through a vertex is not counted twice.
                if (a[1] > lat) == (b[1] > lat) {
                    continue;
                }
                let t = (lat - a[1]) / (b[1] - a[1]);
                crossings.push(a[0] + t * (b[0] - a[0]));
            }
        }
        if crossings.len() < 2 {
            continue;
        }
        crossings.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

        let row_start = (row as usize) * (width as usize);
        for span in crossings.chunks_exact(2) {
            let from = ((span[0] + 180.0) / 360.0 * f64::from(width) - 0.5).ceil();
            let to = ((span[1] + 180.0) / 360.0 * f64::from(width) - 0.5).floor();
            if !from.is_finite() || !to.is_finite() || to < from {
                continue;
            }
            let from = from.max(0.0) as u32;
            let to = (to as i64).min(i64::from(width) - 1);
            for x in from..=(to.max(0) as u32) {
                ids[row_start + x as usize] = id;
            }
        }
    }
}
