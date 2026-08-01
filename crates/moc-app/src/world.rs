//! The loaded world map, and the background job that produces it.
//!
//! Reading and tessellating the world takes long enough to be visible, so it
//! runs on a worker thread while the main menu stays responsive. Nothing in the
//! menu needs the map until a game actually starts.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread::JoinHandle;

use moc_core::{Country, CountryTag, GameState};
use moc_geo::{Equirectangular, MapGeometry};
use moc_map::{Hierarchy, ProvinceOverlay, ProvinceRaster, TraceOptions};

/// The administrative map: the hierarchy, the artwork it indexes and the
/// overlay geometry drawn from it.
pub struct Provinces {
    pub hierarchy: Hierarchy,
    /// Province index per pixel; what a click resolves through.
    pub raster: ProvinceRaster,
    pub overlay: ProvinceOverlay,
}

/// The world map, plus the mapping between map features and countries.
pub struct WorldMap {
    pub geometry: MapGeometry,
    /// Country tag for each map feature, parallel to `geometry.features`.
    pub feature_tags: Vec<CountryTag>,
    /// Starting country data derived from the map, keyed by tag.
    pub countries: BTreeMap<CountryTag, Country>,
    /// The province layer. `None` when the map directory has no province
    /// artwork, in which case the game still runs on the base map alone.
    pub provinces: Option<Provinces>,
}

impl WorldMap {
    /// Loads and tessellates the base map, then derives countries from it.
    pub fn load(assets: &std::path::Path) -> Result<Self, moc_geo::SourceError> {
        let geometry = moc_geo::load_world_map(assets, &Equirectangular)?;
        let (feature_tags, countries) = derive_countries(&geometry);
        Ok(Self {
            geometry,
            feature_tags,
            countries,
            provinces: load_provinces(&assets.join(moc_map::MAP_DIRECTORY)),
        })
    }

    /// Populates a fresh game state with this map's countries.
    pub fn seed(&self, state: &mut GameState) {
        for country in self.countries.values() {
            state.insert_country(country.clone());
        }
    }

    /// Every country tag, in the order the new game screen should list them.
    pub fn playable_countries(&self) -> impl Iterator<Item = &Country> {
        self.countries.values()
    }

    /// The feature index for a country, for focusing the camera on it.
    pub fn feature_of(&self, tag: CountryTag) -> Option<usize> {
        self.feature_tags.iter().position(|&t| t == tag)
    }
}

/// Loads the province layer, or reports why it could not be loaded.
///
/// A missing or broken province map is not fatal: the base map is a complete
/// world on its own, and refusing to start because artwork is being edited
/// would make the map painful to work on.
fn load_provinces(directory: &std::path::Path) -> Option<Provinces> {
    let hierarchy = match moc_map::load_hierarchy(directory) {
        Ok(hierarchy) => hierarchy,
        Err(error) => {
            log::warn!("no province layer: {error}");
            return None;
        }
    };

    let image = directory.join(moc_map::definitions::PROVINCE_IMAGE);
    let raster = match ProvinceRaster::load(&image, &hierarchy) {
        Ok(raster) => raster,
        Err(error) => {
            log::warn!("no province layer: {error}");
            return None;
        }
    };

    let outlines = moc_map::trace(
        &raster,
        hierarchy.provinces().len(),
        &TraceOptions::default(),
    );
    let overlay = moc_map::overlay::build(&outlines);

    let counts = hierarchy.counts();
    log::info!(
        "province layer ready: {} provinces, {} states, {} regions, {} continents",
        counts.provinces,
        counts.states,
        counts.regions,
        counts.continents,
    );
    Some(Provinces {
        hierarchy,
        raster,
        overlay,
    })
}

