//! The province bitmap: `provinces.png` turned into a dense province index.
//!
//! Following Victoria 3, the province map is artwork. Each province is painted
//! a unique RGB, and that colour is its identity — so a province can be
//! reshaped in an image editor without touching a single definition file.
//!
//! At load the image is collapsed from 24-bit colour into a dense `u16` index
//! per pixel. That is half the memory of the source and, more importantly, makes
//! "which province is under this point?" a single array read.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::hierarchy::{Hierarchy, ProvinceId, Rgb};

/// Marks a pixel that belongs to no province — ocean, or unpainted.
pub const NO_PROVINCE: u16 = u16::MAX;

/// Largest number of provinces the raster can distinguish.
///
/// One value is reserved for [`NO_PROVINCE`]. Victoria 3 ships around 14,000
/// provinces, so this leaves a wide margin while keeping the raster at two
/// bytes per pixel instead of four.
pub const MAX_PROVINCES: usize = NO_PROVINCE as usize;

#[derive(Debug, thiserror::Error)]
pub enum BitmapError {
    #[error("could not open the province map `{path}`: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("could not decode the province map `{path}`: {source}")]
    Decode {
        path: PathBuf,
        #[source]
        source: png::DecodingError,
    },
    #[error(
        "the province map `{path}` is {width}x{height}, which is {pixels} pixels; \
         the map must be smaller than 4 gigapixels"
    )]
    TooLarge {
        path: PathBuf,
        width: u32,
        height: u32,
        pixels: u64,
    },
    #[error(
        "the hierarchy defines {count} provinces, more than the {MAX_PROVINCES} the province \
         raster can index"
    )]
    TooManyProvinces { count: usize },
    #[error("the province map `{path}` uses an unsupported colour format: {format:?}")]
    UnsupportedFormat {
        path: PathBuf,
        format: png::ColorType,
    },
}

type Result<T> = std::result::Result<T, BitmapError>;

/// Per-province facts derived from the raster.
#[derive(Debug, Clone, PartialEq)]
pub struct ProvinceShape {
    /// Number of pixels painted with this province's colour.
    pub pixels: u32,
    /// Pixel-space bounding box, inclusive.
    pub min: [u32; 2],
    pub max: [u32; 2],
    /// Centre of mass in world degrees, used to anchor labels.
    pub center: [f32; 2],
}

impl ProvinceShape {
    pub fn is_empty(&self) -> bool {
        self.pixels == 0
    }

    pub fn width(&self) -> u32 {
        self.max[0].saturating_sub(self.min[0]) + 1
    }

    pub fn height(&self) -> u32 {
        self.max[1].saturating_sub(self.min[1]) + 1
    }
}

/// A province index per pixel, plus everything derived from it.
pub struct ProvinceRaster {
    width: u32,
    height: u32,
    /// One entry per pixel, row-major from the north-west corner.
    ids: Vec<u16>,
    shapes: Vec<ProvinceShape>,
    /// Unordered pairs of provinces that share an edge.
    adjacency: Vec<(ProvinceId, ProvinceId)>,
    /// Colours found in the image that no definition claims. Painting a colour
    /// and forgetting to define it is the single easiest mistake to make when
    /// authoring the map, so it is reported rather than ignored.
    undefined_colors: Vec<(Rgb, u32)>,
}

impl ProvinceRaster {
    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn ids(&self) -> &[u16] {
        &self.ids
    }

    pub fn shapes(&self) -> &[ProvinceShape] {
        &self.shapes
    }

    pub fn adjacency(&self) -> &[(ProvinceId, ProvinceId)] {
        &self.adjacency
    }

    pub fn undefined_colors(&self) -> &[(Rgb, u32)] {
        &self.undefined_colors
    }

    pub fn shape(&self, id: ProvinceId) -> Option<&ProvinceShape> {
        self.shapes.get(id.index())
    }

