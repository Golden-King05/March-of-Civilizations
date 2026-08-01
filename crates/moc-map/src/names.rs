//! Per-scenario overrides of a province's name.
//!
//! `provinces.csv` gives every province one name, which is what a province is
//! called today. That is wrong for a handful of provinces in the 1836
//! scenario — Istanbul was Constantinople, Oslo was Christiania — so
//! `historical_names.csv` carries the exceptions:
//!
//! ```text
//! historical_names.csv   hex,year,name
//! ```
//!
//! Sparse by design, the same way [`crate::population`]'s national table is
//! sparse: a province whose name never changed simply has no row, of any
//! year, and falls back to `provinces.csv`. Almost every province is like
//! that, because almost no city was renamed between 1836 and 2016 — this file
//! exists for the few that were.
//!
//! It is generated — see `generate-names` in `moc-tools` — from a curated,
//! hand-checked list of renamings, not derived from any dataset. No published
//! source gives the 1836 name of every settlement on earth, so the file only
//! covers the well-known cases and is meant to be extended by hand as more are
//! found; a province absent from it keeps its modern name in every scenario,
//! which is the same as saying nobody has checked it yet rather than that it
//! is confirmed unchanged.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::hierarchy::{Hierarchy, ProvinceId, Rgb};

/// Relative to the map directory.
pub const HISTORICAL_NAMES_FILE: &str = "historical_names.csv";

#[derive(Debug, thiserror::Error)]
pub enum NamesError {
    #[error("could not read `{path}`: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("could not parse `{path}`: {source}")]
    Csv {
        path: PathBuf,
        #[source]
        source: csv::Error,
    },
    #[error("`{path}` line {line}: {problem}")]
    Malformed {
        path: PathBuf,
        line: u64,
        problem: String,
    },
}

type Result<T> = std::result::Result<T, NamesError>;

/// Every scenario-specific name override the map carries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HistoricalNames {
    by_year: HashMap<i32, HashMap<ProvinceId, String>>,
}

impl HistoricalNames {
    pub fn is_empty(&self) -> bool {
        self.by_year.is_empty()
    }

    /// A province's name in a given year, if the map overrides it there.
    ///
    /// `None` is not "unnamed" — it means this province's `provinces.csv` name
    /// is the right one for that year too, which is true for almost every
    /// province in almost every year.
    pub fn name_for(&self, year: i32, province: ProvinceId) -> Option<&str> {
        self.by_year.get(&year)?.get(&province).map(String::as_str)
    }

    /// Loads `historical_names.csv` from a map directory.
    ///
    /// A missing file is not an error: it means the map has no overrides yet,
    /// which is the state of a map with no province artwork at all, and every
    /// province simply keeps its `provinces.csv` name.
    pub fn load(directory: &Path, hierarchy: &Hierarchy) -> Result<Self> {
        let path = directory.join(HISTORICAL_NAMES_FILE);
        if !path.exists() {
            return Ok(Self::default());
        }
        Self::read(&path, hierarchy)
    }

    /// Reads a names file, resolving each row's colour to a province.
    ///
    /// A colour no province claims is skipped rather than rejected, the same
    /// as [`crate::population::PopulationTable::read`]: deleting a province
    /// from the artwork should not make an unrelated file fail to load.
    pub fn read(path: &Path, hierarchy: &Hierarchy) -> Result<Self> {
        let mut reader = csv::ReaderBuilder::new()
            .trim(csv::Trim::All)
            .comment(Some(b'#'))
            .flexible(false)
            .from_path(path)
            .map_err(|source| NamesError::Csv {
                path: path.to_owned(),
                source,
            })?;

        let mut by_year: HashMap<i32, HashMap<ProvinceId, String>> = HashMap::new();
        for (index, record) in reader.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| NamesError::Csv {
                path: path.to_owned(),
                source,
            })?;

            let hex = record.get(0).unwrap_or_default();
            let Some(color) = Rgb::parse_hex(hex) else {
                return Err(NamesError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!("`{hex}` is not a six-digit hex colour"),
                });
            };
            let year: i32 =
                record
                    .get(1)
                    .unwrap_or_default()
                    .parse()
                    .map_err(|_| NamesError::Malformed {
                        path: path.to_owned(),
                        line,
                        problem: format!("`{}` is not a year", record.get(1).unwrap_or_default()),
                    })?;
            let name = record.get(2).unwrap_or_default().trim();
            if name.is_empty() {
                return Err(NamesError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: "the name column is empty".to_owned(),
                });
            }

            let Some(province) = hierarchy.province_by_color(color) else {
                continue;
            };
            by_year
                .entry(year)
                .or_default()
                .insert(province, name.to_owned());
        }

        Ok(Self { by_year })
    }
}

/// One override, for [`write`].
pub struct HistoricalName {
    pub color: Rgb,
    pub year: i32,
    pub name: String,
}

