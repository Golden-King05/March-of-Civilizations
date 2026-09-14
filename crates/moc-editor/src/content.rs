//! Reading and writing the CSVs this tool edits.
//!
//! Deliberately independent of `moc-map`'s loader: that loader validates
//! against the rest of the game (states, water, adjacency) and rejects
//! anything broken, which is the right behaviour for the game at runtime and
//! the wrong one for an editor whose entire purpose is to hold half-finished
//! content mid-edit. This reads the same files with looser rules and writes
//! them back in the same shape it found them.
//!
//! Three tiers, matching the game's own administrative hierarchy:
//!   province — `provinces.csv`, `population.csv`, `province_resources.csv`,
//!              `province_deposits.csv` — identity, people, land/coast/marine
//!              endowment, and named mineral deposits.
//!   state    — `states.csv`, `state_crops.csv` — identity plus what grows
//!              and grazes there. Land is a state's business and marine space
//!              is a province's, the same split `moc_map::resources` draws
//!              and for the same reason: a state divided between two
//!              countries divides its farmland with it, but a coastline
//!              belongs wholly to whichever piece touches the sea.
//!   region   — `regions.csv` — just a name and which continent it belongs
//!              to. Nothing above this: continents are a fixed eleven, not
//!              editable content.
//!
//! `assets/economy/climate_crops.csv` and `assets/economy/goods.csv` are
//! read too, but only as reference data for validation and autocomplete —
//! this tool never writes either.

use std::collections::{HashMap, HashSet};
use std::path::Path;

pub const PROVINCES_FILE: &str = "provinces.csv";
pub const STATES_FILE: &str = "states.csv";
pub const REGIONS_FILE: &str = "regions.csv";
pub const POPULATION_FILE: &str = "population.csv";
pub const CAPITALS_FILE: &str = "capitals.csv";
pub const PROVINCE_RESOURCES_FILE: &str = "province_resources.csv";
pub const PROVINCE_DEPOSITS_FILE: &str = "province_deposits.csv";
pub const STATE_CROPS_FILE: &str = "state_crops.csv";
pub const PROVINCE_IMAGE: &str = "provinces.png";
pub const CLIMATE_CROPS_FILE: &str = "climate_crops.csv";
pub const GOODS_FILE: &str = "goods.csv";

/// A named deposit — ore, stone, oil, whatever a province happens to sit on.
#[derive(Debug, Clone, PartialEq)]
pub struct Deposit {
    /// A key from `goods.csv`.
    pub good: String,
    pub size: u32,
}

/// One province: its identity, its colour, its people, and its endowment.
#[derive(Debug, Clone, PartialEq)]
pub struct Province {
    /// Six uppercase hex digits, no `#` — the province's colour and identity.
    pub hex: String,
    pub name: String,
    pub state: String,
    pub water: bool,
    pub pop_1836: u64,
    pub pop_2016: u64,
    /// Farmable land, in the same abstract units `generate-resources` uses —
    /// not hectares, just a relative weight against other provinces.
    pub land: u32,
    pub coast_km: u32,
    pub marine: u32,
    pub wilderness: u32,
    pub deposits: Vec<Deposit>,
}

impl Province {
    fn blank(hex: String) -> Self {
        Province {
            hex,
            name: "Unnamed".to_owned(),
            state: String::new(),
            water: false,
            pop_1836: 0,
            pop_2016: 0,
            land: 0,
            coast_km: 0,
            marine: 0,
            wilderness: 0,
            deposits: Vec::new(),
        }
    }
}

/// One state: its identity, and what grows and grazes there.
#[derive(Debug, Clone)]
pub struct StateInfo {
    pub key: String,
    pub name: String,
    pub region: String,
    pub country: String,
    /// A Köppen-Geiger code, or blank if this state has no crops row yet.
    pub climate: String,
    pub arable: f32,
    /// Space-separated good keys, same shape as `climate_crops.csv`.
    pub crops: String,
    pub pastures: String,
    pub game: String,
}