    /// The province at a pixel, or `None` for ocean and unpainted pixels.
    pub fn at_pixel(&self, x: u32, y: u32) -> Option<ProvinceId> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let raw = self.ids[(y as usize) * (self.width as usize) + x as usize];
        (raw != NO_PROVINCE).then(|| ProvinceId(u32::from(raw)))
    }

    /// The province at a world position in degrees.
    ///
    /// This is what a click resolves through, and it is a single array read —
    /// the reason the raster is kept in memory rather than discarded once the
    /// overlay geometry has been built.
    pub fn at_world(&self, lon: f32, lat: f32) -> Option<ProvinceId> {
        let (x, y) = self.world_to_pixel(lon, lat)?;
        self.at_pixel(x, y)
    }

    /// Converts world degrees to pixel coordinates.
    ///
    /// The bitmap is an equirectangular image of the whole globe, so this is a
    /// straight linear remap. Longitude wraps; latitude outside the poles has
    /// no pixel and returns `None`.
    pub fn world_to_pixel(&self, lon: f32, lat: f32) -> Option<(u32, u32)> {
        if !(-90.0..=90.0).contains(&lat) || !lon.is_finite() {
            return None;
        }
        let wrapped = (lon + 180.0).rem_euclid(360.0);
        let x = (wrapped / 360.0 * self.width as f32).floor();
        let y = ((90.0 - lat) / 180.0 * self.height as f32).floor();
        Some((
            (x as u32).min(self.width - 1),
            (y as u32).min(self.height - 1),
        ))
    }

    /// Converts a pixel's centre to world degrees.
    pub fn pixel_to_world(&self, x: u32, y: u32) -> [f32; 2] {
        [
            (x as f32 + 0.5) / self.width as f32 * 360.0 - 180.0,
            90.0 - (y as f32 + 0.5) / self.height as f32 * 180.0,
        ]
    }

    /// Builds a raster from an already-decoded image.
    ///
    /// Separated from file loading so the indexing logic can be tested on small
    /// hand-built images.
    pub fn from_pixels(
        width: u32,
        height: u32,
        pixels: &[Rgb],
        hierarchy: &Hierarchy,
    ) -> Result<Self> {
        if hierarchy.provinces().len() > MAX_PROVINCES {
            return Err(BitmapError::TooManyProvinces {
                count: hierarchy.provinces().len(),
            });
        }

        // A flat table over the whole 24-bit colour space. It costs 32 MiB for
        // the duration of the load, and turns the per-pixel lookup into a single
        // indexed read rather than a hash — worth it across 33 million pixels.
        let mut lookup = vec![NO_PROVINCE; 1 << 24].into_boxed_slice();
        for (&key, id) in hierarchy.color_table() {
            lookup[key as usize] = id.0 as u16;
        }

        let count = (width as usize) * (height as usize);
        let mut ids = vec![NO_PROVINCE; count];
        let mut undefined: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();

        for (index, &color) in pixels.iter().take(count).enumerate() {
            let key = color.key();
            let id = lookup[key as usize];
            ids[index] = id;
            if id == NO_PROVINCE {
                // Pure black is the conventional "nothing here" colour, so it is
                // not reported as a mistake.
                if key != 0 {
                    *undefined.entry(key).or_insert(0) += 1;
                }
            }
        }

        let shapes = build_shapes(width, height, &ids, hierarchy.provinces().len());
        let adjacency = build_adjacency(width, height, &ids);

        let mut undefined_colors: Vec<(Rgb, u32)> = undefined
            .into_iter()
            .map(|(key, count)| (Rgb::from_key(key), count))
            .collect();
        // Most-used first, so the biggest authoring mistake is reported first.
        undefined_colors.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

        Ok(Self {
            width,
            height,
            ids,
            shapes,
            adjacency,
            undefined_colors,
        })
    }

    /// Builds a raster straight from an index per pixel, for a map that is not the province map: the
    /// sub-province map indexes its own list of colours. `count` is how many distinct indices there can
    /// be; a pixel with none is [`NO_PROVINCE`].
    pub fn from_indices(width: u32, height: u32, ids: Vec<u16>, count: usize) -> Self {
        let shapes = build_shapes(width, height, &ids, count);
        let adjacency = build_adjacency(width, height, &ids);
        Self {
            width,
            height,
            ids,
            shapes,
            adjacency,
            undefined_colors: Vec::new(),
        }
    }

    /// Loads `provinces.png` and indexes it against a hierarchy.
    pub fn load(path: &Path, hierarchy: &Hierarchy) -> Result<Self> {
        let (width, height, pixels) = decode_png(path)?;
        let raster = Self::from_pixels(width, height, &pixels, hierarchy)?;

        for (color, count) in raster.undefined_colors().iter().take(8) {
            log::warn!(
                "province map paints colour {color} on {count} pixels, but no province claims it"
            );
        }
        if let Some(empty) = raster
            .shapes
            .iter()
            .enumerate()
            .find(|(_, shape)| shape.is_empty())
        {
            let name = &hierarchy.provinces()[empty.0].name;
            log::warn!("province `{name}` is defined but painted on no pixels");
        }

        log::info!(
            "indexed a {width}x{height} province map: {} provinces, {} adjacencies",
            hierarchy.provinces().len(),
            raster.adjacency.len()
        );
        Ok(raster)
    }
}

