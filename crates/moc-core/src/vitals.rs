//! Births and deaths by age: how many children a woman has, how likely a person is to die at each age, and
//! what moves them.
//!
//! People are held in five-year age bands, 0-4 up to 80 and over ([`BANDS`]), and a week of births and deaths
//! is worked out band by band, so a young country and an old one behave differently and a baby boom comes of
//! age. Where the numbers come from:
//!
//! - **Deaths** follow the Siler model of mortality ([`Siler`]): the sum of an infant hazard that falls
//!   fast, a constant, and an old-age hazard that rises steeply. A country's *life expectancy* picks out one
//!   curve from a ladder fitted to the real relationship between life expectancy, child mortality and adult
//!   mortality ([`Vitals::death_rates`]). Medicine moves the life expectancy
//!   ([`Vitals::medicine_years`]).
//! - **Births** come from the women of 15 to 49, in the proportions of one standard pattern of childbearing, at
//!   a *total fertility rate*: children a woman has over her life. A country starts at its real rate, and
//!   [`Vitals::fertility_factor`] moves it with the circumstances of the people: more schooling, fewer children.
//!
//! The starting figures, 2016's, are in `assets/economy/demography_countries.csv`; how they came to be and
//! what each part of the model stands in for is in `docs/population-growth.md`.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Mutex;

use crate::economy::{EconomyError, csv_reader, field};

/// Five-year age bands: 0-4, 5-9, ... 75-79, and 80 and over.
pub const BANDS: usize = 17;
/// Years in a band.
pub const BAND_YEARS: f64 = 5.0;
/// The first band of childbearing age, 15-19.
pub const FIRST_FERTILE_BAND: usize = 3;
/// How many bands a woman has children in: 15-19 up to 45-49.
pub const FERTILE_BANDS: usize = 7;

/// A number for each age band.
pub type Ages = [f64; BANDS];

pub const DEMOGRAPHY_FILE: &str = "demography.csv";
pub const MORTALITY_FILE: &str = "mortality.csv";
pub const MEDICINE_FILE: &str = "medicine.csv";
pub const COUNTRIES_FILE: &str = "demography_countries.csv";

/// The Siler model of mortality: deaths a year per person alive at age `x` are
/// `a1 e^(-b1 x) + a2 + a3 e^(b3 x)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Siler {
    pub a1: f64,
    pub b1: f64,
    pub a2: f64,
    pub a3: f64,
    pub b3: f64,
}

/// Steps per year when the survival curve is integrated.
const STEPS_PER_YEAR: usize = 4;
/// The age past which nobody is counted alive.
const OLDEST: usize = 120;

impl Siler {
    /// The hazard summed from birth to age `x`.
    pub fn cumulative_hazard(&self, x: f64) -> f64 {
        self.a1 / self.b1 * (1.0 - (-self.b1 * x).exp())
            + self.a2 * x
            + self.a3 / self.b3 * ((self.b3 * x).exp() - 1.0)
    }

    /// The share of a birth cohort alive at age `x`.
    pub fn survival(&self, x: f64) -> f64 {
        (-self.cumulative_hazard(x)).exp()
    }

    /// The survival curve every quarter year from birth to 120.
    fn curve(&self) -> Vec<f64> {
        (0..=OLDEST * STEPS_PER_YEAR)
            .map(|step| self.survival(step as f64 / STEPS_PER_YEAR as f64))
            .collect()
    }

    /// Years a newborn can expect to live.
    pub fn life_expectancy(&self) -> f64 {
        integrate(&self.curve(), 0, OLDEST * STEPS_PER_YEAR)
    }

    /// The chance a child dies before five.
    pub fn under_five(&self) -> f64 {
        1.0 - self.survival(5.0)
    }

    /// The chance a fifteen-year-old dies before sixty.
    pub fn adult_mortality(&self) -> f64 {
        1.0 - self.survival(60.0) / self.survival(15.0)
    }

