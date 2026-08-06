//! The loaded world map, and the background job that produces it.
//!
//! Reading and tessellating the world takes long enough to be visible, so it
//! runs on a worker thread while the main menu stays responsive. Nothing in the
//! menu needs the map until a game actually starts.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread::JoinHandle;

use moc_core::{Country, CountryTag, GameState};
use moc_geo::{Equirectangular, MapGeometry};
use moc_map::{
    Hierarchy, HistoricalNames, PopulationTable, ProvinceOverlay, ProvinceRaster, TraceOptions,
};

/// The administrative map: the hierarchy, the artwork it indexes and the
/// overlay geometry drawn from it.
pub struct Provinces {
    pub hierarchy: Hierarchy,
    /// Province index per pixel; what a click resolves through.
    pub raster: ProvinceRaster,
    pub overlay: ProvinceOverlay,
    /// Opening-day population, one column per scenario year. Empty when the
    /// map ships no figures, which leaves a campaign playable with none.
    pub population: PopulationTable,
    /// National totals per year, summed from the table once at load.
    ///
    /// The new game screen shows a nation's population before any campaign
    /// exists, and re-summing 30,000 provinces for every row of a scrolling
    /// list would be visible. Summing once is not.
    pub country_population: BTreeMap<i32, HashMap<String, u64>>,
    /// Scenario-specific name overrides — Istanbul was Constantinople in 1836.
    /// Empty when the map ships none, which leaves every province with its
    /// `provinces.csv` name in every scenario.
    pub historical_names: HistoricalNames,
}

/// Countries the base map carries as their own separate features, but which
/// are also claimed in full by another country, paired with that claimant.
///
/// The map geometry itself never changes: Somaliland, Kosovo and Palestine
/// are always distinct polygons, in every scenario. What changes is whether
/// [`GameState::disputed_countries_enabled`] is off, in which case each one
/// is folded into its claimant instead of starting as its own nation.
const DISPUTED_CLAIMANTS: &[(&str, &str)] = &[("SOL", "SOM"), ("KOS", "SRB"), ("PSX", "ISR")];

/// The claimant a disputed country joins when disputed countries are
/// disabled, or `None` if the tag is not one of the disputed ones.
pub fn claimant_of(tag: CountryTag) -> Option<CountryTag> {
    DISPUTED_CLAIMANTS
        .iter()
        .find(|(disputed, _)| *disputed == tag.as_str())
        .map(|(_, claimant)| CountryTag::new(claimant).expect("claimant tags are valid"))
}

/// Whether a tag is one the base map carries as a disputed country.
pub fn is_disputed(tag: CountryTag) -> bool {
    DISPUTED_CLAIMANTS
        .iter()
        .any(|(disputed, _)| *disputed == tag.as_str())
}

/// Finds, for each disputed country, the border segments it shares with its
/// claimant — the internal seam that should stop reading as a border once
/// the two are merged into one country.
///
/// Matched by exact endpoint equality rather than a distance threshold: the
/// source data gives adjacent countries the same literal boundary
/// coordinates, so the same projection applied to the same input produces
/// bit-identical floats on both sides of a shared edge. A coastline has no
/// such twin and is correctly left alone — only an edge actually shared with
/// the claimant is hidden, not the disputed country's whole outline.
fn disputed_internal_borders(geometry: &MapGeometry, feature_tags: &[CountryTag]) -> HashSet<u32> {
    let mut hidden = HashSet::new();

    for (disputed, claimant) in DISPUTED_CLAIMANTS {
        let disputed_tag = CountryTag::new(disputed).expect("disputed tags are valid");
        let claimant_tag = CountryTag::new(claimant).expect("claimant tags are valid");
        let Some(disputed_index) = feature_tags.iter().position(|&t| t == disputed_tag) else {
            continue;
        };
        let Some(claimant_index) = feature_tags.iter().position(|&t| t == claimant_tag) else {
            continue;
        };

        let claimant_range = geometry.features[claimant_index].border_range.clone();
        let mut claimant_edges: HashMap<[u32; 4], u32> = HashMap::new();
        for i in claimant_range {
            let segment = geometry.borders[i as usize];
            claimant_edges.insert(edge_key(segment.start, segment.end), i);
        }

        let disputed_range = geometry.features[disputed_index].border_range.clone();
        for i in disputed_range {
            let segment = geometry.borders[i as usize];
            if let Some(&claimant_edge) = claimant_edges.get(&edge_key(segment.start, segment.end))
            {
                hidden.insert(i);
                hidden.insert(claimant_edge);
            }
        }
    }

    hidden
}