/// Decodes a PNG into a flat RGB buffer.
pub(crate) fn decode_png(path: &Path) -> Result<(u32, u32, Vec<Rgb>)> {
    let file = std::fs::File::open(path).map_err(|source| BitmapError::Io {
        path: path.to_owned(),
        source,
    })?;

    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    // Expand palettes and low bit depths so the pixel loop only ever sees
    // 8-bit RGB or RGBA, whatever the image was authored as.
    decoder.set_transformations(png::Transformations::normalize_to_color8());

    let mut reader = decoder.read_info().map_err(|source| BitmapError::Decode {
        path: path.to_owned(),
        source,
    })?;

    let mut buffer = vec![0u8; reader.output_buffer_size().unwrap_or(0)];
    let info = reader
        .next_frame(&mut buffer)
        .map_err(|source| BitmapError::Decode {
            path: path.to_owned(),
            source,
        })?;

    let pixels = (info.width as u64) * (info.height as u64);
    if pixels > u32::MAX as u64 {
        return Err(BitmapError::TooLarge {
            path: path.to_owned(),
            width: info.width,
            height: info.height,
            pixels,
        });
    }

    let channels = match info.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        other => {
            return Err(BitmapError::UnsupportedFormat {
                path: path.to_owned(),
                format: other,
            });
        }
    };

    let rgb = buffer[..info.buffer_size()]
        .chunks_exact(channels)
        .map(|chunk| Rgb([chunk[0], chunk[1], chunk[2]]))
        .collect();
    Ok((info.width, info.height, rgb))
}

/// Accumulates per-province pixel counts, bounds and centre of mass.
fn build_shapes(width: u32, height: u32, ids: &[u16], provinces: usize) -> Vec<ProvinceShape> {
    let mut pixels = vec![0u32; provinces];
    let mut min = vec![[u32::MAX; 2]; provinces];
    let mut max = vec![[0u32; 2]; provinces];
    // Sums are u64 because a large province at 8192x4096 easily exceeds u32
    // once coordinates are accumulated.
    let mut sum_x = vec![0u64; provinces];
    let mut sum_y = vec![0u64; provinces];

    for (index, &raw) in ids.iter().enumerate() {
        if raw == NO_PROVINCE {
            continue;
        }
        let slot = raw as usize;
        if slot >= provinces {
            continue;
        }
        let x = (index % width as usize) as u32;
        let y = (index / width as usize) as u32;

        pixels[slot] += 1;
        min[slot][0] = min[slot][0].min(x);
        min[slot][1] = min[slot][1].min(y);
        max[slot][0] = max[slot][0].max(x);
        max[slot][1] = max[slot][1].max(y);
        sum_x[slot] += u64::from(x);
        sum_y[slot] += u64::from(y);
    }

    (0..provinces)
        .map(|slot| {
            if pixels[slot] == 0 {
                return ProvinceShape {
                    pixels: 0,
                    min: [0, 0],
                    max: [0, 0],
                    center: [0.0, 0.0],
                };
            }
            let count = f64::from(pixels[slot]);
            let mean_x = sum_x[slot] as f64 / count;
            let mean_y = sum_y[slot] as f64 / count;
            ProvinceShape {
                pixels: pixels[slot],
                min: min[slot],
                max: max[slot],
                center: [
                    ((mean_x + 0.5) / f64::from(width) * 360.0 - 180.0) as f32,
                    (90.0 - (mean_y + 0.5) / f64::from(height) * 180.0) as f32,
                ],
            }
        })
        .collect()
}

