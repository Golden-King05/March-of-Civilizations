//! The administrative hierarchy: continent → region → state → province.
//!
//! Provinces are the only tier that owns anything. Every tier above is purely a
//! collection of the tier below — a state *is* its list of provinces, a region
//! *is* its list of states — so any figure for a state or a region is derived by
//! summing its members rather than stored twice and drifting apart.
//!
//! Membership is stored in exactly one direction, on the child (`province.state`,
//! `state.region`, `region.continent`). The upward lists are built from those
//! links when the hierarchy is assembled, which makes it impossible to express a
//! province that belongs to two states.

use moc_core::tr;
use std::collections::HashMap;
use std::fmt;

use serde::{Deserialize, Serialize};

/// A colour in the province bitmap, and the identity of a province.
///
/// Following Victoria 3: each province is painted a unique RGB in
/// `provinces.png`, and that colour *is* its identifier. Nothing else has to be
/// kept in sync with the artwork — repaint a province and it keeps its identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Rgb(pub [u8; 3]);

impl Rgb {
    /// Packs into the 24-bit key used for bitmap lookups.
    pub fn key(self) -> u32 {
        u32::from_be_bytes([0, self.0[0], self.0[1], self.0[2]])
    }

    pub fn from_key(key: u32) -> Self {
        let [_, r, g, b] = key.to_be_bytes();
        Self([r, g, b])
    }

    /// Parses `RRGGBB` or `#RRGGBB`.
    pub fn parse_hex(text: &str) -> Option<Self> {
        let text = text.trim().trim_start_matches('#');
        if text.len() != 6 {
            return None;
        }
        let value = u32::from_str_radix(text, 16).ok()?;
        Some(Self::from_key(value))
    }

    pub fn to_hex(self) -> String {
        format!("{:02X}{:02X}{:02X}", self.0[0], self.0[1], self.0[2])
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

/// The top tier.
///
/// Asia is split as the game intends it rather than as a geography textbook
/// defines it. A single Asia would dwarf every other continent and lump the
/// Arab world, the Indian subcontinent, the Turkic steppe, Siberia and the
/// Sinosphere into one meaningless block, so it is broken into the five
/// spheres that actually behave differently: the Middle East, India, Central
/// Asia, Siberia, and the eastern remainder that keeps the name Asia.
///
/// Continents are geographic, not political: a country that straddles a
/// continental boundary is split by it. Russia is Europe west of the Urals and
/// Siberia east of them; Turkey is Europe west of the Bosphorus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Continent {
    Europe,
    NorthAmerica,
    SouthAmerica,
    Africa,
    /// East and Southeast Asia: the Sinosphere and the maritime south-east.
    /// The rest of the landmass is split out into its own continents.
    Asia,
    MiddleEast,
    India,
    /// The Turkic and Persianate steppe: the five 'stans, Afghanistan and
    /// Mongolia. Belongs to none of its neighbours, which is precisely why it
    /// stands on its own.
    CentralAsia,
    /// Asian Russia, east of the Urals.
    Siberia,
    Oceania,
    /// Not playable, but it is on the map, so it needs somewhere to live.
    Antarctica,
}

impl Continent {
    pub const ALL: [Continent; 11] = [
        Continent::Europe,
        Continent::NorthAmerica,
        Continent::SouthAmerica,
        Continent::Africa,
        Continent::Asia,
        Continent::MiddleEast,
        Continent::India,
        Continent::CentralAsia,
        Continent::Siberia,
        Continent::Oceania,
        Continent::Antarctica,
    ];

    /// Stable key used in definition files.
    pub fn key(self) -> &'static str {
        match self {
            Continent::Europe => "europe",
            Continent::NorthAmerica => "north_america",
            Continent::SouthAmerica => "south_america",
            Continent::Africa => "africa",
            Continent::Asia => "asia",
            Continent::MiddleEast => "middle_east",
            Continent::India => "india",
            Continent::CentralAsia => "central_asia",
            Continent::Siberia => "siberia",
            Continent::Oceania => "oceania",
            Continent::Antarctica => "antarctica",
        }
    }

