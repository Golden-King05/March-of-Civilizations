//! Per-province population, one column per scenario start year.
//!
//! Population is the first simulation figure the map carries, and it is carried
//! on provinces, because the hierarchy defines every tier above a province as a
//! collection of provinces. A state's population is the sum of its provinces';
//! it is not stored, so it cannot disagree with them.
//!
//! ```text
//! population.csv   hex,pop_1836,pop_2016
//! ```
//!
//! Keyed by the province's colour rather than by a row number, exactly like
//! `provinces.csv`, so the figures stay attached to the artwork when it is
//! repainted or reordered. A column is named for the year it describes, and
//! new columns can be added for new scenarios without changing any code: the
//! game asks for the year its scenario starts in and takes whichever column
//! answers to it.
//!
//! The file is generated — see `generate-population` in `moc-tools` — but it is
//! plain enough to edit by hand, which is the point. A province whose figure is
//! wrong is one number in one row.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::hierarchy::{Hierarchy, ProvinceId, Rgb};

/// The generated per-province table, relative to the map directory.
pub const POPULATION_FILE: &str = "population.csv";

/// The hand-authored national totals for 1836, relative to the map directory.
///
/// Read by the generator, not by the game. It lives beside the map because it
/// is map content, not code.
pub const HISTORIC_TOTALS_FILE: &str = "population_1836.csv";

/// Column names are `pop_<year>`.
const COLUMN_PREFIX: &str = "pop_";

#[derive(Debug, thiserror::Error)]
pub enum PopulationError {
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
    #[error("`{path}` has no `pop_<year>` column")]
    NoColumns { path: PathBuf },
}

type Result<T> = std::result::Result<T, PopulationError>;

/// Population for every province, in every year the map has figures for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PopulationTable {
    /// Years in ascending order, parallel to `columns`.
    years: Vec<i32>,
    /// One entry per year; each is one count per province, indexed by
    /// [`ProvinceId`].
    columns: Vec<Vec<u32>>,
}

impl PopulationTable {
    /// The years this table has figures for, ascending.
    pub fn years(&self) -> &[i32] {
        &self.years
    }

    pub fn is_empty(&self) -> bool {
        self.years.is_empty()
    }

    /// Every province's population in a year, or `None` if the map carries no
    /// figures for it.
    ///
    /// A scenario set in a year with no column is not an error: the campaign
    /// runs with no population rather than refusing to start, the same way a
    /// missing province map leaves the base map playable.
    pub fn column(&self, year: i32) -> Option<&[u32]> {
        let index = self.years.iter().position(|&value| value == year)?;
        Some(&self.columns[index])
    }

    /// The population of one province in one year.
    pub fn get(&self, year: i32, province: ProvinceId) -> u32 {
        self.column(year)
            .and_then(|column| column.get(province.index()).copied())
            .unwrap_or(0)
    }

    /// Loads `population.csv` from a map directory.
    pub fn load(directory: &Path, hierarchy: &Hierarchy) -> Result<Self> {
        Self::read(&directory.join(POPULATION_FILE), hierarchy)
    }

    /// Reads a population file, resolving each row's colour to a province.
    ///
    /// Rows whose colour no province claims are skipped rather than rejected:
    /// deleting a province from the artwork should not make the game refuse to
    /// start, and a province with no row simply has no people.
    pub fn read(path: &Path, hierarchy: &Hierarchy) -> Result<Self> {
        let mut reader = csv::ReaderBuilder::new()
            .trim(csv::Trim::All)
            .comment(Some(b'#'))
            .flexible(false)
            .from_path(path)
            .map_err(|source| PopulationError::Csv {
                path: path.to_owned(),
                source,
            })?;

        let headers = reader
            .headers()
            .map_err(|source| PopulationError::Csv {
                path: path.to_owned(),
                source,
            })?
            .clone();

        let hex_column = headers
            .iter()
            .position(|header| header == "hex")
            .ok_or_else(|| PopulationError::Malformed {
                path: path.to_owned(),
                line: 1,
                problem: "missing `hex` column".to_owned(),
            })?;

        // Every other `pop_<year>` column becomes a year the map covers.
        let mut year_columns: Vec<(i32, usize)> = Vec::new();
        for (index, header) in headers.iter().enumerate() {
            let Some(year) = header.strip_prefix(COLUMN_PREFIX) else {
                continue;
            };
            let year: i32 = year.parse().map_err(|_| PopulationError::Malformed {
                path: path.to_owned(),
                line: 1,
                problem: format!("`{header}` does not name a year"),
            })?;
            year_columns.push((year, index));
        }
        if year_columns.is_empty() {
            return Err(PopulationError::NoColumns {
                path: path.to_owned(),
            });
        }
        year_columns.sort_unstable();

        let provinces = hierarchy.provinces().len();
        let mut columns = vec![vec![0u32; provinces]; year_columns.len()];

        for (index, record) in reader.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| PopulationError::Csv {
                path: path.to_owned(),
                source,
            })?;