/// Finds every pair of provinces that share a pixel edge.
///
/// Only right and down neighbours are examined: every shared edge is seen
/// exactly once that way, which halves the work and avoids duplicates.
fn build_adjacency(width: u32, height: u32, ids: &[u16]) -> Vec<(ProvinceId, ProvinceId)> {
    let width = width as usize;
    let height = height as usize;
    let mut pairs: HashSet<(u16, u16)> = HashSet::new();

    for y in 0..height {
        let row = y * width;
        for x in 0..width {
            let here = ids[row + x];
            if here == NO_PROVINCE {
                continue;
            }
            if x + 1 < width {
                let right = ids[row + x + 1];
                if right != NO_PROVINCE && right != here {
                    pairs.insert(ordered(here, right));
                }
            }
            if y + 1 < height {
                let below = ids[row + width + x];
                if below != NO_PROVINCE && below != here {
                    pairs.insert(ordered(here, below));
                }
            }
        }
    }

    let mut adjacency: Vec<(ProvinceId, ProvinceId)> = pairs
        .into_iter()
        .map(|(a, b)| (ProvinceId(u32::from(a)), ProvinceId(u32::from(b))))
        .collect();
    // Sorted so the list is identical between runs, which keeps saves and any
    // pathfinding built on it deterministic.
    adjacency.sort_unstable();
    adjacency
}

