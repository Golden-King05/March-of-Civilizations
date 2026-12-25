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
    /// The measured ways over the sea (`docs/shipping.md`). `None` when the map ships none.
    pub sea: Option<Arc<moc_core::shipping::SeaRoutes>>,
    /// What each canal charged at each start date.
    pub toll_history: Vec<moc_core::shipping::HistoricToll>,
    pub hierarchy: Hierarchy,
    /// Province index per pixel; what a click resolves through.
    pub raster: ProvinceRaster,
    pub overlay: ProvinceOverlay,
    /// Opening-day population, one column per scenario year. Empty when the
    /// map ships no figures, which leaves a campaign playable with none.
    pub population: PopulationTable,
    /// The authored starting capitals. Mostly empty by design: the default is
    /// the largest named place, and this file is for the cases where history
    /// and size disagree.
    pub capitals: moc_map::Capitals,
    /// Who lives in each state. Mostly empty too, for a plainer reason: only
    /// North America has been written yet.
    pub cultures: moc_map::CultureTable,
    /// Where a province speaks something other than what its cultures speak at home: the
    /// Cherokee of North Carolina speak English, those of Oklahoma English and Cherokee.
    pub languages: moc_map::LanguageTable,
    /// The real canals, each with the provinces it crosses and the canal buildings in each.
    pub canals: Vec<CanalStretches>,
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
    /// What each place can farm, fish and dig. Empty when the map ships no
    /// resource tables, which leaves a campaign playable with nothing to build.
    pub resources: moc_map::ResourceTable,
    /// The parts provinces are cut into, which only a map mode shows until the game has to split one off.
    /// Empty when the map ships none.
    pub subprovinces: moc_map::SubprovinceTable,
    /// The outlines of the sub-province map, for drawing it. `None` without one.
    pub sub_overlay: Option<ProvinceOverlay>,
}

/// Countries the base map carries as their own separate features, but which
/// are also claimed in full by another country, paired with that claimant.
///
/// The map geometry itself never changes: Somaliland, Kosovo and Palestine
/// are always distinct polygons, in every scenario. What changes is whether
/// [`GameState::disputed_countries_enabled`] is off, in which case each one
/// is folded into its claimant instead of starting as its own nation.
const DISPUTED_CLAIMANTS: &[(&str, &str)] = &[("SOL", "SOM"), ("KOS", "SRB"), ("PSX", "ISR")]; // no-tr: log text or a country code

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

/// For every border segment, the segment on a *different* feature that
/// traces the exact same edge, plus which feature each segment belongs to.
///
/// This is not specific to disputed countries: it is the shared boundary
/// between every pair of adjacent features on the whole map, found once from
/// the geometry alone. Two adjacent features sharing an edge with no twin —
/// a coastline, or a border facing a feature dropped during tessellation —
/// simply have no entry, so nothing about them is ever touched. Whether a
/// found twin is actually hidden is a separate, later decision based on who
/// currently owns each side (see [`WorldMap::hidden_borders`]), so this
/// general geometric match works for any pair of countries that end up under
/// one owner — not just disputed countries, and not only a fixed pair at
/// that, since a whole-country annex can eliminate any country on the map.
///
/// Matched by exact endpoint equality rather than a distance threshold: the
/// source data gives adjacent features the same literal boundary
/// coordinates, so the same projection applied to the same input produces
/// bit-identical floats on both sides of a shared edge.
fn border_twins(geometry: &MapGeometry) -> (HashMap<u32, u32>, Vec<u32>) {
    let mut owner = vec![0u32; geometry.borders.len()];
    for (feature_index, feature) in geometry.features.iter().enumerate() {
        for i in feature.border_range.clone() {
            owner[i as usize] = feature_index as u32;
        }
    }

    let mut first_seen: HashMap<[u32; 4], u32> = HashMap::with_capacity(geometry.borders.len());
    let mut twins = HashMap::new();
    for (index, segment) in geometry.borders.iter().enumerate() {
        let index = index as u32;
        let key = edge_key(segment.start, segment.end);
        match first_seen.get(&key) {
            Some(&other) if owner[other as usize] != owner[index as usize] => {
                twins.insert(index, other);
                twins.insert(other, index);
            }
            // Either the first segment on this edge, or a second one from
            // the *same* feature — a ring should never revisit its own edge,
            // but if source data ever did, treating it as a shared border
            // would be wrong, so it is simply left alone.
            _ => {
                first_seen.insert(key, index);
            }
        }
    }

    (twins, owner)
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
    /// For a border segment, the segment on the neighbouring feature that
    /// traces the same edge — the shared boundary a merge could hide.
    /// Geometric fact about the map, computed once at load; it says nothing
    /// about which of these are actually hidden today, since that depends on
    /// who currently owns each side (see [`WorldMap::hidden_borders`]).
    pub border_twins: HashMap<u32, u32>,
    /// The feature each border segment belongs to, parallel to
    /// `geometry.borders`.
    pub border_owner: Vec<u32>,
    /// Lake and river geometry as read from disk. `None` when the map
    /// directory has no water assets, in which case the game runs without them
    /// exactly as it did before they existed.
    ///
    /// Kept unprojected and unfiltered because which bodies exist depends on
    /// the year being played — reservoirs and canals have opening dates — and
    /// the world map is loaded once, before any scenario has been chosen.
    pub water: Option<crate::water::Source>,
}

impl WorldMap {
    /// Loads and tessellates the base map, then derives countries from it.
    pub fn load(assets: &std::path::Path) -> Result<Self, moc_geo::SourceError> {
        let geometry = moc_geo::load_world_map(assets, &Equirectangular)?;
        let (feature_tags, countries) = derive_countries(&geometry);
        let (border_twins, border_owner) = border_twins(&geometry);
        let map_directory = assets.join(moc_map::MAP_DIRECTORY);
        Ok(Self {
            geometry,
            feature_tags,
            countries,
            provinces: load_provinces(&map_directory),
            border_twins,
            border_owner,
            water: crate::water::load(&map_directory),
        })
    }

    /// The border segments that should not be drawn because both sides of
    /// them currently belong to the same country — the seam a merged
    /// disputed country or an annexed one leaves behind, found generally
    /// rather than by checking a fixed list of country pairs.
    ///
    /// `owner` resolves a feature's tag to whoever currently holds it — the
    /// caller's job, not this one's, since that can mean "itself" (nothing
    /// merged), a disputed country's claimant, or an eliminated country's
    /// annexer, and only [`GameState`] knows which. This method only ever
    /// asks "do the two sides of this edge currently resolve to the same
    /// country," so any new way for two features to end up under one owner
    /// works here without changing anything in this function.
    pub fn hidden_borders(&self, owner: impl Fn(CountryTag) -> CountryTag) -> HashSet<u32> {
        let mut hidden = HashSet::new();
        for (&segment, &twin) in &self.border_twins {
            let a = self.feature_tags[self.border_owner[segment as usize] as usize];
            let b = self.feature_tags[self.border_owner[twin as usize] as usize];
            if owner(a) == owner(b) {
                hidden.insert(segment);
            }
        }
        hidden
    }

    /// Gives every province to the country the map places it in.
    ///
    /// This is the one place the map's borders are read as ownership: a new game
    /// starts here, and from then on the table in the game state is the record of
    /// who owns what and the map's own country data is not consulted for it again.
    /// A disputed country's provinces start as its claimant's when disputed
    /// countries are off, so that nobody holds a province for a country that does
    /// not exist in this game.
    pub fn seed_ownership(&self, state: &mut GameState) {
        let Some(provinces) = self.provinces.as_ref() else {
            return;
        };
        let mut owners: Vec<Option<CountryTag>> = Vec::new();
        for province in provinces.hierarchy.provinces() {
            let index = province.id.0 as usize;
            if owners.len() <= index {
                owners.resize(index + 1, None);
            }
            let tag = provinces
                .hierarchy
                .state(province.state)
                .and_then(|state| state.country.as_deref())
                .and_then(|code| CountryTag::new(code).ok());
            owners[index] = tag.map(|tag| {
                if state.disputed_countries_enabled {
                    tag
                } else {
                    claimant_of(tag).unwrap_or(tag)
                }
            });
        }
        state.set_province_owners(owners);
    }

    /// Works out, for every province, which goods a homestead there can sell.
    ///
    /// A homestead sells only what grows or lives where it stands, out of the short
    /// list a homestead may sell at all (`homestead_goods.csv`): the crops its
    /// climate allows, the produce of the animals the district keeps, wild game in
    /// range, fish where there is water. It reads the map once and keeps the
    /// answer in the game state, which does not save it, so a loaded game calls
    /// this again.
    pub fn seed_local_goods(&self, state: &mut GameState, catalogue: &moc_core::Catalogue) {
        use moc_core::economy::Local;
        let (Some(provinces), Some(homestead)) = (self.provinces.as_ref(), catalogue.homestead())
        else {
            return;
        };
        let year = state.scenario.start_date().year();
        state.province_local_goods.clear();
        for province in provinces.hierarchy.provinces() {
            let farming = provinces.resources.farming(province.id);
            let has = |list: &[String], keys: &[String]| keys.iter().any(|key| list.contains(key));
            let mut goods = Vec::new();
            for entry in &homestead.goods {
                let exists = catalogue
                    .get(entry.good)
                    .is_some_and(|good| good.exists_in(year));
                let local = exists
                    && match &entry.local {
                        Local::Crop(keys) => farming.is_some_and(|f| has(&f.crops, keys)),
                        Local::Animal(keys) => farming.is_some_and(|f| has(&f.pastures, keys)),
                        Local::Game(keys) => farming.is_some_and(|f| has(&f.game, keys)),
                        Local::Marine => provinces.resources.marine_space(province.id) > 0,
                    };
                if local {
                    goods.push(entry.good);
                }
            }
            if !goods.is_empty() {
                state.province_local_goods.insert(province.id.0, goods);
            }
        }
    }

    /// Tells the game how much forest and wild country each province has room for, so it
    /// can tell how hard the lumber camps and hunting posts in a province are working it
    /// against what is there. Read from the map, which does not change, and not saved: a
    /// loaded game calls this again.
    pub fn seed_stock_room(&self, state: &mut GameState) {
        let Some(provinces) = self.provinces.as_ref() else {
            return;
        };
        for province in provinces.hierarchy.provinces() {
            state.stocks.set_room(
                province.id.0,
                provinces.resources.forest(province.id),
                provinces.resources.wilderness(province.id),
            );
        }
    }

    /// Tells the game what peoples and faiths will not buy and cannot get enough of (see
    /// [`moc_core::taste`]). The permanent tastes are read from the culture files and not saved, so
    /// a loaded game calls this too; `begin` is true only for a new campaign, which starts with the
    /// fads the files schedule. A saved game keeps the fads it had.
    pub fn seed_tastes(&self, state: &mut GameState, cultures: &moc_core::Cultures, begin: bool) {
        state.tastes = cultures.tastes().clone();
        if begin {
            state.trends = state.tastes.scheduled().to_vec();
        }
    }

    /// Tells the game who lives where and which provinces touch, so that people moving between countries
    /// can go where their own people already are (see [`moc_core::immigration`]).
    ///
    /// Read from the map, which does not change, and not saved: a loaded game calls this again. Only
    /// the modern campaign has the data; without it people leave at a flat rate instead.
    /// Puts into the game which provinces touch over land and how far apart they are, which delivery charges are
    /// measured on. The map's, so it is put back when a game is loaded.
    pub fn seed_freight_map(&self, state: &mut GameState) {
        let Some(provinces) = self.provinces.as_ref() else {
            return;
        };
        let all = provinces.hierarchy.provinces();
        let shapes = provinces.raster.shapes();
        let is_land = |id: moc_map::ProvinceId| {
            provinces
                .hierarchy
                .province(id)
                .is_some_and(|province| !province.is_water)
        };
        let pairs = provinces.raster.adjacency().iter().filter_map(|&(a, b)| {
            if !is_land(a) || !is_land(b) {
                return None;
            }
            let (from, to) = (shapes.get(a.index())?.center, shapes.get(b.index())?.center);
            Some((a.0, b.0, kilometres(from, to)))
        });
        let states = all.iter().map(|province| province.state.0 as u16).collect();
        state.freight_map = Some(std::sync::Arc::new(
            moc_core::delivery::FreightMap::new(all.len(), pairs).with_states(states),
        ));
    }

    pub fn seed_migration_map(&self, state: &mut GameState, cultures: &moc_core::Cultures) {
        use moc_core::immigration::{MapInput, MigrationMap};
        if state.scenario != moc_core::ScenarioId::ModernDay2016 {
            return;
        }
        let Some(provinces) = self.provinces.as_ref() else {
            return;
        };
        let year = state.scenario.start_date().year();
        let all = provinces.hierarchy.provinces();
        let mut input = MapInput {
            neighbours: vec![Vec::new(); all.len()],
            cultures: vec![Vec::new(); all.len()],
            languages: vec![Vec::new(); all.len()],
            culture_speech: Vec::new(),
        };
        let is_land = |id: moc_map::ProvinceId| {
            provinces
                .hierarchy
                .province(id)
                .is_some_and(|province| !province.is_water)
        };
        for &(a, b) in provinces.raster.adjacency() {
            if is_land(a) && is_land(b) && a.index() < all.len() && b.index() < all.len() {
                input.neighbours[a.index()].push(b.0);
                input.neighbours[b.index()].push(a.0);
            }
        }
        for province in all.iter().filter(|province| !province.is_water) {
            let at = province.id.index();
            // Where migrants have already settled, who lives there is what was saved.
            let peoples: Vec<moc_map::cultures::Share> =
                match state.province_peoples.get(&province.id.0) {
                    Some(saved) => saved
                        .iter()
                        .map(|(key, share)| moc_map::cultures::Share {
                            culture: key.clone(),
                            share: *share,
                        })
                        .collect(),
                    None => provinces.cultures.of(province.id, year),
                };
            input.languages[at] = provinces
                .languages
                .of_shares(province.id, year, &peoples, cultures)
                .into_iter()
                .map(|share| (share.culture, share.share))
                .collect();
            input.cultures[at] = peoples
                .into_iter()
                .map(|share| (share.culture, share.share))
                .collect();
        }
        // What every people speaks at home, for those who arrive from elsewhere.
        input.culture_speech = cultures
            .cultures()
            .iter()
            .map(|culture| {
                let speech = culture
                    .at_home()
                    .into_iter()
                    .filter_map(|(id, weight)| {
                        cultures
                            .language(id)
                            .map(|language| (language.key.clone(), weight))
                    })
                    .collect();
                (culture.key.clone(), speech)
            })
            .collect();
        let people: Vec<u32> = (0..all.len() as u32)
            .map(|province| state.province_population(province))
            .collect();
        state.migration_map = Some(MigrationMap::build(
            input,
            cultures.diaspora(),
            &state.province_owners,
            &people,
        ));
    }