    pub fn name(self) -> String {
        match self {
            Continent::Europe => tr!("continent.europe"),
            Continent::NorthAmerica => tr!("continent.north_america"),
            Continent::SouthAmerica => tr!("continent.south_america"),
            Continent::Africa => tr!("continent.africa"),
            Continent::Asia => tr!("continent.asia"),
            Continent::MiddleEast => tr!("continent.middle_east"),
            Continent::India => tr!("continent.india"),
            Continent::CentralAsia => tr!("continent.central_asia"),
            Continent::Siberia => tr!("continent.siberia"),
            Continent::Oceania => tr!("continent.oceania"),
            Continent::Antarctica => tr!("continent.antarctica"),
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.key() == key)
    }

    pub fn is_playable(self) -> bool {
        self != Continent::Antarctica
    }
}

macro_rules! tier_id {
    ($name:ident, $inner:ty, $label:literal) => {
        #[doc = concat!("A dense index into the ", $label, " table.")]
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
        )]
        pub struct $name(pub $inner);

        impl $name {
            pub fn index(self) -> usize {
                self.0 as usize
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, concat!($label, " #{}"), self.0)
            }
        }
    };
}

tier_id!(ProvinceId, u32, "province");
tier_id!(StateId, u16, "state");
tier_id!(RegionId, u16, "region");

/// The smallest map unit, roughly one city and its surroundings.
///
/// This is the only tier that carries simulation data; everything above sums it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Province {
    pub id: ProvinceId,
    /// Colour in `provinces.png`, and the province's stable identity.
    pub color: Rgb,
    pub name: String,
    pub state: StateId,
    /// True for provinces that are water or otherwise not settleable.
    pub is_water: bool,
}

/// A group of provinces.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub id: StateId,
    /// Stable key used in definition files, e.g. `usa_california`.
    pub key: String,
    pub name: String,
    pub region: RegionId,
    /// Owning country, as a three-letter tag. States are drawn from real
    /// administrative divisions where they exist and invented where they do
    /// not, so this is the only link back to a country.
    pub country: Option<String>,
    /// Built from the provinces that name this state; never set directly.
    pub provinces: Vec<ProvinceId>,
}

/// A group of states.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub id: RegionId,
    pub key: String,
    pub name: String,
    pub continent: Continent,
    /// Built from the states that name this region; never set directly.
    pub states: Vec<StateId>,
}

/// What went wrong assembling a hierarchy.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum HierarchyError {
    #[error("province `{name}` uses colour {color}, which province `{other}` already uses")]
    DuplicateColor {
        color: Rgb,
        name: String,
        other: String,
    },
    #[error("two {tier}s share the key `{key}`")]
    DuplicateKey { tier: &'static str, key: String },
    #[error("province `{province}` belongs to state `{state}`, which is not defined")]
    UnknownState { province: String, state: String },
    #[error("state `{state}` belongs to region `{region}`, which is not defined")]
    UnknownRegion { state: String, region: String },
    #[error("region `{region}` belongs to continent `{continent}`, which is not a continent")]
    UnknownContinent { region: String, continent: String },
    #[error("state `{0}` contains no provinces")]
    EmptyState(String),
    #[error("region `{0}` contains no states")]
    EmptyRegion(String),
}

/// The assembled hierarchy.
#[derive(Debug)]
pub struct Hierarchy {
    provinces: Vec<Province>,
    states: Vec<State>,
    regions: Vec<Region>,
    /// Colour lookup for the bitmap, keyed by packed RGB.
    by_color: HashMap<u32, ProvinceId>,
    /// Regions belonging to each continent, in [`Continent::ALL`] order.
    continent_regions: [Vec<RegionId>; 11],
    /// States belonging to each country. Countries cut across the tiers, so
    /// this is the one grouping that cannot be walked down from a continent.
    country_states: HashMap<String, Vec<StateId>>,
}

