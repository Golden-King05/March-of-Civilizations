//! Sub-provinces: a second painted map that cuts provinces into parts.
//!
//! A province is the unit the game runs on, and a sub-province is a part of one that the game does nothing
//! with until it has to: a city that becomes independent without the map having had a province for it, say.
//! Until then they are a map and nothing else. They cannot be selected, own nothing, and change none of what a
//! province is or does.
//!
//! Like the province map, this one is artwork. `subprovinces.png` paints every sub-province a unique colour
//! and that colour is its identity, and `subprovinces.csv` says what each is:
//!
//! ```text
//! hex,name,province
//! 3A7BD5,Brooklyn,9E3779
//! ```
//!
//! `province` is the colour of the province it is part of. A sub-province lies inside its province: pixels of
//! it that fall in another are reported and ignored, so the two maps cannot disagree about who owns what.
//! A province that no sub-province is written for is one whole sub-province, itself, and one that has five has
//! five: how many there are is what decides how a province is shared out when one is split off (see
//! `moc_core::subdivision`).
//!
//! The file and the image are both optional, and the game is whole without them.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use crate::bitmap::{NO_PROVINCE, ProvinceRaster, decode_png};
use crate::hierarchy::{Hierarchy, ProvinceId, Rgb};

pub const SUBPROVINCE_IMAGE: &str = "subprovinces.png";
pub const SUBPROVINCES_FILE: &str = "subprovinces.csv";

/// One part of a province.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subprovince {
    /// Its colour in `subprovinces.png`, which is what it is.
    pub color: Rgb,
    pub name: String,
    /// The province it is part of.
    pub province: ProvinceId,
}

/// Every sub-province, and the map they are painted on.
#[derive(Default)]
pub struct SubprovinceTable {
    subs: Vec<Subprovince>,
    by_province: BTreeMap<ProvinceId, Vec<usize>>,
    raster: Option<ProvinceRaster>,
    /// Pixels painted a sub-province's colour that lie in some other province, by sub-province.
    stray: Vec<(usize, u32)>,
}

impl SubprovinceTable {
    /// Reads the table and the image from the map folder. Nothing in either can stop the game: what cannot
    /// be used is reported and left out.
    pub fn load(directory: &Path, hierarchy: &Hierarchy, provinces: &ProvinceRaster) -> Self {
        let mut table = SubprovinceTable::default();
        let file = directory.join(SUBPROVINCES_FILE);
        if !file.exists() {
            return table;
        }
        table.read_definitions(&file, hierarchy);
        let image = directory.join(SUBPROVINCE_IMAGE);
        if image.exists() {
            match decode_png(&image) {
                Ok((width, height, pixels)) => table.index(width, height, &pixels, provinces),
                Err(error) => log::warn!("no sub-province map: {error}"),
            }
        } else {
            log::warn!("{} is there and {} is not", file.display(), image.display());
        }
        table
    }

    fn read_definitions(&mut self, path: &Path, hierarchy: &Hierarchy) {
        let mut reader = match csv::ReaderBuilder::new()
            .trim(csv::Trim::All)
            .comment(Some(b'#'))
            .flexible(true)
            .from_path(path)
        {
            Ok(reader) => reader,
            Err(error) => {
                log::warn!("{}: {error}", path.display());
                return;
            }
        };
        let mut seen: HashMap<u32, usize> = HashMap::new();
        for (index, record) in reader.records().enumerate() {
            let line = index + 2;
            let Ok(record) = record else { continue };
            let field = |column: usize| record.get(column).unwrap_or_default().trim();
            let Some(color) = Rgb::parse_hex(field(0)) else {
                if !field(0).is_empty() {
                    log::warn!(
                        "{} line {line}: `{}` is not a colour",
                        path.display(),
                        field(0)
                    );
                }
                continue;
            };
            let Some(province) =
                Rgb::parse_hex(field(2)).and_then(|parent| hierarchy.province_by_color(parent))
            else {
                log::warn!(
                    "{} line {line}: `{}` is not a province, so {} is left out",
                    path.display(),
                    field(2),
                    field(1)
                );
                continue;
            };
            if let Some(earlier) = seen.insert(color.key(), line) {
                log::warn!(
                    "{} line {line}: colour {} is already used on line {earlier}",
                    path.display(),
                    field(0)
                );
                continue;
            }
            self.by_province
                .entry(province)
                .or_default()
                .push(self.subs.len());
            self.subs.push(Subprovince {
                color,
                name: field(1).to_owned(),
                province,
            });
        }
    }

