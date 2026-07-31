//! Reading and writing the map definition files.
//!
//! Three CSVs, one per grouping tier, chosen over a single nested file so each
//! can be opened in a spreadsheet and edited by hand — the same reason the
//! province map is a PNG.
//!
//! ```text
//! provinces.csv   hex,name,state,water
//! states.csv      key,name,region,country
//! regions.csv     key,name,continent
//! ```

use std::path::{Path, PathBuf};

use crate::hierarchy::{Hierarchy, ProvinceRow, RegionRow, Rgb, StateRow};

pub const PROVINCES_FILE: &str = "provinces.csv";
pub const STATES_FILE: &str = "states.csv";
pub const REGIONS_FILE: &str = "regions.csv";
/// The province artwork, relative to the map directory.
pub const PROVINCE_IMAGE: &str = "provinces.png";

#[derive(Debug, thiserror::Error)]
pub enum DefinitionError {
    #[error("could not read `{path}`: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("`{path}` line {line}: {problem}")]
    Malformed {
        path: PathBuf,
        line: u64,
        problem: String,
    },
    #[error("could not parse `{path}`: {source}")]
    Csv {
        path: PathBuf,
        #[source]
        source: csv::Error,
    },
    #[error(transparent)]
    Hierarchy(#[from] crate::hierarchy::HierarchyError),
}

type Result<T> = std::result::Result<T, DefinitionError>;

/// Loads and assembles the hierarchy from a map directory.
pub fn load_hierarchy(directory: &Path) -> Result<Hierarchy> {
    let provinces = load_provinces(&directory.join(PROVINCES_FILE))?;
    let states = load_states(&directory.join(STATES_FILE))?;
    let regions = load_regions(&directory.join(REGIONS_FILE))?;
    Ok(Hierarchy::assemble(provinces, states, regions)?)
}

fn reader(path: &Path) -> Result<csv::Reader<std::fs::File>> {
    csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        // Allow blank lines and `#` comments so definition files can be
        // annotated by whoever is authoring the map.
        .comment(Some(b'#'))
        .flexible(false)
        .from_path(path)
        .map_err(|source| DefinitionError::Csv {
            path: path.to_owned(),
            source,
        })
}

/// Reads a header-mapped field, failing with the file and line on absence.
fn field(
    record: &csv::StringRecord,
    headers: &csv::StringRecord,
    name: &str,
    path: &Path,
    line: u64,
) -> Result<String> {
    let index = headers
        .iter()
        .position(|header| header == name)
        .ok_or_else(|| DefinitionError::Malformed {
            path: path.to_owned(),
            line,
            problem: format!("missing `{name}` column"),
        })?;
    Ok(record.get(index).unwrap_or_default().to_owned())
}

/// Reads an optional field, treating an absent column as an empty value rather
/// than an error, so older definition files keep loading.
fn optional_field(record: &csv::StringRecord, headers: &csv::StringRecord, name: &str) -> String {
    headers
        .iter()
        .position(|header| header == name)
        .and_then(|index| record.get(index))
        .unwrap_or_default()
        .to_owned()
}

pub fn load_provinces(path: &Path) -> Result<Vec<ProvinceRow>> {
    let mut csv_reader = reader(path)?;
    let headers = csv_reader
        .headers()
        .map_err(|source| DefinitionError::Csv {
            path: path.to_owned(),
            source,
        })?
        .clone();

    let mut rows = Vec::new();
    for (index, record) in csv_reader.records().enumerate() {
        let line = index as u64 + 2; // 1-based, past the header
        let record = record.map_err(|source| DefinitionError::Csv {
            path: path.to_owned(),
            source,
        })?;

        let hex = field(&record, &headers, "hex", path, line)?;
        let color = Rgb::parse_hex(&hex).ok_or_else(|| DefinitionError::Malformed {
            path: path.to_owned(),
            line,
            problem: format!("`{hex}` is not a six-digit hex colour"),
        })?;

        rows.push(ProvinceRow {
            color,
            name: field(&record, &headers, "name", path, line)?,
            state: field(&record, &headers, "state", path, line)?,
            is_water: parse_bool(&optional_field(&record, &headers, "water")),
        });
    }
    Ok(rows)
}

pub fn load_states(path: &Path) -> Result<Vec<StateRow>> {
    let mut csv_reader = reader(path)?;
    let headers = csv_reader
        .headers()
        .map_err(|source| DefinitionError::Csv {
            path: path.to_owned(),
            source,
        })?
        .clone();

    let mut rows = Vec::new();
    for (index, record) in csv_reader.records().enumerate() {
        let line = index as u64 + 2;
        let record = record.map_err(|source| DefinitionError::Csv {
            path: path.to_owned(),
            source,
        })?;
        let country = optional_field(&record, &headers, "country");
        rows.push(StateRow {
            key: field(&record, &headers, "key", path, line)?,
            name: field(&record, &headers, "name", path, line)?,
            region: field(&record, &headers, "region", path, line)?,
            country: (!country.is_empty()).then_some(country),
        });
    }
    Ok(rows)
}

pub fn load_regions(path: &Path) -> Result<Vec<RegionRow>> {
    let mut csv_reader = reader(path)?;
    let headers = csv_reader
        .headers()
        .map_err(|source| DefinitionError::Csv {
            path: path.to_owned(),
            source,
        })?
        .clone();

    let mut rows = Vec::new();
    for (index, record) in csv_reader.records().enumerate() {
        let line = index as u64 + 2;
        let record = record.map_err(|source| DefinitionError::Csv {
            path: path.to_owned(),
            source,
        })?;
        rows.push(RegionRow {
            key: field(&record, &headers, "key", path, line)?,
            name: field(&record, &headers, "name", path, line)?,
            continent: field(&record, &headers, "continent", path, line)?,
        });
    }
    Ok(rows)
}

fn parse_bool(text: &str) -> bool {
    matches!(
        text.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "y" | "water"
    )
}

/// Writes the three definition files into a directory, creating it if needed.
///
/// Used by the map generator; keeping the writer next to the reader is what
/// stops the two drifting apart.
pub fn write_definitions(
    directory: &Path,
    provinces: &[ProvinceRow],
    states: &[StateRow],
    regions: &[RegionRow],
) -> Result<()> {
    std::fs::create_dir_all(directory).map_err(|source| DefinitionError::Io {
        path: directory.to_owned(),
        source,
    })?;

    let path = directory.join(PROVINCES_FILE);
    let mut writer = csv_writer(&path)?;
    write_record(&mut writer, &path, &["hex", "name", "state", "water"])?;
    for row in provinces {
        write_record(
            &mut writer,
            &path,
            &[
                &row.color.to_hex(),
                &row.name,
                &row.state,
                if row.is_water { "1" } else { "0" },
            ],
        )?;
    }
    flush(writer, &path)?;

    let path = directory.join(STATES_FILE);
    let mut writer = csv_writer(&path)?;
    write_record(&mut writer, &path, &["key", "name", "region", "country"])?;
    for row in states {
        write_record(
            &mut writer,
            &path,
            &[
                &row.key,
                &row.name,
                &row.region,
                row.country.as_deref().unwrap_or(""),
            ],
        )?;
    }
    flush(writer, &path)?;

    let path = directory.join(REGIONS_FILE);
    let mut writer = csv_writer(&path)?;
    write_record(&mut writer, &path, &["key", "name", "continent"])?;
    for row in regions {
        write_record(&mut writer, &path, &[&row.key, &row.name, &row.continent])?;
    }
    flush(writer, &path)?;

    Ok(())
}

fn csv_writer(path: &Path) -> Result<csv::Writer<std::fs::File>> {
    csv::Writer::from_path(path).map_err(|source| DefinitionError::Csv {
        path: path.to_owned(),
        source,
    })
}

fn write_record(
    writer: &mut csv::Writer<std::fs::File>,
    path: &Path,
    fields: &[&str],
) -> Result<()> {
    writer
        .write_record(fields)
        .map_err(|source| DefinitionError::Csv {
            path: path.to_owned(),
            source,
        })
}

fn flush(mut writer: csv::Writer<std::fs::File>, path: &Path) -> Result<()> {
    writer.flush().map_err(|source| DefinitionError::Io {
        path: path.to_owned(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hierarchy::{Continent, ProvinceId};

    fn temp_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "moc-defs-{label}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn sample() -> (Vec<ProvinceRow>, Vec<StateRow>, Vec<RegionRow>) {
        (
            vec![
                ProvinceRow {
                    color: Rgb([255, 0, 0]),
                    // A name with a comma and quotes, which is exactly what a
                    // naive CSV writer would corrupt.
                    name: "Washington, D.C.".to_owned(),
                    state: "district".to_owned(),
                    is_water: false,
                },
                ProvinceRow {
                    color: Rgb([0, 128, 255]),
                    name: "Lake \"Superior\"".to_owned(),
                    state: "district".to_owned(),
                    is_water: true,
                },
            ],
            vec![StateRow {
                key: "district".to_owned(),
                name: "District of Columbia".to_owned(),
                region: "northeast".to_owned(),
                country: Some("USA".to_owned()),
            }],
            vec![RegionRow {
                key: "northeast".to_owned(),
                name: "Northeast".to_owned(),
                continent: "north_america".to_owned(),
            }],
        )
    }

    #[test]
    fn definitions_round_trip_through_the_files() {
        let directory = temp_dir("roundtrip");
        let (provinces, states, regions) = sample();
        write_definitions(&directory, &provinces, &states, &regions).unwrap();

        assert_eq!(
            load_provinces(&directory.join(PROVINCES_FILE)).unwrap(),
            provinces
        );
        assert_eq!(load_states(&directory.join(STATES_FILE)).unwrap(), states);
        assert_eq!(
            load_regions(&directory.join(REGIONS_FILE)).unwrap(),
            regions
        );

        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_written_map_assembles_into_a_valid_hierarchy() {
        let directory = temp_dir("assemble");
        let (provinces, states, regions) = sample();
        write_definitions(&directory, &provinces, &states, &regions).unwrap();

        let world = load_hierarchy(&directory).unwrap();
        assert_eq!(world.counts().provinces, 2);
        assert_eq!(
            world.province_by_color(Rgb([0, 128, 255])),
            Some(ProvinceId(1))
        );
        assert!(world.province(ProvinceId(1)).unwrap().is_water);
        assert_eq!(
            world.continent_of_province(ProvinceId(0)),
            Some(Continent::NorthAmerica)
        );

        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn comments_and_blank_lines_are_ignored() {
        let directory = temp_dir("comments");
        std::fs::write(
            directory.join(PROVINCES_FILE),
            "# provinces of the example map\nhex,name,state,water\nFF0000,Chicago,illinois,0\n\n# a lake\n0000FF,Michigan,illinois,1\n",
        )
        .unwrap();
        let rows = load_provinces(&directory.join(PROVINCES_FILE)).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].name, "Michigan");
        assert!(rows[1].is_water);
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_bad_colour_names_the_file_and_line() {
        let directory = temp_dir("badhex");
        std::fs::write(
            directory.join(PROVINCES_FILE),
            "hex,name,state,water\nFF0000,Chicago,illinois,0\nNOTAHEX,Broken,illinois,0\n",
        )
        .unwrap();
        let error = load_provinces(&directory.join(PROVINCES_FILE)).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("line 3"), "got `{message}`");
        assert!(message.contains("NOTAHEX"), "got `{message}`");
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_missing_column_is_reported_rather_than_silently_empty() {
        let directory = temp_dir("nocolumn");
        std::fs::write(directory.join(PROVINCES_FILE), "hex,name\nFF0000,Chicago\n").unwrap();
        let error = load_provinces(&directory.join(PROVINCES_FILE)).unwrap_err();
        assert!(error.to_string().contains("missing `state` column"));
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn the_optional_water_column_may_be_absent() {
        // Older or hand-written files without a water column must still load.
        let directory = temp_dir("nowater");
        std::fs::write(
            directory.join(PROVINCES_FILE),
            "hex,name,state\nFF0000,Chicago,illinois\n",
        )
        .unwrap();
        let rows = load_provinces(&directory.join(PROVINCES_FILE)).unwrap();
        assert!(!rows[0].is_water);
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn water_accepts_the_spellings_an_author_would_reach_for() {
        for yes in ["1", "true", "TRUE", "yes", "y", "water"] {
            assert!(parse_bool(yes), "`{yes}` should mean water");
        }
        for no in ["0", "false", "no", "", "land"] {
            assert!(!parse_bool(no), "`{no}` should not mean water");
        }
    }
}
