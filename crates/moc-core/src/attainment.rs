//! How far through school a population is when a campaign begins.
//!
//! Nobody starts uneducated. A country has a national picture (how many of its adults
//! finished secondary school, how many hold a degree, how many hold a higher one), and
//! the picture inside it is very uneven: Manhattan is not Mountain West Virginia, the
//! Amish leave school after the eighth grade and Seattle's Asian Americans mostly
//! have degrees. This works out each province's split from three things:
//!
//! 1. **The country.** Its national attainment, from `attainment_countries.csv`, or, for
//!    a country without a row, worked out from how developed it is.
//! 2. **Who lives there.** Each culture in the province has a *tilt* from
//!    `attainment_cultures.csv`: how far above or below its country's average its people
//!    tend to be schooled. A province's split is the mix of its peoples' splits.
//! 3. **Where it is.** A place can be given the share of its adults who hold a degree
//!    (`attainment_places.csv`), and within any place the bigger and busier a
//!    province is, the more schooled its people, so cities run ahead of the country
//!    around them.
//!
//! The three are *redistributions*, not additions. Whatever tilts apply, the people of
//! a country or a place taken together come out at the figure the data gives for it,
//! so the Amish being poorly schooled makes everyone else a little better schooled,
//! rather than pulling Pennsylvania's average down.
//!
//! The arithmetic is on the odds. A split is four shares: those who did not finish
//! secondary school, those who did, those with a degree, those with a higher degree.
//! A tilt shifts the log-odds of each step up, by the same amount, which keeps the
//! four shares in order and never leaves any of them negative however large the tilt.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use crate::country::CountryTag;

pub const COUNTRIES_FILE: &str = "attainment_countries.csv";
pub const CULTURES_FILE: &str = "attainment_cultures.csv";
pub const PLACES_FILE: &str = "attainment_places.csv";
pub const SETTINGS_FILE: &str = "attainment_settings.csv";

#[derive(Debug, thiserror::Error)]
pub enum AttainmentError {
    #[error("could not read `{path}`: {source}")]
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

type Result<T> = std::result::Result<T, AttainmentError>;

/// A country's adults: the shares at least this far through school.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Base {
    /// Finished secondary school.
    pub secondary: f64,
    /// Hold a degree.
    pub tertiary: f64,
    /// Hold a higher degree.
    pub advanced: f64,
    /// The share of everyone who is an adult. The rest are children, and count as not
    /// having been to school yet.
    pub adults: f64,
}

/// A culture's tilt.
#[derive(Debug, Clone, PartialEq)]
struct CultureTilt {
    culture: String,
    /// Only among the people of this country, or anywhere if `None`.
    country: Option<CountryTag>,
    tilt: f64,
}

/// A place with a known share of degree-holding adults.
#[derive(Debug, Clone, PartialEq)]
struct Place {
    place: String,
    tertiary: f64,
}

/// The few numbers that are not data about a place or a people.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// How much a province's schooling rises with each doubling of its population over
    /// its country's middle province: the pull of the city.
    pub urban_slope: f64,
    /// The most the pull of the city (or of the countryside) can shift a province, either way.
    pub urban_limit: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            urban_slope: 0.25,
            urban_limit: 0.8,
        }
    }
}

/// One province, as far as schooling is concerned.
#[derive(Debug, Clone, PartialEq)]
pub struct ProvinceInput {
    pub province: u32,
    pub country: CountryTag,
    /// Key of the state it is in.
    pub state: String,
    /// Its name.
    pub name: String,
    pub population: u64,
    /// The peoples who live there and what share of it each is.
    pub cultures: Vec<(String, f32)>,
}

/// Everything that decides how schooled a province is.
#[derive(Debug, Clone, Default)]
pub struct Attainment {
    countries: HashMap<CountryTag, Base>,
    /// How developed each country is, from 0 to 1, for those with no row of their own.
    development: HashMap<CountryTag, f64>,
    cultures: Vec<CultureTilt>,
    places: Vec<Place>,
    settings: Settings,
}