/// A hashable key for a segment's endpoints, order-independent so a shared
/// edge matches regardless of which direction each polygon's ring winds it.
fn edge_key(a: [f32; 2], b: [f32; 2]) -> [u32; 4] {
    let a = [a[0].to_bits(), a[1].to_bits()];
    let b = [b[0].to_bits(), b[1].to_bits()];
    if a <= b {
        [a[0], a[1], b[0], b[1]]
    } else {
        [b[0], b[1], a[0], a[1]]
    }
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
    /// Border segments lying exactly on the seam between a disputed country
    /// and its claimant — indices into `geometry.borders`. Drawn as normal
    /// while disputed countries are enabled; skipped when they are not, so a
    /// merged claimant reads as one country rather than two glued together.
    pub disputed_internal_borders: HashSet<u32>,
}

impl WorldMap {
    /// Loads and tessellates the base map, then derives countries from it.
    pub fn load(assets: &std::path::Path) -> Result<Self, moc_geo::SourceError> {
        let geometry = moc_geo::load_world_map(assets, &Equirectangular)?;
        let (feature_tags, countries) = derive_countries(&geometry);
        let disputed_internal_borders = disputed_internal_borders(&geometry, &feature_tags);
        Ok(Self {
            geometry,
            feature_tags,
            countries,
            provinces: load_provinces(&assets.join(moc_map::MAP_DIRECTORY)),
            disputed_internal_borders,
        })
    }

    /// Populates a fresh game state with this map's countries and population.
    ///
    /// Which population depends on the scenario: the map carries a column per
    /// start year, and the campaign takes the one matching its own. A scenario
    /// set in a year the map says nothing about starts with an empty world
    /// rather than with the wrong century's figures.
    ///
    /// Country populations are *summed from the provinces seeded here*, not
    /// copied from the country data, so the figure on a country and the figures
    /// on its provinces agree from the first frame — and keep agreeing, because
    /// the country's is derived again whenever it is asked for.
    pub fn seed(&self, state: &mut GameState) {
        let year = state.scenario.start_date().year();
        let column = self
            .provinces
            .as_ref()
            .and_then(|provinces| provinces.population.column(year));

        if let (Some(column), Some(provinces)) = (column, self.provinces.as_ref()) {
            state.set_province_populations(column.to_vec());
            let mut totals = moc_map::population::country_totals(&provinces.hierarchy, column);
            if !state.disputed_countries_enabled {
                fold_disputed_totals(&mut totals);
            }
            for country in self.countries.values() {
                if !state.disputed_countries_enabled && is_disputed(country.tag) {
                    continue;
                }
                let mut country = country.clone();
                country.population = totals.get(country.tag.as_str()).copied().unwrap_or(0);
                state.insert_country(country);
            }
            log::info!(
                "seeded {} with a world population of {}",
                year,
                state.world_population()
            );
            return;
        }

        log::warn!("no population figures for {year}; countries start empty");
        for country in self.countries.values() {
            if !state.disputed_countries_enabled && is_disputed(country.tag) {
                continue;
            }
            let mut country = country.clone();
            country.population = 0;
            state.insert_country(country);
        }
    }

    /// Every country tag, in the order the new game screen should list them.
    pub fn playable_countries(&self) -> impl Iterator<Item = &Country> {
        self.countries.values()
    }

