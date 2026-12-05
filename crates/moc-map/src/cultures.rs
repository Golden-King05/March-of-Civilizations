//! Which peoples live in which province.
//!
//! Read from `province_cultures.csv`. Who those peoples *are* — what they
//! speak, what they are called — is rules content and lives in
//! [`moc_core::culture`]; this is only the distribution.
//!
//! A province's population is made of one group per people that lives there,
//! sized by that people's share: a thousand people might be five hundred of
//! one culture and five hundred of another, or five hundred, two hundred and
//! fifty and two hundred and fifty. The shares are applied to whatever
//! population the province actually has, so the same rows mean a different
//! head-count in a city than in a village, and a share small enough to come out
//! as a hundred people is never rounded away.
//!
//! Shares are normalised on load, so the authored file does not have to sum to
//! one and a row can be added or taken out without rebalancing every other row
//! in that province by hand.
//!
//! Each row carries the year it describes. Who lives in a province is not a
//! constant: Utah is Mormon-settled Yankee in both eras but Manhattan is not the
//! same people in 1836 and 2016, so each scenario year has its own set of
//! rows and a campaign reads the set for the year it starts in.
//!
//! A province absent from the file for a year is entirely [`FALLBACK`], which is wrong for
//! most of the world and is meant to be visibly so: the placeholder is named
//! "Unwritten" precisely so it cannot be mistaken for a real people while the
//! authoring catches up.

use std::collections::BTreeMap;
use std::path::Path;

use crate::hierarchy::{Hierarchy, ProvinceId, Rgb};

pub const PROVINCE_CULTURES_FILE: &str = "province_cultures.csv";

/// The culture every unwritten province is made of.
pub const FALLBACK: &str = "other";

/// One people's share of one province.
#[derive(Debug, Clone, PartialEq)]
pub struct Share {
    /// Key from `assets/culture/cultures.csv`.
    pub culture: String,
    /// Fraction of the province's people, summing to one across the province.
    pub share: f32,
}

/// Who lives where.
#[derive(Debug, Clone, Default)]
pub struct CultureTable {
    /// Per year, indexed by [`ProvinceId`]. Empty for a province the file does
    /// not mention in that year.
    years: BTreeMap<i32, Vec<Vec<Share>>>,
}

impl CultureTable {
    pub fn is_empty(&self) -> bool {
        self.years
            .values()
            .all(|provinces| provinces.iter().all(Vec::is_empty))
    }

    /// A table of one year with the given provinces written, in order, for tests that need
    /// peoples without a file.
    pub fn from_shares(year: i32, provinces: Vec<Vec<Share>>) -> Self {
        CultureTable {
            years: BTreeMap::from([(year, provinces)]),
        }
    }

