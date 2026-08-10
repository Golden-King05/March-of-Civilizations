//! What each place can farm, fish and dig — loaded from the generated tables.
//!
//! Three files, all produced by `generate-resources` and all meant to be
//! edited afterwards:
//!
//! ```text
//! state_crops.csv        state,climate,arable,crops,pastures,game
//! province_resources.csv hex,land,coast_km,marine,wilderness
//! province_deposits.csv  hex,good,size
//! ```
//!
//! The split between them is the split the design rests on. Land is a state's
//! business, because a field is built against a state's pool of acreage.
//! Marine space and deposits are a *province's*, because whether you can fish
//! depends on owning a particular coastline and whether you can mine depends
//! on owning the particular ground the ore is under. A state divided between
//! two countries therefore divides sensibly, with the inland half getting
//! farmland and no fishery at all.
//!
//! Nothing here knows who owns anything. This is the map's fixed endowment;
//! turning it into pools that belong to somebody is [`moc_core::industry`]'s
//! job, and it needs ownership to do it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::hierarchy::{Hierarchy, ProvinceId, Rgb, StateId};

pub const STATE_CROPS_FILE: &str = "state_crops.csv";
pub const PROVINCE_RESOURCES_FILE: &str = "province_resources.csv";
pub const PROVINCE_DEPOSITS_FILE: &str = "province_deposits.csv";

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
}

/// What one state can grow and graze.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StateFarming {
    /// Köppen classes covering the state, for display.
    pub climate: String,
    /// Fraction of the state's land worth farming, 0.0 to 1.0.
    pub arable: f32,
    pub crops: Vec<String>,
    pub pastures: Vec<String>,
    /// Wild animals in range here, for the hunting post. Kept apart from
    /// `pastures` because an animal can be both — a wild elephant is hunted
    /// and a kept one is herded — and because this is the only one of the
    /// three lists a player can empty.
    pub game: Vec<String>,
}

impl StateFarming {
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
    /// Indexed by [`StateId`].
    farming: Vec<StateFarming>,
    /// Farmable land per province, indexed by [`ProvinceId`]. Per province
    /// rather than per state so that a divided state divides its land too.
    land: Vec<u32>,
    /// Fishable water per province, indexed by [`ProvinceId`].
    marine: Vec<u32>,
    /// Huntable wilderness per province, indexed by [`ProvinceId`].
    wilderness: Vec<u32>,
    /// Deposits per province, indexed by [`ProvinceId`].
    deposits: Vec<Vec<Deposit>>,
}

impl ResourceTable {
    pub fn is_empty(&self) -> bool {
        self.farming.is_empty() && self.marine.is_empty() && self.deposits.is_empty()
    }

    /// A province's farmable land, or zero where nothing grows.
    pub fn land(&self, province: ProvinceId) -> u32 {
        self.land.get(province.index()).copied().unwrap_or(0)
    }

    /// What a state can grow and graze. Empty for a state the table omits.
    pub fn farming(&self, state: StateId) -> Option<&StateFarming> {
        self.farming.get(state.index())
    }

    /// A province's marine space, or zero if it is landlocked.
    pub fn marine_space(&self, province: ProvinceId) -> u32 {
        self.marine.get(province.index()).copied().unwrap_or(0)
    }

    /// A province's huntable wilderness, or zero where nothing lives.
    pub fn wilderness(&self, province: ProvinceId) -> u32 {
        self.wilderness.get(province.index()).copied().unwrap_or(0)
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
            farming: vec![StateFarming::default(); hierarchy.states().len()],
            land: vec![0; hierarchy.provinces().len()],
            marine: vec![0; hierarchy.provinces().len()],
            wilderness: vec![0; hierarchy.provinces().len()],
            deposits: vec![Vec::new(); hierarchy.provinces().len()],
        };

        if let Err(error) = table.read_farming(&directory.join(STATE_CROPS_FILE), hierarchy) {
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

        log::info!(
            "resources: {} states can farm, {} land units, {} provinces can fish, \
             {} wilderness units, {} deposits",
            table.farming.iter().filter(|f| !f.crops.is_empty()).count(),
            table.land.iter().map(|&land| u64::from(land)).sum::<u64>(),
            table.marine.iter().filter(|&&space| space > 0).count(),
            table.wilderness.iter().map(|&w| u64::from(w)).sum::<u64>(),
            table.deposits.iter().map(Vec::len).sum::<usize>(),
        );
        table
    }

    fn read_farming(&mut self, path: &Path, hierarchy: &Hierarchy) -> Result<()> {
        let by_key: HashMap<&str, StateId> = hierarchy
            .states()
            .iter()
            .map(|state| (state.key.as_str(), state.id))
            .collect();

        for record in reader(path)?.records() {
            let record = record.map_err(|source| ResourceError::Csv {
                path: path.to_owned(),
                source,
            })?;
            // A row naming a state the map no longer has is skipped rather
            // than rejected, for the same reason a province row is: the map is
            // regenerated from time to time and keys drift.
            let Some(&state) = by_key.get(field(&record, 0)) else {
                continue;
            };
            self.farming[state.index()] = StateFarming {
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
    fn a_state_allows_both_its_crops_and_its_herds() {
        let farming = StateFarming {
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
        assert!(table.farming(StateId(0)).is_none());
    }

    #[test]
    fn a_space_separated_list_splits_and_drops_blanks() {
        assert_eq!(split("corn wheat  rice"), ["corn", "wheat", "rice"]);
        assert!(split("").is_empty());
        assert!(split("   ").is_empty());
    }
}