            let hex = record.get(hex_column).unwrap_or_default();
            let Some(color) = Rgb::parse_hex(hex) else {
                return Err(PopulationError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!("`{hex}` is not a six-digit hex colour"),
                });
            };
            let Some(province) = hierarchy.province_by_color(color) else {
                continue;
            };

            for (slot, &(_, column)) in year_columns.iter().enumerate() {
                let text = record.get(column).unwrap_or_default();
                let count: u32 = if text.is_empty() {
                    0
                } else {
                    text.parse().map_err(|_| PopulationError::Malformed {
                        path: path.to_owned(),
                        line,
                        problem: format!("`{text}` is not a whole number of people"),
                    })?
                };
                columns[slot][province.index()] = count;
            }
        }

        Ok(Self {
            years: year_columns.into_iter().map(|(year, _)| year).collect(),
            columns,
        })
    }
}

/// Writes a population file. Used by the generator.
///
/// Kept next to the reader so the two cannot drift apart, which is the same
/// reason [`crate::definitions::write_definitions`] lives next to its loader.
pub fn write(path: &Path, hierarchy: &Hierarchy, columns: &[(i32, &[u32])]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| PopulationError::Io {
            path: parent.to_owned(),
            source,
        })?;
    }

    let mut writer = csv::Writer::from_path(path).map_err(|source| PopulationError::Csv {
        path: path.to_owned(),
        source,
    })?;

    let mut header = vec!["hex".to_owned()];
    header.extend(
        columns
            .iter()
            .map(|(year, _)| format!("{COLUMN_PREFIX}{year}")),
    );
    writer
        .write_record(&header)
        .map_err(|source| PopulationError::Csv {
            path: path.to_owned(),
            source,
        })?;

    for province in hierarchy.provinces() {
        let mut row = vec![province.color.to_hex()];
        row.extend(columns.iter().map(|(_, values)| {
            values
                .get(province.id.index())
                .copied()
                .unwrap_or(0)
                .to_string()
        }));
        writer
            .write_record(&row)
            .map_err(|source| PopulationError::Csv {
                path: path.to_owned(),
                source,
            })?;
    }

    writer.flush().map_err(|source| PopulationError::Io {
        path: path.to_owned(),
        source,
    })
}

/// Totals for every tier above a province, summed from the provinces.
///
/// Nothing here is stored: each figure is derived on request from the same
/// per-province numbers, which is what makes it impossible for a state's
/// population to disagree with its provinces'.
#[derive(Debug, Clone, Copy)]
pub struct Totals<'a> {
    hierarchy: &'a Hierarchy,
    /// One count per province, indexed by [`ProvinceId`].
    population: &'a [u32],
}

impl<'a> Totals<'a> {
    pub fn new(hierarchy: &'a Hierarchy, population: &'a [u32]) -> Self {
        Self {
            hierarchy,
            population,
        }
    }

    pub fn province(&self, id: ProvinceId) -> u64 {
        self.population
            .get(id.index())
            .copied()
            .map_or(0, u64::from)
    }

    pub fn of(&self, provinces: impl IntoIterator<Item = ProvinceId>) -> u64 {
        provinces.into_iter().map(|id| self.province(id)).sum()
    }

    pub fn state(&self, id: crate::hierarchy::StateId) -> u64 {
        self.of(self.hierarchy.provinces_of_state(id).iter().copied())
    }

    pub fn region(&self, id: crate::hierarchy::RegionId) -> u64 {
        self.of(self.hierarchy.provinces_of_region(id))
    }

    pub fn continent(&self, continent: crate::hierarchy::Continent) -> u64 {
        self.of(self.hierarchy.provinces_of_continent(continent))
    }

    /// Every province of a country, walked through its states.
    pub fn country(&self, country: &str) -> u64 {
        self.of(self.hierarchy.provinces_of_country(country))
    }

    pub fn world(&self) -> u64 {
        self.population.iter().map(|&count| u64::from(count)).sum()
    }
}