    /// A country's population in a given year, before any campaign exists.
    ///
    /// Zero for a year the map has no figures for, which is what lets the new
    /// game screen show 1836 populations on the grand campaign and present-day
    /// ones on the modern scenario without either knowing about the other.
    ///
    /// When `disputed_countries_enabled` is false this already folds a
    /// claimant's disputed territory into its own figure, so the new game
    /// screen shows the same number the campaign will actually start with.
    pub fn country_population(
        &self,
        year: i32,
        tag: CountryTag,
        disputed_countries_enabled: bool,
    ) -> u64 {
        let Some(totals) = self
            .provinces
            .as_ref()
            .and_then(|provinces| provinces.country_population.get(&year))
        else {
            return 0;
        };
        let own = totals.get(tag.as_str()).copied().unwrap_or(0);
        if disputed_countries_enabled {
            return own;
        }
        if is_disputed(tag) {
            return 0;
        }
        own + DISPUTED_CLAIMANTS
            .iter()
            .filter(|(_, claimant)| *claimant == tag.as_str())
            .filter_map(|(disputed, _)| totals.get(*disputed))
            .sum::<u64>()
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

    // Population is content the map may simply not have yet, so a missing or
    // broken table costs the figures rather than the province layer.
    let population = match PopulationTable::load(directory, &hierarchy) {
        Ok(table) => {
            log::info!("population figures for {:?}", table.years());
            table
        }
        Err(error) => {
            log::warn!("no population figures: {error}");
            PopulationTable::default()
        }
    };

    let counts = hierarchy.counts();
    log::info!(
        "province layer ready: {} provinces, {} states, {} regions, {} continents",
        counts.provinces,
        counts.states,
        counts.regions,
        counts.continents,
    );
    let country_population = population
        .years()
        .iter()
        .map(|&year| {
            let column = population.column(year).unwrap_or(&[]);
            (
                year,
                moc_map::population::country_totals(&hierarchy, column),
            )
        })
        .collect();

    // Missing or broken name overrides cost only the overrides: every province
    // still has the name in `provinces.csv`, in every scenario.
    let historical_names = match HistoricalNames::load(directory, &hierarchy) {
        Ok(names) => names,
        Err(error) => {
            log::warn!("no historical province names: {error}");
            HistoricalNames::default()
        }
    };

    Some(Provinces {
        hierarchy,
        raster,
        overlay,
        population,
        country_population,
        historical_names,
    })
}

/// Folds each disputed country's population total into its claimant's, so a
/// claimant's figure is correct even though its own province hierarchy never
/// included the disputed country's provinces.
fn fold_disputed_totals(totals: &mut HashMap<String, u64>) {
    for (disputed, claimant) in DISPUTED_CLAIMANTS {
        if let Some(total) = totals.remove(*disputed) {
            *totals.entry((*claimant).to_owned()).or_insert(0) += total;
        }
    }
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
    use moc_geo::{Bounds, Equirectangular, FeatureAttributes, MapFeature};

    /// A square feature, ring given as a list of `[lon, lat]` corners.
    fn square(id: &str, name: &str, corners: &[[f64; 2]]) -> moc_geo::Feature {
        moc_geo::Feature {
            attributes: FeatureAttributes {
                id: Some(id.to_owned()),
                name: name.to_owned(),
                population: Some(1000),
                continent: None,
            },
            polygons: vec![moc_geo::Polygon {
                exterior: corners.to_vec(),
                holes: Vec::new(),
            }],
        }
    }

    fn feature(id: Option<&str>, name: &str) -> MapFeature {
        MapFeature {
            attributes: FeatureAttributes {
                id: id.map(str::to_owned),
                name: name.to_owned(),
                population: Some(1000),
                continent: None,
            },
            index_range: 0..3,
            border_range: 0..0,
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
    fn claimant_of_resolves_every_disputed_country() {
        assert_eq!(
            claimant_of(CountryTag::new("SOL").unwrap()).map(|t| t.as_str().to_owned()),
            Some("SOM".to_owned())
        );
        assert_eq!(
            claimant_of(CountryTag::new("KOS").unwrap()).map(|t| t.as_str().to_owned()),
            Some("SRB".to_owned())
        );
        assert_eq!(
            claimant_of(CountryTag::new("PSX").unwrap()).map(|t| t.as_str().to_owned()),
            Some("ISR".to_owned())
        );
        assert_eq!(claimant_of(CountryTag::new("USA").unwrap()), None);
    }

    #[test]
    fn is_disputed_only_flags_the_three_disputed_tags() {
        assert!(is_disputed(CountryTag::new("SOL").unwrap()));
        assert!(is_disputed(CountryTag::new("KOS").unwrap()));
        assert!(is_disputed(CountryTag::new("PSX").unwrap()));
        assert!(!is_disputed(CountryTag::new("SOM").unwrap()));
        assert!(!is_disputed(CountryTag::new("USA").unwrap()));
    }

    #[test]
    fn folding_totals_adds_each_disputed_figure_onto_its_claimant() {
        let mut totals: HashMap<String, u64> = HashMap::new();
        totals.insert("SOM".to_owned(), 15_000_000);
        totals.insert("SOL".to_owned(), 5_600_000);
        totals.insert("USA".to_owned(), 321_000_000);

        fold_disputed_totals(&mut totals);

        assert_eq!(totals.get("SOM"), Some(&20_600_000));
        assert_eq!(totals.get("SOL"), None, "the disputed entry is folded away");
        assert_eq!(totals.get("USA"), Some(&321_000_000));
    }

    #[test]
    fn folding_totals_still_creates_the_claimant_if_it_had_no_figure_of_its_own() {
        // A claimant with no provinces of its own on this map would otherwise
        // vanish from the totals entirely instead of inheriting the figure.
        let mut totals: HashMap<String, u64> = HashMap::new();
        totals.insert("KOS".to_owned(), 1_800_000);

        fold_disputed_totals(&mut totals);

        assert_eq!(totals.get("SRB"), Some(&1_800_000));
        assert_eq!(totals.get("KOS"), None);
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
            disputed_internal_borders: HashSet::new(),
        };
        assert_eq!(map.feature_of(CountryTag::new("FRA").unwrap()), Some(1));
        assert_eq!(map.feature_of(CountryTag::new("ZZZ").unwrap()), None);
    }

    #[test]
    fn seeding_without_a_province_layer_leaves_countries_empty() {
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
            disputed_internal_borders: HashSet::new(),
        };

        let mut state = GameState::new(moc_core::ScenarioId::ModernDay2016);
        map.seed(&mut state);
        assert_eq!(state.countries.len(), 2);

        // A country's population is summed from its provinces, so with no
        // province layer there is nothing to sum and the figure is zero. The
        // map feature's own estimate is deliberately not used as a stand-in:
        // one that disagreed with the provinces would be worse than none.
        assert_eq!(
            state
                .country(CountryTag::new("FRA").unwrap())
                .unwrap()
                .population,
            0
        );
        assert_eq!(state.world_population(), 0);
    }

    #[test]
    fn disabling_disputed_countries_leaves_them_out_of_the_seeded_state() {
        let map_geometry = geometry(vec![
            feature(Some("SOM"), "Somalia"),
            feature(Some("SOL"), "Somaliland"),
            feature(Some("USA"), "United States of America"),
        ]);
        let (feature_tags, countries) = derive_countries(&map_geometry);
        let map = WorldMap {
            geometry: map_geometry,
            feature_tags,
            countries,
            provinces: None,
            disputed_internal_borders: HashSet::new(),
        };

        let mut state = GameState::new(moc_core::ScenarioId::ModernDay2016);
        state.disputed_countries_enabled = false;
        map.seed(&mut state);

        assert_eq!(state.countries.len(), 2, "Somaliland should not be seeded");
        assert!(state.country(CountryTag::new("SOL").unwrap()).is_none());
        assert!(state.country(CountryTag::new("SOM").unwrap()).is_some());
    }

    #[test]
    fn enabling_disputed_countries_seeds_them_as_their_own_nation() {
        let map_geometry = geometry(vec![
            feature(Some("SOM"), "Somalia"),
            feature(Some("SOL"), "Somaliland"),
        ]);
        let (feature_tags, countries) = derive_countries(&map_geometry);
        let map = WorldMap {
            geometry: map_geometry,
            feature_tags,
            countries,
            provinces: None,
            disputed_internal_borders: HashSet::new(),
        };

        let mut state = GameState::new(moc_core::ScenarioId::ModernDay2016);
        assert!(state.disputed_countries_enabled, "on by default");
        map.seed(&mut state);

        assert_eq!(state.countries.len(), 2);
        assert!(state.country(CountryTag::new("SOL").unwrap()).is_some());
    }

    /// Somalia's northern edge has a vertex at the point where Somaliland
    /// meets it, splitting that edge exactly where Somaliland's own southern
    /// edge starts — the way two adjacent countries actually share a border
    /// vertex-for-vertex in the source data. The rest of each shape is a
    /// plain coastline, matching nothing on the other feature.
    fn som_and_sol_features() -> Vec<moc_geo::Feature> {
        vec![
            square(
                "SOM",
                "Somalia",
                &[[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [1.0, 1.0], [0.0, 1.0]],
            ),
            square(
                "SOL",
                "Somaliland",
                &[[0.0, 1.0], [1.0, 1.0], [1.0, 2.0], [0.0, 2.0]],
            ),
            square(
                "USA",
                "United States of America",
                &[[10.0, 10.0], [11.0, 10.0], [11.0, 11.0], [10.0, 11.0]],
            ),
        ]
    }

    #[test]
    fn finds_exactly_the_shared_edge_between_a_disputed_country_and_its_claimant() {
        let features = som_and_sol_features();
        let geometry = moc_geo::tessellate::build(&features, &Equirectangular);
        let tags = [
            CountryTag::new("SOM").unwrap(),
            CountryTag::new("SOL").unwrap(),
            CountryTag::new("USA").unwrap(),
        ];

        let hidden = disputed_internal_borders(&geometry, &tags);

        // One copy of the shared edge from each feature's own ring.
        assert_eq!(
            hidden.len(),
            2,
            "expected one segment from each side: {hidden:?}"
        );
        for &index in &hidden {
            let segment = geometry.borders[index as usize];
            let is_shared_edge = (segment.start == [1.0, 1.0] && segment.end == [0.0, 1.0])
                || (segment.start == [0.0, 1.0] && segment.end == [1.0, 1.0]);
            assert!(is_shared_edge, "hid the wrong segment: {segment:?}");
        }
    }

    #[test]
    fn leaves_every_coastline_and_unrelated_border_alone() {
        let features = som_and_sol_features();
        let geometry = moc_geo::tessellate::build(&features, &Equirectangular);
        let tags = [
            CountryTag::new("SOM").unwrap(),
            CountryTag::new("SOL").unwrap(),
            CountryTag::new("USA").unwrap(),
        ];

        let hidden = disputed_internal_borders(&geometry, &tags);

        // Somalia has 5 edges, Somaliland 4, the USA square 4: 13 in total,
        // and only the two making up the shared edge should ever be hidden.
        assert_eq!(geometry.borders.len(), 13);
        assert_eq!(hidden.len(), 2);
    }

    #[test]
    fn does_nothing_when_a_disputed_pair_is_not_on_the_map() {
        // A map with Somaliland but not Somalia — nothing to fold it into, so
        // nothing should be flagged, and this must not panic.
        let features = vec![square(
            "SOL",
            "Somaliland",
            &[[0.0, 1.0], [1.0, 1.0], [1.0, 2.0], [0.0, 2.0]],
        )];
        let geometry = moc_geo::tessellate::build(&features, &Equirectangular);
        let tags = [CountryTag::new("SOL").unwrap()];

        assert!(disputed_internal_borders(&geometry, &tags).is_empty());
    }
}
