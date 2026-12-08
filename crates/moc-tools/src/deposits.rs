//! Placing deposits by coordinate.
//!
//! `province_deposits.csv` is the truth about what lies under each province: the game
//! reads it, and the map editor edits it. This module is the other way of putting a
//! row in it: say where on the earth a deposit is, and it finds the province that
//! point is in and writes the row there. What it writes is an ordinary row, so once it
//! is placed it can be edited, moved or deleted like any other, and running this
//! again changes nothing that is already right.

use std::path::Path;

use anyhow::{Context, Result, bail};
use moc_map::{Hierarchy, ProvinceId, ProvinceRaster};

/// A deposit at one real place, as `point_deposits.csv` states it.
#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    pub good: String,
    pub lat: f32,
    pub lon: f32,
    pub size: u8,
    /// `surface`, `underground`, or blank for either.
    pub access: String,
    pub note: String,
    /// The line of the file it came from, for errors.
    pub line: usize,
}

/// One row of `province_deposits.csv`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub hex: String,
    pub good: String,
    pub size: u8,
    pub access: String,
    pub note: String,
}

/// Reads `point_deposits.csv`, checking every good against the catalogue.
pub fn read_points(path: &Path, catalogue: &moc_core::Catalogue) -> Result<Vec<Point>> {
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .comment(Some(b'#'))
        .flexible(true)
        .from_path(path)
        .with_context(|| format!("reading {}", path.display()))?;
    let mut points = Vec::new();
    for (index, record) in reader.records().enumerate() {
        let line = index + 2;
        let record = record?;
        let field = |column: usize| record.get(column).unwrap_or_default().trim();
        let good = field(0);
        if good.is_empty() {
            continue;
        }
        if catalogue.by_key(good).is_none() {
            bail!("{} line {line}: `{good}` is not a good", path.display());
        }
        let number = |column: usize, what: &str| -> Result<f32> {
            field(column)
                .parse()
                .with_context(|| format!("{} line {line}: {what} is not a number", path.display()))
        };
        let size: u8 = field(3)
            .parse()
            .with_context(|| format!("{} line {line}: size is not a number", path.display()))?;
        if !(1..=10).contains(&size) {
            bail!(
                "{} line {line}: size {size} is outside 1 to 10",
                path.display()
            );
        }
        let access = field(4);
        if !matches!(access, "" | "surface" | "underground") {
            bail!(
                "{} line {line}: access `{access}` should be `surface`, `underground` or blank",
                path.display()
            );
        }
        points.push(Point {
            good: good.to_owned(),
            lat: number(1, "latitude")?,
            lon: number(2, "longitude")?,
            size,
            access: access.to_owned(),
            note: field(5).to_owned(),
            line,
        });
    }
    Ok(points)
}

/// The land province at a pixel, or the closest one within a short way of it.
pub fn nearest_land_province(
    hierarchy: &Hierarchy,
    raster: &ProvinceRaster,
    x: u32,
    y: u32,
) -> Option<ProvinceId> {
    let (width, height) = (i64::from(raster.width()), i64::from(raster.height()));
    for radius in 0i64..=24 {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                if dx.abs() != radius && dy.abs() != radius {
                    continue;
                }
                let (px, py) = (i64::from(x) + dx, i64::from(y) + dy);
                if !(0..width).contains(&px) || !(0..height).contains(&py) {
                    continue;
                }
                if let Some(id) = raster.at_pixel(px as u32, py as u32)
                    && hierarchy.province(id).is_some_and(|row| !row.is_water)
                {
                    return Some(id);
                }
            }
        }
    }
    None
}

/// The province a point on the earth is in: the one under it, or the nearest land
/// province if it lies a little offshore or on a lake.
pub fn province_at(
    hierarchy: &Hierarchy,
    raster: &ProvinceRaster,
    lat: f32,
    lon: f32,
) -> Option<ProvinceId> {
    let (x, y) = raster.world_to_pixel(lon, lat)?;
    nearest_land_province(hierarchy, raster, x, y)
}

/// Resolves every point to the row it should be.
pub fn resolve(
    points: &[Point],
    hierarchy: &Hierarchy,
    raster: &ProvinceRaster,
) -> Result<Vec<Row>> {
    points
        .iter()
        .map(|point| {
            let Some(province) = province_at(hierarchy, raster, point.lat, point.lon) else {
                bail!(
                    "line {}: nothing near {}, {} to put a {} deposit in",
                    point.line,
                    point.lat,
                    point.lon,
                    point.good
                );
            };
            let color = hierarchy
                .province(province)
                .map(|row| row.color.to_hex())
                .with_context(|| {
                    format!("line {}: province {} vanished", point.line, province.0)
                })?;
            Ok(Row {
                hex: color,
                good: point.good.clone(),
                size: point.size,
                access: point.access.clone(),
                note: point.note.clone(),
            })
        })
        .collect()
}

