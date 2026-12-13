//! What each place can farm, fish and dig — loaded from the generated tables.
//!
//! Three files, all produced by `generate-resources` and all meant to be
//! edited afterwards:
//!
//! ```text
//! province_farming.csv   hex,climate,arable,crops,pastures,game
//! province_resources.csv hex,land,coast_km,marine,wilderness,forest
//! province_deposits.csv  hex,good,size,access
//! province_islands.csv   hex,pieces,main_share   (only the provinces made of several islands)
//! ```
//!
//! All three are keyed on the province, because the province is the unit the
//! game's economy is built on: what grows, what can be fished and what lies
//! under the ground are each a fact about one small piece of country. A state
//! is only a label over them — it decides none of this, which is why a state
//! divided between two countries, or a province redrawn across a state line,
//! needs no special handling.
//!
//! Nothing here knows who owns anything. This is the map's fixed endowment;
//! turning it into pools that belong to somebody is [`moc_core::industry`]'s
//! job, and it needs ownership to do it.

use std::path::{Path, PathBuf};

use crate::hierarchy::{Hierarchy, ProvinceId, Rgb};

pub const PROVINCE_FARMING_FILE: &str = "province_farming.csv";
pub const PROVINCE_RESOURCES_FILE: &str = "province_resources.csv";
pub const PROVINCE_DEPOSITS_FILE: &str = "province_deposits.csv";
pub const PROVINCE_ISLANDS_FILE: &str = "province_islands.csv";

#[derive(Debug, thiserror::Error)]
pub enum ResourceError {
    #[error("could not read `{path}`: {source}")]
    Csv {
        path: PathBuf,
        #[source]
        source: csv::Error,
    },
}

type Result<T> = std::result::Result<T, ResourceError>;

/// A mineral or stone deposit under one province.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deposit {
    /// Key from the goods catalogue.
    pub good: String,
    /// 1 to 10. How much can be got out of the ground here.
    pub size: u8,
    /// How it lies: `surface`, `underground`, or blank for either. The map layer
    /// only carries the word; what it means is [`moc_core::economy::Access`]'s.
    pub access: String,
}

/// What one province can grow and graze.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Farming {
    /// The province's Köppen class, for display.
    pub climate: String,
    /// Fraction of the province's land worth farming, 0.0 to 1.0.
    pub arable: f32,
    pub crops: Vec<String>,
    pub pastures: Vec<String>,
    /// Wild animals in range here, for the hunting post. Kept apart from
    /// `pastures` because an animal can be both — a wild elephant is hunted
    /// and a kept one is herded — and because this is the only one of the
    /// three lists a player can empty.
    pub game: Vec<String>,
}

impl Farming {
    /// Whether a good may be produced here at all.
    pub fn allows(&self, good: &str) -> bool {
        self.crops.iter().any(|crop| crop == good)
            || self.pastures.iter().any(|animal| animal == good)
            || self.game.iter().any(|animal| animal == good)
    }

    /// Whether an animal can be hunted here.
    pub fn hunts(&self, good: &str) -> bool {
        self.game.iter().any(|animal| animal == good)
    }
}

/// The map's fixed endowment: what can be farmed, fished and dug, and where.
#[derive(Debug, Clone, Default)]
pub struct ResourceTable {
    /// What each province can grow, indexed by [`ProvinceId`].
    farming: Vec<Farming>,
    /// Farmable land per province, indexed by [`ProvinceId`].
    land: Vec<u32>,
    /// Fishable water per province, indexed by [`ProvinceId`].
    marine: Vec<u32>,
    /// Huntable wilderness per province, indexed by [`ProvinceId`].
    wilderness: Vec<u32>,
    /// Standing forest per province, in lumber camps' worth, indexed by [`ProvinceId`].
    forest: Vec<u32>,
    /// Deposits per province, indexed by [`ProvinceId`].
    deposits: Vec<Vec<Deposit>>,
    /// The provinces made of more than one island, and for each how many and how much of it is on the biggest.
    islands: std::collections::BTreeMap<ProvinceId, (u8, f32)>,
}

impl ResourceTable {
    pub fn is_empty(&self) -> bool {
        self.farming.is_empty() && self.marine.is_empty() && self.deposits.is_empty()
    }