/// Assigns a unique country tag to every map feature and builds the countries.
///
/// Natural Earth's codes are the preferred source, but they are not usable as
/// primary keys on their own: some features carry no code at all, and a few
/// share one. Since the simulation keys everything by tag, a collision would
/// silently merge two countries — so every feature is guaranteed its own tag
/// here, falling back through the country's name and finally to a generated
/// code.
fn derive_countries(geometry: &MapGeometry) -> (Vec<CountryTag>, BTreeMap<CountryTag, Country>) {
    let mut used: HashSet<CountryTag> = HashSet::with_capacity(geometry.features.len());
    let mut feature_tags = Vec::with_capacity(geometry.features.len());
    let mut countries = BTreeMap::new();
    let mut next_generated = 0u32;

    for feature in &geometry.features {
        let attributes = &feature.attributes;

        let tag = attributes
            .id
            .as_deref()
            .and_then(|id| CountryTag::new(id).ok())
            .filter(|tag| !used.contains(tag))
            .or_else(|| tag_from_name(&attributes.name).filter(|tag| !used.contains(tag)))
            .unwrap_or_else(|| generate_tag(&mut next_generated, &used));

        used.insert(tag);
        feature_tags.push(tag);

        let mut country = Country::new(tag, attributes.name.clone());
        // Natural Earth's population estimates are contemporary, so they are a
        // reasonable starting figure for the modern scenario and meaningless
        // for 1836. They are carried here regardless and the scenario decides
        // what to do with them; historical figures are a content task.
        country.population = attributes.population.unwrap_or(0);
        countries.insert(tag, country);
    }

    (feature_tags, countries)
}

/// Builds a tag from the first three ASCII alphanumerics of a name.
fn tag_from_name(name: &str) -> Option<CountryTag> {
    let letters: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(3)
        .collect();
    CountryTag::new(&letters).ok()
}

/// Produces a tag that is not yet in use, as a last resort.
fn generate_tag(counter: &mut u32, used: &HashSet<CountryTag>) -> CountryTag {
    const DIGITS: &[u8; 36] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    loop {
        let value = *counter;
        *counter += 1;
        let text = [
            DIGITS[(value / 1296 % 36) as usize],
            DIGITS[(value / 36 % 36) as usize],
            DIGITS[(value % 36) as usize],
        ];
        let tag = CountryTag::new(std::str::from_utf8(&text).expect("ASCII digits"))
            .expect("generated tags are alphanumeric");
        if !used.contains(&tag) {
            return tag;
        }
        // 46,656 combinations against a few hundred features; exhausting them
        // is not reachable, but the loop terminates either way because the
        // counter always advances.
    }
}

/// Progress of the background map load.
pub enum WorldLoader {
    Loading(JoinHandle<Result<WorldMap, moc_geo::SourceError>>),
    Ready(Arc<WorldMap>),
    Failed(String),
    /// Transient state while ownership of the join handle is taken.
    Taken,
}

impl WorldLoader {
    /// Starts loading the world on a worker thread.
    pub fn spawn(assets: PathBuf) -> Self {
        let handle = std::thread::Builder::new()
            .name("world-loader".to_owned())
            .spawn(move || WorldMap::load(&assets))
            .expect("failed to spawn the world loading thread");
        Self::Loading(handle)
    }

    /// Collects the result if the worker has finished. Never blocks.
    pub fn poll(&mut self) {
        let Self::Loading(handle) = self else {
            return;
        };
        if !handle.is_finished() {
            return;
        }

        let Self::Loading(handle) = std::mem::replace(self, Self::Taken) else {
            unreachable!("just matched on Loading");
        };
        *self = match handle.join() {
            Ok(Ok(world)) => Self::Ready(Arc::new(world)),
            Ok(Err(error)) => Self::Failed(error.to_string()),
            // A panicked worker must surface as a message rather than take the
            // whole game down with it.
            Err(_) => Self::Failed("the world loader thread panicked".to_owned()),
        };
    }

    pub fn ready(&self) -> Option<&Arc<WorldMap>> {
        match self {
            Self::Ready(world) => Some(world),
            _ => None,
        }
    }