/// A province as it appears in a definition file, before ids are assigned.
#[derive(Debug, Clone, PartialEq)]
pub struct ProvinceRow {
    pub color: Rgb,
    pub name: String,
    pub state: String,
    pub is_water: bool,
}

/// A state as it appears in a definition file.
#[derive(Debug, Clone, PartialEq)]
pub struct StateRow {
    pub key: String,
    pub name: String,
    pub region: String,
    pub country: Option<String>,
}

/// A region as it appears in a definition file.
#[derive(Debug, Clone, PartialEq)]
pub struct RegionRow {
    pub key: String,
    pub name: String,
    pub continent: String,
}

impl Hierarchy {
    /// Assembles and validates a hierarchy from definition rows.
    ///
    /// Ids are assigned in the order rows are given, so a definition file's
    /// order determines the ids and stays stable between runs.
    pub fn assemble(
        province_rows: Vec<ProvinceRow>,
        state_rows: Vec<StateRow>,
        region_rows: Vec<RegionRow>,
    ) -> Result<Self, HierarchyError> {
        // --- Regions ---------------------------------------------------------
        let mut regions = Vec::with_capacity(region_rows.len());
        let mut region_index: HashMap<String, RegionId> = HashMap::new();
        for row in region_rows {
            let continent = Continent::from_key(&row.continent).ok_or_else(|| {
                HierarchyError::UnknownContinent {
                    region: row.key.clone(),
                    continent: row.continent.clone(),
                }
            })?;
            let id = RegionId(regions.len() as u16);
            if region_index.insert(row.key.clone(), id).is_some() {
                return Err(HierarchyError::DuplicateKey {
                    tier: "region",
                    key: row.key,
                });
            }
            regions.push(Region {
                id,
                key: row.key,
                name: row.name,
                continent,
                states: Vec::new(),
            });
        }

        // --- States ----------------------------------------------------------
        let mut states = Vec::with_capacity(state_rows.len());
        let mut state_index: HashMap<String, StateId> = HashMap::new();
        for row in state_rows {
            let region =
                *region_index
                    .get(&row.region)
                    .ok_or_else(|| HierarchyError::UnknownRegion {
                        state: row.key.clone(),
                        region: row.region.clone(),
                    })?;
            let id = StateId(states.len() as u16);
            if state_index.insert(row.key.clone(), id).is_some() {
                return Err(HierarchyError::DuplicateKey {
                    tier: "state",
                    key: row.key,
                });
            }
            regions[region.index()].states.push(id);
            states.push(State {
                id,
                key: row.key,
                name: row.name,
                region,
                country: row.country,
                provinces: Vec::new(),
            });
        }

        // --- Provinces -------------------------------------------------------
        let mut provinces: Vec<Province> = Vec::with_capacity(province_rows.len());
        let mut by_color: HashMap<u32, ProvinceId> = HashMap::with_capacity(province_rows.len());
        for row in province_rows {
            let state =
                *state_index
                    .get(&row.state)
                    .ok_or_else(|| HierarchyError::UnknownState {
                        province: row.name.clone(),
                        state: row.state.clone(),
                    })?;
            let id = ProvinceId(provinces.len() as u32);

            // A duplicate colour would make two provinces indistinguishable in
            // the bitmap, silently merging them.
            if let Some(existing) = by_color.insert(row.color.key(), id) {
                return Err(HierarchyError::DuplicateColor {
                    color: row.color,
                    name: row.name,
                    other: provinces[existing.index()].name.clone(),
                });
            }

            states[state.index()].provinces.push(id);
            provinces.push(Province {
                id,
                color: row.color,
                name: row.name,
                state,
                is_water: row.is_water,
            });
        }

        // --- Validation ------------------------------------------------------
        if let Some(state) = states.iter().find(|state| state.provinces.is_empty()) {
            return Err(HierarchyError::EmptyState(state.key.clone()));
        }
        if let Some(region) = regions.iter().find(|region| region.states.is_empty()) {
            return Err(HierarchyError::EmptyRegion(region.key.clone()));
        }

        let mut country_states: HashMap<String, Vec<StateId>> = HashMap::new();
        for state in &states {
            if let Some(country) = &state.country {
                country_states
                    .entry(country.clone())
                    .or_default()
                    .push(state.id);
            }
        }

        let mut continent_regions: [Vec<RegionId>; 11] = Default::default();
        for region in &regions {
            let slot = Continent::ALL
                .iter()
                .position(|c| *c == region.continent)
                .expect("continent is from the fixed set");
            continent_regions[slot].push(region.id);
        }

        Ok(Self {
            provinces,
            states,
            regions,
            by_color,
            continent_regions,
            country_states,
        })
    }