    /// Deaths a year per person, in each age band, in a population that has lived under this curve long
    /// enough to be in balance with it: the people who die in a band over the years its survivors spend in it.
    ///
    /// The oldest band is the people alive at 80 over the years they have left.
    pub fn band_rates(&self) -> Ages {
        let survival = self.curve();
        let per_band = STEPS_PER_YEAR * BAND_YEARS as usize;
        let mut rates = [0.0; BANDS];
        for (band, rate) in rates.iter_mut().enumerate() {
            let from = band * per_band;
            let to = if band + 1 == BANDS {
                OLDEST * STEPS_PER_YEAR
            } else {
                from + per_band
            };
            let years = integrate(&survival, from, to);
            let died = survival[from] - if band + 1 == BANDS { 0.0 } else { survival[to] };
            *rate = if years > 0.0 { died / years } else { 0.0 };
        }
        rates
    }
}

/// The area under a survival curve between two steps, by the trapezium rule, in years.
fn integrate(curve: &[f64], from: usize, to: usize) -> f64 {
    let mut area = 0.0;
    for step in from..to {
        area += (curve[step] + curve[step + 1]) / 2.0;
    }
    area / STEPS_PER_YEAR as f64
}

/// One rung of the ladder of mortality curves: the curve for a life expectancy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rung {
    pub e0: f64,
    pub siler: Siler,
}

/// The age that half of a people are younger than, from their shares in each band, taking the people to be
/// spread evenly within a band. The oldest band is counted as ending at ninety.
pub fn median_age(ages: &Ages) -> f64 {
    let total: f64 = ages.iter().sum();
    if total <= 0.0 {
        return 0.0;
    }
    let mut below = 0.0;
    for (band, share) in ages.iter().enumerate() {
        let share = share / total;
        if below + share >= 0.5 {
            let width = if band + 1 == BANDS { 10.0 } else { BAND_YEARS };
            return band as f64 * BAND_YEARS + width * (0.5 - below) / share.max(f64::MIN_POSITIVE);
        }
        below += share;
    }
    90.0
}

/// A country's starting point.
#[derive(Debug, Clone, PartialEq)]
pub struct CountryVitals {
    /// Children a woman has over her life, in 2016.
    pub tfr: f64,
    /// Years a newborn can expect to live, in 2016.
    pub e0: f64,
    /// The share of the people in each age band, adding to one.
    pub ages: Ages,
    /// People who came to the country less people who left it, a year, per thousand of its people, as
    /// it stood in 2016. Negative where more leave than arrive; zero for a place with no figure.
    pub net: f64,
}

/// What the game knows about births and deaths: loaded from the catalogue's tables.
#[derive(Debug)]
pub struct Vitals {
    /// STAND-IN(sex-split): the same share of women at every age and in every country.
    female_share: f64,
    schooling_elasticity: f64,
    factor_min: f64,
    factor_max: f64,
    tfr_min: f64,
    tfr_max: f64,
    /// Years of schooling a person at each level has had in all, uneducated first.
    school_years: [f64; 4],
    /// The share of a woman's children born in each of her fertile bands.
    ///
    /// STAND-IN(fertility-pattern): one pattern of childbearing for every country and every year.
    pattern: [f64; FERTILE_BANDS],
    ladder: Vec<Rung>,
    countries: HashMap<String, CountryVitals>,
    /// Years of life expectancy each medical technology adds.
    medicine: BTreeMap<String, f64>,
    /// Death rates already worked out, by life expectancy in hundredths of a year.
    cache: Mutex<HashMap<i64, Ages>>,
}

impl Clone for Vitals {
    fn clone(&self) -> Self {
        Self {
            female_share: self.female_share,
            schooling_elasticity: self.schooling_elasticity,
            factor_min: self.factor_min,
            factor_max: self.factor_max,
            tfr_min: self.tfr_min,
            tfr_max: self.tfr_max,
            school_years: self.school_years,
            pattern: self.pattern,
            ladder: self.ladder.clone(),
            countries: self.countries.clone(),
            medicine: self.medicine.clone(),
            cache: Mutex::new(HashMap::new()),
        }
    }
}