    /// Puts up the buildings a 2016 campaign begins with: the dams, wind farms and solar parks, the
    /// geothermal fields and the lumber camps of the real world, where they really are
    /// (`start_industry_2016.csv`, built from real data by `tools/build-start-industry.py`).
    ///
    /// Each stands in the province named, belongs to whoever holds it, is set to what the table says
    /// and is worked the way it says. Nothing is paid for and nothing is built over time: they are
    /// standing the first day, and are ordinary buildings from then on. The 1836 campaign starts bare.
    /// Returns how many buildings went up.
    /// Gives every province with people the homes a campaign opens with, so that nobody starts without a roof:
    /// the bigger the province, the denser the building subtype. Returns how many buildings went up.
    ///
    /// STAND-IN(housing-by-size): which building subtype a province has is guessed from how many live there, not
    /// taken from any record of how its people are housed.
    pub fn seed_housing(&self, state: &mut GameState, catalogue: &moc_core::Catalogue) -> u32 {
        let Some(provinces) = self.provinces.as_ref() else {
            return 0;
        };
        let rate = catalogue
            .income()
            .map_or(0.0, |income| income.housing_per_capita);
        let Some(housing) = catalogue.housing() else {
            return 0;
        };
        let modern = state.scenario == moc_core::ScenarioId::ModernDay2016;
        let mut placed = 0;
        for province in provinces.hierarchy.provinces() {
            let id = province.id;
            let Some(owner) = state.province_owner(id.0) else {
                continue;
            };
            if !state.countries.contains_key(&owner) {
                continue;
            }
            let people = f64::from(state.province_population(id.0));
            if people < 1.0 {
                continue;
            }
            // Smallest first: the largest the province's size reaches is what it is built of.
            let kinds: &[(f64, &str)] = if modern {
                &[
                    (0.0, "mobile_homes"),
                    (30_000.0, "single_family"),
                    (80_000.0, "row_houses"),
                    (200_000.0, "apartment_block"),
                    (1_000_000.0, "mid_rise"),
                    (3_000_000.0, "high_rise"),
                ]
            } else {
                &[(0.0, "single_family"), (100_000.0, "row_houses")]
            };
            let Some(&(_, key)) = kinds.iter().rev().find(|(least, _)| people >= *least) else {
                continue;
            };
            let Some(kind) = catalogue.id_of(key) else {
                continue;
            };
            let each: f32 = catalogue
                .outputs_of(kind, moc_core::Building::Housing)
                .iter()
                .filter(|output| output.good == housing)
                .map(|output| output.amount)
                .sum();
            if each <= 0.0 {
                continue;
            }
            let units = people * f64::from(rate);
            let count = ((units / f64::from(each)).round() as u32).max(1);
            let plot = moc_core::Plot {
                state: province.state.0,
                province: id.0,
                owner,
            };
            state
                .industry
                .place(plot, moc_core::Building::Housing, count);
            state
                .industry
                .assign(plot, moc_core::Building::Housing, kind, count);
            placed += count;
        }
        placed
    }

    /// Notes what each canal charged at the campaign's start date, for its opening toll.
    pub fn seed_canal_tolls(&self, state: &mut GameState) {
        let Some(provinces) = self.provinces.as_ref() else {
            return;
        };
        let year = state.scenario.start_date().year();
        state.canal_history = provinces
            .toll_history
            .iter()
            .filter(|toll| toll.year == year)
            .cloned()
            .collect();
    }

    /// Where the stock exchanges a campaign begins with stand: their key, the country that holds the place, and
    /// the most lived-in province of their state there, with the state.
    pub fn exchange_sites(
        &self,
        state: &GameState,
        catalogue: &moc_core::Catalogue,
    ) -> Vec<(String, moc_core::CountryTag, u32, u16)> {
        let Some(provinces) = self.provinces.as_ref() else {
            return Vec::new();
        };
        let year = state.scenario.start_date().year();
        let ground = Self::provinces_by_country(provinces, state);
        catalogue
            .named_exchanges()
            .iter()
            .filter(|exchange| exchange.from.is_none_or(|from| year >= from))
            .filter_map(|exchange| {
                ground
                    .values()
                    .flatten()
                    .filter(|(_, _, key, _)| *key == exchange.state)
                    .max_by_key(|(people, ..)| *people)
                    .map(|(_, plot, ..)| {
                        (exchange.key.clone(), plot.owner, plot.province, plot.state)
                    })
            })
            .collect()
    }

    /// Stands the canals that were open when the campaign's first day came, in every province they cross.
    pub fn seed_canals(&self, state: &mut GameState, catalogue: &moc_core::Catalogue) -> u32 {
        use moc_core::Building;
        let Some(provinces) = self.provinces.as_ref() else {
            return 0;
        };
        let year = state.scenario.start_date().year();
        let mut placed = 0;
        for (canal, stretches) in &provinces.canals {
            let Some(subtype) = catalogue.id_of(&canal.subtype) else {
                log::warn!(
                    "canal {}: no building subtype `{}`",
                    canal.key,
                    canal.subtype
                );
                continue;
            };
            if canal.opened > year {
                continue;
            }
            for &(id, count) in stretches {
                let Some(owner) = state.province_owner(id) else {
                    continue;
                };
                let Some(province) = provinces.hierarchy.province(moc_map::ProvinceId(id)) else {
                    continue;
                };
                if !state.countries.contains_key(&owner) {
                    continue;
                }
                let plot = moc_core::Plot {
                    state: province.state.0,
                    province: id,
                    owner,
                };
                state.industry.place(plot, Building::Canal, count);
                state.industry.assign(plot, Building::Canal, subtype, count);
                placed += count;
            }
        }
        placed
    }

    pub fn seed_industry(&self, state: &mut GameState, catalogue: &moc_core::Catalogue) -> u32 {
        if state.scenario != moc_core::ScenarioId::ModernDay2016 {
            return 0;
        }
        let Some(provinces) = self.provinces.as_ref() else {
            return 0;
        };
        self.seed_islands(state);
        self.seed_marks(state, catalogue);
        // The tariffs each country really charged.
        state
            .tariffs
            .adopt(catalogue.tariff_statutes(), state.days_elapsed);
        let mut placed = 0;
        for row in catalogue.start_industry() {
            let Some(id) = moc_map::hierarchy::Rgb::parse_hex(&row.hex)
                .and_then(|color| provinces.hierarchy.province_by_color(color))
            else {
                continue;
            };
            let Some(owner) = state.province_owner(id.0) else {
                continue;
            };
            let Some(province) = provinces.hierarchy.province(id) else {
                continue;
            };
            if !state.countries.contains_key(&owner) {
                continue;
            }
            let plot = moc_core::Plot {
                state: province.state.0,
                province: id.0,
                owner,
            };
            state.industry.place(plot, row.building, row.count);
            state
                .industry
                .assign(plot, row.building, row.good, row.count);
            if !row.modes.is_empty() {
                state
                    .industry
                    .set_mode(plot, row.building, row.good, Some(&row.modes));
            }
            placed += row.count;
        }
        placed += self.seed_dairies(state, catalogue);
        placed += self.seed_mills(state, catalogue);
        placed += self.seed_salt(state, catalogue);
        placed += self.seed_vehicles(state, catalogue);
        placed += self.seed_refineries(state, catalogue);
        self.seed_horse_meat(state, catalogue);
        placed + self.seed_island_ports(state, catalogue)
    }

