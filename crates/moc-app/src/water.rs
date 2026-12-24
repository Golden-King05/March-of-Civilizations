//! Loading the water layer into renderable geometry.
//!
//! Two files, deliberately split. `water.geojson` holds the shapes, generated
//! and not meant to be edited by hand. `water_bodies.csv` holds everything a
//! designer would want to change about a body — how salty it is, whether cargo
//! can move on it, what year it came into existence — keyed by the same
//! identifier. Tuning the Dead Sea to yield nothing is a CSV edit; it does not
//! require regenerating a ten-megabyte geometry file.
//!
//! A campaign starting in 1836 must not open with Lake Mead and the Suez Canal
//! already on the map, so bodies with a later start year are dropped at load
//! from the year being played.

use std::collections::HashMap;
use std::path::Path;

use moc_geo::{BorderSegment, Projection};
use moc_render::{WaterGeometry, WaterStyle};

pub const GEOMETRY_FILE: &str = "water.geojson";
pub const BODIES_FILE: &str = "water_bodies.csv";

/// How salty a body is, which is what decides its colour here and what will
/// decide what can be fished from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Salinity {
    Fresh,
    Brackish,
    Saline,
    Hypersaline,
    Dead,
}

impl Salinity {
    fn parse(text: &str) -> Self {
        match text.trim() {
            "brackish" => Salinity::Brackish,
            "saline" => Salinity::Saline,
            "hypersaline" => Salinity::Hypersaline,
            "dead" => Salinity::Dead,
            _ => Salinity::Fresh,
        }
    }

    /// How far along the fresh-to-dead scale this sits, for colouring.
    fn deadness(self) -> f32 {
        match self {
            Salinity::Fresh => 0.0,
            Salinity::Brackish => 0.25,
            Salinity::Saline => 0.5,
            Salinity::Hypersaline => 0.85,
            Salinity::Dead => 1.0,
        }
    }
}

/// What the CSV says about one body.
#[derive(Debug, Clone)]
pub struct WaterBody {
    pub name: String,
    pub kind: String,
    pub salinity: Salinity,
    pub navigable: bool,
    /// The year it came into being, for reservoirs and canals.
    pub from_year: Option<i32>,
}

impl WaterBody {
    /// Whether this body exists in the given year.
    fn exists_in(&self, year: i32) -> bool {
        self.from_year.is_none_or(|from| year >= from)
    }

    /// A short label for logs, naming the thing rather than its identifier.
    fn describe(&self) -> String {
        if self.kind.is_empty() {
            self.name.clone()
        } else {
            format!("{} ({})", self.name, self.kind)
        }
    }
}

/// Canals the water data also carries as rivers. `canal_marks` draws them as canals, so their river lines are left
/// off the game's map.
const DRAWN_AS_CANALS: [&str; 6] = [
    "river_suez_canal",
    "river_panama_canal",
    "river_caledonian_canal",
    "river_welland_canal",
    "river_erie_canal",
    "river_oneida_river_erie_canal",
];

/// Reads `water_bodies.csv` into a table keyed by identifier.
pub fn load_bodies(directory: &Path) -> HashMap<String, WaterBody> {
    let path = directory.join(BODIES_FILE);
    let mut reader = match csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .comment(Some(b'#'))
        .from_path(&path)
    {
        Ok(reader) => reader,
        Err(error) => {
            log::warn!("no water attributes: {error}");
            return HashMap::new();
        }
    };

    let mut bodies = HashMap::new();
    for record in reader.deserialize::<HashMap<String, String>>().flatten() {
        let Some(id) = record.get("id").filter(|id| !id.is_empty()) else {
            continue;
        };
        bodies.insert(
            id.clone(),
            WaterBody {
                name: record.get("name").cloned().unwrap_or_default(),
                kind: record.get("kind").cloned().unwrap_or_default(),
                salinity: Salinity::parse(record.get("salinity").map_or("", String::as_str)),
                navigable: record.get("navigable").is_some_and(|value| value == "1"),
                from_year: record.get("from_year").and_then(|year| year.parse().ok()),
            },
        );
    }
    bodies
}

/// The water layer as read from disk, before any particular year is applied.
///
/// Parsed once, when the world map loads, because reading and parsing ten
/// megabytes of geometry is far too slow to repeat whenever a campaign starts.
/// Which bodies actually exist depends on the year, and that question is
/// answered cheaply by [`Source::geometry`] instead.
pub struct Source {
    features: Vec<moc_geo::Feature>,
    bodies: HashMap<String, WaterBody>,
}

/// Reads the water assets. `None` when the map directory has none, which keeps
/// the game running on a map that predates them.
pub fn load(directory: &Path) -> Option<Source> {
    let bodies = load_bodies(directory);
    let path = directory.join(GEOMETRY_FILE);
    if !path.exists() {
        log::warn!("no water layer: {} is missing", path.display());
        return None;
    }

    // The generated file names its identifier `id` and its label `name`, so
    // the reader is pointed at those rather than Natural Earth's own fields.
    let mut source = moc_geo::GeoJsonSource::natural_earth_countries(&path);
    source.id_property = "id".to_owned();
    source.name_property = "name".to_owned();
    source.population_property = None;
    source.continent_property = None;

    let features = match moc_geo::FeatureSource::load(&source) {
        Ok(features) => features,
        Err(error) => {
            log::warn!("no water layer: {error}");
            return None;
        }
    };
    log::info!(
        "read {} water features and {} attribute rows", // no-tr: log text
        features.len(),
        bodies.len()
    );
    Some(Source { features, bodies })
}