fn logit(share: f64) -> f64 {
    let share = share.clamp(1e-4, 1.0 - 1e-4);
    (share / (1.0 - share)).ln()
}

fn logistic(odds: f64) -> f64 {
    1.0 / (1.0 + (-odds).exp())
}

impl Base {
    /// The four shares of the adults who are at each level, after a tilt: not through
    /// secondary school, through it, with a degree, with a higher degree.
    fn adults_at(&self, tilt: f64) -> [f64; 4] {
        let secondary = logistic(logit(self.secondary) + tilt);
        let tertiary = logistic(logit(self.tertiary) + tilt);
        let advanced = logistic(logit(self.advanced) + tilt);
        [
            1.0 - secondary,
            secondary - tertiary,
            tertiary - advanced,
            advanced,
        ]
    }

    /// The same, as shares of everyone: the children have not been to school yet.
    fn everyone_at(&self, tilt: f64) -> [f64; 4] {
        let adults = self.adults_at(tilt);
        [
            (1.0 - self.adults) + self.adults * adults[0],
            self.adults * adults[1],
            self.adults * adults[2],
            self.adults * adults[3],
        ]
    }
}

impl Attainment {
    pub fn settings(&self) -> Settings {
        self.settings
    }

    /// A country's national figures: its own row, or what its development implies.
    pub fn base_for(&self, country: CountryTag) -> Base {
        let d = self.development.get(&country).copied().unwrap_or(0.3);
        if let Some(base) = self.countries.get(&country) {
            let mut base = *base;
            if base.adults < 0.0 {
                base.adults = Self::adults_for(d);
            }
            return base;
        }
        Base {
            secondary: 0.10 + 0.78 * d.powf(1.2),
            tertiary: 0.02 + 0.28 * d.powf(2.0),
            advanced: 0.005 + 0.10 * d.powf(2.2),
            adults: Self::adults_for(d),
        }
    }

    /// The share of a developing country's people who are adults; its children are most
    /// of the rest. Older populations have more.
    fn adults_for(development: f64) -> f64 {
        0.58 + 0.24 * development
    }

    /// The tilt of a people among the people of a country.
    fn tilt_of(&self, culture: &str, country: CountryTag) -> f64 {
        // A row that names the country wins over one that does not.
        self.cultures
            .iter()
            .filter(|row| row.culture == culture && row.country == Some(country))
            .chain(
                self.cultures
                    .iter()
                    .filter(|row| row.culture == culture && row.country.is_none()),
            )
            .map(|row| row.tilt)
            .next()
            .unwrap_or(0.0)
    }