    /// Indexes the image against the sub-provinces, and against the provinces under it.
    fn index(&mut self, width: u32, height: u32, pixels: &[Rgb], provinces: &ProvinceRaster) {
        if (width, height) != (provinces.width(), provinces.height()) {
            log::warn!(
                "the sub-province map is {width}x{height} and the province map {}x{}; it is not used",
                provinces.width(),
                provinces.height()
            );
            return;
        }
        let mut lookup: HashMap<u32, u16> = HashMap::new();
        for (index, sub) in self.subs.iter().enumerate() {
            if index < NO_PROVINCE as usize {
                lookup.insert(sub.color.key(), index as u16);
            }
        }
        let province_ids = provinces.ids();
        let mut ids = vec![NO_PROVINCE; pixels.len()];
        let mut stray = vec![0u32; self.subs.len()];
        for (at, color) in pixels.iter().enumerate() {
            let Some(&sub) = lookup.get(&color.key()) else {
                continue;
            };
            // Only what is inside its own province counts: the two maps cannot disagree about it.
            if province_ids.get(at).copied() == Some(self.subs[sub as usize].province.0 as u16) {
                ids[at] = sub;
            } else {
                stray[sub as usize] += 1;
            }
        }
        self.stray = stray
            .into_iter()
            .enumerate()
            .filter(|(_, count)| *count > 0)
            .collect();
        for (sub, count) in self.stray.iter().take(8) {
            log::warn!(
                "{} pixels of sub-province {} are outside its province and are ignored",
                count,
                self.subs[*sub].name
            );
        }
        self.raster = Some(ProvinceRaster::from_indices(
            width,
            height,
            ids,
            self.subs.len(),
        ));
    }

    /// A table of sub-provinces with no map behind it: the sharing rule and tests need only the list.
    pub fn from_subs(subs: Vec<Subprovince>) -> Self {
        let mut by_province: BTreeMap<ProvinceId, Vec<usize>> = BTreeMap::new();
        for (index, sub) in subs.iter().enumerate() {
            by_province.entry(sub.province).or_default().push(index);
        }
        SubprovinceTable {
            subs,
            by_province,
            raster: None,
            stray: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.subs.is_empty()
    }

    pub fn subs(&self) -> &[Subprovince] {
        &self.subs
    }

    /// The painted map, indexed by position in [`SubprovinceTable::subs`]. `None` without an image.
    pub fn raster(&self) -> Option<&ProvinceRaster> {
        self.raster.as_ref()
    }

    /// The sub-provinces written for a province, by position in `subs`. Empty for a province that is whole.
    pub fn in_province(&self, province: ProvinceId) -> &[usize] {
        self.by_province.get(&province).map_or(&[], Vec::as_slice)
    }

    /// How many sub-provinces a province is made of: the ones written for it, and one if none are, since a
    /// province nobody has cut up is one whole piece.
    pub fn count_in(&self, province: ProvinceId) -> usize {
        self.in_province(province).len().max(1)
    }

    /// The sub-province at a pixel, if the map has one there.
    pub fn at_pixel(&self, x: u32, y: u32) -> Option<usize> {
        self.raster.as_ref()?.at_pixel(x, y).map(|id| id.index())
    }

    /// Pixels painted a sub-province's colour that lie outside its province, by position in `subs`.
    pub fn stray_pixels(&self) -> &[(usize, u32)] {
        &self.stray
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sub(color: [u8; 3], name: &str, province: u32) -> Subprovince {
        Subprovince {
            color: Rgb(color),
            name: name.to_owned(),
            province: ProvinceId(province),
        }
    }

    #[test]
    fn a_province_is_as_many_pieces_as_it_has_subs_and_at_least_one() {
        let table = SubprovinceTable::from_subs(vec![
            sub([1, 0, 0], "a", 4),
            sub([2, 0, 0], "b", 4),
            sub([3, 0, 0], "c", 4),
            sub([4, 0, 0], "d", 9),
        ]);
        assert_eq!(table.count_in(ProvinceId(4)), 3);
        assert_eq!(table.count_in(ProvinceId(9)), 1);
        // A province nobody has cut up is one whole piece.
        assert_eq!(table.count_in(ProvinceId(77)), 1);
        assert!(table.in_province(ProvinceId(77)).is_empty());
        assert_eq!(table.in_province(ProvinceId(4)), &[0, 1, 2]);
    }

    #[test]
    fn an_index_raster_has_its_own_shapes_and_neighbours() {
        // Two sub-provinces side by side on a 4x1 strip.
        let raster = ProvinceRaster::from_indices(4, 1, vec![0, 0, 1, NO_PROVINCE], 2);
        assert_eq!(raster.shape(ProvinceId(0)).unwrap().pixels, 2);
        assert_eq!(raster.shape(ProvinceId(1)).unwrap().pixels, 1);
        assert_eq!(raster.at_pixel(2, 0), Some(ProvinceId(1)));
        assert_eq!(raster.at_pixel(3, 0), None);
        assert_eq!(raster.adjacency(), &[(ProvinceId(0), ProvinceId(1))]);
    }
}
