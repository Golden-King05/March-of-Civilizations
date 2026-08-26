//! Reading and writing the CSVs this tool edits.
//!
//! Deliberately independent of `moc-map`'s loader: that loader validates
//! against the rest of the game (states, water, adjacency) and rejects
//! anything broken, which is the right behaviour for the game at runtime and
//! the wrong one for an editor whose entire purpose is to hold half-finished
//! content mid-edit. This reads the same three files with looser rules and
//! writes them back in the same shape it found them.

use std::collections::{HashMap, HashSet};
use std::path::Path;

pub const PROVINCES_FILE: &str = "provinces.csv";
pub const STATES_FILE: &str = "states.csv";
pub const POPULATION_FILE: &str = "population.csv";
pub const CAPITALS_FILE: &str = "capitals.csv";
pub const PROVINCE_IMAGE: &str = "provinces.png";

/// One province: its identity, its colour, and its starting population.
#[derive(Debug, Clone, PartialEq)]
pub struct Province {
    /// Six uppercase hex digits, no `#` — the province's colour and identity.
    pub hex: String,
    pub name: String,
    pub state: String,
    pub water: bool,
    pub pop_1836: u64,
    pub pop_2016: u64,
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
        }
    }
}

#[derive(Debug, Clone)]
pub struct StateInfo {
    pub key: String,
    pub name: String,
}

/// Whether a colour is free to use for a new province.
pub enum ColorStatus {
    Free,
    /// Already the colour of the named province.
    UsedBy(String),
}

/// Everything this tool loads from `assets/map` and can write back.
#[derive(Default)]
pub struct Content {
    pub provinces: Vec<Province>,
    by_hex: HashMap<String, usize>,
    pub states: Vec<StateInfo>,
    state_keys: HashSet<String>,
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
                pop_1836: 0,
                pop_2016: 0,
            };
            content.insert(province);
        }

        // Population lives in a separate file keyed by the same hex; missing
        // entirely is survivable (every province just starts at zero) since
        // this tool's job is drawing provinces, not authoring demographics.
        if let Ok(mut reader) = open_csv(&map_dir.join(POPULATION_FILE)) {
            for record in reader.records().flatten() {
                let hex = normalise_hex(record.get(0).unwrap_or_default());
                let Some(&index) = content.by_hex.get(&hex) else {
                    continue;
                };
                content.provinces[index].pop_1836 = record
                    .get(1)
                    .unwrap_or_default()
                    .trim()
                    .parse()
                    .unwrap_or(0);
                content.provinces[index].pop_2016 = record
                    .get(2)
                    .unwrap_or_default()
                    .trim()
                    .parse()
                    .unwrap_or(0);
            }
        }

        if let Ok(mut reader) = open_csv(&map_dir.join(STATES_FILE)) {
            for record in reader.records().flatten() {
                let key = record.get(0).unwrap_or_default().trim().to_owned();
                if key.is_empty() {
                    continue;
                }
                content.state_keys.insert(key.clone());
                content.states.push(StateInfo {
                    key,
                    name: record.get(1).unwrap_or_default().trim().to_owned(),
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

        Ok(content)
    }

    /// Writes `provinces.csv` and `population.csv` back, one row per
    /// province in insertion order — newly painted provinces landed at the
    /// end of `self.provinces`, so they land at the end of both files too.
    pub fn save(&self, map_dir: &Path) -> anyhow::Result<()> {
        let mut provinces_writer = csv::Writer::from_path(map_dir.join(PROVINCES_FILE))?;
        provinces_writer.write_record(["hex", "name", "state", "water"])?;
        let mut population_writer = csv::Writer::from_path(map_dir.join(POPULATION_FILE))?;
        population_writer.write_record(["hex", "pop_1836", "pop_2016"])?;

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
        }
        provinces_writer.flush()?;
        population_writer.flush()?;
        Ok(())
    }

    pub fn find(&self, hex: &str) -> Option<usize> {
        self.by_hex.get(&normalise_hex(hex)).copied()
    }

    pub fn is_known_state(&self, key: &str) -> bool {
        self.state_keys.contains(key)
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
    pub fn get_or_create(&mut self, hex: &str) -> usize {
        let hex = normalise_hex(hex);
        if let Some(&index) = self.by_hex.get(&hex) {
            return index;
        }
        self.insert(Province::blank(hex))
    }

    fn insert(&mut self, province: Province) -> usize {
        let index = self.provinces.len();
        self.by_hex.insert(province.hex.clone(), index);
        self.provinces.push(province);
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
            content.insert(Province::blank(rgb_to_hex([0, 0, n as u8])));
        }
        for _ in 0..50 {
            let hex = content.random_unused_color();
            assert!(matches!(content.color_status(&hex), ColorStatus::Free));
        }
    }

    #[test]
    fn get_or_create_does_not_duplicate_an_existing_colour() {
        let mut content = Content::default();
        let first = content.get_or_create("ABCDEF");
        content.provinces[first].name = "Named".to_owned();
        let second = content.get_or_create("abcdef");
        assert_eq!(first, second);
        assert_eq!(content.provinces[second].name, "Named");
    }
}