impl Source {
    /// Builds the geometry for one year, projected and ready to upload.
    ///
    /// The year is what keeps Lake Mead and the Suez Canal off an 1836 map.
    pub fn geometry(
        &self,
        projection: &dyn Projection,
        style: &WaterStyle,
        year: i32,
    ) -> WaterGeometry {
        let mut geometry = WaterGeometry::default();
        let mut lakes = Vec::new();
        let (mut skipped, mut unknown) = (0usize, 0usize);

        for feature in &self.features {
            let id = feature.attributes.id.clone().unwrap_or_default();
            let body = match self.bodies.get(&id) {
                Some(body) => body,
                None => {
                    // Geometry with no row in the CSV still draws, as fresh
                    // water that is always present: losing a lake because
                    // someone deleted a line would be a worse failure than
                    // showing it plainly.
                    unknown += 1;
                    &WaterBody {
                        name: feature.attributes.name.clone(),
                        kind: String::new(),
                        salinity: Salinity::Fresh,
                        navigable: false,
                        from_year: None,
                    }
                }
            };
            if !body.exists_in(year) {
                if skipped < 5 {
                    log::debug!(
                        "{} is not there yet in {year}; built {}", // no-tr: log text
                        body.describe(),
                        body.from_year.unwrap_or_default()
                    );
                }
                skipped += 1;
                continue;
            }

            if DRAWN_AS_CANALS.contains(&id.as_str()) {
                continue;
            }

            if !feature.polygons.is_empty() {
                geometry.colors.push(lake_color(style, body.salinity));
                lakes.push(feature.clone());
            } else {
                let segments = if body.navigable {
                    &mut geometry.navigable_rivers
                } else {
                    &mut geometry.minor_rivers
                };
                for line in &feature.polylines {
                    for pair in line.windows(2) {
                        segments.push(BorderSegment {
                            start: projection.project(pair[0][0], pair[0][1]),
                            end: projection.project(pair[1][0], pair[1][1]),
                        });
                    }
                }
            }
        }

        // Lakes are tessellated together so each vertex carries the index of
        // its own lake, which is what lets one draw call colour them
        // individually.
        let tessellated = moc_geo::tessellate::build(&lakes, projection);
        geometry.vertices = tessellated.vertices;
        geometry.indices = tessellated.indices;

        log::info!(
            "water layer for {year}: {} lakes, {} navigable river segments, {} minor, \
             {skipped} not yet built, {unknown} with no attributes",
            geometry.colors.len(),
            geometry.navigable_rivers.len(),
            geometry.minor_rivers.len(),
        );
        geometry
    }
}

/// Blends a lake's colour from fresh toward the saline end of the palette.
fn lake_color(style: &WaterStyle, salinity: Salinity) -> [f32; 4] {
    let fresh = moc_render::colour_vision::adapt_linear(style.fresh.to_linear_rgb());
    let saline = moc_render::colour_vision::adapt_linear(style.saline.to_linear_rgb());
    let t = salinity.deadness();
    [
        fresh[0] + (saline[0] - fresh[0]) * t,
        fresh[1] + (saline[1] - fresh[1]) * t,
        fresh[2] + (saline[2] - fresh[2]) * t,
        1.0,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_left_to_the_canals_are_in_the_water_data() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let bodies = load_bodies(&assets.join("map"));
        for id in DRAWN_AS_CANALS {
            assert!(bodies.contains_key(id), "{id}");
        }
    }

    fn body(from_year: Option<i32>) -> WaterBody {
        WaterBody {
            name: "Test".to_owned(),
            kind: "lake".to_owned(),
            salinity: Salinity::Fresh,
            navigable: false,
            from_year,
        }
    }

    #[test]
    fn a_natural_body_exists_in_every_year() {
        assert!(body(None).exists_in(1836));
        assert!(body(None).exists_in(2016));
    }

    #[test]
    fn a_reservoir_does_not_exist_before_its_dam() {
        // Lake Mead in an 1836 campaign is the case this prevents.
        let mead = body(Some(1936));
        assert!(!mead.exists_in(1836));
        assert!(mead.exists_in(2016));
    }

    #[test]
    fn a_body_exists_in_the_year_it_was_finished() {
        assert!(body(Some(1869)).exists_in(1869));
    }

    #[test]
    fn salinity_parses_the_spellings_the_generator_writes() {
        assert_eq!(Salinity::parse("dead"), Salinity::Dead);
        assert_eq!(Salinity::parse("brackish"), Salinity::Brackish);
        assert_eq!(Salinity::parse("hypersaline"), Salinity::Hypersaline);
        // Anything unrecognised is fresh, which is the common case and the
        // safe one: an unknown grade should not turn a lake into a salt pan.
        assert_eq!(Salinity::parse(""), Salinity::Fresh);
        assert_eq!(Salinity::parse("nonsense"), Salinity::Fresh);
    }

    #[test]
    fn a_saltier_body_colours_further_from_fresh() {
        let style = WaterStyle::default();
        let fresh = lake_color(&style, Salinity::Fresh);
        let dead = lake_color(&style, Salinity::Dead);
        assert_ne!(fresh, dead);
        // The Dead Sea should land on the saline colour exactly, not part way.
        let saline = moc_render::colour_vision::adapt_linear(style.saline.to_linear_rgb());
        assert!((dead[0] - saline[0]).abs() < 1e-6);
    }
}