    /// How schooled each province is when a campaign begins: for each, the shares of
    /// all of its people who are uneducated, through high school, through college
    /// and through university.
    pub fn start_shares(&self, provinces: &[ProvinceInput]) -> BTreeMap<u32, [f64; 4]> {
        let mut shares = BTreeMap::new();
        // How big each country's middle province is, for the pull of the city.
        let mut sizes: HashMap<CountryTag, Vec<u64>> = HashMap::new();
        for province in provinces.iter().filter(|p| p.population > 0) {
            sizes
                .entry(province.country)
                .or_default()
                .push(province.population);
        }
        let middle: HashMap<CountryTag, f64> = sizes
            .into_iter()
            .map(|(country, mut sizes)| {
                sizes.sort_unstable();
                (country, sizes[sizes.len() / 2].max(1) as f64)
            })
            .collect();

        // The part of each province's tilt that does not depend on the culture: the pull of
        // the city. The culture part is added per people, below.
        let pull: Vec<f64> = provinces
            .iter()
            .map(|province| {
                let middle = middle.get(&province.country).copied().unwrap_or(1.0);
                let ratio = (province.population.max(1) as f64 / middle).ln();
                (self.settings.urban_slope * ratio / std::f64::consts::LN_2)
                    .clamp(-self.settings.urban_limit, self.settings.urban_limit)
            })
            .collect();

        // Provinces are calibrated in groups that share a target: one named
        // province, a state, or the rest of a country.
        let mut groups: BTreeMap<(CountryTag, String), Vec<usize>> = BTreeMap::new();
        for (at, province) in provinces.iter().enumerate() {
            let key = if self.places.iter().any(|p| p.place == province.name) {
                format!("province:{}", province.name)
            } else if self.places.iter().any(|p| p.place == province.state) {
                format!("state:{}", province.state)
            } else {
                String::new()
            };
            groups.entry((province.country, key)).or_default().push(at);
        }

        for ((country, key), members) in groups {
            let base = self.base_for(country);
            let target = match key.split_once(':') {
                Some((_, place)) => self
                    .places
                    .iter()
                    .find(|p| p.place == place)
                    .map_or(base.tertiary, |p| p.tertiary),
                None => base.tertiary,
            };
            // The tilt each province's peoples have, before the group's shift.
            let tilts: Vec<Vec<(f64, f64)>> = members
                .iter()
                .map(|&at| {
                    let province = &provinces[at];
                    let total: f64 = province.cultures.iter().map(|(_, s)| f64::from(*s)).sum();
                    province
                        .cultures
                        .iter()
                        .map(|(culture, share)| {
                            let weight = if total > 0.0 {
                                f64::from(*share) / total
                            } else {
                                0.0
                            };
                            (weight, self.tilt_of(culture, country) + pull[at])
                        })
                        .collect()
                })
                .collect();
            let weights: Vec<f64> = members
                .iter()
                .map(|&at| provinces[at].population as f64)
                .collect();
            // An empty province has no weight in its group, but still gets a split: its
            // peoples and its size say how schooled anyone who settled there would be.
            let total_weight: f64 = weights.iter().sum();
            // Degree holders among the adults of the group, for a shift.
            let degrees = |shift: f64| -> f64 {
                let mut sum = 0.0;
                for (k, mix) in tilts.iter().enumerate() {
                    for (weight, tilt) in mix {
                        let at = base.adults_at(tilt + shift);
                        sum += weights[k] * weight * (at[2] + at[3]);
                    }
                }
                sum / total_weight.max(1.0)
            };
            // Bisection: more shift, more degrees.
            let (mut low, mut high) = (-8.0_f64, 8.0_f64);
            for _ in 0..48 {
                let mid = (low + high) / 2.0;
                if degrees(mid) < target {
                    low = mid;
                } else {
                    high = mid;
                }
            }
            let shift = (low + high) / 2.0;
            for (k, &at) in members.iter().enumerate() {
                let mut mixed = [0.0_f64; 4];
                let mut covered = 0.0;
                for (weight, tilt) in &tilts[k] {
                    let split = base.everyone_at(tilt + shift);
                    for (slot, part) in mixed.iter_mut().zip(split) {
                        *slot += weight * part;
                    }
                    covered += weight;
                }
                if covered <= 0.0 {
                    mixed = base.everyone_at(pull[at] + shift);
                } else if covered < 1.0 {
                    for slot in &mut mixed {
                        *slot /= covered;
                    }
                }
                shares.insert(provinces[at].province, mixed);
            }
        }
        shares
    }

    /// Reads everything from the culture directory and the technology file.
    pub fn load(assets: &Path) -> Result<Self> {
        let directory = assets.join(crate::culture::CULTURE_DIRECTORY);
        let mut attainment = Attainment::default();
        let countries = directory.join(COUNTRIES_FILE);
        if countries.exists() {
            attainment.read_countries(&countries)?;
        }
        let cultures = directory.join(CULTURES_FILE);
        if cultures.exists() {
            attainment.read_cultures(&cultures)?;
        }
        let places = directory.join(PLACES_FILE);
        if places.exists() {
            attainment.read_places(&places)?;
        }
        let settings = directory.join(SETTINGS_FILE);
        if settings.exists() {
            attainment.read_settings(&settings)?;
        }
        let levels = assets.join("tech").join("tech_levels.csv");
        if levels.exists() {
            attainment.read_development(&levels)?;
        }
        Ok(attainment)
    }