    /// The years the file has rows for, earliest first.
    pub fn years(&self) -> impl Iterator<Item = i32> + '_ {
        self.years.keys().copied()
    }

    /// The peoples of one province in one year, largest share first.
    ///
    /// Never empty: a province the file does not mention is entirely the
    /// placeholder, so every province in the world has an answer from the
    /// first day rather than a hole to be checked for at every call site.
    pub fn of(&self, province: ProvinceId, year: i32) -> Vec<Share> {
        let shares = self
            .years
            .get(&year)
            .and_then(|provinces| provinces.get(province.index()));
        match shares {
            Some(shares) if !shares.is_empty() => shares.clone(),
            _ => vec![Share {
                culture: FALLBACK.to_owned(),
                share: 1.0,
            }],
        }
    }

    /// How many people of one culture live in a province of this size.
    ///
    /// Rounded to whole people, and *not* floored to zero for a share that is
    /// merely small: a hundred people among sixteen million is exactly the
    /// scale this was built to represent, and rounding it away would be
    /// deciding the minority does not exist.
    pub fn people(&self, province: ProvinceId, year: i32, population: u64) -> Vec<(String, u64)> {
        self.of(province, year)
            .into_iter()
            .map(|share| {
                let people = (share.share as f64 * population as f64).round() as u64;
                (share.culture, people)
            })
            .collect()
    }

    /// Reads the table, warning about anything it cannot resolve.
    ///
    /// A row whose colour no province claims is skipped rather than rejected,
    /// for the same reason every other map table does it: provinces are
    /// repainted and removed, and a campaign that will not start because one
    /// was is worse than one that falls back to the placeholder.
    pub fn load(directory: &Path, hierarchy: &Hierarchy) -> Self {
        let path = directory.join(PROVINCE_CULTURES_FILE);
        let mut table = CultureTable::default();
        let mut reader = match csv::ReaderBuilder::new()
            .trim(csv::Trim::All)
            .comment(Some(b'#'))
            .flexible(true)
            .from_path(&path)
        {
            Ok(reader) => reader,
            Err(error) => {
                log::warn!("no culture table: {error}");
                return table;
            }
        };

        let province_count = hierarchy.provinces().len();
        let mut skipped = 0usize;
        for record in reader.records().flatten() {
            let Ok(year) = record.get(1).unwrap_or_default().trim().parse::<i32>() else {
                skipped += 1;
                continue;
            };
            let culture = record.get(2).unwrap_or_default().trim();
            if culture.is_empty() {
                continue;
            }
            let province = Rgb::parse_hex(record.get(0).unwrap_or_default().trim())
                .and_then(|color| hierarchy.province_by_color(color));
            let Some(province) = province else {
                skipped += 1;
                continue;
            };
            let share: f32 = record
                .get(3)
                .unwrap_or_default()
                .trim()
                .parse()
                .unwrap_or(0.0);
            if share <= 0.0 {
                continue;
            }
            table
                .years
                .entry(year)
                .or_insert_with(|| vec![Vec::new(); province_count])[province.index()]
            .push(Share {
                culture: culture.to_owned(),
                share,
            });
        }

        // Normalise, so the file can be edited a row at a time without anyone
        // having to rebalance the rest, and sort so the UI has an order.
        for (year, provinces) in &mut table.years {
            let mut written = 0usize;
            for shares in provinces.iter_mut() {
                if shares.is_empty() {
                    continue;
                }
                written += 1;
                let total: f32 = shares.iter().map(|share| share.share).sum();
                if total > 0.0 {
                    for share in shares.iter_mut() {
                        share.share /= total;
                    }
                }
                shares.sort_by(|a, b| {
                    b.share
                        .partial_cmp(&a.share)
                        .unwrap_or(std::cmp::Ordering::Equal)
                        .then_with(|| a.culture.cmp(&b.culture))
                });
            }
            log::info!(
                "cultures {year}: {written} provinces written, {} left to the placeholder",
                province_count.saturating_sub(written)
            );
        }
        if skipped > 0 {
            log::info!("cultures: {skipped} rows skipped");
        }
        table
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-province table with one year written.
    fn table_of(year: i32, shares: Vec<Share>) -> CultureTable {
        CultureTable {
            years: BTreeMap::from([(year, vec![shares])]),
        }
    }

    #[test]
    fn an_unwritten_province_is_entirely_the_placeholder() {
        // Every province in the world has an answer from the first day, so no call
        // site has to check for a hole.
        let table = CultureTable::default();
        let shares = table.of(ProvinceId(0), 2016);
        assert_eq!(shares.len(), 1);
        assert_eq!(shares[0].culture, FALLBACK);
        assert_eq!(shares[0].share, 1.0);
    }

    #[test]
    fn a_hundred_people_in_sixteen_million_survives_the_arithmetic() {
        // The scale the whole design was asked for. A share this small is a
        // real minority and must not round to nothing.
        let table = table_of(
            1836,
            vec![
                Share {
                    culture: "midwesterner".to_owned(),
                    share: 1.0 - 100.0 / 16_000_000.0,
                },
                Share {
                    culture: "miami".to_owned(),
                    share: 100.0 / 16_000_000.0,
                },
            ],
        );
        let people = table.people(ProvinceId(0), 1836, 16_000_000);
        let miami = people
            .iter()
            .find(|(culture, _)| culture == "miami")
            .expect("the minority is still listed");
        assert!(
            miami.1 > 0,
            "a hundred people must not round away, got {}",
            miami.1
        );
    }

    #[test]
    fn shares_of_one_province_add_up_to_its_whole_population() {
        let table = table_of(
            2016,
            vec![
                Share {
                    culture: "dixie".to_owned(),
                    share: 0.55,
                },
                Share {
                    culture: "cajun".to_owned(),
                    share: 0.45,
                },
            ],
        );
        let total: u64 = table
            .people(ProvinceId(0), 2016, 350_000)
            .iter()
            .map(|(_, people)| people)
            .sum();
        assert_eq!(total, 350_000);
    }

    #[test]
    fn a_year_with_no_rows_is_the_placeholder_even_when_another_year_is_written() {
        // 1836's peoples must not leak into a 2016 campaign: a scenario that has
        // not been authored shows as visibly unwritten rather than as a wrong
        // answer.
        let table = table_of(
            1836,
            vec![Share {
                culture: "yankee".to_owned(),
                share: 1.0,
            }],
        );
        assert_eq!(table.of(ProvinceId(0), 1836)[0].culture, "yankee");
        assert_eq!(table.of(ProvinceId(0), 2016)[0].culture, FALLBACK);
        assert_eq!(table.years().collect::<Vec<_>>(), vec![1836]);
    }
}