    pub fn error(&self) -> Option<&str> {
        match self {
            Self::Failed(message) => Some(message),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moc_geo::{Bounds, FeatureAttributes, MapFeature};

    fn feature(id: Option<&str>, name: &str) -> MapFeature {
        MapFeature {
            attributes: FeatureAttributes {
                id: id.map(str::to_owned),
                name: name.to_owned(),
                population: Some(1000),
                continent: None,
            },
            index_range: 0..3,
            bounds: Bounds {
                min: [0.0, 0.0],
                max: [1.0, 1.0],
            },
            label_anchor: [0.5, 0.5],
        }
    }

    fn geometry(features: Vec<MapFeature>) -> MapGeometry {
        MapGeometry {
            features,
            ..Default::default()
        }
    }

    #[test]
    fn uses_the_source_code_when_it_is_usable() {
        let (tags, countries) = derive_countries(&geometry(vec![
            feature(Some("USA"), "United States of America"),
            feature(Some("FRA"), "France"),
        ]));
        assert_eq!(tags[0].as_str(), "USA");
        assert_eq!(tags[1].as_str(), "FRA");
        assert_eq!(countries.len(), 2);
        assert_eq!(countries[&tags[0]].name, "United States of America");
    }

    #[test]
    fn every_feature_gets_a_distinct_tag() {
        // Duplicates, missing codes and unusable codes all in one map: without
        // per-feature uniqueness these would silently collapse into one country.
        let (tags, countries) = derive_countries(&geometry(vec![
            feature(Some("USA"), "United States of America"),
            feature(Some("USA"), "A Duplicate"),
            feature(None, "Nowhere"),
            feature(Some("-99"), "Disputed"),
            feature(Some("TOOLONG"), "Overlong"),
            feature(None, "!!!"),
        ]));

        let unique: HashSet<_> = tags.iter().collect();
        assert_eq!(unique.len(), tags.len(), "tags collided: {tags:?}");
        assert_eq!(countries.len(), tags.len());
        // The first feature still keeps the code it was entitled to.
        assert_eq!(tags[0].as_str(), "USA");
    }

    #[test]
    fn falls_back_to_the_name_before_generating_a_code() {
        let (tags, _) = derive_countries(&geometry(vec![feature(None, "Belgium")]));
        assert_eq!(tags[0].as_str(), "BEL");
    }

    #[test]
    fn generated_tags_avoid_everything_already_used() {
        let mut used = HashSet::new();
        used.insert(CountryTag::new("000").unwrap());
        used.insert(CountryTag::new("001").unwrap());
        let mut counter = 0;
        let tag = generate_tag(&mut counter, &used);
        assert!(!used.contains(&tag));
        assert_eq!(tag.as_str(), "002");
    }

    #[test]
    fn feature_lookup_finds_the_right_country() {
        let map = WorldMap {
            geometry: geometry(vec![
                feature(Some("USA"), "United States of America"),
                feature(Some("FRA"), "France"),
            ]),
            feature_tags: vec![
                CountryTag::new("USA").unwrap(),
                CountryTag::new("FRA").unwrap(),
            ],
            countries: BTreeMap::new(),
            provinces: None,
        };
        assert_eq!(map.feature_of(CountryTag::new("FRA").unwrap()), Some(1));
        assert_eq!(map.feature_of(CountryTag::new("ZZZ").unwrap()), None);
    }

    #[test]
    fn seeding_copies_every_country_into_the_state() {
        let map_geometry = geometry(vec![
            feature(Some("USA"), "United States of America"),
            feature(Some("FRA"), "France"),
        ]);
        let (feature_tags, countries) = derive_countries(&map_geometry);
        let map = WorldMap {
            geometry: map_geometry,
            feature_tags,
            countries,
            provinces: None,
        };

        let mut state = GameState::new(moc_core::ScenarioId::ModernDay2016);
        map.seed(&mut state);
        assert_eq!(state.countries.len(), 2);
        assert_eq!(
            state
                .country(CountryTag::new("FRA").unwrap())
                .unwrap()
                .population,
            1000
        );
    }
}