    pub fn provinces(&self) -> &[Province] {
        &self.provinces
    }

    pub fn states(&self) -> &[State] {
        &self.states
    }

    pub fn regions(&self) -> &[Region] {
        &self.regions
    }

    pub fn province(&self, id: ProvinceId) -> Option<&Province> {
        self.provinces.get(id.index())
    }

    pub fn state(&self, id: StateId) -> Option<&State> {
        self.states.get(id.index())
    }

    pub fn region(&self, id: RegionId) -> Option<&Region> {
        self.regions.get(id.index())
    }

    /// The province painted with a colour, if any.
    pub fn province_by_color(&self, color: Rgb) -> Option<ProvinceId> {
        self.by_color.get(&color.key()).copied()
    }

    /// Lookup table from packed RGB to province id, for indexing the bitmap.
    pub fn color_table(&self) -> &HashMap<u32, ProvinceId> {
        &self.by_color
    }

    pub fn regions_of(&self, continent: Continent) -> &[RegionId] {
        let slot = Continent::ALL
            .iter()
            .position(|c| *c == continent)
            .expect("continent is from the fixed set");
        &self.continent_regions[slot]
    }

    /// Walks a province up to its continent.
    pub fn continent_of_province(&self, id: ProvinceId) -> Option<Continent> {
        let province = self.province(id)?;
        let state = self.state(province.state)?;
        Some(self.region(state.region)?.continent)
    }

    pub fn region_of_province(&self, id: ProvinceId) -> Option<RegionId> {
        Some(self.state(self.province(id)?.state)?.region)
    }

    /// Every province in a state.
    pub fn provinces_of_state(&self, id: StateId) -> &[ProvinceId] {
        self.state(id).map_or(&[], |state| &state.provinces)
    }

    /// Every province in a region, walked through its states.
    pub fn provinces_of_region(&self, id: RegionId) -> Vec<ProvinceId> {
        let Some(region) = self.region(id) else {
            return Vec::new();
        };
        region
            .states
            .iter()
            .flat_map(|state| self.provinces_of_state(*state).iter().copied())
            .collect()
    }

    /// Every state a country owns.
    ///
    /// Countries are the one grouping that cuts across the four tiers: a state
    /// names its country directly, and a country's states can sit in different
    /// regions and even on different continents — Russia's do. So this is
    /// indexed at assembly rather than walked, which is what keeps a country
    /// total from costing a scan of all 3,782 states.
    pub fn states_of_country(&self, country: &str) -> &[StateId] {
        self.country_states
            .get(country)
            .map_or(&[], |states| states.as_slice())
    }

    /// Every province a country owns, walked through its states.
    pub fn provinces_of_country(&self, country: &str) -> Vec<ProvinceId> {
        self.states_of_country(country)
            .iter()
            .flat_map(|state| self.provinces_of_state(*state).iter().copied())
            .collect()
    }

    /// Every country code the map uses, sorted.
    pub fn countries(&self) -> Vec<&str> {
        let mut codes: Vec<&str> = self.country_states.keys().map(String::as_str).collect();
        codes.sort_unstable();
        codes
    }

    /// Every province on a continent, walked through its regions and states.
    pub fn provinces_of_continent(&self, continent: Continent) -> Vec<ProvinceId> {
        self.regions_of(continent)
            .iter()
            .flat_map(|region| self.provinces_of_region(*region))
            .collect()
    }