    fn read_countries(&mut self, path: &Path) -> Result<()> {
        for (index, record) in reader(path)?.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| AttainmentError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let key = field(&record, 0);
            if key.is_empty() {
                continue;
            }
            let bad = |problem: String| AttainmentError::Malformed {
                path: path.to_owned(),
                line,
                problem,
            };
            let tag = CountryTag::new(key).map_err(|_| bad(format!("`{key}` is not a country")))?;
            let share = |column: usize, what: &str| -> Result<f64> {
                let raw = field(&record, column);
                let value: f64 = raw
                    .parse()
                    .map_err(|_| bad(format!("`{raw}` is not a number for {what}")))?;
                if !(0.0..=1.0).contains(&value) {
                    return Err(bad(format!("{what} {value} is outside 0 to 1")));
                }
                Ok(value)
            };
            let secondary = share(1, "secondary")?;
            let tertiary = share(2, "tertiary")?;
            let advanced = share(3, "advanced")?;
            if !(secondary >= tertiary && tertiary >= advanced && advanced > 0.0) {
                return Err(bad(
                    "each step has to be a part of the one before: secondary, then tertiary, \
                     then advanced, and advanced above zero"
                        .to_owned(),
                ));
            }
            self.countries.insert(
                tag,
                Base {
                    secondary,
                    tertiary,
                    advanced,
                    // Replaced by what the country's development implies, once that is
                    // read.
                    adults: -1.0,
                },
            );
        }
        Ok(())
    }

    fn read_cultures(&mut self, path: &Path) -> Result<()> {
        for (index, record) in reader(path)?.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| AttainmentError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let culture = field(&record, 0);
            if culture.is_empty() {
                continue;
            }
            let bad = |problem: String| AttainmentError::Malformed {
                path: path.to_owned(),
                line,
                problem,
            };
            let country = match field(&record, 1) {
                "" => None,
                key => Some(
                    CountryTag::new(key).map_err(|_| bad(format!("`{key}` is not a country")))?,
                ),
            };
            let raw = field(&record, 2);
            let tilt: f64 = raw
                .parse()
                .map_err(|_| bad(format!("`{raw}` is not a number")))?;
            if !(-6.0..=6.0).contains(&tilt) {
                return Err(bad(format!(
                    "a tilt of {tilt} is out of any sensible range"
                )));
            }
            self.cultures.push(CultureTilt {
                culture: culture.to_owned(),
                country,
                tilt,
            });
        }
        Ok(())
    }

    fn read_places(&mut self, path: &Path) -> Result<()> {
        for (index, record) in reader(path)?.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| AttainmentError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let place = field(&record, 0);
            if place.is_empty() {
                continue;
            }
            let raw = field(&record, 1);
            let tertiary: f64 = raw.parse().map_err(|_| AttainmentError::Malformed {
                path: path.to_owned(),
                line,
                problem: format!("`{raw}` is not a number"),
            })?;
            if !(0.001..1.0).contains(&tertiary) {
                return Err(AttainmentError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!("{tertiary} is not a sensible share of adults"),
                });
            }
            self.places.push(Place {
                place: place.to_owned(),
                tertiary,
            });
        }
        Ok(())
    }

    fn read_settings(&mut self, path: &Path) -> Result<()> {
        for (index, record) in reader(path)?.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| AttainmentError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let key = field(&record, 0);
            if key.is_empty() {
                continue;
            }
            let raw = field(&record, 1);
            let value: f64 = raw.parse().map_err(|_| AttainmentError::Malformed {
                path: path.to_owned(),
                line,
                problem: format!("`{raw}` is not a number"),
            })?;
            match key {
                "urban_slope" => self.settings.urban_slope = value,
                "urban_limit" => self.settings.urban_limit = value,
                other => {
                    return Err(AttainmentError::Malformed {
                        path: path.to_owned(),
                        line,
                        problem: format!("`{other}` is not a setting this file has"),
                    });
                }
            }
        }
        Ok(())
    }

    /// How developed each country is, from the year of technology it commands in 2016.
    fn read_development(&mut self, path: &Path) -> Result<()> {
        for record in reader(path)?.records() {
            let record = record.map_err(|source| AttainmentError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let (Ok(tag), Ok(year)) = (
                CountryTag::new(field(&record, 0)),
                field(&record, 2).parse::<f64>(),
            ) else {
                continue;
            };
            self.development
                .insert(tag, ((year - 1955.0) / 61.0).clamp(0.0, 1.0));
        }
        // A country with a row of its own still has the adult share its development
        // implies.
        let countries: Vec<CountryTag> = self.countries.keys().copied().collect();
        for tag in countries {
            let d = self.development.get(&tag).copied().unwrap_or(0.3);
            if let Some(base) = self.countries.get_mut(&tag) {
                base.adults = Self::adults_for(d);
            }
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
        .map_err(|source| AttainmentError::Csv {
            path: path.to_owned(),
            source,
        })
}

fn field(record: &csv::StringRecord, index: usize) -> &str {
    record.get(index).unwrap_or_default().trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(text: &str) -> CountryTag {
        CountryTag::new(text).unwrap()
    }

    fn base() -> Base {
        Base {
            secondary: 0.90,
            tertiary: 0.32,
            advanced: 0.12,
            adults: 0.80,
        }
    }

    fn world() -> Attainment {
        let mut attainment = Attainment::default();
        attainment.countries.insert(tag("USA"), base());
        attainment.settings = Settings {
            urban_slope: 0.25,
            urban_limit: 0.8,
        };
        attainment
    }

    fn province(id: u32, state: &str, population: u64, cultures: &[(&str, f32)]) -> ProvinceInput {
        ProvinceInput {
            province: id,
            country: tag("USA"),
            state: state.to_owned(),
            name: format!("Province {id}"),
            population,
            cultures: cultures
                .iter()
                .map(|(culture, share)| ((*culture).to_owned(), *share))
                .collect(),
        }
    }

    fn degrees(shares: &[f64; 4]) -> f64 {
        shares[2] + shares[3]
    }

    #[test]
    fn a_split_is_four_shares_that_add_to_one_whatever_the_tilt() {
        for tilt in [-6.0, -2.0, 0.0, 1.5, 6.0] {
            let split = base().everyone_at(tilt);
            assert!((split.iter().sum::<f64>() - 1.0).abs() < 1e-9, "{tilt}");
            assert!(split.iter().all(|share| *share >= 0.0), "{tilt}: {split:?}");
        }
        // No tilt gives the country's own figures: ninety in a hundred adults through
        // school, a third with a degree.
        let adults = base().adults_at(0.0);
        assert!((adults[0] - 0.10).abs() < 1e-9);
        assert!((adults[2] + adults[3] - 0.32).abs() < 1e-9);
        // The children are counted as not yet schooled.
        let everyone = base().everyone_at(0.0);
        assert!((everyone[0] - (0.2 + 0.8 * 0.10)).abs() < 1e-9);
    }

    #[test]
    fn a_tilt_moves_every_step_the_same_way() {
        let up = base().adults_at(1.0);
        let down = base().adults_at(-1.0);
        assert!(up[0] < down[0], "fewer who did not finish school");
        assert!(up[2] + up[3] > down[2] + down[3], "more degrees");
        assert!(up[3] > down[3], "more higher degrees");
    }

    #[test]
    fn a_country_taken_whole_comes_out_at_its_national_figure() {
        let mut attainment = world();
        attainment.cultures.push(CultureTilt {
            culture: "amish".into(),
            country: Some(tag("USA")),
            tilt: -3.5,
        });
        let provinces = [
            province(1, "usa_pennsylvania", 5_000_000, &[("yankee", 1.0)]),
            province(
                2,
                "usa_pennsylvania",
                400_000,
                &[("amish", 0.9), ("yankee", 0.1)],
            ),
            province(3, "usa_ohio", 2_000_000, &[("yankee", 1.0)]),
        ];
        let shares = attainment.start_shares(&provinces);
        let weight: f64 = provinces.iter().map(|p| p.population as f64).sum();
        let adults: f64 = provinces
            .iter()
            .map(|p| {
                let s = shares[&p.province];
                p.population as f64 * degrees(&s) / 0.80
            })
            .sum::<f64>()
            / weight;
        assert!((adults - 0.32).abs() < 0.01, "{adults}");
    }

    #[test]
    fn the_amish_are_poorly_schooled_and_asian_americans_in_a_city_are_highly_so() {
        let mut attainment = world();
        for (culture, tilt) in [("amish", -3.5), ("asian_american", 1.0), ("yankee", 0.0)] {
            attainment.cultures.push(CultureTilt {
                culture: culture.into(),
                country: Some(tag("USA")),
                tilt,
            });
        }
        let provinces = [
            province(1, "usa_x", 1_000_000, &[("amish", 1.0)]),
            province(2, "usa_x", 1_000_000, &[("asian_american", 1.0)]),
            province(3, "usa_x", 1_000_000, &[("yankee", 1.0)]),
        ];
        let shares = attainment.start_shares(&provinces);
        let (amish, asian, yankee) = (shares[&1], shares[&2], shares[&3]);
        // Most Amish adults never finished high school; most Asian Americans hold a degree.
        assert!(amish[0] > 0.6, "{amish:?}");
        assert!(degrees(&asian) / 0.80 > 0.5, "{asian:?}");
        assert!(degrees(&amish) < 0.05);
        assert!(amish[0] > yankee[0] && yankee[0] > asian[0]);
        assert!(degrees(&asian) > degrees(&yankee) && degrees(&yankee) > degrees(&amish));
    }

    #[test]
    fn a_mixed_province_is_the_mix_of_its_peoples() {
        let mut attainment = world();
        attainment.cultures.push(CultureTilt {
            culture: "amish".into(),
            country: None,
            tilt: -3.0,
        });
        let alone = province(1, "usa_x", 1_000_000, &[("amish", 1.0)]);
        let other = province(2, "usa_x", 1_000_000, &[("yankee", 1.0)]);
        let mixed = province(3, "usa_x", 1_000_000, &[("amish", 0.5), ("yankee", 0.5)]);
        let shares = attainment.start_shares(&[alone, other, mixed]);
        let halfway = (degrees(&shares[&1]) + degrees(&shares[&2])) / 2.0;
        assert!((degrees(&shares[&3]) - halfway).abs() < 0.02);
    }

    #[test]
    fn a_big_city_is_more_schooled_than_the_countryside_around_it() {
        let attainment = world();
        let provinces = [
            province(1, "usa_x", 12_000_000, &[("yankee", 1.0)]),
            province(2, "usa_x", 300_000, &[("yankee", 1.0)]),
            province(3, "usa_x", 300_000, &[("yankee", 1.0)]),
            province(4, "usa_x", 20_000, &[("yankee", 1.0)]),
        ];
        let shares = attainment.start_shares(&provinces);
        assert!(degrees(&shares[&1]) > degrees(&shares[&2]));
        assert!(degrees(&shares[&2]) > degrees(&shares[&4]));
        assert!(shares[&1][0] < shares[&4][0]);
    }

    #[test]
    fn a_place_with_a_known_share_of_degrees_is_calibrated_to_it() {
        let mut attainment = world();
        attainment.places.push(Place {
            place: "usa_west_virginia".into(),
            tertiary: 0.20,
        });
        attainment.places.push(Place {
            place: "usa_massachusetts".into(),
            tertiary: 0.43,
        });
        let mut provinces = Vec::new();
        for (state, first) in [
            ("usa_west_virginia", 1),
            ("usa_massachusetts", 11),
            ("usa_ohio", 21),
        ] {
            for k in 0..4 {
                provinces.push(province(
                    first + k,
                    state,
                    200_000 * u64::from(k + 1),
                    &[("yankee", 1.0)],
                ));
            }
        }
        let shares = attainment.start_shares(&provinces);
        let of = |ids: std::ops::Range<u32>| -> f64 {
            let (mut sum, mut weight) = (0.0, 0.0);
            for p in provinces.iter().filter(|p| ids.contains(&p.province)) {
                sum += p.population as f64 * degrees(&shares[&p.province]) / 0.80;
                weight += p.population as f64;
            }
            sum / weight
        };
        assert!((of(1..5) - 0.20).abs() < 0.005, "{}", of(1..5));
        assert!((of(11..15) - 0.43).abs() < 0.005, "{}", of(11..15));
        // A state with no figure of its own is the rest of the country: the national figure.
        assert!((of(21..25) - 0.32).abs() < 0.005, "{}", of(21..25));
    }

    #[test]
    fn a_named_province_beats_its_state() {
        let mut attainment = world();
        attainment.places.push(Place {
            place: "usa_new_york".into(),
            tertiary: 0.36,
        });
        attainment.places.push(Place {
            place: "Manhattan".into(),
            tertiary: 0.62,
        });
        let mut manhattan = province(1, "usa_new_york", 1_600_000, &[("yankee", 1.0)]);
        manhattan.name = "Manhattan".into();
        let upstate = province(2, "usa_new_york", 300_000, &[("yankee", 1.0)]);
        let shares = attainment.start_shares(&[manhattan, upstate]);
        assert!((degrees(&shares[&1]) / 0.80 - 0.62).abs() < 0.005);
        assert!((degrees(&shares[&2]) / 0.80 - 0.36).abs() < 0.005);
    }

    #[test]
    fn a_tilt_that_names_a_country_beats_one_that_names_none() {
        let mut attainment = world();
        attainment.cultures.push(CultureTilt {
            culture: "x".into(),
            country: None,
            tilt: -1.0,
        });
        attainment.cultures.push(CultureTilt {
            culture: "x".into(),
            country: Some(tag("USA")),
            tilt: 2.0,
        });
        assert_eq!(attainment.tilt_of("x", tag("USA")), 2.0);
        assert_eq!(attainment.tilt_of("x", tag("CAN")), -1.0);
        assert_eq!(attainment.tilt_of("nobody", tag("USA")), 0.0);
    }

    #[test]
    fn a_country_without_figures_is_schooled_according_to_how_developed_it_is() {
        let mut attainment = Attainment::default();
        attainment.development.insert(tag("AAA"), 0.0);
        attainment.development.insert(tag("BBB"), 0.5);
        attainment.development.insert(tag("CCC"), 1.0);
        let (poor, middle, rich) = (
            attainment.base_for(tag("AAA")),
            attainment.base_for(tag("BBB")),
            attainment.base_for(tag("CCC")),
        );
        assert!(poor.secondary < middle.secondary && middle.secondary < rich.secondary);
        assert!(poor.tertiary < middle.tertiary && middle.tertiary < rich.tertiary);
        for base in [poor, middle, rich] {
            assert!(base.secondary > base.tertiary && base.tertiary > base.advanced);
            assert!(base.advanced > 0.0 && base.adults > 0.5 && base.adults < 1.0);
        }
        assert!(rich.secondary > 0.8 && poor.secondary < 0.2);
    }
}