impl Vitals {
    /// Reads the tables from an economy directory. `None` if the directory carries no demography at all, so a
    /// catalogue without it still loads.
    pub fn load(directory: &Path) -> Result<Option<Vitals>, EconomyError> {
        let countries_path = directory.join(COUNTRIES_FILE);
        if !countries_path.exists() {
            return Ok(None);
        }
        let settings = read_settings(&directory.join(DEMOGRAPHY_FILE))?;
        let ladder = read_ladder(&directory.join(MORTALITY_FILE))?;
        let countries = read_countries(&countries_path)?;
        let medicine = read_medicine(&directory.join(MEDICINE_FILE))?;
        if !countries.contains_key("WLD") {
            return Err(malformed(
                &countries_path,
                0,
                "the world (`WLD`) is needed, as the fallback",
            ));
        }
        let get = |key: &str| settings.get(key).copied().unwrap_or(0.0);
        let mut pattern = [0.0; FERTILE_BANDS];
        for (index, slot) in pattern.iter_mut().enumerate() {
            *slot = get(&format!("pattern_{}", 15 + 5 * index));
        }
        if (pattern.iter().sum::<f64>() - 1.0).abs() > 1e-6 {
            return Err(malformed(
                &directory.join(DEMOGRAPHY_FILE),
                0,
                "the `pattern_` shares must add to one",
            ));
        }
        Ok(Some(Vitals {
            female_share: get("female_share"),
            schooling_elasticity: get("fertility_schooling_elasticity"),
            factor_min: get("fertility_factor_min"),
            factor_max: get("fertility_factor_max"),
            tfr_min: get("tfr_min"),
            tfr_max: get("tfr_max"),
            school_years: [
                0.0,
                get("years_high_school"),
                get("years_college"),
                get("years_university"),
            ],
            pattern,
            ladder,
            countries,
            medicine,
            cache: Mutex::new(HashMap::new()),
        }))
    }

    /// A country's starting point, or the world's if it has none of its own.
    pub fn country(&self, tag: &str) -> &CountryVitals {
        self.countries
            .get(tag)
            .or_else(|| self.countries.get("WLD"))
            .expect("the world is always present")
    }