impl StateInfo {
    fn blank(key: String) -> Self {
        StateInfo {
            key,
            name: String::new(),
            region: String::new(),
            country: String::new(),
            climate: String::new(),
            arable: 0.0,
            crops: String::new(),
            pastures: String::new(),
            game: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct RegionInfo {
    pub key: String,
    pub name: String,
    pub continent: String,
}

/// Reference data from `assets/economy/climate_crops.csv`: what a climate
/// makes possible, before a state's own row narrows or overrides it.
#[derive(Debug, Clone)]
pub struct ClimateInfo {
    pub key: String,
    pub name: String,
    pub arable: f32,
    pub crops: String,
    pub pastures: String,
    pub game: String,
}

/// Reference data from `assets/economy/goods.csv`, for deposit autocomplete.
#[derive(Debug, Clone)]
pub struct GoodInfo {
    pub key: String,
    pub name: String,
}

/// The eleven continents the game recognises. Fixed, not editable content —
/// see `moc_map::hierarchy::Continent`.
pub const CONTINENTS: &[(&str, &str)] = &[
    ("europe", "Europe"),
    ("north_america", "North America"),
    ("south_america", "South America"),
    ("africa", "Africa"),
    ("asia", "Asia"),
    ("middle_east", "Middle East"),
    ("india", "India"),
    ("central_asia", "Central Asia"),
    ("siberia", "Siberia"),
    ("oceania", "Oceania"),
    ("antarctica", "Antarctica"),
];

/// Whether a colour is free to use for a new province.
pub enum ColorStatus {
    Free,
    /// Already the colour of the named province.
    UsedBy(String),
}

/// Everything this tool loads from `assets/map` (and, read-only, from
/// `assets/economy`) and can write back.
#[derive(Default)]
pub struct Content {
    pub provinces: Vec<Province>,
    by_hex: HashMap<String, usize>,

    pub states: Vec<StateInfo>,
    state_index: HashMap<String, usize>,

    pub regions: Vec<RegionInfo>,
    region_index: HashMap<String, usize>,

    pub climates: Vec<ClimateInfo>,
    climate_keys: HashSet<String>,

    pub goods: Vec<GoodInfo>,
    good_keys: HashSet<String>,

    /// The one capital this tool shows: a state's, if `capitals.csv` names
    /// one and it happens to resolve to a province already in `provinces`.
    /// Country capitals and the `from`-year history are out of scope here —
    /// this is a hint, not the authoritative source `moc-map::Capitals` is.
    pub state_capitals: HashMap<String, String>,
}

impl Content {
    pub fn load(map_dir: &Path) -> anyhow::Result<Self> {
        let mut content = Content::default();

        let mut provinces_reader = open_csv(&map_dir.join(PROVINCES_FILE))?;
        for record in provinces_reader.records() {
            let record = record?;
            let hex = normalise_hex(record.get(0).unwrap_or_default());
            if hex.is_empty() {
                continue;
            }
            let province = Province {
                hex: hex.clone(),
                name: record.get(1).unwrap_or_default().trim().to_owned(),
                state: record.get(2).unwrap_or_default().trim().to_owned(),
                water: parse_bool(record.get(3).unwrap_or_default().trim()),
                ..Province::blank(hex)
            };
            content.insert_province(province);
        }

        // Population, land/coast/marine endowment and deposits all live in
        // separate files keyed by the same hex; missing any of them is
        // survivable, since this tool's job is drawing provinces first and
        // everything else can be filled in afterwards.
        if let Ok(mut reader) = open_csv(&map_dir.join(POPULATION_FILE)) {
            for record in reader.records().flatten() {
                let hex = normalise_hex(record.get(0).unwrap_or_default());
                let Some(&index) = content.by_hex.get(&hex) else {
                    continue;
                };
                content.provinces[index].pop_1836 =
                    parse_or_default(record.get(1).unwrap_or_default());
                content.provinces[index].pop_2016 =
                    parse_or_default(record.get(2).unwrap_or_default());
            }
        }

        if let Ok(mut reader) = open_csv(&map_dir.join(PROVINCE_RESOURCES_FILE)) {
            for record in reader.records().flatten() {
                let hex = normalise_hex(record.get(0).unwrap_or_default());
                let Some(&index) = content.by_hex.get(&hex) else {
                    continue;
                };
                let province = &mut content.provinces[index];
                province.land = parse_or_default(record.get(1).unwrap_or_default());
                province.coast_km = parse_or_default(record.get(2).unwrap_or_default());
                province.marine = parse_or_default(record.get(3).unwrap_or_default());
                province.wilderness = parse_or_default(record.get(4).unwrap_or_default());
            }
        }

        if let Ok(mut reader) = open_csv(&map_dir.join(PROVINCE_DEPOSITS_FILE)) {
            for record in reader.records().flatten() {
                let hex = normalise_hex(record.get(0).unwrap_or_default());
                let Some(&index) = content.by_hex.get(&hex) else {
                    continue;
                };
                let good = record.get(1).unwrap_or_default().trim().to_owned();
                if good.is_empty() {
                    continue;
                }
                content.provinces[index].deposits.push(Deposit {
                    good,
                    size: parse_or_default(record.get(2).unwrap_or_default()),
                });
            }
        }

        if let Ok(mut reader) = open_csv(&map_dir.join(STATES_FILE)) {
            for record in reader.records().flatten() {
                let key = record.get(0).unwrap_or_default().trim().to_owned();
                if key.is_empty() {
                    continue;
                }
                let state = StateInfo {
                    name: record.get(1).unwrap_or_default().trim().to_owned(),
                    region: record.get(2).unwrap_or_default().trim().to_owned(),
                    country: record.get(3).unwrap_or_default().trim().to_owned(),
                    ..StateInfo::blank(key)
                };
                content.insert_state(state);
            }
        }

        if let Ok(mut reader) = open_csv(&map_dir.join(STATE_CROPS_FILE)) {
            for record in reader.records().flatten() {
                let key = record.get(0).unwrap_or_default().trim();
                let Some(&index) = content.state_index.get(key) else {
                    continue;
                };
                let state = &mut content.states[index];
                state.climate = record.get(1).unwrap_or_default().trim().to_owned();
                state.arable = parse_or_default(record.get(2).unwrap_or_default());
                state.crops = record.get(3).unwrap_or_default().trim().to_owned();
                state.pastures = record.get(4).unwrap_or_default().trim().to_owned();
                state.game = record.get(5).unwrap_or_default().trim().to_owned();
            }
        }

        if let Ok(mut reader) = open_csv(&map_dir.join(REGIONS_FILE)) {
            for record in reader.records().flatten() {
                let key = record.get(0).unwrap_or_default().trim().to_owned();
                if key.is_empty() {
                    continue;
                }
                content
                    .region_index
                    .insert(key.clone(), content.regions.len());
                content.regions.push(RegionInfo {
                    key,
                    name: record.get(1).unwrap_or_default().trim().to_owned(),
                    continent: record.get(2).unwrap_or_default().trim().to_owned(),
                });
            }
        }

        if let Ok(mut reader) = open_csv(&map_dir.join(CAPITALS_FILE)) {
            for record in reader.records().flatten() {
                if record.get(0).map(str::trim) != Some("state") {
                    continue;
                }
                let key = record.get(1).unwrap_or_default().trim().to_owned();
                let province = record.get(2).unwrap_or_default().trim().to_owned();
                if !key.is_empty() && !province.is_empty() {
                    content.state_capitals.insert(key, province);
                }
            }
        }

        // Reference-only data, one level up in `assets/economy`. Absent
        // entirely just means no autocomplete — every field it would inform
        // stays a plain, uncorrected text box.
        if let Some(assets) = map_dir.parent() {
            let economy = assets.join("economy");
            if let Ok(mut reader) = open_csv(&economy.join(CLIMATE_CROPS_FILE)) {
                for record in reader.records().flatten() {
                    let key = record.get(0).unwrap_or_default().trim().to_owned();
                    if key.is_empty() {
                        continue;
                    }
                    content.climate_keys.insert(key.clone());
                    content.climates.push(ClimateInfo {
                        key,
                        name: record.get(1).unwrap_or_default().trim().to_owned(),
                        arable: parse_or_default(record.get(2).unwrap_or_default()),
                        crops: record.get(3).unwrap_or_default().trim().to_owned(),
                        pastures: record.get(4).unwrap_or_default().trim().to_owned(),
                        // Column 5 is `wild`, the wilderness fraction — not a
                        // good list, so `game` is column 6.
                        game: record.get(6).unwrap_or_default().trim().to_owned(),
                    });
                }
            }
            if let Ok(mut reader) = open_csv(&economy.join(GOODS_FILE)) {
                for record in reader.records().flatten() {
                    let key = record.get(0).unwrap_or_default().trim().to_owned();
                    if key.is_empty() {
                        continue;
                    }
                    content.good_keys.insert(key.clone());
                    content.goods.push(GoodInfo {
                        key,
                        name: record.get(1).unwrap_or_default().trim().to_owned(),
                    });
                }
            }
        }

        Ok(content)
    }

    /// Writes every file this tool owns back to `map_dir`, one row per
    /// province or state in insertion order — newly created rows landed at
    /// the end of the relevant list, so they land at the end of the file too.
    ///
    /// `states.csv`, `regions.csv`, `capitals.csv` and the `assets/economy`
    /// reference files are untouched by this tool except `states.csv` and
    /// `regions.csv`, which this *does* write — the state/region editors are
    /// this tool's job, unlike capitals and the fixed economy catalogue.
    pub fn save(&self, map_dir: &Path) -> anyhow::Result<()> {
        let mut provinces_writer = csv::Writer::from_path(map_dir.join(PROVINCES_FILE))?;
        provinces_writer.write_record(["hex", "name", "state", "water"])?;
        let mut population_writer = csv::Writer::from_path(map_dir.join(POPULATION_FILE))?;
        population_writer.write_record(["hex", "pop_1836", "pop_2016"])?;
        let mut resources_writer = csv::Writer::from_path(map_dir.join(PROVINCE_RESOURCES_FILE))?;
        resources_writer.write_record(["hex", "land", "coast_km", "marine", "wilderness"])?;
        let mut deposits_writer = csv::Writer::from_path(map_dir.join(PROVINCE_DEPOSITS_FILE))?;
        deposits_writer.write_record(["hex", "good", "size"])?;

        for province in &self.provinces {
            provinces_writer.write_record([
                province.hex.as_str(),
                province.name.as_str(),
                province.state.as_str(),
                if province.water { "1" } else { "0" },
            ])?;
            population_writer.write_record([
                province.hex.as_str(),
                &province.pop_1836.to_string(),
                &province.pop_2016.to_string(),
            ])?;
            resources_writer.write_record([
                province.hex.as_str(),
                &province.land.to_string(),
                &province.coast_km.to_string(),
                &province.marine.to_string(),
                &province.wilderness.to_string(),
            ])?;
            for deposit in &province.deposits {
                deposits_writer.write_record([
                    province.hex.as_str(),
                    deposit.good.as_str(),
                    &deposit.size.to_string(),
                ])?;
            }
        }
        provinces_writer.flush()?;
        population_writer.flush()?;
        resources_writer.flush()?;
        deposits_writer.flush()?;

        let mut states_writer = csv::Writer::from_path(map_dir.join(STATES_FILE))?;
        states_writer.write_record(["key", "name", "region", "country"])?;
        let mut crops_writer = csv::Writer::from_path(map_dir.join(STATE_CROPS_FILE))?;
        crops_writer.write_record(["state", "climate", "arable", "crops", "pastures", "game"])?;
        for state in &self.states {
            states_writer.write_record([
                state.key.as_str(),
                state.name.as_str(),
                state.region.as_str(),
                state.country.as_str(),
            ])?;
            crops_writer.write_record([
                state.key.as_str(),
                state.climate.as_str(),
                &state.arable.to_string(),
                state.crops.as_str(),
                state.pastures.as_str(),
                state.game.as_str(),
            ])?;
        }
        states_writer.flush()?;
        crops_writer.flush()?;

        let mut regions_writer = csv::Writer::from_path(map_dir.join(REGIONS_FILE))?;
        regions_writer.write_record(["key", "name", "continent"])?;
        for region in &self.regions {
            regions_writer.write_record([
                region.key.as_str(),
                region.name.as_str(),
                region.continent.as_str(),
            ])?;
        }
        regions_writer.flush()?;

        Ok(())
    }

    pub fn find(&self, hex: &str) -> Option<usize> {
        self.by_hex.get(&normalise_hex(hex)).copied()
    }

    pub fn find_state(&self, key: &str) -> Option<usize> {
        self.state_index.get(key).copied()
    }

    pub fn is_known_region(&self, key: &str) -> bool {
        self.region_index.contains_key(key)
    }

    pub fn is_known_climate(&self, key: &str) -> bool {
        self.climate_keys.contains(key)
    }

    pub fn is_known_good(&self, key: &str) -> bool {
        self.good_keys.contains(key)
    }

    pub fn climate(&self, key: &str) -> Option<&ClimateInfo> {
        self.climates.iter().find(|climate| climate.key == key)
    }

    /// Whether a colour is free, and who already holds it if not.
    pub fn color_status(&self, hex: &str) -> ColorStatus {
        let hex = normalise_hex(hex);
        match self.by_hex.get(&hex) {
            Some(&index) => ColorStatus::UsedBy(self.provinces[index].name.clone()),
            None => ColorStatus::Free,
        }
    }

    /// A colour no province in the table currently uses.
    ///
    /// A tiny xorshift rather than pulling in a `rand` dependency for one call
    /// site: the quality that matters here is "not already taken", which the
    /// lookup below guarantees regardless of how the candidate was drawn.
    pub fn random_unused_color(&self) -> String {
        let mut state = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.subsec_nanos() as u64)
            .unwrap_or(0x9E3779B9)
            ^ 0xD1B5_4A32_D192_ED03;
        loop {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let hex = rgb_to_hex([(state >> 16) as u8, (state >> 8) as u8, state as u8]);
            if !self.by_hex.contains_key(&hex) {
                return hex;
            }
        }
    }

    /// Registers a freshly painted colour as a new province, or returns the
    /// existing one if the colour is already claimed.
    pub fn get_or_create_province(&mut self, hex: &str) -> usize {
        let hex = normalise_hex(hex);
        if let Some(&index) = self.by_hex.get(&hex) {
            return index;
        }
        self.insert_province(Province::blank(hex))
    }

    /// Registers a new state, or returns the existing one if the key is
    /// already taken.
    pub fn get_or_create_state(&mut self, key: &str) -> usize {
        let key = key.trim().to_owned();
        if let Some(&index) = self.state_index.get(&key) {
            return index;
        }
        self.insert_state(StateInfo::blank(key))
    }

    /// Registers a new region, or returns the existing one if the key is
    /// already taken.
    pub fn get_or_create_region(&mut self, key: &str) -> usize {
        let key = key.trim().to_owned();
        if let Some(&index) = self.region_index.get(&key) {
            return index;
        }
        let index = self.regions.len();
        self.region_index.insert(key.clone(), index);
        self.regions.push(RegionInfo {
            key,
            name: String::new(),
            continent: String::new(),
        });
        index
    }

    fn insert_province(&mut self, province: Province) -> usize {
        let index = self.provinces.len();
        self.by_hex.insert(province.hex.clone(), index);
        self.provinces.push(province);
        index
    }

    fn insert_state(&mut self, state: StateInfo) -> usize {
        let index = self.states.len();
        self.state_index.insert(state.key.clone(), index);
        self.states.push(state);
        index
    }
}

fn open_csv(path: &Path) -> anyhow::Result<csv::Reader<std::fs::File>> {
    Ok(csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .comment(Some(b'#'))
        .flexible(true)
        .from_path(path)?)
}

fn parse_bool(text: &str) -> bool {
    matches!(
        text.to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "y" | "water"
    )
}

fn parse_or_default<T: std::str::FromStr + Default>(text: &str) -> T {
    text.trim().parse().unwrap_or_default()
}

/// Six uppercase hex digits, `#` and surrounding space stripped.
pub fn normalise_hex(text: &str) -> String {
    text.trim().trim_start_matches('#').to_ascii_uppercase()
}

pub fn hex_to_rgb(hex: &str) -> Option<[u8; 3]> {
    let hex = normalise_hex(hex);
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |slice: &str| u8::from_str_radix(slice, 16).ok();
    Some([byte(&hex[0..2])?, byte(&hex[2..4])?, byte(&hex[4..6])?])
}

pub fn rgb_to_hex([r, g, b]: [u8; 3]) -> String {
    format!("{r:02X}{g:02X}{b:02X}")
}

/// Packs a colour into one 24-bit integer, for indexing a dense lookup table
/// instead of hashing a string — the same trick `moc_map::bitmap` uses to turn
/// a raster's colours into province ids in one array read per pixel.
pub fn color_key([r, g, b]: [u8; 3]) -> u32 {
    (r as u32) << 16 | (g as u32) << 8 | b as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips_through_rgb() {
        assert_eq!(hex_to_rgb("9e3779"), Some([0x9E, 0x37, 0x79]));
        assert_eq!(hex_to_rgb("#9E3779"), Some([0x9E, 0x37, 0x79]));
        assert_eq!(rgb_to_hex([0x9E, 0x37, 0x79]), "9E3779");
        assert_eq!(hex_to_rgb("nope"), None);
        assert_eq!(hex_to_rgb("12345"), None);
    }

    #[test]
    fn random_colors_avoid_every_taken_hex() {
        let mut content = Content::default();
        for n in 0..200u32 {
            content.insert_province(Province::blank(rgb_to_hex([0, 0, n as u8])));
        }
        for _ in 0..50 {
            let hex = content.random_unused_color();
            assert!(matches!(content.color_status(&hex), ColorStatus::Free));
        }
    }

    #[test]
    fn get_or_create_does_not_duplicate_an_existing_colour() {
        let mut content = Content::default();
        let first = content.get_or_create_province("ABCDEF");
        content.provinces[first].name = "Named".to_owned();
        let second = content.get_or_create_province("abcdef");
        assert_eq!(first, second);
        assert_eq!(content.provinces[second].name, "Named");
    }

    #[test]
    fn get_or_create_state_does_not_duplicate_an_existing_key() {
        let mut content = Content::default();
        let first = content.get_or_create_state("usa_indiana");
        content.states[first].name = "Indiana".to_owned();
        let second = content.get_or_create_state("usa_indiana");
        assert_eq!(first, second);
        assert_eq!(content.states[second].name, "Indiana");
    }
}