    /// Counts, for logging and for the map summary.
    pub fn counts(&self) -> HierarchyCounts {
        HierarchyCounts {
            provinces: self.provinces.len(),
            states: self.states.len(),
            regions: self.regions.len(),
            continents: self
                .continent_regions
                .iter()
                .filter(|regions| !regions.is_empty())
                .count(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HierarchyCounts {
    pub provinces: usize,
    pub states: usize,
    pub regions: usize,
    pub continents: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(key: &str, continent: &str) -> RegionRow {
        RegionRow {
            key: key.to_owned(),
            name: key.to_owned(),
            continent: continent.to_owned(),
        }
    }

    fn state(key: &str, region: &str) -> StateRow {
        StateRow {
            key: key.to_owned(),
            name: key.to_owned(),
            region: region.to_owned(),
            country: Some("USA".to_owned()),
        }
    }

    fn province(rgb: [u8; 3], name: &str, state: &str) -> ProvinceRow {
        ProvinceRow {
            color: Rgb(rgb),
            name: name.to_owned(),
            state: state.to_owned(),
            is_water: false,
        }
    }

    fn sample() -> Hierarchy {
        Hierarchy::assemble(
            vec![
                province([1, 0, 0], "Chicago", "illinois"),
                province([2, 0, 0], "Springfield", "illinois"),
                province([3, 0, 0], "Detroit", "michigan"),
                province([4, 0, 0], "Lyon", "rhone"),
            ],
            vec![
                state("illinois", "midwest"),
                state("michigan", "midwest"),
                state("rhone", "occitanie"),
            ],
            vec![
                region("midwest", "north_america"),
                region("occitanie", "europe"),
            ],
        )
        .expect("sample hierarchy is valid")
    }

    #[test]
    fn upper_tiers_are_collections_of_the_tier_below() {
        let world = sample();
        let counts = world.counts();
        assert_eq!(counts.provinces, 4);
        assert_eq!(counts.states, 3);
        assert_eq!(counts.regions, 2);
        assert_eq!(counts.continents, 2);

        // A state is its provinces.
        assert_eq!(world.provinces_of_state(StateId(0)).len(), 2);
        // A region is its states, and transitively their provinces.
        assert_eq!(world.provinces_of_region(RegionId(0)).len(), 3);
        // A continent is its regions.
        assert_eq!(
            world.provinces_of_continent(Continent::NorthAmerica).len(),
            3
        );
        assert_eq!(world.provinces_of_continent(Continent::Europe).len(), 1);
    }

    #[test]
    fn every_province_walks_up_to_a_continent() {
        let world = sample();
        for province in world.provinces() {
            assert!(
                world.continent_of_province(province.id).is_some(),
                "`{}` does not reach a continent",
                province.name
            );
        }
        assert_eq!(
            world.continent_of_province(ProvinceId(3)),
            Some(Continent::Europe)
        );
    }

    #[test]
    fn colour_is_the_province_identity() {
        let world = sample();
        assert_eq!(world.province_by_color(Rgb([3, 0, 0])), Some(ProvinceId(2)));
        assert_eq!(world.province_by_color(Rgb([9, 9, 9])), None);
        assert_eq!(world.province(ProvinceId(2)).unwrap().name, "Detroit");
    }

    #[test]
    fn duplicate_colours_are_rejected() {
        // Two provinces sharing a colour would be indistinguishable in the
        // bitmap and would silently merge into one.
        let error = Hierarchy::assemble(
            vec![
                province([1, 0, 0], "Chicago", "illinois"),
                province([1, 0, 0], "Springfield", "illinois"),
            ],
            vec![state("illinois", "midwest")],
            vec![region("midwest", "north_america")],
        )
        .unwrap_err();
        assert!(
            matches!(error, HierarchyError::DuplicateColor { .. }),
            "got {error:?}"
        );
    }

    #[test]
    fn dangling_parents_are_rejected() {
        let missing_state = Hierarchy::assemble(
            vec![province([1, 0, 0], "Nowhere", "atlantis")],
            vec![state("illinois", "midwest")],
            vec![region("midwest", "north_america")],
        )
        .unwrap_err();
        assert!(matches!(missing_state, HierarchyError::UnknownState { .. }));

        let missing_region = Hierarchy::assemble(
            vec![province([1, 0, 0], "Chicago", "illinois")],
            vec![state("illinois", "narnia")],
            vec![region("midwest", "north_america")],
        )
        .unwrap_err();
        assert!(matches!(
            missing_region,
            HierarchyError::UnknownRegion { .. }
        ));

        let missing_continent = Hierarchy::assemble(
            vec![province([1, 0, 0], "Chicago", "illinois")],
            vec![state("illinois", "midwest")],
            vec![region("midwest", "pangaea")],
        )
        .unwrap_err();
        assert!(matches!(
            missing_continent,
            HierarchyError::UnknownContinent { .. }
        ));
    }

    #[test]
    fn empty_groupings_are_rejected() {
        // An empty state is always an authoring mistake: the grouping tiers have
        // no meaning of their own, so a state with no provinces is nothing.
        let empty_state = Hierarchy::assemble(
            vec![province([1, 0, 0], "Chicago", "illinois")],
            vec![state("illinois", "midwest"), state("ohio", "midwest")],
            vec![region("midwest", "north_america")],
        )
        .unwrap_err();
        assert_eq!(empty_state, HierarchyError::EmptyState("ohio".to_owned()));

        let empty_region = Hierarchy::assemble(
            vec![province([1, 0, 0], "Chicago", "illinois")],
            vec![state("illinois", "midwest")],
            vec![
                region("midwest", "north_america"),
                region("cascadia", "north_america"),
            ],
        )
        .unwrap_err();
        assert_eq!(
            empty_region,
            HierarchyError::EmptyRegion("cascadia".to_owned())
        );
    }

    #[test]
    fn duplicate_keys_are_rejected() {
        let error = Hierarchy::assemble(
            vec![province([1, 0, 0], "Chicago", "illinois")],
            vec![state("illinois", "midwest"), state("illinois", "midwest")],
            vec![region("midwest", "north_america")],
        )
        .unwrap_err();
        assert!(matches!(
            error,
            HierarchyError::DuplicateKey { tier: "state", .. }
        ));
    }

    #[test]
    fn rgb_round_trips_through_hex_and_key() {
        let color = Rgb([0x1F, 0xA0, 0x07]);
        assert_eq!(color.to_hex(), "1FA007");
        assert_eq!(Rgb::parse_hex("1FA007"), Some(color));
        assert_eq!(Rgb::parse_hex("#1fa007"), Some(color));
        assert_eq!(Rgb::from_key(color.key()), color);
        assert_eq!(Rgb::parse_hex("12345"), None);
        assert_eq!(Rgb::parse_hex("gggggg"), None);
    }

    #[test]
    fn continent_keys_round_trip_and_asia_is_split() {
        for continent in Continent::ALL {
            assert_eq!(Continent::from_key(continent.key()), Some(continent));
        }
        // The split Asia asked for: three separate continents, not one.
        assert_ne!(Continent::Asia, Continent::MiddleEast);
        assert_ne!(Continent::Asia, Continent::India);
        assert_eq!(Continent::ALL.len(), 11);
        // The eastern landmass is five continents, not one.
        for split in [
            Continent::Asia,
            Continent::MiddleEast,
            Continent::India,
            Continent::CentralAsia,
            Continent::Siberia,
        ] {
            assert!(split.is_playable());
        }
        assert!(!Continent::Antarctica.is_playable());
        assert!(Continent::Europe.is_playable());
    }

    #[test]
    fn ids_follow_definition_order_so_saves_stay_stable() {
        let world = sample();
        assert_eq!(world.province(ProvinceId(0)).unwrap().name, "Chicago");
        assert_eq!(world.state(StateId(0)).unwrap().key, "illinois");
        assert_eq!(world.region(RegionId(0)).unwrap().key, "midwest");
    }
}