/// Writes a names file. Used by the generator.
pub fn write(path: &Path, entries: &[HistoricalName]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| NamesError::Io {
            path: parent.to_owned(),
            source,
        })?;
    }
    let mut writer = csv::Writer::from_path(path).map_err(|source| NamesError::Csv {
        path: path.to_owned(),
        source,
    })?;
    writer
        .write_record(["hex", "year", "name"])
        .map_err(|source| NamesError::Csv {
            path: path.to_owned(),
            source,
        })?;
    for entry in entries {
        writer
            .write_record([&entry.color.to_hex(), &entry.year.to_string(), &entry.name])
            .map_err(|source| NamesError::Csv {
                path: path.to_owned(),
                source,
            })?;
    }
    writer.flush().map_err(|source| NamesError::Io {
        path: path.to_owned(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hierarchy::{ProvinceRow, RegionRow, StateRow};

    fn temp_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "moc-names-{label}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn world() -> Hierarchy {
        Hierarchy::assemble(
            vec![
                ProvinceRow {
                    color: Rgb([255, 0, 0]),
                    name: "Istanbul".to_owned(),
                    state: "marmara".to_owned(),
                    is_water: false,
                },
                ProvinceRow {
                    color: Rgb([0, 255, 0]),
                    name: "Ankara".to_owned(),
                    state: "marmara".to_owned(),
                    is_water: false,
                },
            ],
            vec![StateRow {
                key: "marmara".to_owned(),
                name: "Marmara".to_owned(),
                region: "anatolia".to_owned(),
                country: Some("TUR".to_owned()),
            }],
            vec![RegionRow {
                key: "anatolia".to_owned(),
                name: "Anatolia".to_owned(),
                continent: "middle_east".to_owned(),
            }],
        )
        .unwrap()
    }

    #[test]
    fn a_written_table_reads_back_unchanged() {
        let directory = temp_dir("roundtrip");
        let hierarchy = world();
        let path = directory.join(HISTORICAL_NAMES_FILE);

        write(
            &path,
            &[HistoricalName {
                color: Rgb([255, 0, 0]),
                year: 1836,
                name: "Constantinople".to_owned(),
            }],
        )
        .unwrap();

        let names = HistoricalNames::read(&path, &hierarchy).unwrap();
        assert_eq!(names.name_for(1836, ProvinceId(0)), Some("Constantinople"));
        // Ankara has no override: it keeps its `provinces.csv` name, which this
        // table says nothing about at all.
        assert_eq!(names.name_for(1836, ProvinceId(1)), None);
        // No override exists for 2016 either.
        assert_eq!(names.name_for(2016, ProvinceId(0)), None);

        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_missing_file_is_empty_rather_than_an_error() {
        let directory = temp_dir("missing");
        let hierarchy = world();
        let names = HistoricalNames::load(&directory, &hierarchy).unwrap();
        assert!(names.is_empty());
        assert_eq!(names.name_for(1836, ProvinceId(0)), None);
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_colour_no_province_uses_is_skipped_rather_than_fatal() {
        let directory = temp_dir("unknown");
        let hierarchy = world();
        let path = directory.join(HISTORICAL_NAMES_FILE);
        std::fs::write(&path, "hex,year,name\nABCDEF,1836,Nowhere\n").unwrap();
        let names = HistoricalNames::read(&path, &hierarchy).unwrap();
        assert!(names.is_empty());
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn an_empty_name_is_rejected_rather_than_silently_blanking_a_province() {
        let directory = temp_dir("emptyname");
        let hierarchy = world();
        let path = directory.join(HISTORICAL_NAMES_FILE);
        std::fs::write(&path, "hex,year,name\nFF0000,1836,\n").unwrap();
        let error = HistoricalNames::read(&path, &hierarchy)
            .unwrap_err()
            .to_string();
        assert!(error.contains("line 2"), "got `{error}`");
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn two_years_for_the_same_province_stay_distinct() {
        let directory = temp_dir("twoyears");
        let hierarchy = world();
        let path = directory.join(HISTORICAL_NAMES_FILE);
        write(
            &path,
            &[
                HistoricalName {
                    color: Rgb([255, 0, 0]),
                    year: 1836,
                    name: "Constantinople".to_owned(),
                },
                HistoricalName {
                    color: Rgb([255, 0, 0]),
                    year: 1930,
                    name: "Constantinople".to_owned(),
                },
            ],
        )
        .unwrap();
        let names = HistoricalNames::read(&path, &hierarchy).unwrap();
        assert_eq!(names.name_for(1836, ProvinceId(0)), Some("Constantinople"));
        assert_eq!(names.name_for(1930, ProvinceId(0)), Some("Constantinople"));
        assert_eq!(names.name_for(2016, ProvinceId(0)), None);
        std::fs::remove_dir_all(&directory).unwrap();
    }
}