    /// The Siler curve for a life expectancy: found by search along the ladder of rungs, so the curve's own
    /// life expectancy is the one asked for. Outside the ladder it is held to the nearest end.
    pub fn curve_for(&self, e0: f64) -> Siler {
        let (low, high) = (self.ladder[0].e0, self.ladder[self.ladder.len() - 1].e0);
        let target = e0.clamp(low, high);
        let (mut lo, mut hi) = (low, high);
        for _ in 0..48 {
            let mid = (lo + hi) / 2.0;
            if self.at(mid).life_expectancy() < target {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        self.at((lo + hi) / 2.0)
    }

    /// The curve at a position along the ladder, its parameters interpolated between the two nearest rungs:
    /// the three scales in logarithms, since they change by orders of magnitude.
    fn at(&self, position: f64) -> Siler {
        let ladder = &self.ladder;
        let index = ladder
            .windows(2)
            .position(|pair| position <= pair[1].e0)
            .unwrap_or(ladder.len() - 2);
        let (a, b) = (&ladder[index], &ladder[index + 1]);
        let share = ((position - a.e0) / (b.e0 - a.e0)).clamp(0.0, 1.0);
        let log = |x: f64, y: f64| (x.ln() * (1.0 - share) + y.ln() * share).exp();
        Siler {
            a1: log(a.siler.a1, b.siler.a1),
            b1: a.siler.b1,
            a2: log(a.siler.a2, b.siler.a2),
            a3: log(a.siler.a3, b.siler.a3),
            b3: a.siler.b3 * (1.0 - share) + b.siler.b3 * share,
        }
    }

    /// Deaths a year per person in each age band, for a life expectancy.
    pub fn death_rates(&self, e0: f64) -> Ages {
        let key = (e0 * 100.0).round() as i64;
        if let Some(rates) = self.cache.lock().expect("cache").get(&key) {
            return *rates;
        }
        let rates = self.curve_for(key as f64 / 100.0).band_rates();
        self.cache.lock().expect("cache").insert(key, rates);
        rates
    }

    /// Births a year, for these people at a total fertility rate. Children are born to the women of 15 to 49,
    /// each band in its proportion of the lifetime's births.
    pub fn births_per_year(&self, people: &Ages, tfr: f64) -> f64 {
        (0..FERTILE_BANDS)
            .map(|index| {
                people[FIRST_FERTILE_BAND + index] * self.female_share * tfr * self.pattern[index]
                    / BAND_YEARS
            })
            .sum()
    }

    /// The years of schooling an average person has had, from the share of people at each level.
    pub fn schooling_years(&self, share: [f64; 4]) -> f64 {
        share
            .iter()
            .zip(self.school_years)
            .map(|(share, years)| share * years)
            .sum()
    }

    /// How much a change in schooling changes fertility, as a multiple: less schooling than the starting
    /// figure, more children. Held between the limits the table sets.
    ///
    /// STAND-IN(fertility-drivers): schooling is the only circumstance that moves fertility, and it stands for
    /// all of them. See docs/population-growth.md.
    pub fn fertility_factor(&self, years: f64, anchor: f64) -> f64 {
        (-self.schooling_elasticity * (years - anchor))
            .exp()
            .clamp(self.factor_min, self.factor_max)
    }

    /// Keeps a fertility rate between the fewest and most children a woman may have.
    pub fn bounded_tfr(&self, tfr: f64) -> f64 {
        tfr.clamp(self.tfr_min, self.tfr_max)
    }

    /// Years of life expectancy the medical technologies among `techs` add, by their keys.
    pub fn medicine_years<'a>(&self, techs: impl IntoIterator<Item = &'a str>) -> f64 {
        techs
            .into_iter()
            .filter_map(|key| self.medicine.get(key))
            .sum()
    }

    /// The technologies that add to life expectancy, and by how much.
    pub fn medicine(&self) -> &BTreeMap<String, f64> {
        &self.medicine
    }

    /// The people of a country at the start, in each band, if there were `people` of them.
    pub fn starting_ages(&self, tag: &str) -> Ages {
        self.country(tag).ages
    }
}

fn malformed(path: &Path, line: u64, problem: &str) -> EconomyError {
    EconomyError::Malformed {
        path: path.to_owned(),
        line,
        problem: problem.to_owned(),
    }
}

fn number(path: &Path, line: u64, raw: &str) -> Result<f64, EconomyError> {
    raw.parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or_else(|| malformed(path, line, &format!("`{raw}` is not a number")))
}

const SETTINGS: [&str; 15] = [
    "female_share",
    "fertility_schooling_elasticity",
    "fertility_factor_min",
    "fertility_factor_max",
    "tfr_min",
    "tfr_max",
    "years_high_school",
    "years_college",
    "years_university",
    "pattern_15",
    "pattern_20",
    "pattern_25",
    "pattern_30",
    "pattern_35",
    "pattern_40",
];

fn read_settings(path: &Path) -> Result<HashMap<String, f64>, EconomyError> {
    let mut settings = HashMap::new();
    let mut reader = csv_reader(path)?;
    for (index, record) in reader.records().enumerate() {
        let line = index as u64 + 2;
        let record = record.map_err(|source| EconomyError::Csv {
            path: path.to_owned(),
            source,
        })?;
        let key = field(&record, 0);
        if key.is_empty() {
            continue;
        }
        settings.insert(key.to_owned(), number(path, line, field(&record, 1))?);
    }
    for key in SETTINGS.iter().chain(&["pattern_45"]) {
        if !settings.contains_key(*key) {
            return Err(malformed(path, 0, &format!("`{key}` is needed")));
        }
    }
    Ok(settings)
}

fn read_ladder(path: &Path) -> Result<Vec<Rung>, EconomyError> {
    let mut ladder: Vec<Rung> = Vec::new();
    let mut reader = csv_reader(path)?;
    for (index, record) in reader.records().enumerate() {
        let line = index as u64 + 2;
        let record = record.map_err(|source| EconomyError::Csv {
            path: path.to_owned(),
            source,
        })?;
        if field(&record, 0).is_empty() {
            continue;
        }
        let value = |column: usize| number(path, line, field(&record, column));
        let rung = Rung {
            e0: value(0)?,
            siler: Siler {
                a1: value(1)?,
                b1: value(2)?,
                a2: value(3)?,
                a3: value(4)?,
                b3: value(5)?,
            },
        };
        let positive = [
            rung.siler.a1,
            rung.siler.b1,
            rung.siler.a2,
            rung.siler.a3,
            rung.siler.b3,
        ];
        if positive.iter().any(|x| *x <= 0.0) {
            return Err(malformed(path, line, "every parameter is above zero"));
        }
        if ladder.last().is_some_and(|last| last.e0 >= rung.e0) {
            return Err(malformed(
                path,
                line,
                "the rows run from the lowest life expectancy up",
            ));
        }
        ladder.push(rung);
    }
    if ladder.len() < 2 {
        return Err(malformed(path, 0, "at least two rows are needed"));
    }
    Ok(ladder)
}

fn read_countries(path: &Path) -> Result<HashMap<String, CountryVitals>, EconomyError> {
    let mut countries = HashMap::new();
    let mut reader = csv_reader(path)?;
    for (index, record) in reader.records().enumerate() {
        let line = index as u64 + 2;
        let record = record.map_err(|source| EconomyError::Csv {
            path: path.to_owned(),
            source,
        })?;
        let tag = field(&record, 0);
        if tag.is_empty() {
            continue;
        }
        let tfr = number(path, line, field(&record, 1))?;
        let e0 = number(path, line, field(&record, 2))?;
        let mut ages = [0.0; BANDS];
        for (band, slot) in ages.iter_mut().enumerate() {
            *slot = number(path, line, field(&record, 3 + band))?;
        }
        let total: f64 = ages.iter().sum();
        if !(95.0..=105.0).contains(&total) {
            return Err(malformed(
                path,
                line,
                "the age shares are per cent and add to a hundred",
            ));
        }
        ages = ages.map(|share| share / total);
        // The net migration follows the age bands. A file without the column has none.
        let net = match field(&record, 3 + BANDS) {
            "" => 0.0,
            raw => number(path, line, raw)?,
        };
        countries.insert(tag.to_owned(), CountryVitals { tfr, e0, ages, net });
    }
    Ok(countries)
}

fn read_medicine(path: &Path) -> Result<BTreeMap<String, f64>, EconomyError> {
    let mut medicine = BTreeMap::new();
    if !path.exists() {
        return Ok(medicine);
    }
    let mut reader = csv_reader(path)?;
    for (index, record) in reader.records().enumerate() {
        let line = index as u64 + 2;
        let record = record.map_err(|source| EconomyError::Csv {
            path: path.to_owned(),
            source,
        })?;
        let tech = field(&record, 0);
        if tech.is_empty() {
            continue;
        }
        medicine.insert(tech.to_owned(), number(path, line, field(&record, 1))?);
    }
    Ok(medicine)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vitals() -> Vitals {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/economy");
        Vitals::load(&assets)
            .expect("the shipped demography must load")
            .expect("the shipped catalogue has demography")
    }

    /// A population with the age structure of a country, and what its births and deaths come to a year, as
    /// crude rates per thousand.
    fn crude_rates(vitals: &Vitals, tag: &str) -> (f64, f64) {
        let country = vitals.country(tag);
        let births = vitals.births_per_year(&country.ages, country.tfr);
        let rates = vitals.death_rates(country.e0);
        let deaths: f64 = country
            .ages
            .iter()
            .zip(rates)
            .map(|(share, rate)| share * rate)
            .sum();
        (births * 1000.0, deaths * 1000.0)
    }

    #[test]
    fn every_life_expectancy_gets_its_own_curve() {
        let vitals = vitals();
        for e0 in [36.0, 45.0, 52.2, 60.0, 69.7, 72.19, 78.5, 83.98, 88.0] {
            let found = vitals.curve_for(e0).life_expectancy();
            assert!(
                (found - e0).abs() < 0.01,
                "asked for {e0}, curve gives {found}"
            );
        }
    }

    #[test]
    fn longer_lives_mean_fewer_deaths_at_every_age() {
        let vitals = vitals();
        let mut last = vitals.death_rates(40.0);
        for e0 in [50.0, 60.0, 70.0, 80.0, 85.0] {
            let now = vitals.death_rates(e0);
            for band in 0..BANDS {
                assert!(
                    now[band] < last[band],
                    "at e0 {e0}, band {band}: {} is not below {}",
                    now[band],
                    last[band]
                );
            }
            last = now;
        }
    }

    #[test]
    fn the_curves_match_what_the_countries_of_2016_show() {
        let vitals = vitals();
        // Life expectancy, the chance a child dies before five and the chance a fifteen-year-old dies before
        // sixty, against the relationship among countries in 2016: Nigeria 52 years, 100 and 0.35; India 70,
        // 35 and 0.19; Japan 84, 3 and 0.05.
        let (nigeria, india, japan) = (
            vitals.curve_for(52.0),
            vitals.curve_for(70.0),
            vitals.curve_for(84.0),
        );
        assert!(
            (0.10..0.16).contains(&nigeria.under_five()),
            "{}",
            nigeria.under_five()
        );
        assert!(
            (0.30..0.45).contains(&nigeria.adult_mortality()),
            "{}",
            nigeria.adult_mortality()
        );
        assert!(
            (0.020..0.040).contains(&india.under_five()),
            "{}",
            india.under_five()
        );
        assert!(
            (0.15..0.22).contains(&india.adult_mortality()),
            "{}",
            india.adult_mortality()
        );
        assert!(
            (0.001..0.005).contains(&japan.under_five()),
            "{}",
            japan.under_five()
        );
        assert!(
            (0.03..0.07).contains(&japan.adult_mortality()),
            "{}",
            japan.adult_mortality()
        );
    }

    #[test]
    fn the_starting_rates_are_close_to_the_real_ones() {
        let vitals = vitals();
        // Births and deaths a year per thousand people, as the World Bank gives them for 2016.
        for (tag, births, deaths) in [
            ("USA", 12.0, 8.5),
            ("NGA", 38.9, 11.5),
            ("JPN", 7.8, 10.7),
            ("IND", 19.5, 7.3),
            ("CHN", 12.9, 7.1),
            ("NER", 47.0, 9.5),
            ("DEU", 9.4, 11.3),
            ("BRA", 14.0, 6.2),
        ] {
            let (found_births, found_deaths) = crude_rates(&vitals, tag);
            assert!(
                (found_births - births).abs() <= births * 0.15 + 1.0,
                "{tag}: births {found_births:.1} a thousand, real {births}"
            );
            assert!(
                (found_deaths - deaths).abs() <= deaths * 0.25 + 1.0,
                "{tag}: deaths {found_deaths:.1} a thousand, real {deaths}"
            );
        }
    }

    #[test]
    fn a_young_country_grows_and_an_old_one_shrinks() {
        let vitals = vitals();
        let growth = |tag: &str| {
            let (births, deaths) = crude_rates(&vitals, tag);
            (births - deaths) / 10.0
        };
        assert!(growth("NGA") > 2.0, "Nigeria {:+.2}%", growth("NGA"));
        assert!(growth("NER") > 3.0, "Niger {:+.2}%", growth("NER"));
        assert!(growth("JPN") < -0.1, "Japan {:+.2}%", growth("JPN"));
        assert!(growth("DEU") < 0.1, "Germany {:+.2}%", growth("DEU"));
    }

    #[test]
    fn less_schooling_means_more_children_and_the_change_is_bounded() {
        let vitals = vitals();
        let (none, some, much) = (
            vitals.schooling_years([1.0, 0.0, 0.0, 0.0]),
            vitals.schooling_years([0.3, 0.5, 0.15, 0.05]),
            vitals.schooling_years([0.0, 0.0, 0.0, 1.0]),
        );
        assert_eq!(none, 0.0);
        assert!(some > none && some < much);
        // At the starting figure nothing changes; below it fertility rises, above it falls.
        assert!((vitals.fertility_factor(some, some) - 1.0).abs() < 1e-12);
        assert!(vitals.fertility_factor(some - 2.0, some) > 1.0);
        assert!(vitals.fertility_factor(some + 2.0, some) < 1.0);
        // However far schooling goes, the factor stays within the table's limits.
        assert_eq!(vitals.fertility_factor(1000.0, 0.0), 0.6);
        assert_eq!(vitals.fertility_factor(-1000.0, 0.0), 1.6);
        assert_eq!(vitals.bounded_tfr(0.1), 0.7);
        assert_eq!(vitals.bounded_tfr(20.0), 8.5);
    }

    #[test]
    fn medicine_adds_up_by_technology() {
        let vitals = vitals();
        assert_eq!(vitals.medicine_years([]), 0.0);
        let sanitation = vitals.medicine_years(["public_sanitation"]);
        assert!(sanitation > 3.0);
        let both = vitals.medicine_years(["public_sanitation", "antibiotics", "not_a_technology"]);
        assert!((both - sanitation - vitals.medicine_years(["antibiotics"])).abs() < 1e-12);
    }

    #[test]
    fn every_stand_in_in_the_code_is_in_the_docs_and_the_other_way_round() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let docs = std::fs::read_to_string(root.join("../../docs/population-growth.md"))
            .expect("the population docs");
        let mut in_code = std::collections::BTreeSet::new();
        for entry in std::fs::read_dir(root.join("src")).expect("the source") {
            let path = entry.expect("entry").path();
            if path.extension().is_some_and(|extension| extension == "rs") {
                let text = std::fs::read_to_string(&path).expect("a source file");
                // The marker is built here so that this test does not find itself.
                let marker = format!("{}{}", "STAND", "-IN(");
                for part in text.split(marker.as_str()).skip(1) {
                    if let Some(name) = part.split(')').next() {
                        in_code.insert(name.to_owned());
                    }
                }
            }
        }
        // The tags in the docs are the names in the table's first column.
        let in_docs: std::collections::BTreeSet<String> = docs
            .lines()
            .filter_map(|line| line.strip_prefix("| `"))
            .filter_map(|line| line.split('`').next())
            .map(str::to_owned)
            .collect();
        assert!(in_code.len() >= 8, "stand-ins found in code: {in_code:?}");
        for name in &in_code {
            assert!(
                in_docs.contains(name),
                "`{name}` is a stand-in in the code and not in docs/population-growth.md"
            );
        }
        for name in &in_docs {
            assert!(
                in_code.contains(name),
                "`{name}` is in docs/population-growth.md and no code is tagged with it"
            );
        }
    }

    /// Prints the starting births, deaths and natural increase of some countries:
    /// `cargo test -p moc-core --lib print_the_starting_rates -- --ignored --nocapture`.
    #[test]
    #[ignore = "a report, not a check"]
    fn print_the_starting_rates() {
        let vitals = vitals();
        for tag in [
            "NER", "NGA", "ETH", "EGY", "IND", "BRA", "USA", "CHN", "RUS", "DEU", "ITA", "JPN",
            "KOR",
        ] {
            let (births, deaths) = crude_rates(&vitals, tag);
            let country = vitals.country(tag);
            println!(
                "{tag}: {:.2} children, lives to {:.1}, births {births:.1}, deaths {deaths:.1}, grows {:+.2}% a year",
                country.tfr,
                country.e0,
                (births - deaths) / 10.0
            );
        }
    }

    #[test]
    fn a_country_with_no_figures_of_its_own_is_the_world() {
        let vitals = vitals();
        assert_eq!(vitals.country("ZZZ"), vitals.country("WLD"));
        let ages = vitals.starting_ages("NGA");
        assert!((ages.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        assert!(ages[0] > ages[16] * 10.0, "Nigeria is young");
    }
}