fn ordered(a: u16, b: u16) -> (u16, u16) {
    if a <= b { (a, b) } else { (b, a) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hierarchy::{ProvinceRow, RegionRow, StateRow};

    /// Builds a hierarchy whose provinces are the given colours.
    fn hierarchy(colors: &[[u8; 3]]) -> Hierarchy {
        Hierarchy::assemble(
            colors
                .iter()
                .enumerate()
                .map(|(index, &rgb)| ProvinceRow {
                    color: Rgb(rgb),
                    name: format!("p{index}"),
                    state: "s".to_owned(),
                    is_water: false,
                })
                .collect(),
            vec![StateRow {
                key: "s".to_owned(),
                name: "S".to_owned(),
                region: "r".to_owned(),
                country: None,
            }],
            vec![RegionRow {
                key: "r".to_owned(),
                name: "R".to_owned(),
                continent: "europe".to_owned(),
            }],
        )
        .unwrap()
    }

    /// A 4x2 image: two provinces side by side, with ocean in the corners.
    ///
    /// ```text
    ///  .  A  B  .
    ///  A  A  B  B
    /// ```
    fn sample() -> (Hierarchy, ProvinceRaster) {
        let a = Rgb([255, 0, 0]);
        let b = Rgb([0, 0, 255]);
        let sea = Rgb([0, 0, 0]);
        let world = hierarchy(&[[255, 0, 0], [0, 0, 255]]);
        let pixels = vec![sea, a, b, sea, a, a, b, b];
        let raster = ProvinceRaster::from_pixels(4, 2, &pixels, &world).unwrap();
        (world, raster)
    }

    #[test]
    fn colours_become_a_dense_province_index() {
        let (_, raster) = sample();
        assert_eq!(raster.at_pixel(1, 0), Some(ProvinceId(0)));
        assert_eq!(raster.at_pixel(2, 0), Some(ProvinceId(1)));
        // Ocean is not a province.
        assert_eq!(raster.at_pixel(0, 0), None);
        assert_eq!(raster.at_pixel(3, 0), None);
        // Off the edge is not a panic.
        assert_eq!(raster.at_pixel(99, 99), None);
    }

    #[test]
    fn shapes_count_pixels_and_bound_each_province() {
        let (_, raster) = sample();
        let a = raster.shape(ProvinceId(0)).unwrap();
        assert_eq!(a.pixels, 3);
        assert_eq!(a.min, [0, 0]);
        assert_eq!(a.max, [1, 1]);
        assert_eq!(a.width(), 2);
        assert_eq!(a.height(), 2);
        assert_eq!(raster.shape(ProvinceId(1)).unwrap().pixels, 3);
    }

    #[test]
    fn adjacency_finds_touching_provinces_once_each() {
        let (_, raster) = sample();
        assert_eq!(
            raster.adjacency(),
            &[(ProvinceId(0), ProvinceId(1))],
            "the two provinces touch exactly once"
        );
    }

    #[test]
    fn provinces_that_never_touch_are_not_adjacent() {
        // A | ocean | B — separated, so no shared edge.
        let world = hierarchy(&[[255, 0, 0], [0, 0, 255]]);
        let pixels = vec![Rgb([255, 0, 0]), Rgb([0, 0, 0]), Rgb([0, 0, 255])];
        let raster = ProvinceRaster::from_pixels(3, 1, &pixels, &world).unwrap();
        assert!(raster.adjacency().is_empty());
    }

    #[test]
    fn diagonal_touching_does_not_count_as_adjacency() {
        // A .
        // . B
        // The provinces meet only at a corner, which is not a shared border.
        let world = hierarchy(&[[255, 0, 0], [0, 0, 255]]);
        let pixels = vec![
            Rgb([255, 0, 0]),
            Rgb([0, 0, 0]),
            Rgb([0, 0, 0]),
            Rgb([0, 0, 255]),
        ];
        let raster = ProvinceRaster::from_pixels(2, 2, &pixels, &world).unwrap();
        assert!(raster.adjacency().is_empty());
    }

    #[test]
    fn undefined_colours_are_reported_but_black_is_not() {
        let world = hierarchy(&[[255, 0, 0]]);
        let pixels = vec![
            Rgb([255, 0, 0]),
            Rgb([7, 7, 7]), // painted but undefined
            Rgb([7, 7, 7]),
            Rgb([0, 0, 0]), // conventional "nothing here"
        ];
        let raster = ProvinceRaster::from_pixels(4, 1, &pixels, &world).unwrap();
        assert_eq!(raster.undefined_colors(), &[(Rgb([7, 7, 7]), 2)]);
    }

    #[test]
    fn a_defined_but_unpainted_province_has_an_empty_shape() {
        let world = hierarchy(&[[255, 0, 0], [0, 255, 0]]);
        let raster = ProvinceRaster::from_pixels(1, 1, &[Rgb([255, 0, 0])], &world).unwrap();
        assert!(raster.shape(ProvinceId(1)).unwrap().is_empty());
    }

    #[test]
    fn world_and_pixel_coordinates_are_inverses() {
        let world = hierarchy(&[[255, 0, 0]]);
        let raster =
            ProvinceRaster::from_pixels(360, 180, &vec![Rgb([255, 0, 0]); 360 * 180], &world)
                .unwrap();

        for (x, y) in [(0, 0), (359, 179), (180, 90), (12, 34)] {
            let [lon, lat] = raster.pixel_to_world(x, y);
            assert_eq!(
                raster.world_to_pixel(lon, lat),
                Some((x, y)),
                "pixel {x},{y} became {lon},{lat} and did not come back"
            );
        }
    }

    #[test]
    fn the_corners_of_the_world_map_to_the_corners_of_the_image() {
        let world = hierarchy(&[[255, 0, 0]]);
        let raster = ProvinceRaster::from_pixels(4, 2, &[Rgb([255, 0, 0]); 8], &world).unwrap();

        // North-west corner of the world is the top-left pixel.
        assert_eq!(raster.world_to_pixel(-180.0, 90.0), Some((0, 0)));
        // South-east corner is the bottom-right pixel.
        assert_eq!(raster.world_to_pixel(179.9, -89.9), Some((3, 1)));
        // Longitude wraps rather than falling off the edge.
        assert_eq!(raster.world_to_pixel(180.0, 0.0), Some((0, 1)));
        // Latitude beyond the poles has no pixel.
        assert_eq!(raster.world_to_pixel(0.0, 91.0), None);
    }

    #[test]
    fn centres_land_inside_their_province() {
        let world = hierarchy(&[[255, 0, 0]]);
        // A province filling the eastern half of the world.
        let pixels: Vec<Rgb> = (0..8)
            .map(|index| {
                if index % 4 >= 2 {
                    Rgb([255, 0, 0])
                } else {
                    Rgb([0, 0, 0])
                }
            })
            .collect();
        let raster = ProvinceRaster::from_pixels(4, 2, &pixels, &world).unwrap();
        let center = raster.shape(ProvinceId(0)).unwrap().center;
        assert!(center[0] > 0.0, "centre {center:?} should be east");
        assert_eq!(raster.at_world(center[0], center[1]), Some(ProvinceId(0)));
    }

    #[test]
    fn picking_resolves_world_positions_to_provinces() {
        let (_, raster) = sample();
        // Pixel (2,0) is province B; its centre in world degrees must pick it.
        let [lon, lat] = raster.pixel_to_world(2, 0);
        assert_eq!(raster.at_world(lon, lat), Some(ProvinceId(1)));
        // Ocean picks nothing rather than the nearest province.
        let [lon, lat] = raster.pixel_to_world(0, 0);
        assert_eq!(raster.at_world(lon, lat), None);
    }
}