/// What putting the rows into the table changed.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Merged {
    pub added: usize,
    /// Rows that were already there; their note is filled in if it was blank.
    pub present: usize,
}

/// Puts `wanted` into `table`, leaving every other row exactly as it was. A row that
/// is already there (same province, good, size and access) is not added twice.
pub fn merge(table: &mut Vec<Row>, wanted: &[Row]) -> Merged {
    let mut merged = Merged::default();
    for row in wanted {
        let found = table.iter_mut().find(|have| {
            have.hex == row.hex
                && have.good == row.good
                && have.size == row.size
                && have.access == row.access
        });
        match found {
            Some(have) => {
                if have.note.is_empty() {
                    have.note.clone_from(&row.note);
                }
                merged.present += 1;
            }
            None => {
                // Beside the rest of that province's rows, which are kept together.
                let at = table
                    .iter()
                    .rposition(|have| have.hex == row.hex)
                    .map_or(table.len(), |last| last + 1);
                table.insert(at, row.clone());
                merged.added += 1;
            }
        }
    }
    merged
}

/// Reads the table the game reads.
pub fn read_table(path: &Path) -> Result<Vec<Row>> {
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .comment(Some(b'#'))
        .flexible(true)
        .from_path(path)
        .with_context(|| format!("reading {}", path.display()))?;
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record?;
        let field = |column: usize| record.get(column).unwrap_or_default().trim().to_owned();
        if field(1).is_empty() {
            continue;
        }
        rows.push(Row {
            hex: field(0),
            good: field(1),
            size: field(2).parse().unwrap_or(1),
            access: field(3),
            note: field(4),
        });
    }
    Ok(rows)
}

/// Writes the table back, in the shape the game and the editor read.
///
/// A row with no access and no note is written with just its first three columns, as
/// the generator writes it, so that placing a deposit changes that deposit's line and
/// no other.
pub fn write_table(path: &Path, rows: &[Row]) -> Result<()> {
    let mut writer = csv::WriterBuilder::new().flexible(true).from_path(path)?;
    writer.write_record(["hex", "good", "size", "access", "note"])?;
    for row in rows {
        let size = row.size.to_string();
        let mut fields = vec![row.hex.as_str(), row.good.as_str(), size.as_str()];
        if !row.access.is_empty() || !row.note.is_empty() {
            fields.push(row.access.as_str());
        }
        if !row.note.is_empty() {
            fields.push(row.note.as_str());
        }
        writer.write_record(fields)?;
    }
    writer.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(hex: &str, good: &str, size: u8, access: &str, note: &str) -> Row {
        Row {
            hex: hex.to_owned(),
            good: good.to_owned(),
            size,
            access: access.to_owned(),
            note: note.to_owned(),
        }
    }

    #[test]
    fn a_row_already_there_is_not_added_twice_and_gains_its_note() {
        let mut table = vec![
            row("AAAAAA", "iron", 3, "", ""),
            row("BBBBBB", "uranium", 5, "surface", ""),
        ];
        let merged = merge(
            &mut table,
            &[row("BBBBBB", "uranium", 5, "surface", "Rossing")],
        );
        assert_eq!(
            merged,
            Merged {
                added: 0,
                present: 1
            }
        );
        assert_eq!(table.len(), 2);
        assert_eq!(table[1].note, "Rossing");
        // A note somebody wrote is not overwritten.
        merge(
            &mut table,
            &[row("BBBBBB", "uranium", 5, "surface", "something else")],
        );
        assert_eq!(table[1].note, "Rossing");
    }

    #[test]
    fn a_new_row_goes_beside_the_rest_of_its_province_and_nothing_else_moves() {
        let mut table = vec![
            row("AAAAAA", "iron", 3, "", ""),
            row("AAAAAA", "coal", 2, "", ""),
            row("BBBBBB", "gravel", 1, "", ""),
        ];
        let before = table.clone();
        let merged = merge(
            &mut table,
            &[row("AAAAAA", "uranium", 4, "underground", "Shaft")],
        );
        assert_eq!(merged.added, 1);
        assert_eq!(table[2].good, "uranium");
        assert_eq!(table[3], before[2]);
        // A province with nothing yet is added at the end.
        merge(&mut table, &[row("CCCCCC", "thorium", 2, "surface", "")]);
        assert_eq!(table.last().unwrap().hex, "CCCCCC");
        // And two deposits of one good in the same province are two rows.
        merge(
            &mut table,
            &[row("AAAAAA", "uranium", 6, "underground", "Another")],
        );
        assert_eq!(table.iter().filter(|r| r.good == "uranium").count(), 2);
    }

    #[test]
    fn running_it_again_changes_nothing() {
        let wanted = [row("AAAAAA", "uranium", 4, "underground", "Shaft")];
        let mut table = vec![row("AAAAAA", "iron", 3, "", "")];
        merge(&mut table, &wanted);
        let once = table.clone();
        let again = merge(&mut table, &wanted);
        assert_eq!(table, once);
        assert_eq!(again.added, 0);
    }
}