    /// A province's farmable land, or zero where nothing grows.
    pub fn land(&self, province: ProvinceId) -> u32 {
        self.land.get(province.index()).copied().unwrap_or(0)
    }

    /// What a province can grow and graze. Empty for a province the table
    /// omits.
    pub fn farming(&self, province: ProvinceId) -> Option<&Farming> {
        self.farming.get(province.index())
    }

    /// A province's marine space, or zero if it is landlocked.
    pub fn marine_space(&self, province: ProvinceId) -> u32 {
        self.marine.get(province.index()).copied().unwrap_or(0)
    }

    /// A province's huntable wilderness, or zero where nothing lives.
    pub fn wilderness(&self, province: ProvinceId) -> u32 {
        self.wilderness.get(province.index()).copied().unwrap_or(0)
    }

    /// A province's standing forest, in lumber camps' worth, or zero where there is none.
    pub fn forest(&self, province: ProvinceId) -> u32 {
        self.forest.get(province.index()).copied().unwrap_or(0)
    }

    /// Everything under a province.
    pub fn deposits(&self, province: ProvinceId) -> &[Deposit] {
        self.deposits
            .get(province.index())
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Loads all three tables from a map directory.
    ///
    /// A missing file leaves that part of the endowment empty rather than
    /// failing: a map that predates the resource generator should still open,
    /// with nothing to build rather than no game at all.
    pub fn load(directory: &Path, hierarchy: &Hierarchy) -> Self {
        let mut table = ResourceTable {
            farming: vec![Farming::default(); hierarchy.provinces().len()],
            land: vec![0; hierarchy.provinces().len()],
            marine: vec![0; hierarchy.provinces().len()],
            wilderness: vec![0; hierarchy.provinces().len()],
            forest: vec![0; hierarchy.provinces().len()],
            deposits: vec![Vec::new(); hierarchy.provinces().len()],
            islands: Default::default(),
        };

        if let Err(error) = table.read_farming(&directory.join(PROVINCE_FARMING_FILE), hierarchy) {
            log::warn!("no farming table: {error}");
        }
        if let Err(error) =
            table.read_endowment(&directory.join(PROVINCE_RESOURCES_FILE), hierarchy)
        {
            log::warn!("no province endowment: {error}");
        }
        if let Err(error) = table.read_deposits(&directory.join(PROVINCE_DEPOSITS_FILE), hierarchy)
        {
            log::warn!("no deposit table: {error}");
        }

        if directory.join(PROVINCE_ISLANDS_FILE).exists()
            && let Err(error) =
                table.read_islands(&directory.join(PROVINCE_ISLANDS_FILE), hierarchy)
        {
            log::warn!("no island table: {error}");
        }

        log::info!(
            "resources: {} provinces can farm, {} land units, {} provinces can fish, \
             {} wilderness units, {} forest units, {} deposits",
            table.farming.iter().filter(|f| !f.crops.is_empty()).count(),
            table.land.iter().map(|&land| u64::from(land)).sum::<u64>(),
            table.marine.iter().filter(|&&space| space > 0).count(),
            table.wilderness.iter().map(|&w| u64::from(w)).sum::<u64>(),
            table.forest.iter().map(|&w| u64::from(w)).sum::<u64>(),
            table.deposits.iter().map(Vec::len).sum::<usize>(),
        );
        table
    }

    /// Every province made of several islands, with how many and how much of it is on the biggest.
    pub fn islands(&self) -> impl Iterator<Item = (ProvinceId, u8, f32)> + '_ {
        self.islands
            .iter()
            .map(|(province, (pieces, share))| (*province, *pieces, *share))
    }