/// Country totals for a whole column, for seeding a campaign in one pass.
///
/// Doing this per country would walk the hierarchy once per country; walking it
/// once and tallying as it goes is the difference between 240 passes and one.
pub fn country_totals(hierarchy: &Hierarchy, population: &[u32]) -> HashMap<String, u64> {
    let mut totals: HashMap<String, u64> = HashMap::new();
    for state in hierarchy.states() {
        let Some(country) = state.country.as_deref() else {
            continue;
        };
        let count: u64 = state
            .provinces
            .iter()
            .filter_map(|id| population.get(id.index()))
            .map(|&count| u64::from(count))
            .sum();
        if count > 0 {
            *totals.entry(country.to_owned()).or_default() += count;
        }
    }
    totals
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hierarchy::{Continent, ProvinceRow, RegionRow, StateRow};

    fn temp_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "moc-pop-{label}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    /// Two states in two countries, on two continents, so every tier has
    /// something to sum.
    fn world() -> Hierarchy {
        Hierarchy::assemble(
            vec![
                ProvinceRow {
                    color: Rgb([255, 0, 0]),
                    name: "Chicago".to_owned(),
                    state: "illinois".to_owned(),
                    is_water: false,
                },
                ProvinceRow {
                    color: Rgb([0, 255, 0]),
                    name: "Springfield".to_owned(),
                    state: "illinois".to_owned(),
                    is_water: false,
                },
                ProvinceRow {
                    color: Rgb([0, 0, 255]),
                    name: "Lyon".to_owned(),
                    state: "rhone".to_owned(),
                    is_water: false,
                },
            ],
            vec![
                StateRow {
                    key: "illinois".to_owned(),
                    name: "Illinois".to_owned(),
                    region: "midwest".to_owned(),
                    country: Some("USA".to_owned()),
                },
                StateRow {
                    key: "rhone".to_owned(),
                    name: "Rhône".to_owned(),
                    region: "occitanie".to_owned(),
                    country: Some("FRA".to_owned()),
                },
            ],
            vec![
                RegionRow {
                    key: "midwest".to_owned(),
                    name: "Midwest".to_owned(),
                    continent: "north_america".to_owned(),
                },
                RegionRow {
                    key: "occitanie".to_owned(),
                    name: "Occitanie".to_owned(),
                    continent: "europe".to_owned(),
                },
            ],
        )
        .unwrap()
    }

    #[test]
    fn a_written_table_reads_back_unchanged() {
        let directory = temp_dir("roundtrip");
        let hierarchy = world();
        let path = directory.join(POPULATION_FILE);

        let historic = [10u32, 20, 30];
        let modern = [100u32, 200, 300];
        write(&path, &hierarchy, &[(1836, &historic), (2016, &modern)]).unwrap();

        let table = PopulationTable::read(&path, &hierarchy).unwrap();
        assert_eq!(table.years(), [1836, 2016]);
        assert_eq!(table.column(1836).unwrap(), historic);
        assert_eq!(table.column(2016).unwrap(), modern);
        assert_eq!(table.get(2016, ProvinceId(1)), 200);
        // A year the map says nothing about is absent, not zero-filled.
        assert!(table.column(1900).is_none());

        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn rows_are_matched_by_colour_not_by_order() {
        // The whole point of keying on colour: reordering the file, or
        // reordering the artwork, must not shuffle the figures.
        let directory = temp_dir("bycolour");
        let hierarchy = world();
        let path = directory.join(POPULATION_FILE);
        std::fs::write(&path, "hex,pop_2016\n0000FF,300\n00FF00,200\nFF0000,100\n").unwrap();

        let table = PopulationTable::read(&path, &hierarchy).unwrap();
        assert_eq!(table.column(2016).unwrap(), [100, 200, 300]);
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_colour_no_province_uses_is_skipped_rather_than_fatal() {
        let directory = temp_dir("unknown");
        let hierarchy = world();
        let path = directory.join(POPULATION_FILE);
        std::fs::write(
            &path,
            "hex,pop_2016\nFF0000,100\nABCDEF,999999\n# a comment\n",
        )
        .unwrap();

        let table = PopulationTable::read(&path, &hierarchy).unwrap();
        assert_eq!(table.column(2016).unwrap(), [100, 0, 0]);
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_file_with_no_year_column_is_rejected() {
        let directory = temp_dir("nocolumns");
        let hierarchy = world();
        let path = directory.join(POPULATION_FILE);
        std::fs::write(&path, "hex,name\nFF0000,Chicago\n").unwrap();
        assert!(matches!(
            PopulationTable::read(&path, &hierarchy),
            Err(PopulationError::NoColumns { .. })
        ));
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_bad_figure_names_the_line() {
        let directory = temp_dir("badfigure");
        let hierarchy = world();
        let path = directory.join(POPULATION_FILE);
        std::fs::write(&path, "hex,pop_2016\nFF0000,100\n00FF00,lots\n").unwrap();
        let message = PopulationTable::read(&path, &hierarchy)
            .unwrap_err()
            .to_string();
        assert!(message.contains("line 3"), "got `{message}`");
        assert!(message.contains("lots"), "got `{message}`");
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn every_tier_sums_its_provinces() {
        let hierarchy = world();
        let population = [100u32, 200, 300];
        let totals = Totals::new(&hierarchy, &population);

        assert_eq!(totals.province(ProvinceId(0)), 100);
        assert_eq!(totals.state(hierarchy.states()[0].id), 300);
        assert_eq!(totals.region(hierarchy.regions()[0].id), 300);
        assert_eq!(totals.continent(Continent::NorthAmerica), 300);
        assert_eq!(totals.continent(Continent::Europe), 300);
        // A continent with no provinces is zero rather than missing.
        assert_eq!(totals.continent(Continent::Antarctica), 0);
        assert_eq!(totals.country("USA"), 300);
        assert_eq!(totals.country("FRA"), 300);
        assert_eq!(totals.country("ZZZ"), 0);
        assert_eq!(totals.world(), 600);
    }

    #[test]
    fn country_totals_match_walking_each_country() {
        let hierarchy = world();
        let population = [100u32, 200, 300];
        let totals = country_totals(&hierarchy, &population);
        assert_eq!(totals["USA"], 300);
        assert_eq!(totals["FRA"], 300);

        let walked = Totals::new(&hierarchy, &population);
        for (country, &value) in &totals {
            assert_eq!(walked.country(country), value, "{country}");
        }
    }
}