    /// The provinces of each country, most lived-in first, with the keys of their state and region.
    fn provinces_by_country(
        provinces: &Provinces,
        state: &GameState,
    ) -> std::collections::BTreeMap<moc_core::CountryTag, Vec<(u32, moc_core::Plot, String, String)>>
    {
        let mut ground: std::collections::BTreeMap<
            moc_core::CountryTag,
            Vec<(u32, moc_core::Plot, String, String)>,
        > = Default::default();
        for province in provinces.hierarchy.provinces() {
            let id = province.id.0;
            let Some(owner) = state.province_owner(id) else {
                continue;
            };
            if !state.countries.contains_key(&owner) {
                continue;
            }
            let Some(home) = provinces.hierarchy.state(province.state) else {
                continue;
            };
            let region = provinces
                .hierarchy
                .region(home.region)
                .map_or_else(String::new, |region| region.key.clone());
            let plot = moc_core::Plot {
                state: province.state.0,
                province: id,
                owner,
            };
            ground.entry(owner).or_default().push((
                state.province_population(id),
                plot,
                home.key.clone(),
                region,
            ));
        }
        for places in ground.values_mut() {
            places.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.province.cmp(&b.1.province)));
        }
        ground
    }

    /// The refineries a 2016 campaign begins with, by each country's capacity that year, so that its motor vehicles
    /// have something to burn.
    ///
    /// STAND-IN(refineries): capacities are rounded public figures, and every country's refineries are taken to
    /// turn out the same mix.
    fn seed_refineries(&self, state: &mut GameState, catalogue: &moc_core::Catalogue) -> u32 {
        use moc_core::Building;
        /// Thousands of barrels a day in 2016, and the states the refineries stand in (none named: where most live).
        const REFINERIES: &[(&str, u32, &[&str])] = &[
            (
                "USA",
                18_600,
                &["usa_texas", "usa_louisiana", "usa_california"],
            ),
            (
                "CHN",
                14_200,
                &["chn_shandong", "chn_liaoning", "chn_guangdong"],
            ),
            (
                "RUS",
                6_600,
                &[
                    "rus_bashkortostan",
                    "rus_omsk",
                    "rus_samara",
                    "rus_tatarstan",
                ],
            ),
            ("IND", 4_600, &["ind_gujarat"]),
            ("JPN", 3_600, &["jpn_chiba", "jpn_kanagawa"]),
            ("KOR", 3_300, &["kor_ulsan", "kor_south_jeolla"]),
            ("SAU", 2_900, &["sau_ash_sharqiyah"]),
            ("BRA", 2_300, &["bra_sao_paulo", "bra_rio_de_janeiro"]),
            ("IRN", 2_100, &["irn_khuzestan", "irn_hormozgan"]),
            (
                "DEU",
                2_000,
                &["deu_niedersachsen", "deu_nordrhein_westfalen", "deu_bayern"],
            ),
            ("ITA", 1_900, &["ita_sicily", "ita_sardegna"]),
            ("CAN", 1_900, &["can_alberta", "can_quebec", "can_ontario"]),
            ("MEX", 1_600, &["mex_veracruz", "mex_tamaulipas"]),
            ("ESP", 1_600, &["esp_andalucia", "esp_cataluna"]),
            ("SGP", 1_500, &[]),
            ("VEN", 1_300, &[]),
            ("NLD", 1_300, &["nld_zuid_holland"]),
            (
                "FRA",
                1_300,
                &["fra_normandie", "fra_provence_alpes_cote_d_azur"],
            ),
            ("GBR", 1_200, &["gbr_hampshire", "gbr_essex"]),
            ("THA", 1_200, &[]),
            ("TWN", 1_200, &[]),
            ("ARE", 1_100, &["are_abu_dhabi"]),
            ("IDN", 1_100, &[]),
            ("KWT", 900, &["kwt_al_ahmadi"]),
            ("IRQ", 900, &["irq_al_basrah"]),
            ("EGY", 800, &[]),
            ("BEL", 800, &[]),
            ("TUR", 600, &[]),
            ("ARG", 600, &[]),
            ("DZA", 600, &[]),
            ("MYS", 600, &[]),
            ("ZAF", 500, &[]),
            ("POL", 500, &[]),
            ("GRC", 500, &[]),
            ("AUS", 400, &[]),
            ("NGA", 400, &[]),
            ("PAK", 400, &[]),
        ];
        /// A refinery for every so many thousand barrels a day.
        const EACH: u32 = 500;
        /// What a country's refineries are set to, in hundredths.
        const MIX: [(&str, u32); 7] = [
            ("diesel", 25),
            ("lpg", 22),
            ("gasoline", 22),
            ("kerosene", 15),
            ("fuel_oil", 13),
            ("jet_fuel", 2),
            ("lubricants", 1),
        ];
        /// The small products, too little wanted to be a share of every country's mix.
        const SPECIALS: [(&str, &str); 6] = [
            ("USA", "lubricants"),
            ("USA", "paraffin_wax"),
            ("CHN", "paraffin_wax"),
            ("USA", "petroleum_jelly"),
            ("CHN", "petroleum_jelly"),
            ("DEU", "lubricants"),
        ];
        let Some(provinces) = self.provinces.as_ref() else {
            return 0;
        };
        let ground = Self::provinces_by_country(provinces, state);
        let mut placed = 0;
        for &(tag, barrels, areas) in REFINERIES {
            let Some(places) = moc_core::CountryTag::new(tag)
                .ok()
                .and_then(|owner| ground.get(&owner))
            else {
                continue;
            };
            // The most lived-in province of each state named, or else of the country.
            let mut homes: Vec<moc_core::Plot> = areas
                .iter()
                .filter_map(|area| {
                    places
                        .iter()
                        .find(|(_, _, home, region)| home == area || region == area)
                })
                .map(|place| place.1)
                .collect();
            if homes.is_empty() {
                homes = places.iter().take(2).map(|place| place.1).collect();
            }
            // Each in turn goes to the product furthest behind its share.
            let total = barrels.div_ceil(EACH);
            let mut made = [0u32; MIX.len()];
            for turn in 0..total {
                let next = (0..MIX.len())
                    .max_by_key(|&at| i64::from(MIX[at].1 * (turn + 1)) - i64::from(made[at] * 100))
                    .expect("there is a mix");
                made[next] += 1;
                let Some(good) = catalogue.id_of(MIX[next].0) else {
                    continue;
                };
                let plot = homes[turn as usize % homes.len()];
                state.industry.place(plot, Building::Refinery, 1);
                state.industry.assign(plot, Building::Refinery, good, 1);
                placed += 1;
            }
            for (_, product) in SPECIALS.iter().filter(|(country, _)| *country == tag) {
                let Some(good) = catalogue.id_of(product) else {
                    continue;
                };
                state.industry.place(homes[0], Building::Refinery, 1);
                state.industry.assign(homes[0], Building::Refinery, good, 1);
                placed += 1;
            }
        }
        placed
    }

    /// Stands up each country's car industry as it was in 2016 (`vehicle_plants_2016.csv`), and beside its Vehicle
    /// Plants the Parts Works that make enough of each part for them.
    ///
    /// STAND-IN(vehicle-plants): one plant stands for so many thousand vehicles a year, and the parts are taken to be
    /// made in the country that assembles them; really they cross borders in every direction.
    fn seed_vehicles(&self, state: &mut GameState, catalogue: &moc_core::Catalogue) -> u32 {
        use moc_core::Building;
        let Some(provinces) = self.provinces.as_ref() else {
            return 0;
        };
        let ground = Self::provinces_by_country(provinces, state);
        let mut placed = 0;
        // How many parts, in plants' worth, each country's assembly asks for, and where its plants are.
        let mut parts: std::collections::BTreeMap<
            (moc_core::CountryTag, moc_core::GoodId),
            (f32, String, Vec<String>),
        > = Default::default();
        // Where the next plant of each country goes, so that they spread over its car towns.
        let mut next: std::collections::BTreeMap<moc_core::CountryTag, usize> = Default::default();
        let mut put = |state: &mut GameState,
                       owner: moc_core::CountryTag,
                       building: Building,
                       good: moc_core::GoodId,
                       method: &str,
                       areas: &[String],
                       count: u32| {
            let Some(places) = ground.get(&owner) else {
                return 0;
            };
            let mut there: Vec<moc_core::Plot> = places
                .iter()
                .filter(|(_, _, home, region)| {
                    areas.iter().any(|area| area == home || area == region)
                })
                .map(|place| place.1)
                .collect();
            if there.is_empty() {
                there = places.iter().take(8).map(|place| place.1).collect();
            }
            // One in each state named before a second in any of them: the most lived-in province of each first.
            let mut seen = std::collections::BTreeSet::new();
            let (mut spread, rest): (Vec<_>, Vec<_>) =
                there.into_iter().partition(|plot| seen.insert(plot.state));
            spread.extend(rest);
            let turn = next.entry(owner).or_default();
            for _ in 0..count {
                let plot = spread[*turn % spread.len()];
                *turn += 1;
                state.industry.place(plot, building, 1);
                state.industry.assign(plot, building, good, 1);
                state.industry.set_mode(plot, building, good, Some(method));
            }
            count
        };
        for maker in catalogue.car_makers() {
            let Ok(owner) = moc_core::CountryTag::new(&maker.country) else {
                continue;
            };
            if !state.countries.contains_key(&owner) {
                continue;
            }
            // Rounded up from a quarter of a plant, so that a smaller maker still has one.
            let count =
                (maker.thousands / thousands_a_plant(catalogue, maker.good) + 0.25).round() as u32;
            if count == 0 {
                continue;
            }
            placed += put(
                state,
                owner,
                Building::VehiclePlant,
                maker.good,
                &maker.method,
                &maker.areas,
                count,
            );
            if let Some(recipe) = catalogue.recipe_for(Building::VehiclePlant, maker.good) {
                for &(input, per_unit) in
                    [(recipe.input, recipe.per_unit)].iter().chain(&recipe.also)
                {
                    if catalogue.recipe_for(Building::PartsWorks, input).is_some() {
                        let wanted = parts
                            .entry((owner, input))
                            .or_insert_with(|| (0.0, maker.method.clone(), maker.areas.clone()));
                        wanted.0 += count as f32 / per_unit;
                    }
                }
            }
        }
        // The same method at both ends, so a plant's worth of parts is what one Parts Works makes.
        for ((owner, part), (wanted, method, areas)) in parts {
            if wanted < 0.25 {
                continue;
            }
            let count = wanted.round().max(1.0) as u32;
            placed += put(
                state,
                owner,
                Building::PartsWorks,
                part,
                &method,
                &areas,
                count,
            );
        }
        placed
    }

    /// Keeps a share of the horse herds for meat in the countries that eat it, so that there is horse meat in 2016.
    ///
    /// STAND-IN(horse-meat): the shares are estimates from how much horse meat each country produces.
    fn seed_horse_meat(&self, state: &mut GameState, catalogue: &moc_core::Catalogue) {
        use moc_core::Building;
        const SHARES: &[(&str, f32)] = &[
            ("ARG", 0.25),
            ("AUS", 0.1),
            ("BEL", 0.25),
            ("BRA", 0.05),
            ("CAN", 0.2),
            ("CHN", 0.35),
            ("FRA", 0.1),
            ("ITA", 0.3),
            ("KAZ", 0.6),
            ("KGZ", 0.5),
            ("MEX", 0.15),
            ("MNG", 0.4),
            ("POL", 0.1),
            ("RUS", 0.3),
        ];
        let Some(horses) = catalogue.id_of("horses") else {
            return;
        };
        for &(tag, share) in SHARES {
            let Ok(owner) = moc_core::CountryTag::new(tag) else {
                continue;
            };
            let herds: Vec<(moc_core::Plot, u32)> = state
                .industry
                .specialised()
                .filter(|(plot, building, good, _)| {
                    plot.owner == owner && *building == Building::Pasture && *good == horses
                })
                .map(|(plot, _, _, count)| (plot, count))
                .collect();
            let total: u32 = herds.iter().map(|(_, count)| count).sum();
            let mut left = (total as f32 * share).ceil() as u32;
            for (plot, count) in herds {
                if left == 0 {
                    break;
                }
                state
                    .industry
                    .set_mode(plot, Building::Pasture, horses, Some("meat_horses"));
                left = left.saturating_sub(count);
            }
        }
    }

    /// Gives each country the salt works its people want, on its real salt deposits.
    ///
    /// STAND-IN(salt-by-people): the deposits are the map's; how many works stand on them is worked out from the
    /// population, with a fifth over for what preserves and butter use. A country with no salt must import it.
    fn seed_salt(&self, state: &mut GameState, catalogue: &moc_core::Catalogue) -> u32 {
        use moc_core::Building;
        let (Some(provinces), Some(salt)) = (self.provinces.as_ref(), catalogue.id_of("salt"))
        else {
            return 0;
        };
        let Some(each) = catalogue
            .needs()
            .iter()
            .find(|need| need.key == "salt")
            .map(|need| f64::from(need.per_capita))
        else {
            return 0;
        };
        // What each country wants, and where its salt lies.
        let mut wanted: std::collections::BTreeMap<moc_core::CountryTag, f64> = Default::default();
        let mut lies: std::collections::BTreeMap<moc_core::CountryTag, Vec<_>> = Default::default();
        for province in provinces.hierarchy.provinces() {
            let id = province.id;
            let Some(owner) = state.province_owner(id.0) else {
                continue;
            };
            if !state.countries.contains_key(&owner) {
                continue;
            }
            *wanted.entry(owner).or_default() +=
                f64::from(state.province_population(id.0)) * each * 1.2;
            for deposit in provinces.resources.deposits(id) {
                if deposit.good != "salt" {
                    continue;
                }
                let plot = moc_core::Plot {
                    state: province.state.0,
                    province: id.0,
                    owner,
                };
                lies.entry(owner).or_default().push((
                    deposit.size,
                    plot,
                    moc_core::Access::parse(&deposit.access),
                ));
            }
        }
        let mut placed = 0;
        for (owner, mut deposits) in lies {
            let mut left = wanted.get(&owner).copied().unwrap_or(0.0);
            deposits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.province.cmp(&b.1.province)));
            for (size, plot, access) in deposits {
                if left <= 0.0 {
                    break;
                }
                // A quarry where it lies open, a shaft where it lies deep.
                let building = if Building::Quarry.reaches(access) {
                    Building::Quarry
                } else {
                    Building::Mineshaft
                };
                let Some(good) = catalogue.get(salt) else {
                    break;
                };
                let each_work = f64::from(good.yield_from(building).unwrap_or(0.0));
                if each_work <= 0.0 {
                    continue;
                }
                let count = ((left / each_work).ceil() as u32).min(u32::from(size));
                state.industry.place(plot, building, count);
                state.industry.assign(plot, building, salt, count);
                left -= f64::from(count) * each_work;
                placed += count;
            }
        }
        placed
    }

    /// Gives the dairy countries their creameries, where the cheese is really from, among the herds that fill
    /// their churns, adding cows, ewes or goats where the region's own are too few.
    ///
    /// STAND-IN(dairies-by-cheese): no list of the real world's dairies or herds is in the game yet.
    fn seed_dairies(&self, state: &mut GameState, catalogue: &moc_core::Catalogue) -> u32 {
        use moc_core::Building;
        /// Country, what is made, the region or state it is made in (blank: anywhere), family dairies, and whether
        /// a factory makes it too.
        const DAIRIES: &[(&str, &str, &str, u32, bool)] = &[
            ("USA", "cheddar", "usa_wisconsin", 6, true),
            ("USA", "mozzarella", "usa_california", 3, true),
            ("USA", "cream_cheese", "usa_new_york", 2, true),
            ("USA", "butter", "usa_wisconsin", 2, false),
            ("USA", "american_cheese", "usa_wisconsin", 0, true),
            ("USA", "artificial_parmesan", "", 0, true),
            ("CAN", "cheddar", "can_quebec", 2, false),
            ("FRA", "brie", "", 2, false),
            ("FRA", "camembert", "fra_calvados", 2, false),
            ("FRA", "roquefort", "fra_aveyron", 2, false),
            ("FRA", "comte", "fra_doubs", 2, false),
            ("FRA", "chevre", "fra_deux_sevres", 2, false),
            ("FRA", "epoisses", "fra_cote_d_or", 2, false),
            ("FRA", "butter", "fra_normandie", 1, false),
            ("ITA", "parmigiano_reggiano", "ita_emilia_romagna", 3, false),
            ("ITA", "mozzarella", "ita_campania", 2, true),
            ("ITA", "buffalo_mozzarella", "ita_campania", 2, false),
            ("ITA", "gorgonzola", "ita_piemonte", 2, false),
            ("ITA", "taleggio", "ita_lombardia", 2, false),
            ("ITA", "pecorino_romano", "ita_lazio", 2, false),
            ("ITA", "burrata", "ita_apulia", 2, false),
            ("NLD", "gouda", "nld_zuid_holland", 2, true),
            ("DEU", "gouda", "", 2, true),
            ("POL", "gouda", "", 2, false),
            ("CHE", "swiss_cheese", "che_bern", 2, true),
            ("DNK", "blue_cheese", "", 2, false),
            ("GBR", "cheddar", "gbr_somerset", 2, false),
            ("IRL", "cheddar", "", 2, false),
            ("AUS", "cheddar", "", 2, false),
            ("NZL", "cheddar", "", 2, true),
            ("NZL", "butter", "", 2, false),
            ("ARG", "mozzarella", "", 2, false),
            ("BRA", "mozzarella", "", 3, false),
            ("GRC", "feta", "", 3, false),
            ("TUR", "white_cheese", "", 2, false),
            ("EGY", "white_cheese", "", 2, false),
            ("IRN", "white_cheese", "", 2, false),
            ("IND", "paneer", "", 4, true),
        ];
        /// The most pastures one family dairy is given.
        const MOST_PASTURES: u32 = 30;
        let Some(provinces) = self.provinces.as_ref() else {
            return 0;
        };
        let mut placed = 0;
        for &(tag, product, area, farms, factory) in DAIRIES {
            let Ok(owner) = moc_core::CountryTag::new(tag) else {
                continue;
            };
            let herd_key = match product {
                "feta" | "roquefort" | "pecorino_romano" => "sheep",
                "chevre" => "goats",
                "buffalo_mozzarella" => "water_buffalo",
                _ => "cattle",
            };
            let (Some(good), Some(herd), Some(milk)) = (
                catalogue.id_of(product),
                catalogue.id_of(herd_key),
                catalogue.id_of("milk"),
            ) else {
                continue;
            };
            // How many pastures fill one family dairy. A cheese only factories make is measured by theirs, which
            // takes a fifth as much milk for each unit, so the same herd.
            let Some(per_unit) = catalogue
                .recipe_for(Building::Creamery, good)
                .map(|recipe| recipe.per_unit)
                .or_else(|| {
                    catalogue
                        .recipe_for(Building::FactoryCreamery, good)
                        .map(|recipe| recipe.per_unit * 5.0)
                })
            else {
                continue;
            };
            let per_pasture: f32 = catalogue
                .outputs_of(herd, Building::Pasture)
                .iter()
                .filter(|output| output.good == milk)
                .map(|output| output.amount * Building::Pasture.output_share())
                .sum();
            if per_pasture <= 0.0 {
                continue;
            }
            let pastures = ((1.0 / per_unit / per_pasture).ceil() as u32).min(MOST_PASTURES);
            // Where it is made, if the herd can be kept there.
            let free = |state: &GameState, id: moc_map::ProvinceId, plot: moc_core::Plot| {
                provinces
                    .resources
                    .land(id)
                    .saturating_sub(state.industry.used(plot, Building::Pasture))
            };
            let ground = |within: &str| -> Vec<(moc_map::ProvinceId, moc_core::Plot)> {
                provinces
                    .hierarchy
                    .provinces()
                    .iter()
                    .filter(|province| state.province_owner(province.id.0) == Some(owner))
                    .filter(|province| {
                        within.is_empty()
                            || provinces
                                .hierarchy
                                .state(province.state)
                                .is_some_and(|home| {
                                    home.key == within
                                        || provinces
                                            .hierarchy
                                            .region(home.region)
                                            .is_some_and(|region| region.key == within)
                                })
                    })
                    .filter(|province| {
                        // A protected cheese never leaves its home.
                        catalogue.protection(good).is_none_or(|row| {
                            state.industry.marks_in(province.id.0).contains(&row.mark)
                        })
                    })
                    .filter(|province| {
                        // The home of a protected cheese may keep its animal whatever the climate says.
                        state.industry.marks_in(province.id.0).iter().any(|&mark| {
                            catalogue
                                .protected()
                                .iter()
                                .any(|row| row.mark == mark && row.herd == herd)
                        }) || provinces
                            .resources
                            .farming(province.id)
                            .is_some_and(|farming| farming.allows(herd_key))
                    })
                    .map(|province| {
                        (
                            province.id,
                            moc_core::Plot {
                                state: province.state.0,
                                province: province.id.0,
                                owner,
                            },
                        )
                    })
                    .collect()
            };
            let mut open = ground(area);
            // A region the herd or the map does not know falls back on the whole country.
            if open.is_empty() {
                open = ground("");
            }
            // The herds already standing there: the start gives most countries their real ones.
            let standing: std::collections::HashMap<u32, u32> = {
                let mut standing = std::collections::HashMap::new();
                for (plot, building, kept, count) in state.industry.specialised() {
                    if plot.owner == owner && building == Building::Pasture && kept == herd {
                        *standing.entry(plot.province).or_insert(0) += count;
                    }
                }
                standing
            };
            let here = |id: moc_map::ProvinceId| standing.get(&id.0).copied().unwrap_or(0);
            open.sort_by_key(|&(id, plot)| {
                (
                    std::cmp::Reverse(here(id)),
                    std::cmp::Reverse(free(state, id, plot)),
                    id.0,
                )
            });
            if open.is_empty() {
                continue;
            }
            // Where the herds are too small to fill the dairies, more are put to them.
            let need = pastures * (farms + if factory { 5 } else { 0 });
            let have: u32 = open.iter().map(|&(id, _)| here(id)).sum();
            let mut short = need.saturating_sub(have);
            let each = short.div_ceil(open.len() as u32).max(1);
            for &(_, plot) in &open {
                if short == 0 {
                    break;
                }
                let add = each.min(short);
                state.industry.place(plot, Building::Pasture, add);
                state.industry.assign(plot, Building::Pasture, herd, add);
                short -= add;
                placed += add;
            }
            // The family dairies are spread where the most cows are; a factory stands among the most.
            let homes = (0..farms as usize)
                .map(|farm| (Building::Creamery, open[farm % open.len()].1))
                .chain(factory.then_some((Building::FactoryCreamery, open[0].1)));
            for (building, plot) in homes {
                state.industry.place(plot, building, 1);
                state.industry.assign(plot, building, good, 1);
                placed += 1;
            }
        }
        placed
    }

    /// Gives each country the sawmills, steel mills, kilns and sugar mills that what it already fells, smelts,
    /// quarries and grows would feed, so that a country with industry can build from the first week
    /// (`docs/materials.md`).
    ///
    /// STAND-IN(mills-by-supply): no list of the real world's mills is in the game yet, so there is one for every so
    /// many of what feeds it, standing where there is most of that.
    fn seed_mills(&self, state: &mut GameState, catalogue: &moc_core::Catalogue) -> u32 {
        use moc_core::Building;
        // (what feeds it, what that makes, the mill, what the mill makes, how many of the first to one mill)
        let chains = [
            (
                Building::LumberCamp,
                "wood",
                Building::Sawmill,
                "lumber",
                20,
            ),
            (
                Building::Smelter,
                "iron",
                Building::IndustrialMill,
                "steel",
                4,
            ),
            (
                Building::Smelter,
                "iron",
                Building::IndustrialMill,
                "tools",
                8,
            ),
            (
                Building::IndustrialMill,
                "steel",
                Building::IndustrialMill,
                "machinery",
                2,
            ),
            (Building::Quarry, "sand", Building::Kiln, "glass", 4),
            (Building::Quarry, "clay", Building::Kiln, "brick", 4),
            (Building::Quarry, "limestone", Building::Kiln, "cement", 8),
            (
                Building::Field,
                "sugarcane",
                Building::FoodWorks,
                "cane_sugar",
                40,
            ),
            (
                Building::Field,
                "sugar_beets",
                Building::FoodWorks,
                "beet_sugar",
                30,
            ),
            (
                Building::Pasture,
                "cattle",
                Building::Cannery,
                "canned_meat",
                100,
            ),
            (
                Building::Fishery,
                "fish",
                Building::Cannery,
                "canned_fish",
                20,
            ),
            (
                Building::Field,
                "soybeans",
                Building::CandleMaker,
                "soy_candles",
                200,
            ),
        ];
        let mut placed = 0;
        for (source, fed_by, mill, makes, per) in chains {
            let (Some(fed_by), Some(makes)) = (catalogue.id_of(fed_by), catalogue.id_of(makes))
            else {
                continue;
            };
            // What feeds it, by country and then by province.
            let mut feed: std::collections::BTreeMap<
                moc_core::CountryTag,
                std::collections::BTreeMap<(u32, u16), u32>,
            > = Default::default();
            for (plot, building, good, count) in state.industry.specialised() {
                if building == source && good == fed_by {
                    *feed
                        .entry(plot.owner)
                        .or_default()
                        .entry((plot.province, plot.state))
                        .or_default() += count;
                }
            }
            for (owner, provinces) in feed {
                let total: u32 = provinces.values().sum();
                let mut left = (total + per / 2) / per;
                let mut richest: Vec<((u32, u16), u32)> = provinces.into_iter().collect();
                richest.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
                for ((province, state_id), here) in richest {
                    if left == 0 {
                        break;
                    }
                    let count = (here / per).max(1).min(left);
                    let plot = moc_core::Plot {
                        state: state_id,
                        province,
                        owner,
                    };
                    state.industry.place(plot, mill, count);
                    state.industry.assign(plot, mill, makes, count);
                    left -= count;
                    placed += count;
                }
            }
        }
        placed
    }

    /// Says which provinces are the home of a protected cheese, so that their herds give its marked milk. It is
    /// the map's to say, so it is put back whenever a game is begun or loaded.
    pub fn seed_marks(&self, state: &mut GameState, catalogue: &moc_core::Catalogue) {
        let mut marks: std::collections::BTreeMap<u32, Vec<moc_core::GoodId>> = Default::default();
        if let Some(provinces) = self.provinces.as_ref() {
            for province in provinces.hierarchy.provinces() {
                let Some(home) = provinces.hierarchy.state(province.state) else {
                    continue;
                };
                let region = provinces.hierarchy.region(home.region);
                for row in catalogue.protected() {
                    let there = row.areas.iter().any(|area| {
                        *area == home.key || region.is_some_and(|region| *area == region.key)
                    });
                    if there {
                        marks.entry(province.id.0).or_default().push(row.mark);
                    }
                }
            }
        }
        state.industry.set_marks(marks);
    }

    /// Puts the island provinces, the provinces made of several islands, into the game: what the economy has to ship
    /// between their islands (`docs/trade-and-ports.md`). Their data is the map's, so it is put back whenever a game is
    /// begun or loaded.
    pub fn seed_islands(&self, state: &mut GameState) {
        state.islands.clear();
        let Some(provinces) = self.provinces.as_ref() else {
            return;
        };
        for (province, pieces, main_share) in provinces.resources.islands() {
            state.islands.insert(
                province.0,
                moc_core::lands::Archipelago { pieces, main_share },
            );
        }
    }

    /// Gives every separated part of a country that has people or industry, however small, a port to ship with, and
    /// every province of several islands the ports to carry what passes between its own (`docs/trade-and-ports.md`),
    /// as the real world has: every island of Japan and Indonesia, Alaska, Hawaii, the islets of the Pacific.
    ///
    /// A small place gets *personal boats* (a way of working a port with no ships to buy, for up to five a province)
    /// and a bigger one wooden merchantmen with a yard beside them. The home part of a country that has none is given
    /// ports sized to what it has to carry for the rest.
    fn seed_island_ports(&self, state: &mut GameState, catalogue: &moc_core::Catalogue) -> u32 {
        use moc_core::Building;
        let (Some(provinces), Some(map), Some(capacity), Some(ship)) = (
            self.provinces.as_ref(),
            state.migration_map.as_ref(),
            catalogue.trade_capacity(),
            catalogue.id_of("wooden_ship"),
        ) else {
            return 0;
        };
        let pieces = moc_core::lands::lands_of(&state.province_owners, |province| {
            map.neighbours_of(province)
        });
        let mut made: std::collections::HashMap<u32, f32> = std::collections::HashMap::new();
        let mut harbours: std::collections::HashSet<u32> = std::collections::HashSet::new();
        for (plot, building, _, count) in state.industry.specialised() {
            match building {
                Building::Port => {
                    harbours.insert(plot.province);
                }
                Building::Field
                | Building::Pasture
                | Building::Fishery
                | Building::HuntingPost
                | Building::LumberCamp
                | Building::SurfaceMine
                | Building::Mineshaft
                | Building::BoreWell
                | Building::OilWell
                | Building::Quarry
                | Building::Smelter
                | Building::TextileMill
                | Building::SpinningMill
                | Building::FlourMill
                | Building::FoodWorks
                | Building::Cannery
                | Building::Creamery
                | Building::FactoryCreamery
                | Building::Apiary
                | Building::CandleMaker
                | Building::Refinery
                | Building::Bakery
                | Building::IndustrialBakery
                | Building::LeavenWorks
                | Building::Sawmill
                | Building::IndustrialMill
                | Building::Kiln
                | Building::PartsWorks
                | Building::VehiclePlant
                | Building::OilPress => {
                    *made.entry(plot.province).or_default() += count as f32;
                }
                _ => {}
            }
        }
        let people = |province: u32| f64::from(state.province_population(province));
        let units = |province: u32| made.get(&province).copied().unwrap_or(0.0);
        // What each province is to be given ports for, by how much has to be carried through them.
        let mut wanted: std::collections::BTreeMap<u32, f32> = std::collections::BTreeMap::new();
        let mut owner_of: std::collections::BTreeMap<u32, moc_core::CountryTag> =
            std::collections::BTreeMap::new();
        for (owner, parts) in &pieces {
            if parts.len() < 2 || !state.countries.contains_key(owner) {
                continue;
            }
            let part_people =
                |part: &Vec<u32>| part.iter().map(|province| people(*province)).sum::<f64>();
            let part_units =
                |part: &Vec<u32>| part.iter().map(|province| units(*province)).sum::<f32>();
            let home = parts
                .iter()
                .enumerate()
                .max_by(|a, b| part_people(a.1).total_cmp(&part_people(b.1)))
                .map_or(0, |(index, _)| index);
            let mut carried = 0.0f32;
            let mut needs: Vec<(usize, f32)> = Vec::new();
            for (index, part) in parts.iter().enumerate() {
                if index == home {
                    continue;
                }
                let need = 0.5 * part_units(part) + (part_people(part) / 5000.0) as f32;
                if need > 0.0 {
                    carried += need;
                    needs.push((index, need));
                }
            }
            needs.push((home, carried));
            for (index, need) in needs {
                let part = &parts[index];
                if need <= 0.0 || part.iter().any(|province| harbours.contains(province)) {
                    continue;
                }
                // Its best shore: the most coast, among the places people live; an islet with no recorded coast
                // still has a shore, and the most populous of its provinces is where it goes.
                let shore = part.iter().copied().max_by_key(|province| {
                    (
                        provinces
                            .resources
                            .marine_space(moc_map::ProvinceId(*province)),
                        state.province_population(*province),
                    )
                });
                if let Some(shore) = shore {
                    *wanted.entry(shore).or_default() += need;
                    owner_of.insert(shore, *owner);
                }
            }
        }
        // A province of several islands needs ports of its own for the islands within it.
        for (province, archipelago) in &state.islands {
            let Some(Some(owner)) = state.province_owners.get(*province as usize) else {
                continue;
            };
            if harbours.contains(province) || wanted.contains_key(province) {
                continue;
            }
            let need = archipelago.outlying()
                * moc_core::lands::ISLAND_MIX
                * (units(*province) + (people(*province) / 5000.0) as f32);
            if need > 0.0 {
                wanted.insert(*province, need);
                owner_of.insert(*province, *owner);
            }
        }
        let mut placed = 0;
        for (province, need) in wanted {
            let (Some(owner), Some(record)) = (
                owner_of.get(&province),
                provinces.hierarchy.province(moc_map::ProvinceId(province)),
            ) else {
                continue;
            };
            let plot = moc_core::Plot {
                state: record.state.0,
                province,
                owner: *owner,
            };
            // Personal boats where five of them carry it; real ships (and a yard) where they would not.
            let personal = catalogue.mode(Building::Port, capacity, "personal_boats");
            let (personal_each, limit) = personal.map_or((0.0, 0), |mode| {
                (
                    moc_core::economy::TRADE_CAPACITY_PER_PORT * mode.output,
                    mode.limit.unwrap_or(0),
                )
            });
            let boats = if personal_each > 0.0 {
                ((need / personal_each).ceil() as u32).max(1)
            } else {
                u32::MAX
            };
            if boats <= limit {
                state.industry.place(plot, Building::Port, boats);
                state.industry.assign(plot, Building::Port, capacity, boats);
                state
                    .industry
                    .set_mode(plot, Building::Port, capacity, Some("personal_boats"));
                placed += boats;
            } else {
                let count = ((need / moc_core::economy::TRADE_CAPACITY_PER_PORT).ceil() as u32)
                    .clamp(1, 40);
                state.industry.place(plot, Building::Port, count);
                state.industry.assign(plot, Building::Port, capacity, count);
                // A wooden-ship yard beside them, for the ships they wear out (a fifth over).
                let yards = ((count as f32 * 0.25 * 1.2).ceil() as u32).max(1);
                state.industry.place(plot, Building::DryDock, yards);
                state.industry.assign(plot, Building::DryDock, ship, yards);
                placed += count + yards;
            }
        }
        placed
    }

    /// Gives every province the schooling its people begin a modern campaign with.
    ///
    /// Nobody starts uneducated in 2016. Each province's split is worked out from who
    /// lives in it, how big it is and what is known of its state (see
    /// [`moc_core::attainment`]), and put in the market of the country that holds it. The
    /// 1836 campaign has no such data and keeps its everyone-uneducated start.
    pub fn seed_education(
        &self,
        state: &mut GameState,
        cultures: &moc_core::Cultures,
        catalogue: &moc_core::Catalogue,
    ) {
        use moc_core::attainment::ProvinceInput;
        if state.scenario != moc_core::ScenarioId::ModernDay2016 {
            return;
        }
        let Some(provinces) = self.provinces.as_ref() else {
            return;
        };
        let year = state.scenario.start_date().year();
        let inputs: Vec<ProvinceInput> = provinces
            .hierarchy
            .provinces()
            .iter()
            .filter(|province| !province.is_water)
            .filter_map(|province| {
                let country = state.province_owner(province.id.0)?;
                let key = provinces.hierarchy.state(province.state)?.key.clone();
                Some(ProvinceInput {
                    province: province.id.0,
                    country,
                    state: key,
                    name: province.name.clone(),
                    population: u64::from(state.province_population(province.id.0)),
                    cultures: provinces
                        .cultures
                        .of(province.id, year)
                        .into_iter()
                        .map(|share| (share.culture, share.share))
                        .collect(),
                })
            })
            .collect();
        let shares = cultures.attainment().start_shares(&inputs);
        for input in &inputs {
            if let (Some(share), Some(country)) = (
                shares.get(&input.province),
                state.countries.get_mut(&input.country),
            ) {
                country
                    .market
                    .set_education(input.province, *share, catalogue);
            }
        }
    }

    /// Records how many people in each province belong to an uncontacted culture,
    /// and how many to a semi-contacted one.
    ///
    /// Read from the culture placement for the scenario's year, against the
    /// population just seeded, so it follows [`WorldMap::seed`]. Like ownership, it
    /// is read from the map once, when a game starts, and kept in the game after.
    pub fn seed_tribes(&self, state: &mut GameState, cultures: &moc_core::Cultures) {
        let Some(provinces) = self.provinces.as_ref() else {
            return;
        };
        let year = state.scenario.start_date().year();
        state.province_uncontacted.clear();
        state.province_semicontacted.clear();
        for province in provinces.hierarchy.provinces() {
            let population = state.province_population(province.id.0);
            if population == 0 {
                continue;
            }
            let (mut uncontacted, mut semicontacted) = (0_u64, 0_u64);
            for (key, people) in provinces
                .cultures
                .people(province.id, year, u64::from(population))
            {
                // Each culture's people in the province are split by how much of
                // the culture is out of contact.
                let (out, trading) = cultures.contact(&key).split(people);
                uncontacted += out;
                semicontacted += trading;
            }
            let cap = |people: u64| people.min(u64::from(u32::MAX)) as u32;
            if uncontacted > 0 {
                state.set_uncontacted(province.id.0, cap(uncontacted));
            }
            if semicontacted > 0 {
                state.set_semicontacted(province.id.0, cap(semicontacted));
            }
        }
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
        self.seed_ownership(state);
        let column = self
            .provinces
            .as_ref()
            .and_then(|provinces| provinces.population.column(year));

        if let (Some(column), Some(provinces)) = (column, self.provinces.as_ref()) {
            state.set_province_populations(column.to_vec());
            seed_capitals(state, provinces, column, year);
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
                country.treasury = starting_treasury(country.population);
                state.insert_country(country);
            }
            log::info!(
                "seeded {} with a world population of {}", // no-tr: log text or a country code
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
        "province layer ready: {} provinces, {} states, {} regions, {} continents", // no-tr: log text or a country code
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

    let resources = moc_map::ResourceTable::load(directory, &hierarchy);
    let capitals = moc_map::Capitals::load(directory, &hierarchy);
    let cultures = moc_map::CultureTable::load(directory, &hierarchy);
    let languages = moc_map::LanguageTable::load(directory, &hierarchy);
    let subprovinces = moc_map::SubprovinceTable::load(directory, &hierarchy, &raster);
    let sub_overlay = subprovinces.raster().map(|sub_raster| {
        let outlines = moc_map::trace(
            sub_raster,
            subprovinces.subs().len(),
            &TraceOptions::default(),
        );
        moc_map::overlay::build(&outlines)
    });

    let canals = load_canals(directory, &hierarchy, &raster);
    let sea = load_sea(directory, &hierarchy, &canals);
    let toll_history = std::fs::read_to_string(directory.join("canal_tolls.csv"))
        .map(|text| moc_core::shipping::parse_history(&text))
        .unwrap_or_default();

    Some(Provinces {
        sea,
        toll_history,
        canals,
        hierarchy,
        raster,
        overlay,
        population,
        country_population,
        historical_names,
        resources,
        capitals,
        cultures,
        languages,
        subprovinces,
        sub_overlay,
    })
}

/// The sea routes of `sea_routes.csv`, with each canal that shortens them.
fn load_sea(
    directory: &std::path::Path,
    hierarchy: &Hierarchy,
    canals: &[CanalStretches],
) -> Option<Arc<moc_core::shipping::SeaRoutes>> {
    let text = std::fs::read_to_string(directory.join("sea_routes.csv")).ok()?;
    let parsed = moc_core::shipping::SeaRoutes::parse(
        &text,
        |hex| {
            moc_map::Rgb::parse_hex(hex)
                .and_then(|color| hierarchy.province_by_color(color))
                .map(|id| id.0)
        },
        |key| {
            canals
                .iter()
                .find(|(canal, _)| canal.key == key)
                .map(|(canal, stretches)| (canal.name.clone(), stretches.clone()))
        },
    );
    match parsed {
        Ok(sea) => Some(Arc::new(sea)),
        Err(error) => {
            log::warn!("no sea routes: {error}");
            None
        }
    }
}

/// A canal and, along its way, each province with the canal buildings that stand there.
pub type CanalStretches = (moc_core::canal::Canal, Vec<(u32, u32)>);

/// The canals of `canals.csv`, laid over the provinces. A map without the file has none.
fn load_canals(
    directory: &std::path::Path,
    hierarchy: &Hierarchy,
    raster: &ProvinceRaster,
) -> Vec<CanalStretches> {
    let canals = match std::fs::read_to_string(directory.join("canals.csv")) {
        Ok(text) => moc_core::canal::parse(&text),
        Err(error) => Err(error.to_string()),
    };
    let canals = canals.unwrap_or_else(|error| {
        log::warn!("no canals: {error}");
        Vec::new()
    });
    canals
        .into_iter()
        .map(|mut canal| {
            let id = format!("canal.{}.name", moc_core::i18n::slug(&canal.key));
            canal.name = moc_core::i18n::data(&id, &canal.name);
            let stretches = canal.stretches(|[lon, lat]| {
                raster
                    .at_world(lon, lat)
                    .filter(|&id| hierarchy.province(id).is_some_and(|p| !p.is_water))
                    .map(|id| id.0)
            });
            (canal, stretches)
        })
        .collect()
}

/// Gives every country and every holding a seat of government.
///
/// A capital is not decoration: it counts as one Public Works that nobody
/// built, and that is the only reason a country can put up its first building.
/// So this has to run for *everybody*, including the countries the player will
/// never look at, or half the world would be unable to build anything at all.
///
/// The authored table wins where it has an opinion *for this scenario's year*,
/// because capitals move: a campaign opening in 1836 is run from Rio de Janeiro
/// and Saint Petersburg and Constantinople, and one opening in 2016 from
/// Brasília and Moscow and Ankara.
///
/// The largest named place answers everywhere the table is silent, which is
/// right far more often than not — most capitals in the world are also their
/// country's largest city. It is emphatically not a substitute for the table:
/// it is what answers when a war splits a state and the real seat is on the
/// other side of the line.
fn seed_capitals(state: &mut GameState, provinces: &Provinces, population: &[u32], year: i32) {
    use std::collections::BTreeMap;

    let hierarchy = &provinces.hierarchy;
    // Group each state's provinces by who holds them, so a state split between
    // two powers gets a seat on each side of the line.
    let mut holdings: BTreeMap<(u16, String), Vec<moc_map::ProvinceId>> = BTreeMap::new();
    for province in hierarchy.provinces() {
        let Some(owner) = hierarchy
            .state(province.state)
            .and_then(|state| state.country.clone())
        else {
            continue;
        };
        holdings
            .entry((province.state.0, owner))
            .or_default()
            .push(province.id);
    }

    let mut seated = 0usize;
    for ((state_id, owner), members) in holdings {
        let Ok(tag) = moc_core::CountryTag::new(&owner) else {
            continue;
        };
        let state_key = moc_map::StateId(state_id);
        let capital = provinces
            .capitals
            .state(state_key, year)
            .or_else(|| moc_map::capitals::largest(members, hierarchy, population));
        let Some(capital) = capital else { continue };
        let holding = moc_core::Holding {
            state: state_id,
            owner: tag,
        };
        state.state_capitals.insert(holding, capital.0);
        state.capital_holdings.insert(holding);
        seated += 1;
    }

    // And one seat per country. Authored where it is known — nothing about
    // counting heads produces Canberra — and the largest place otherwise.
    let mut country_provinces: BTreeMap<String, Vec<moc_map::ProvinceId>> = BTreeMap::new();
    for province in hierarchy.provinces() {
        if let Some(owner) = hierarchy
            .state(province.state)
            .and_then(|state| state.country.clone())
        {
            country_provinces
                .entry(owner)
                .or_default()
                .push(province.id);
        }
    }
    for (owner, members) in country_provinces {
        let Ok(tag) = moc_core::CountryTag::new(&owner) else {
            continue;
        };
        let capital = provinces
            .capitals
            .country(&owner, year)
            .or_else(|| moc_map::capitals::largest(members, hierarchy, population));
        if let (Some(capital), Some(country)) = (capital, state.countries.get_mut(&tag)) {
            country.capital = Some(capital.0);
        }
    }
    log::info!("seated {seated} holdings and their countries");
}

/// What a nation starts with in its treasury.
///
/// Derived from population rather than authored, because a per-country table
/// of opening balances is a great deal of guesswork for a figure that only has
/// to be *plausible* until taxation exists to replace it. A nation's people are
/// the closest thing the map has to a measure of what it can raise.
///
/// The rate is set so an opening treasury buys a meaningful start rather than a
/// finished country: the United States begins able to put up a couple of
/// hundred fields, not the several thousand its land could hold. The floor
/// exists so that the smallest nations can still do something at all — Aruba
/// has five thousand people, and at the bare rate could not afford one field.
fn starting_treasury(population: u64) -> moc_core::Money {
    /// People per unit of opening treasury.
    const PEOPLE_PER_UNIT: u64 = 800;
    /// Nobody starts with less than this, however small.
    const FLOOR: i64 = 250;

    moc_core::Money((population / PEOPLE_PER_UNIT) as i64).max(moc_core::Money(FLOOR))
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
            Err(_) => Self::Failed("the world loader thread panicked".to_owned()), // no-tr: log text or a country code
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

/// How many thousand vehicles a year one Vehicle Plant stands for in the 2016 start. A semi-truck or an electric car
/// is built in far smaller numbers than an ordinary car, and a motorcycle in far greater.
fn thousands_a_plant(catalogue: &moc_core::Catalogue, good: moc_core::GoodId) -> f32 {
    match catalogue.get(good).map_or("", |good| good.key.as_str()) {
        "motorcycle" | "electric_motorcycle" => 10000.0,
        "semi_truck" | "electric_semi" => 1000.0,
        "electric_car" | "electric_suv" | "electric_pickup" => 400.0,
        _ => 2000.0,
    }
}

/// The distance over the globe between two places given as longitude and latitude in degrees.
fn kilometres(from: [f32; 2], to: [f32; 2]) -> f32 {
    let (lat_a, lat_b) = (from[1].to_radians(), to[1].to_radians());
    let north = (lat_b - lat_a) / 2.0;
    let east = (to[0] - from[0]).to_radians() / 2.0;
    let half = north.sin().powi(2) + lat_a.cos() * lat_b.cos() * east.sin().powi(2);
    2.0 * 6371.0 * half.sqrt().min(1.0).asin()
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
            polylines: Vec::new(),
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
            border_twins: HashMap::new(),
            border_owner: Vec::new(),
            water: None,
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
            border_twins: HashMap::new(),
            border_owner: Vec::new(),
            water: None,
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
            border_twins: HashMap::new(),
            border_owner: Vec::new(),
            water: None,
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
            border_twins: HashMap::new(),
            border_owner: Vec::new(),
            water: None,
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

    /// Builds a `WorldMap` around the given features, wired up the same way
    /// `WorldMap::load` would — geometry, tags and the border-twin tables all
    /// derived from it — but with no province layer, matching the other
    /// tests in this module.
    fn world_map(features: &[moc_geo::Feature]) -> WorldMap {
        let geometry = moc_geo::tessellate::build(features, &Equirectangular);
        let (feature_tags, countries) = derive_countries(&geometry);
        let (border_twins, border_owner) = border_twins(&geometry);
        WorldMap {
            geometry,
            feature_tags,
            countries,
            provinces: None,
            border_twins,
            border_owner,
            water: None,
        }
    }

    /// The resolver `hidden_borders` would be given for a campaign with
    /// disputed countries merged into their claimants and nothing else
    /// touched — the shape every test below needs, without pulling in a real
    /// `GameState`.
    fn merge_disputed(tag: CountryTag) -> CountryTag {
        claimant_of(tag).unwrap_or(tag)
    }

    #[test]
    fn finds_exactly_the_shared_edge_between_a_disputed_country_and_its_claimant() {
        let map = world_map(&som_and_sol_features());

        let hidden = map.hidden_borders(merge_disputed);

        // One copy of the shared edge from each feature's own ring.
        assert_eq!(
            hidden.len(),
            2,
            "expected one segment from each side: {hidden:?}"
        );
        for &index in &hidden {
            let segment = map.geometry.borders[index as usize];
            let is_shared_edge = (segment.start == [1.0, 1.0] && segment.end == [0.0, 1.0])
                || (segment.start == [0.0, 1.0] && segment.end == [1.0, 1.0]);
            assert!(is_shared_edge, "hid the wrong segment: {segment:?}");
        }
    }

    #[test]
    fn leaves_every_coastline_and_unrelated_border_alone() {
        let map = world_map(&som_and_sol_features());

        let hidden = map.hidden_borders(merge_disputed);

        // Somalia has 5 edges, Somaliland 4, the USA square 4: 13 in total,
        // and only the two making up the shared edge should ever be hidden.
        assert_eq!(map.geometry.borders.len(), 13);
        assert_eq!(hidden.len(), 2);
    }

    #[test]
    fn nothing_is_hidden_when_the_resolver_never_merges_anything() {
        let map = world_map(&som_and_sol_features());
        assert!(map.hidden_borders(|tag| tag).is_empty());
    }

    #[test]
    fn does_nothing_when_a_disputed_pair_is_not_on_the_map() {
        // A map with Somaliland but not Somalia — nothing to fold it into, so
        // nothing should be flagged, and this must not panic.
        let map = world_map(&[square(
            "SOL",
            "Somaliland",
            &[[0.0, 1.0], [1.0, 1.0], [1.0, 2.0], [0.0, 2.0]],
        )]);

        assert!(map.hidden_borders(merge_disputed).is_empty());
    }

    #[test]
    fn a_resolver_that_does_not_merge_a_pair_leaves_their_border_alone() {
        // The twin-finding itself is general — it would find this shared edge
        // between two ordinary countries just as readily as it finds
        // Somaliland's. What decides whether it is actually hidden is
        // entirely the resolver passed in: with one that never merges
        // anything (the shape a campaign with no annex and disputed
        // countries enabled would pass), the border stays.
        let features = vec![
            square(
                "RUS",
                "Russia",
                &[[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [1.0, 1.0], [0.0, 1.0]],
            ),
            square(
                "CHN",
                "China",
                &[[0.0, 1.0], [1.0, 1.0], [1.0, 2.0], [0.0, 2.0]],
            ),
        ];
        let map = world_map(&features);

        // The geometry does share an edge, same as Somalia/Somaliland...
        assert_eq!(map.border_twins.len(), 2);
        // ...but nothing merges them, so nothing hides.
        assert!(map.hidden_borders(|tag| tag).is_empty());
    }

    #[test]
    fn a_resolver_that_merges_an_otherwise_unrelated_pair_hides_their_border() {
        // The flip side of the test above: `hidden_borders` itself has no
        // opinion on which countries can merge — that is entirely up to
        // whatever the caller's resolver decides, so a resolver that merges
        // Russia and China hides the border between them just as readily as
        // one that merges Somaliland into Somalia. This is what makes an
        // annex able to reuse this same function unmodified.
        let features = vec![
            square(
                "RUS",
                "Russia",
                &[[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [1.0, 1.0], [0.0, 1.0]],
            ),
            square(
                "CHN",
                "China",
                &[[0.0, 1.0], [1.0, 1.0], [1.0, 2.0], [0.0, 2.0]],
            ),
        ];
        let map = world_map(&features);
        let rus = CountryTag::new("RUS").unwrap();
        let chn = CountryTag::new("CHN").unwrap();

        let hidden = map.hidden_borders(|tag| if tag == chn { rus } else { tag });

        assert_eq!(hidden.len(), 2);
    }

    #[test]
    fn homesteads_sell_only_what_the_land_of_each_province_allows() {
        use moc_core::economy::Local;
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let world = WorldMap::load(&assets).expect("the shipped map must load");
        let catalogue = moc_core::Catalogue::load(&assets).expect("the catalogue must load");
        let mut state = GameState::new(moc_core::ScenarioId::ModernDay2016);
        world.seed(&mut state);
        world.seed_local_goods(&mut state, &catalogue);
        let provinces = world.provinces.as_ref().unwrap();
        let homestead = catalogue.homestead().unwrap();
        assert!(!state.province_local_goods.is_empty());

        let key = |good| catalogue.get(good).unwrap().key.clone();
        let (mut with_rice, mut with_wheat, mut with_fish, mut with_deer) = (0, 0, 0, 0);
        for (province, goods) in &state.province_local_goods {
            let id = moc_map::ProvinceId(*province);
            let farming = provinces.resources.farming(id);
            for good in goods {
                let entry = homestead.goods.iter().find(|e| e.good == *good).unwrap();
                // Every good listed is one the land really allows.
                let ok = match &entry.local {
                    Local::Crop(keys) => {
                        farming.is_some_and(|f| keys.iter().any(|k| f.crops.contains(k)))
                    }
                    Local::Animal(keys) => {
                        farming.is_some_and(|f| keys.iter().any(|k| f.pastures.contains(k)))
                    }
                    Local::Game(keys) => {
                        farming.is_some_and(|f| keys.iter().any(|k| f.game.contains(k)))
                    }
                    Local::Marine => provinces.resources.marine_space(id) > 0,
                };
                assert!(ok, "{} is not local to province {province}", key(*good));
            }
            let has = |name: &str| goods.iter().any(|g| key(*g) == name);
            with_rice += i32::from(has("rice"));
            with_wheat += i32::from(has("wheat"));
            with_fish += i32::from(has("fish"));
            with_deer += i32::from(has("deer"));
        }
        // The land differs from place to place: rice grows in some provinces and not in
        // others, and so for the rest; none is everywhere.
        let total = provinces.hierarchy.provinces().len() as i32;
        for (name, count) in [
            ("rice", with_rice),
            ("wheat", with_wheat),
            ("fish", with_fish),
            ("deer", with_deer),
        ] {
            assert!(count > 0, "{name} is sold nowhere");
            assert!(count < total, "{name} is sold everywhere");
        }
    }

    #[test]
    fn a_real_2016_campaign_seeds_its_tribal_peoples_from_the_culture_placement() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let world = WorldMap::load(&assets).expect("the shipped map must load");
        let cultures = moc_core::Cultures::load(&assets).expect("the cultures must load");
        let mut state = GameState::new(moc_core::ScenarioId::ModernDay2016);
        world.seed(&mut state);
        world.seed_tribes(&mut state, &cultures);

        let uncontacted: u64 = state
            .province_uncontacted
            .values()
            .map(|n| u64::from(*n))
            .sum();
        let semi: u64 = state
            .province_semicontacted
            .values()
            .map(|n| u64::from(*n))
            .sum();
        // A few hundred uncontacted people in all, and about as many semi-contacted
        // ones as the Andamanese and the contacted parts of the other peoples come to:
        // small numbers beside a world of billions, and not none.
        assert!(uncontacted > 100, "{uncontacted} uncontacted");
        assert!(uncontacted < 20_000, "{uncontacted} uncontacted");
        assert!(semi > 100, "{semi} semi-contacted");
        assert!(semi < 100_000, "{semi} semi-contacted");
        // No province has more tribal people than people.
        for (province, out) in &state.province_uncontacted {
            let trading = state.semicontacted_in(*province);
            assert!(out + trading <= state.province_population(*province));
        }
        // The Sentinelese are in the province that holds the Andaman Islands.
        let provinces = world.provinces.as_ref().unwrap();
        let port_blair = provinces
            .hierarchy
            .provinces()
            .iter()
            .find(|province| province.name == "Port Blair")
            .expect("Port Blair is a province");
        assert!(state.uncontacted_in(port_blair.id.0) > 0);
        assert!(state.semicontacted_in(port_blair.id.0) > 0);
    }

    /// The real 2016 map, seeded the way a new game seeds it, with each province's
    /// schooling read back. Set `MOC_EDUCATION_REPORT` to a file name to also write the
    /// whole breakdown there as a table.
    fn real_2016_schooling() -> (WorldMap, GameState, moc_core::Catalogue) {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let world = WorldMap::load(&assets).expect("the shipped map must load");
        let cultures = moc_core::Cultures::load(&assets).expect("the cultures must load");
        let catalogue = moc_core::Catalogue::load(&assets).expect("the catalogue must load");
        let mut state = GameState::new(moc_core::ScenarioId::ModernDay2016);
        world.seed(&mut state);
        world.seed_education(&mut state, &cultures, &catalogue);
        (world, state, catalogue)
    }

    /// The shares of a province's people at each level of schooling.
    fn schooling_of(state: &GameState, catalogue: &moc_core::Catalogue, province: u32) -> [f64; 4] {
        state
            .province_owner(province)
            .and_then(|tag| state.countries.get(&tag))
            .expect("the province has an owner")
            .market
            .education_in(province, catalogue)
    }

    #[test]
    fn the_canals_of_each_start_stand_where_they_run_and_stay_staffed() {
        use moc_core::Building;
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let world = WorldMap::load(&assets).expect("the shipped map must load");
        let catalogue = moc_core::Catalogue::load(&assets).expect("the catalogue must load");
        let provinces = world.provinces.as_ref().expect("the map has provinces");
        assert!(provinces.canals.len() >= 18);
        for (canal, stretches) in &provinces.canals {
            assert!(!stretches.is_empty(), "{} crosses no province", canal.key);
            assert!(
                catalogue.id_of(&canal.subtype).is_some(),
                "{}",
                canal.subtype
            );
        }
        // Suez opened in 1869: it is not there in 1836, and the Erie Canal of 1825 is.
        let standing = |scenario| {
            let mut state = GameState::new(scenario);
            world.seed(&mut state);
            assert!(world.seed_canals(&mut state, &catalogue) > 0);
            let at: std::collections::HashSet<u32> = state
                .industry
                .specialised()
                .filter(|(_, building, ..)| *building == Building::Canal)
                .map(|(plot, ..)| plot.province)
                .collect();
            let has = |key: &str| {
                let (_, stretches) = provinces.canals.iter().find(|(c, _)| c.key == key).unwrap();
                stretches.iter().any(|(province, _)| at.contains(province))
            };
            (has("suez"), has("erie"), has("panama"))
        };
        assert_eq!(
            standing(moc_core::ScenarioId::GrandCampaign1836),
            (false, true, false)
        );
        assert_eq!(
            standing(moc_core::ScenarioId::ModernDay2016),
            (true, true, true)
        );
    }

    /// The real 2016 world as a new game seeds it, with who lives where as well, run for some weeks.
    fn real_2016_run(weeks: u32) -> (WorldMap, moc_core::Cultures, GameState) {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let world = WorldMap::load(&assets).expect("the shipped map must load");
        let cultures = moc_core::Cultures::load(&assets).expect("the cultures must load");
        let catalogue = moc_core::Catalogue::load(&assets).expect("the catalogue must load");
        let tech = moc_core::TechTree::default();
        let mut state = GameState::new(moc_core::ScenarioId::ModernDay2016);
        world.seed(&mut state);
        world.seed_tribes(&mut state, &cultures);
        world.seed_local_goods(&mut state, &catalogue);
        world.seed_stock_room(&mut state);
        world.seed_education(&mut state, &cultures, &catalogue);
        world.seed_migration_map(&mut state, &cultures);
        world.seed_freight_map(&mut state);
        world.seed_tastes(&mut state, &cultures, true);
        world.seed_industry(&mut state, &catalogue);
        assert!(
            state
                .migration_map
                .as_ref()
                .is_some_and(|map| !map.is_empty())
        );
        state.clock.set_speed(moc_core::Speed::Speed1);
        for _ in 0..weeks * 7 {
            state.update(1.0, &tech, &catalogue);
        }
        (world, cultures, state)
    }

    #[test]
    fn a_2016_campaign_starts_with_the_car_industry_and_herds_kept_for_meat() {
        use moc_core::Building;
        let (_, _, state) = real_2016_run(0);
        let catalogue = moc_core::Catalogue::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
        )
        .unwrap();
        let good = |key: &str| catalogue.id_of(key).unwrap();
        // How many buildings of a kind a country has set to one good.
        let making = |code: &str, building: Building, product: &str| -> u32 {
            let owner = CountryTag::new(code).unwrap();
            state
                .industry
                .specialised()
                .filter(|(plot, b, g, _)| {
                    plot.owner == owner && *b == building && *g == good(product)
                })
                .map(|(.., count)| count)
                .sum()
        };
        for code in ["CHN", "USA", "JPN", "DEU", "IND", "MEX", "KOR"] {
            assert!(making(code, Building::VehiclePlant, "car") > 0, "{code}");
            assert!(
                making(code, Building::PartsWorks, "car_engine") > 0,
                "{code}"
            );
            assert!(making(code, Building::PartsWorks, "tyres") > 0, "{code}");
        }
        assert!(making("USA", Building::VehiclePlant, "pickup_truck") > 0);
        assert!(making("THA", Building::VehiclePlant, "pickup_truck") > 0);
        assert!(making("IND", Building::VehiclePlant, "motorcycle") > 0);
        assert!(making("USA", Building::VehiclePlant, "semi_truck") > 0);
        // The refineries that keep those vehicles running, the small products among them.
        for code in ["USA", "CHN", "SAU", "DEU"] {
            assert!(making(code, Building::Refinery, "diesel") > 0, "{code}");
            assert!(making(code, Building::Refinery, "gasoline") > 0, "{code}");
        }
        assert!(making("USA", Building::Refinery, "petroleum_jelly") > 0);
        assert!(making("USA", Building::Refinery, "paraffin_wax") > 0);
        assert!(making("CHN", Building::VehiclePlant, "electric_car") > 0);
        assert!(making("CHN", Building::VehiclePlant, "electric_motorcycle") > 0);
        assert!(making("CHN", Building::PartsWorks, "ev_battery") > 0);
        // Nobody built electric pickups or electric semi-trucks in numbers in 2016.
        for code in ["USA", "CHN"] {
            assert_eq!(making(code, Building::VehiclePlant, "electric_semi"), 0);
            assert_eq!(making(code, Building::VehiclePlant, "electric_pickup"), 0);
        }
        // Some horse herds are kept for meat where horse is eaten, and none in the United States.
        let meat_herds = |code: &str| {
            let owner = CountryTag::new(code).unwrap();
            state
                .industry
                .specialised()
                .filter(|(plot, b, g, _)| {
                    plot.owner == owner && *b == Building::Pasture && *g == good("horses")
                })
                .filter(|(plot, b, g, _)| {
                    state
                        .industry
                        .groups(*plot, *b, *g)
                        .iter()
                        .any(|(modes, _)| modes.contains("meat_horses"))
                })
                .count()
        };
        assert!(meat_herds("KAZ") > 0);
        assert!(meat_herds("ITA") > 0);
        assert_eq!(meat_herds("USA"), 0);
    }

    #[test]
    fn a_2016_campaign_starts_with_salt_works_and_the_cheeses_countries_are_known_for() {
        use moc_core::Building;
        let (_, _, state) = real_2016_run(0);
        let catalogue = moc_core::Catalogue::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
        )
        .unwrap();
        let good = |key: &str| catalogue.id_of(key).unwrap();
        // How many buildings a country has set to one good.
        let making = |code: &str, product: &str| -> u32 {
            let owner = CountryTag::new(code).unwrap();
            state
                .industry
                .specialised()
                .filter(|(plot, _, g, _)| plot.owner == owner && *g == good(product))
                .map(|(.., count)| count)
                .sum()
        };
        for code in ["USA", "CHN", "IND", "DEU"] {
            assert!(making(code, "salt") > 0, "{code} has no salt works");
        }
        for (code, cheese) in [
            ("USA", "cheddar"),
            ("FRA", "camembert"),
            ("ITA", "parmigiano_reggiano"),
            ("NLD", "gouda"),
        ] {
            assert!(making(code, cheese) > 0, "{code} makes no {cheese}");
        }
        // America's cheese comes from family dairies and from a factory both.
        let by = |building: Building| {
            state.industry.specialised().any(|(plot, b, g, _)| {
                plot.owner == CountryTag::new("USA").unwrap()
                    && b == building
                    && g == good("cheddar")
            })
        };
        assert!(by(Building::Creamery));
        assert!(by(Building::FactoryCreamery));
        // No creamery starts making a protected cheese away from its home, where it would get no milk for it.
        for (plot, building, made, _) in state.industry.specialised() {
            if matches!(building, Building::Creamery | Building::FactoryCreamery)
                && let Some(row) = catalogue.protection(made)
            {
                assert!(
                    state.industry.marks_in(plot.province).contains(&row.mark),
                    "{} makes {} away from home",
                    plot.owner,
                    catalogue.get(made).unwrap().key
                );
            }
        }
        // The world starts with its real herds, so most of it has meat, milk and wool from the first week.
        let herds = |code: &str, animal: &str| making(code, animal);
        for (code, animal, least) in [
            ("BRA", "cattle", 1000),
            ("IND", "cattle", 1000),
            ("CHN", "pigs", 700),
            ("AUS", "sheep", 30),
            ("PAK", "water_buffalo", 150),
            ("EGY", "cattle", 20),
            ("EGY", "water_buffalo", 15),
            ("NGA", "goats", 30),
        ] {
            assert!(
                herds(code, animal) >= least,
                "{code} has {} of {animal}",
                herds(code, animal)
            );
        }
        // And the cows that fill them, where the cheese is from.
        assert!(making("USA", "cattle") > 100, "{}", making("USA", "cattle"));
        assert!(making("FRA", "sheep") > 0, "no flocks for roquefort");
        assert!(making("USA", "canned_meat") > 0, "herds feed canneries too");
        // The protected cheeses are made at home, buffalo and all.
        for code in ["parmigiano_reggiano", "buffalo_mozzarella", "gorgonzola"] {
            assert!(making("ITA", code) > 0, "Italy makes no {code}");
        }
        assert!(making("USA", "american_cheese") > 0);
        for code in ["TUR", "EGY", "IRN"] {
            assert!(
                making(code, "white_cheese") > 0,
                "{code} makes no white cheese"
            );
        }
        let parma = state
            .industry
            .specialised()
            .find(|(_, _, g, _)| *g == good("parmigiano_reggiano"))
            .map(|(plot, ..)| plot.province)
            .unwrap();
        assert!(
            state
                .industry
                .marks_in(parma)
                .contains(&good("parmigiano_reggiano_milk"))
        );
    }

    #[test]
    fn a_2016_campaign_starts_with_the_real_dams_and_logging_camps() {
        use moc_core::Building;
        let (world, _, state) = real_2016_run(0);
        let provinces = world.provinces.as_ref().unwrap();
        let tag = |code: &str| CountryTag::new(code).unwrap();
        let catalogue = moc_core::Catalogue::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
        )
        .unwrap();
        let good = |key: &str| catalogue.id_of(key).unwrap();
        // What a country has of one building set to one good.
        let count = |owner: CountryTag, building: Building, product: &str| -> u32 {
            state
                .industry
                .specialised()
                .filter(|(plot, b, g, _)| {
                    plot.owner == owner && *b == building && *g == good(product)
                })
                .map(|(.., n)| n)
                .sum()
        };
        let hydro = |owner: &str| count(tag(owner), Building::RenewablePowerPlant, "hydropower");
        let camps = |owner: &str| count(tag(owner), Building::LumberCamp, "wood");
        // Dams: the great hydro countries have the most, in about their real proportions.
        let (china, canada, brazil, usa, norway) = (
            hydro("CHN"),
            hydro("CAN"),
            hydro("BRA"),
            hydro("USA"),
            hydro("NOR"),
        );
        assert!(
            china > canada && china > brazil && china > usa,
            "{china} {canada} {brazil} {usa}"
        );
        assert!((60..160).contains(&usa), "United States {usa}");
        assert!(norway > 30, "Norway {norway}");
        assert_eq!(hydro("SAU"), 0);
        // Logging: countries that cut hard have camps, and a desert has none.
        assert!(camps("USA") > 100 && camps("CAN") > 40 && camps("CHN") > 100);
        assert!(camps("SWE") > 10 && camps("FIN") > 10);
        assert_eq!(camps("SAU"), 0);
        // Nothing stands where there is no room for it: camps on the forest a province has, and
        // geothermal plants on the fields beneath it.
        let mut checked = 0;
        let mut fields: std::collections::BTreeMap<u32, u32> = Default::default();
        for (plot, building, product, number) in state.industry.specialised() {
            let id = moc_map::ProvinceId(plot.province);
            match building {
                Building::LumberCamp => assert!(
                    number <= provinces.resources.forest(id),
                    "{number} camps in a province with room for {}",
                    provinces.resources.forest(id)
                ),
                Building::RenewablePowerPlant if product == good("geothermal") => {
                    let field: u32 = provinces
                        .resources
                        .deposits(id)
                        .iter()
                        .filter(|deposit| deposit.good == "geothermal")
                        .map(|deposit| u32::from(deposit.size))
                        .sum();
                    assert!(
                        number <= field,
                        "{number} geothermal plants on a field of {field}"
                    );
                }
                Building::Field => *fields.entry(plot.province).or_default() += number,
                Building::Fishery => assert!(
                    number <= provinces.resources.marine_space(id),
                    "{number} fisheries on a coast with room for {}",
                    provinces.resources.marine_space(id)
                ),
                _ => {}
            }
            checked += 1;
        }
        // Fields share the farmland of a province, and nowhere is given more than it has.
        for (province, number) in &fields {
            let room = provinces.resources.land(moc_map::ProvinceId(*province));
            assert!(
                *number <= room,
                "{number} fields on {room} slots of farmland"
            );
        }
        assert!(fields.values().sum::<u32>() > 10_000, "{}", fields.len());
        // Farms and fisheries are where the real ones are: the great farming countries have most fields.
        let fields_of = |owner: &str| {
            count(tag(owner), Building::Field, "wheat")
                + count(tag(owner), Building::Field, "corn")
                + count(tag(owner), Building::Field, "rice")
        };
        assert!(fields_of("USA") > 100 && fields_of("CHN") > 100 && fields_of("IND") > 100);
        assert_eq!(
            count(tag("CHN"), Building::Field, "rice") > count(tag("CAN"), Building::Field, "rice"),
            true
        );
        assert!(count(tag("PER"), Building::Fishery, "fish") > 20);
        assert_eq!(count(tag("SAU"), Building::Field, "tea"), 0);
        assert!(checked > 10_000, "{checked}");
        // Mines, wells and quarries stand on what is under them: no building kind has more than the
        // province's deposits give it room for, and no good is worked past the size of its deposit.
        for (plot, building, product, _) in state.industry.specialised() {
            if !matches!(
                building,
                Building::SurfaceMine
                    | Building::Mineshaft
                    | Building::OilWell
                    | Building::BoreWell
                    | Building::Quarry
            ) {
                continue;
            }
            let id = moc_map::ProvinceId(plot.province);
            let pools = moc_core::Pools::default().with_deposits_by_access(
                &catalogue,
                provinces.resources.deposits(id).iter().map(|deposit| {
                    (
                        deposit.good.as_str(),
                        u32::from(deposit.size),
                        moc_core::Access::parse(&deposit.access),
                    )
                }),
            );
            assert!(
                state.industry.used(plot, building) <= pools.for_building(building),
                "{building:?} in province {} has room for {}",
                plot.province,
                pools.for_building(building)
            );
            let size: u32 = provinces
                .resources
                .deposits(id)
                .iter()
                .filter(|deposit| catalogue.id_of(&deposit.good) == Some(product))
                .map(|deposit| u32::from(deposit.size))
                .sum();
            assert!(
                state.industry.worked(plot, product) <= size,
                "{product:?} is worked past its deposit of {size}"
            );
        }
        // Plants burn what their own country digs: no fleet is bigger than its fuel can run. Fuel oil is the
        // exception, being refined, and traded to countries with no refinery.
        let mut supply: std::collections::BTreeMap<(CountryTag, moc_core::GoodId), f32> =
            Default::default();
        for (plot, building, product, number) in state.industry.specialised() {
            if let Some(fraction) = catalogue
                .get(product)
                .and_then(|good| good.yield_from(building))
                && matches!(
                    building,
                    Building::SurfaceMine | Building::Mineshaft | Building::OilWell
                )
            {
                *supply.entry((plot.owner, product)).or_default() += fraction * number as f32;
            }
        }
        for (plot, building, product, number) in state.industry.specialised() {
            let (fuel, per_plant) = match (building, catalogue.get(product).map(|g| g.key.as_str()))
            {
                (Building::FossilPowerPlant, Some("coal_fired")) => ("coal", 12.0),
                (Building::FossilPowerPlant, Some("gas_fired")) => ("natural_gas", 6.0),
                (Building::NuclearPowerPlant, Some("uranium_fuelled")) => ("uranium", 1.0),
                _ => continue,
            };
            let fed = supply
                .get(&(plot.owner, good(fuel)))
                .copied()
                .unwrap_or(0.0);
            assert!(
                fed >= per_plant * number as f32,
                "{number} plants in {} burn {per_plant} {fuel} a week each and only {fed} is mined",
                plot.owner
            );
        }
        // The way the camps are worked: richer countries replant, poorer ones less so.
        let (usa_plot, ..) = state
            .industry
            .specialised()
            .find(|(plot, b, ..)| plot.owner == tag("USA") && *b == Building::LumberCamp)
            .unwrap();
        let modes = state
            .industry
            .modes_chosen(usa_plot, Building::LumberCamp, good("wood"));
        assert!(
            modes.contains(&"chainsaws") && modes.contains(&"regenerative"),
            "{modes:?}"
        );
    }

    #[test]
    fn people_move_between_countries_at_about_their_real_2016_rates() {
        let (world, cultures, mut state) = real_2016_run(2);
        let tag = |code: &str| CountryTag::new(code).unwrap();
        let mut report = String::new();
        let mut arrived = 0.0;
        let mut left = 0.0;
        for tag in state.countries.keys() {
            let change = state.country_change(*tag);
            arrived += f64::from(change.flow.arrived);
            left += f64::from(change.flow.exits);
        }
        for code in [
            "USA", "DEU", "JPN", "KOR", "ITA", "MEX", "RUS", "SYR", "SAU", "IND", "ARE", "FRA",
            "GBR", "CHN", "NGA",
        ] {
            let change = state.country_change(tag(code));
            report.push_str(&format!(
                "{code}: people {:>12} births {:5.1} deaths {:5.1} net migration {:+6.2} per thousand, growth {:+5.2}%\n",
                change.people,
                change.birth_rate(),
                change.death_rate(),
                change.migration_rate(),
                change.growth_percent(),
            ));
        }
        eprintln!("{report}arrived {arrived:.0} left {left:.0} a year");
        eprintln!(
            "{} provinces have new peoples",
            state.province_peoples.len()
        );
        for code in ["USA", "DEU", "JPN", "SYR"] {
            let mut market = state.countries[&tag(code)].market.clone();
            eprintln!(
                "{code}: jobless x{:.2}, pay x{:.2}",
                market.jobless_ratio(),
                market.income_ratio()
            );
        }
        // Everyone who leaves arrives somewhere.
        assert!(left > 100_000.0, "{left}");
        assert!(
            (arrived - left).abs() / left < 0.05,
            "arrived {arrived:.0}, left {left:.0}"
        );
        // The signs of the real figures, and roughly their size.
        for (code, low, high) in [
            ("USA", 0.5, 2.5),
            ("DEU", 0.4, 2.5),
            ("JPN", 0.1, 1.2),
            ("KOR", 0.1, 1.2),
            ("ITA", 0.0, 1.0),
            ("SYR", -6.0, -1.0),
            ("SAU", -12.0, -2.0),
        ] {
            let rate = state.country_change(tag(code)).migration_rate();
            assert!(
                (low..high).contains(&rate),
                "{code}: {rate:.2} per thousand"
            );
        }
        // The buildings the campaign began with are hiring: dams, wind farms and camps have workers.
        let staffing = state.countries[&tag("USA")].market.staffing();
        let working = |building: moc_core::Building| -> f64 {
            staffing
                .iter()
                .filter(|staff| staff.building == building)
                .map(|staff| staff.workers)
                .sum()
        };
        assert!(working(moc_core::Building::RenewablePowerPlant) > 50_000.0);
        assert!(working(moc_core::Building::Field) > 1_000_000.0);
        assert!(working(moc_core::Building::Fishery) > 10_000.0);
        assert!(working(moc_core::Building::LumberCamp) > 1_000.0);
        // The people who came changed who lives where, and a game loaded from this one draws the same.
        let (&province, saved) = state
            .province_peoples
            .iter()
            .next()
            .expect("migrants have settled somewhere");
        let live = state.migration_map.as_ref().unwrap().peoples_of(province);
        assert_eq!(live.len(), saved.len());
        state.migration_map = None;
        world.seed_migration_map(&mut state, &cultures);
        let loaded = state.migration_map.as_ref().unwrap().peoples_of(province);
        for ((a, x), (b, y)) in live.iter().zip(&loaded) {
            assert_eq!(a, b);
            assert!((x - y).abs() < 1e-4, "{a}: {x} against {y}");
        }
        // No province was emptied, and nobody was lost from the books: the countries add up to the provinces.
        let provinces: u64 = (0..state.province_owners.len() as u32)
            .map(|province| u64::from(state.province_population(province)))
            .sum();
        let countries: u64 = state
            .countries
            .values()
            .map(|country| country.population)
            .sum();
        assert!(provinces >= countries);
    }

    #[test]
    fn the_amish_have_no_electricity_in_their_homes_in_the_real_2016_world() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let catalogue = moc_core::Catalogue::load(&assets).expect("the catalogue must load");
        let (world, _, state) = real_2016_run(0);
        let usa = moc_core::CountryTag::new("USA").unwrap();
        let appetites = state.appetites(usa, &catalogue);
        let provinces = world.provinces.as_ref().unwrap();
        let refusing: Vec<(String, f32)> = provinces
            .hierarchy
            .provinces()
            .iter()
            .filter_map(|province| {
                let share = appetites.home_power_refused(province.id.0);
                (share > 0.0).then(|| (province.name.clone(), share))
            })
            .collect();
        assert!(
            !refusing.is_empty(),
            "somewhere in America the Amish keep their lamps"
        );
        let most = refusing
            .iter()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .expect("one refuses most");
        assert!(
            most.1 > 0.05 && most.1 < 1.0,
            "the Amish are a minority even where they are most: {most:?}"
        );
        // Nobody else's provinces are touched: the whole country is not off the grid.
        assert!(refusing.len() < 200, "{} provinces refuse", refusing.len());
    }

    #[test]
    fn a_real_2016_campaign_report_of_schooling() {
        // Writes the whole breakdown as a table when asked; otherwise a quick sanity pass.
        let (world, state, catalogue) = real_2016_schooling();
        let provinces = world.provinces.as_ref().unwrap();
        let mut rows = String::from(
            "province,state,country,population,uneducated,high_school,college,university,cultures\n",
        );
        for province in provinces
            .hierarchy
            .provinces()
            .iter()
            .filter(|p| !p.is_water)
        {
            let Some(owner) = state.province_owner(province.id.0) else {
                continue;
            };
            let [u, h, c, v] = schooling_of(&state, &catalogue, province.id.0);
            let key = provinces
                .hierarchy
                .state(province.state)
                .map(|s| s.key.clone())
                .unwrap_or_default();
            let mut mix: Vec<_> = provinces.cultures.of(province.id, 2016);
            mix.sort_by(|a, b| b.share.total_cmp(&a.share));
            let mix: Vec<String> = mix
                .iter()
                .take(3)
                .map(|s| format!("{} {:.0}%", s.culture, s.share * 100.0))
                .collect();
            rows.push_str(&format!(
                "\"{}\",{},{},{},{:.4},{:.4},{:.4},{:.4},\"{}\"\n",
                province.name,
                key,
                owner.as_str(),
                state.province_population(province.id.0),
                u,
                h,
                c,
                v,
                mix.join("; ")
            ));
        }
        if let Ok(path) = std::env::var("MOC_EDUCATION_REPORT") {
            std::fs::write(path, rows).expect("the report must be writable");
        }
    }

    /// Share of a province's people with a degree, found by its exact name.
    fn degrees_in(
        world: &WorldMap,
        state: &GameState,
        catalogue: &moc_core::Catalogue,
        name: &str,
    ) -> f64 {
        let provinces = world.provinces.as_ref().unwrap();
        let province = provinces
            .hierarchy
            .provinces()
            .iter()
            .find(|province| province.name == name)
            .unwrap_or_else(|| panic!("{name} is not a province"));
        let [_, _, college, university] = schooling_of(state, catalogue, province.id.0);
        college + university
    }

    #[test]
    fn a_real_2016_campaign_starts_every_province_schooled_in_its_own_way() {
        let (world, state, catalogue) = real_2016_schooling();
        let provinces = world.provinces.as_ref().unwrap();

        // Nobody is left on the everyone-uneducated start, and every split is a whole.
        for province in provinces
            .hierarchy
            .provinces()
            .iter()
            .filter(|p| !p.is_water)
        {
            if state.province_owner(province.id.0).is_none() {
                continue;
            }
            let split = schooling_of(&state, &catalogue, province.id.0);
            let sum: f64 = split.iter().sum();
            assert!((sum - 1.0).abs() < 1e-6, "{} adds to {sum}", province.name);
            assert!(
                split[0] < 0.999,
                "{} is still wholly uneducated: {split:?}",
                province.name
            );
        }

        // New York and Boston against the hills of West Virginia and the Delta.
        let manhattan = degrees_in(&world, &state, &catalogue, "Manhattan (New York)");
        let boston = degrees_in(&world, &state, &catalogue, "Boston");
        let charleston = degrees_in(&world, &state, &catalogue, "Charleston (West Virginia)");
        let delta = degrees_in(&world, &state, &catalogue, "Mississippi 7");
        assert!(manhattan > charleston * 1.5, "{manhattan} v {charleston}");
        assert!(boston > charleston * 1.7, "{boston} v {charleston}");
        assert!(charleston > delta, "{charleston} v {delta}");

        // The Amish belt of Pennsylvania is the least schooled part of it, beside a metro
        // with the same state behind it.
        let amish = degrees_in(&world, &state, &catalogue, "Harrisburg");
        let philadelphia = degrees_in(&world, &state, &catalogue, "Philadelphia");
        assert!(amish < philadelphia * 0.6, "{amish} v {philadelphia}");
        let [uneducated, ..] = schooling_of(
            &state,
            &catalogue,
            provinces
                .hierarchy
                .provinces()
                .iter()
                .find(|p| p.name == "Harrisburg")
                .unwrap()
                .id
                .0,
        );
        assert!(
            uneducated > 0.4,
            "the Amish belt is {uneducated} uneducated"
        );

        // Seattle and the Bay Area are the most schooled places of their states.
        let seattle = degrees_in(&world, &state, &catalogue, "Seattle");
        let bay = degrees_in(&world, &state, &catalogue, "San Francisco (California)");
        let bakersfield = degrees_in(&world, &state, &catalogue, "San Bernardino");
        assert!(seattle > 0.34, "{seattle}");
        assert!(bay > bakersfield * 1.5, "{bay} v {bakersfield}");

        // A country's people as a whole come out at its own figure: the United States
        // is about a third degree-holding among adults and a quarter of its whole
        // population, children counted, and Niger is a very different place.
        let national = |tag: &str| -> f64 {
            let tag = tag.parse::<moc_core::CountryTag>().unwrap();
            let mut people = 0.0;
            let mut degrees = 0.0;
            for province in state.provinces_of(tag) {
                let population = f64::from(state.province_population(province));
                let [_, _, college, university] = schooling_of(&state, &catalogue, province);
                people += population;
                degrees += population * (college + university);
            }
            degrees / people.max(1.0)
        };
        let (usa, niger, japan) = (national("USA"), national("NER"), national("JPN"));
        assert!((0.22..0.34).contains(&usa), "USA {usa}");
        assert!(niger < 0.04, "Niger {niger}");
        assert!(japan > 0.2, "Japan {japan}");
    }

    #[test]
    fn the_1836_campaign_keeps_its_everyone_uneducated_start() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let world = WorldMap::load(&assets).expect("the shipped map must load");
        let cultures = moc_core::Cultures::load(&assets).expect("the cultures must load");
        let catalogue = moc_core::Catalogue::load(&assets).expect("the catalogue must load");
        let mut state = GameState::new(moc_core::ScenarioId::GrandCampaign1836);
        world.seed(&mut state);
        world.seed_education(&mut state, &cultures, &catalogue);
        let schooled = state
            .countries
            .keys()
            .flat_map(|tag| state.provinces_of(*tag))
            .any(|province| schooling_of(&state, &catalogue, province)[0] < 0.999);
        assert!(!schooled, "1836 should not seed schooling");
    }

    #[test]
    fn a_real_map_has_forest_where_the_climate_grows_trees() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let world = WorldMap::load(&assets).expect("the shipped map must load");
        let provinces = world.provinces.as_ref().unwrap();
        // Average standing forest, in lumber camps' worth, by climate.
        let average = |climates: &[&str]| -> f64 {
            let mut total = 0u64;
            let mut count = 0u64;
            for province in provinces.hierarchy.provinces() {
                let climate = provinces
                    .resources
                    .farming(province.id)
                    .map(|farming| farming.climate.as_str())
                    .unwrap_or_default();
                if climates.contains(&climate) {
                    total += u64::from(provinces.resources.forest(province.id));
                    count += 1;
                }
            }
            total as f64 / count.max(1) as f64
        };
        let rainforest = average(&["Af", "Am"]);
        let taiga = average(&["Dfc", "Dfd"]);
        let desert = average(&["BWh", "BWk"]);
        let ice = average(&["EF"]);
        assert!(rainforest > 0.5, "rainforest {rainforest}");
        assert!(taiga > 0.5, "taiga {taiga}");
        assert!(desert < 0.05, "desert {desert}");
        assert_eq!(ice, 0.0);
        assert!(rainforest > desert * 10.0);

        // And a real game knows how many camps each province has room for.
        let mut state = GameState::new(moc_core::ScenarioId::ModernDay2016);
        world.seed(&mut state);
        world.seed_stock_room(&mut state);
        // Nothing has been used yet.
        let province = provinces.hierarchy.provinces()[0].id.0;
        assert!(state.stocks.depleted_in(province).is_empty());
    }

    #[test]
    fn a_real_modern_day_campaign_saves_and_loads() {
        // The shipped map, end to end, with the ledgers a real game fills in:
        // every holding seated at load, and a building and a site on the books.
        // Saving used to fail on exactly this, because JSON cannot use a struct
        // as a map key, and no test ever saved a state that had any.
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let world = WorldMap::load(&assets).expect("the shipped map must load");
        let mut state = GameState::new(moc_core::ScenarioId::ModernDay2016);
        world.seed(&mut state);
        assert!(
            !state.state_capitals.is_empty(),
            "seeding should seat every holding"
        );

        let (&holding, &seat) = state.state_capitals.iter().next().unwrap();
        state.industry.place(
            moc_core::Plot {
                state: holding.state,
                province: seat,
                owner: holding.owner,
            },
            moc_core::Building::Field,
            3,
        );
        state
            .construction
            .begin(holding, seat, moc_core::Building::Field, 100.0);

        let directory = std::env::temp_dir().join(format!("moc-real-save-{}", std::process::id()));
        let manager = moc_core::SaveManager::new(&directory);
        let path = manager
            .save("Real campaign", &state)
            .expect("a real campaign must be savable");
        let (_, restored) = manager.load(&path).expect("and loadable again");
        assert_eq!(restored, state);
        std::fs::remove_dir_all(&directory).ok();
    }
    /// The ports of every province.
    fn ports_of(state: &GameState) -> std::collections::HashMap<u32, u32> {
        let mut ports = std::collections::HashMap::new();
        for (plot, building, _, count) in state.industry.specialised() {
            if building == moc_core::Building::Port {
                *ports.entry(plot.province).or_default() += count;
            }
        }
        ports
    }

    #[test]
    fn every_cut_off_part_of_a_country_with_people_starts_with_a_port() {
        let (_, _, state) = real_2016_run(0);
        let map = state.migration_map.as_ref().unwrap();
        let ports = ports_of(&state);
        let lands = moc_core::lands::lands_of(&state.province_owners, |province| {
            map.neighbours_of(province)
        });
        let (mut separate, mut without) = (0, Vec::new());
        for (owner, parts) in &lands {
            if parts.len() < 2 || !state.countries.contains_key(owner) {
                continue;
            }
            let people = |part: &Vec<u32>| -> u64 {
                part.iter()
                    .map(|province| u64::from(state.province_population(*province)))
                    .sum()
            };
            let home = parts.iter().map(people).max().unwrap_or(0);
            for part in parts {
                if people(part) == 0 || (people(part) == home && parts.len() > 1) {
                    continue;
                }
                separate += 1;
                if !part.iter().any(|province| ports.contains_key(province)) {
                    without.push((*owner, part.clone()));
                }
            }
        }
        assert!(separate > 50, "the world has plenty of islands: {separate}");
        assert!(
            without.is_empty(),
            "{} of {separate} cut-off parts have people and no port, e.g. {:?}",
            without.len(),
            without.iter().take(3).collect::<Vec<_>>()
        );
    }

    #[test]
    fn every_province_of_several_islands_with_people_starts_with_a_port() {
        let (_, _, state) = real_2016_run(0);
        assert!(
            state.islands.len() >= 20,
            "the map has a few dozen provinces of several islands: {}",
            state.islands.len()
        );
        let ports = ports_of(&state);
        let missing: Vec<u32> = state
            .islands
            .keys()
            .copied()
            .filter(|province| {
                state.province_owner(*province).is_some()
                    && state.province_population(*province) > 0
                    && !ports.contains_key(province)
            })
            .collect();
        assert!(missing.is_empty(), "no port in {missing:?}");
    }

    #[test]
    fn no_province_starts_with_more_personal_boat_ports_than_the_limit() {
        let (_, _, state) = real_2016_run(0);
        let mut by_province: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
        for (plot, building, _, _) in state.industry.specialised() {
            if building == moc_core::Building::Port {
                let boats = state
                    .industry
                    .count_with_mode(plot, building, "personal_boats");
                by_province.insert(plot.province, boats);
            }
        }
        assert!(
            by_province.values().any(|boats| *boats > 0),
            "small places work their ports with personal boats"
        );
        assert!(
            by_province.values().all(|boats| *boats <= 5),
            "{by_province:?}"
        );
    }
}