    fn read_islands(&mut self, path: &Path, hierarchy: &Hierarchy) -> Result<()> {
        for record in reader(path)?.records() {
            let record = record.map_err(|source| ResourceError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let Some(province) = province_of(&record, hierarchy) else {
                continue;
            };
            let pieces: u8 = field(&record, 1).parse().unwrap_or(1);
            let share: f32 = field(&record, 2).parse().unwrap_or(1.0);
            if pieces > 1 {
                self.islands
                    .insert(province, (pieces, share.clamp(0.0, 1.0)));
            }
        }
        Ok(())
    }

    fn read_farming(&mut self, path: &Path, hierarchy: &Hierarchy) -> Result<()> {
        for record in reader(path)?.records() {
            let record = record.map_err(|source| ResourceError::Csv {
                path: path.to_owned(),
                source,
            })?;
            // A row whose colour no province claims is skipped rather than
            // rejected: deleting a province from the artwork should not stop
            // the game starting.
            let Some(province) = province_of(&record, hierarchy) else {
                continue;
            };
            self.farming[province.index()] = Farming {
                climate: field(&record, 1).to_owned(),
                arable: field(&record, 2).parse().unwrap_or(0.0),
                crops: split(field(&record, 3)),
                pastures: split(field(&record, 4)),
                game: split(field(&record, 5)),
            };
        }
        Ok(())
    }

    fn read_endowment(&mut self, path: &Path, hierarchy: &Hierarchy) -> Result<()> {
        for record in reader(path)?.records() {
            let record = record.map_err(|source| ResourceError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let Some(province) = province_of(&record, hierarchy) else {
                continue;
            };
            self.land[province.index()] = field(&record, 1).parse().unwrap_or(0);
            self.marine[province.index()] = field(&record, 3).parse().unwrap_or(0);
            self.wilderness[province.index()] = field(&record, 4).parse().unwrap_or(0);
            self.forest[province.index()] = field(&record, 5).parse().unwrap_or(0);
        }
        Ok(())
    }

    fn read_deposits(&mut self, path: &Path, hierarchy: &Hierarchy) -> Result<()> {
        for record in reader(path)?.records() {
            let record = record.map_err(|source| ResourceError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let Some(province) = province_of(&record, hierarchy) else {
                continue;
            };
            let good = field(&record, 1);
            if good.is_empty() {
                continue;
            }
            self.deposits[province.index()].push(Deposit {
                good: good.to_owned(),
                size: field(&record, 2).parse().unwrap_or(1),
                access: field(&record, 3).to_owned(),
            });
        }
        Ok(())
    }
}

fn reader(path: &Path) -> Result<csv::Reader<std::fs::File>> {
    csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .comment(Some(b'#'))
        .flexible(true)
        .from_path(path)
        .map_err(|source| ResourceError::Csv {
            path: path.to_owned(),
            source,
        })
}

fn field(record: &csv::StringRecord, index: usize) -> &str {
    record.get(index).unwrap_or_default().trim()
}

fn province_of(record: &csv::StringRecord, hierarchy: &Hierarchy) -> Option<ProvinceId> {
    Rgb::parse_hex(field(record, 0)).and_then(|color| hierarchy.province_by_color(color))
}

/// Splits a space-separated list, dropping empties.
fn split(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_province_allows_both_its_crops_and_its_herds() {
        let farming = Farming {
            climate: "Cfa".to_owned(),
            arable: 0.75,
            crops: vec!["corn".to_owned(), "wheat".to_owned()],
            pastures: vec!["cattle".to_owned()],
            game: vec!["deer".to_owned()],
        };
        assert!(farming.allows("corn"));
        assert!(farming.allows("cattle"));
        assert!(farming.allows("deer"));
        assert!(!farming.allows("coffee"));
        // Hunting is the narrower question: a cow is not game.
        assert!(farming.hunts("deer"));
        assert!(!farming.hunts("cattle"));
    }

    #[test]
    fn an_empty_table_answers_without_panicking() {
        // A map with no resource files at all still has to be playable, so
        // every lookup has to have a sensible empty answer.
        let table = ResourceTable::default();
        assert!(table.is_empty());
        assert_eq!(table.marine_space(ProvinceId(0)), 0);
        assert_eq!(table.land(ProvinceId(0)), 0);
        assert_eq!(table.wilderness(ProvinceId(0)), 0);
        assert!(table.deposits(ProvinceId(9999)).is_empty());
        assert!(table.farming(ProvinceId(0)).is_none());
    }

    #[test]
    fn a_space_separated_list_splits_and_drops_blanks() {
        assert_eq!(split("corn wheat  rice"), ["corn", "wheat", "rice"]);
        assert!(split("").is_empty());
        assert!(split("   ").is_empty());
    }
}
