//! Generates `population.csv`: a head-count for every province, at every
//! scenario start date.
//!
//! Population is the first simulation figure the map carries, and it belongs on
//! provinces, because every tier above a province is defined as a collection of
//! provinces — a state's population is the sum of its provinces' and is never
//! stored anywhere else.
//!
//! No dataset gives population per province for 30,000 provinces of our own
//! invention, so it is derived from things that *are* published:
//!
//! 1. **A national total.** For the modern scenario, Natural Earth's `POP_EST`.
//!    For 1836, `population_1836.csv` in the map directory, authored by hand
//!    from the historical demography and meant to be argued with.
//! 2. **Where inside the country people are.** Natural Earth's populated-places
//!    layer: 7,342 geolocated settlements with population figures. Each is
//!    resolved to a province through the province raster, exactly the way a
//!    click is, so the weighting follows the artwork and re-derives itself when
//!    the artwork is repainted.
//! 3. **How much habitable land each province has.** Its area, corrected for
//!    the latitude distortion of the raster and damped by how near the nearest
//!    settlement is. See [`habitability`].
//!
//! The distribution runs in two stages — country to state, then state to
//! province — rather than straight from country to province. A single stage
//! would hand a country's whole interior to whichever provinces happen to
//! contain a listed city and give the rest nothing.
//!
//! ```text
//! ./tools/fetch-map-data.sh --with-places
//! cargo run --release --bin generate-population -- \
//!     --places ne_10m_populated_places.geojson \
//!     --admin0 assets/map/ne_10m_admin_0_countries.geojson \
//!     --map assets/map
//! ```

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use moc_map::{Continent, Hierarchy, ProvinceId, ProvinceRaster, StateId};
use rayon::prelude::*;

/// Which scenario a column is being built for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Era {
    /// 1836: pre-industrial, about nine tenths rural.
    Historic,
    /// 2016: the present day, and majority urban.
    Modern,
}

impl Era {
    /// What a settlement of a given size counts for in this era.
    fn city_weight(self, population: f64) -> f64 {
        match self {
            Era::Historic => population.powf(HISTORIC_CITY_EXPONENT),
            Era::Modern => population,
        }
    }
}

/// How much a city's size counts towards its province's share, in 1836.
///
/// A modern city's size is a poor guide to its size two centuries ago: the
/// urban hierarchy was far flatter, and today's largest cities are exactly the
/// ones that grew most in between. Raising each figure to this power compresses
/// the range — a 20-million city outweighs a 20-thousand town 12-fold rather
/// than 1000-fold — which is closer to 1836 without pretending to know more.
const HISTORIC_CITY_EXPONENT: f64 = 0.85;

/// The share of the historical distribution that follows cities rather than
/// habitable land.
///
/// In 1836 the world was roughly nine tenths rural, so most people are placed
/// by land. The city term is not dropped, because a city is still evidence that
/// its surroundings were worth living in.
const HISTORIC_CITY_WEIGHT: f64 = 0.25;

/// Bounds on the modern city weight, which is otherwise derived rather than
/// chosen — see [`modern_city_weight`].
const MODERN_CITY_WEIGHT_RANGE: (f64, f64) = (0.15, 0.85);

/// The distance, in kilometres, at which a settlement counts half as much
/// towards the land around it being settled.
///
/// The falloff is the fourth power of distance, which is steep on purpose: a
/// gentler curve lets Tokyo, five thousand kilometres away, be the dominant
/// influence on a province in Siberia. At this radius a city 200 km off counts
/// half, 400 km off counts a seventeenth, and 2,000 km off counts a ten
/// thousandth — which is to say, not at all.
const SETTLEMENT_RADIUS_KM: f64 = 200.0;

/// How far, in pixels, a city may be nudged to land in a province of its own
/// country.
///
/// Natural Earth's coastlines and its city coordinates come from different
/// compilations, so a port sometimes falls a pixel or two out to sea, or over a
/// border. Snapping is bounded so a genuinely mislocated city is dropped rather
/// than dragged into the wrong country.
const SNAP_RADIUS: i32 = 12;

/// Kilometres per degree of latitude.
const KM_PER_DEGREE: f64 = 111.32;

struct Options {
    places: PathBuf,
    admin0: PathBuf,
    map: PathBuf,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            places: PathBuf::from("ne_10m_populated_places.geojson"),
            admin0: PathBuf::from("assets/map/ne_10m_admin_0_countries.geojson"),
            map: PathBuf::from("assets/map"),
        }
    }
}

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let options = parse_arguments()?;

    let hierarchy = moc_map::load_hierarchy(&options.map)
        .with_context(|| format!("loading the map definitions in {}", options.map.display()))?;
    let image = options.map.join(moc_map::definitions::PROVINCE_IMAGE);
    let raster = ProvinceRaster::load(&image, &hierarchy)
        .with_context(|| format!("loading {}", image.display()))?;

    let counts = hierarchy.counts();
    log::info!(
        "map: {} provinces in {} states",
        counts.provinces,
        counts.states
    );

    let modern_totals = read_modern_totals(&options.admin0)?;
    log::info!("modern totals for {} countries", modern_totals.len());

    let historic_path = options.map.join(moc_map::population::HISTORIC_TOTALS_FILE);
    let authored = read_authored(&historic_path, &hierarchy)?;
    log::info!(
        "1836: {} national totals summing to {}, and {} sub-national corrections",
        authored.countries.len(),
        authored.countries.values().sum::<u64>(),
        authored.overrides.len()
    );

    let cities = read_cities(&options.places)?;
    log::info!("{} settlements with a population figure", cities.len());

    let weights = CityWeights::assign(&cities, &raster, &hierarchy);
    log::info!(
        "{} settlements landed in a province, {} could not be placed",
        weights.placed,
        weights.dropped
    );

    let historic_totals = fill_missing_historic(&hierarchy, &modern_totals, authored.countries);

    let modern = distribute(
        &hierarchy,
        &habitable_area(&raster, &hierarchy, &cities, Era::Modern),
        &weights.modern,
        &modern_totals,
        &HashMap::new(),
        Era::Modern,
    );
    let historic = distribute(
        &hierarchy,
        &habitable_area(&raster, &hierarchy, &cities, Era::Historic),
        &weights.historic,
        &historic_totals,
        &authored.overrides,
        Era::Historic,
    );

    let out = options.map.join(moc_map::population::POPULATION_FILE);
    moc_map::population::write(&out, &hierarchy, &[(1836, &historic), (2016, &modern)])
        .with_context(|| format!("writing {}", out.display()))?;

    log::info!(
        "wrote {}: world population {} in 1836, {} in 2016",
        out.display(),
        historic.iter().map(|&p| u64::from(p)).sum::<u64>(),
        modern.iter().map(|&p| u64::from(p)).sum::<u64>(),
    );
    report(&hierarchy, &historic, &modern);
    Ok(())
}

fn parse_arguments() -> Result<Options> {
    let mut options = Options::default();
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        let mut value = || {
            arguments
                .next()
                .ok_or_else(|| anyhow::anyhow!("`{argument}` needs a value"))
        };
        match argument.as_str() {
            "--places" => options.places = PathBuf::from(value()?),
            "--admin0" => options.admin0 = PathBuf::from(value()?),
            "--map" => options.map = PathBuf::from(value()?),
            "--help" | "-h" => {
                println!(
                    "generate-population --places <places.geojson> --admin0 <admin0.geojson> --map <dir>"
                );
                std::process::exit(0);
            }
            other => bail!("unrecognised argument `{other}`"),
        }
    }
    Ok(options)
}

// --- Inputs ------------------------------------------------------------------

struct City {
    country: String,
    lon: f32,
    lat: f32,
    population: f64,
}

/// Reads the populated-places layer.
///
/// `POP_MAX` is the metropolitan figure and `POP_MIN` the city-proper one. The
/// larger is used because a province is a region rather than a municipality, so
/// the suburbs belong in it too.
fn read_cities(path: &Path) -> Result<Vec<City>> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("reading the populated places layer {}", path.display()))?;
    let document: serde_json::Value = serde_json::from_str(&text)?;
    let features = document["features"]
        .as_array()
        .context("the populated places file has no `features` array")?;

    let mut cities = Vec::with_capacity(features.len());
    for feature in features {
        let properties = &feature["properties"];
        let population = properties["POP_MAX"]
            .as_f64()
            .or_else(|| properties["POP_MIN"].as_f64())
            .unwrap_or(0.0);
        if population <= 0.0 {
            continue;
        }
        let coordinates = &feature["geometry"]["coordinates"];
        let (Some(lon), Some(lat)) = (coordinates[0].as_f64(), coordinates[1].as_f64()) else {
            continue;
        };
        cities.push(City {
            country: properties["ADM0_A3"].as_str().unwrap_or("").to_owned(),
            lon: lon as f32,
            lat: lat as f32,
            population,
        });
    }
    Ok(cities)
}

/// Reads present-day national totals from Natural Earth's admin-0 layer.
fn read_modern_totals(path: &Path) -> Result<HashMap<String, u64>> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("reading the admin-0 layer {}", path.display()))?;
    let document: serde_json::Value = serde_json::from_str(&text)?;
    let features = document["features"]
        .as_array()
        .context("the admin-0 file has no `features` array")?;

    let mut totals = HashMap::new();
    for feature in features {
        let properties = &feature["properties"];
        let Some(code) = properties["ADM0_A3"].as_str() else {
            continue;
        };
        let population = properties["POP_EST"].as_f64().unwrap_or(0.0);
        if population <= 0.0 {
            continue;
        }
        // A country can appear as several features; they add up to the country.
        *totals.entry(code.to_owned()).or_insert(0) += population as u64;
    }
    Ok(totals)
}

/// The hand-authored 1836 figures, split by which tier each names.
#[derive(Default)]
struct Authored {
    /// Keyed by country code: the total for the whole country.
    countries: HashMap<String, u64>,
    /// Keyed by region or state key: a figure carved out of the country total,
    /// for the places where two centuries of internal migration make the
    /// modern distribution actively misleading.
    overrides: HashMap<String, u64>,
}

/// Reads `population_1836.csv`, sorting each row by the tier its key names.
///
/// A row may name a country, a region or a state. Country rows set the total;
/// region and state rows carve a share out of it, and whatever is left is
/// spread over the rest of the country. That is what lets the United States be
/// authored as a national figure *and* have five sixths of its people put east
/// of the Mississippi where they belong, without anyone authoring 3,782 states.
fn read_authored(path: &Path, hierarchy: &Hierarchy) -> Result<Authored> {
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .comment(Some(b'#'))
        .flexible(true)
        .from_path(path)
        .with_context(|| format!("reading {}", path.display()))?;

    let countries: std::collections::HashSet<&str> = hierarchy.countries().into_iter().collect();
    let regions: std::collections::HashSet<&str> = hierarchy
        .regions()
        .iter()
        .map(|region| region.key.as_str())
        .collect();
    let states: std::collections::HashSet<&str> = hierarchy
        .states()
        .iter()
        .map(|state| state.key.as_str())
        .collect();

    let mut authored = Authored::default();
    let mut unknown = Vec::new();
    for (index, record) in reader.records().enumerate() {
        let record = record?;
        let (Some(key), Some(population)) = (record.get(0), record.get(1)) else {
            continue;
        };
        if key.is_empty() {
            continue;
        }
        let population: u64 = population.parse().with_context(|| {
            format!(
                "{}: `{population}` on data row {} is not a whole number",
                path.display(),
                index + 1
            )
        })?;

        // Most specific first, so a state named the same as a country would
        // still be read as the state.
        if states.contains(key) || regions.contains(key) {
            authored.overrides.insert(key.to_owned(), population);
        } else if countries.contains(key) {
            authored.countries.insert(key.to_owned(), population);
        } else {
            // A country in the table that the map does not have — most of them
            // microstates folded into a neighbour's state by the generator.
            authored.countries.insert(key.to_owned(), population);
            unknown.push(key.to_owned());
        }
    }

    if !unknown.is_empty() {
        log::debug!(
            "{} authored countries have no state on the map: {}",
            unknown.len(),
            unknown.join(" ")
        );
    }
    Ok(authored)
}

// --- Deriving weights --------------------------------------------------------

/// Per-province habitable area, in units proportional to real surface area.
///
/// Two corrections are applied to a raw pixel count. The raster is
/// equirectangular, so a pixel's ground area falls off with the cosine of its
/// latitude; ignoring that would make one Nunavut province the size of a
/// continent. And land is weighted by [`habitability`], because area alone
/// says the Sahara should hold as many people as the Nile.
///
/// Water provinces get no area, and therefore no population.
fn habitable_area(
    raster: &ProvinceRaster,
    hierarchy: &Hierarchy,
    cities: &[City],
    era: Era,
) -> Vec<f64> {
    hierarchy
        .provinces()
        .par_iter()
        .map(|province| {
            if province.is_water {
                return 0.0;
            }
            let Some(shape) = raster.shape(province.id) else {
                return 0.0;
            };
            let (lon, lat) = (f64::from(shape.center[0]), f64::from(shape.center[1]));
            let ground = f64::from(shape.pixels) * lat.to_radians().cos().max(0.0);
            ground * settledness(lon, lat, cities, era)
        })
        .collect()
}

/// How settled the country around a point is, as a smoothed density of the
/// listed settlements near it.
///
/// This is the correction that stops empty land swallowing a country's
/// population, and it has to weigh settlements rather than merely count them.
/// Distance to the nearest town alone still gives Indonesian Papua a quarter of
/// Indonesia — Papua has towns; what it does not have is Java's thirty cities
/// within a day's travel of each other. Summing the settlements near a point,
/// each faded out by distance, measures that difference directly, and it
/// measures it for the countryside as much as for the towns, because rural
/// population is dense exactly where urban population is.
///
/// For 1836 the settlement figures are compressed first, so the field describes
/// how thickly a place is settled rather than how large its largest city grew
/// by 2015.
fn settledness(lon: f64, lat: f64, cities: &[City], era: Era) -> f64 {
    let scale = lat.to_radians().cos().max(0.05);
    let radius_squared = SETTLEMENT_RADIUS_KM * SETTLEMENT_RADIUS_KM;
    let mut total = 0.0;
    for city in cities {
        // Equirectangular distance rather than a great circle: over the few
        // hundred kilometres that matter here the difference is far below the
        // accuracy of anything else in this file, and it is a great deal
        // cheaper across 220 million pairs.
        let dy = (lat - f64::from(city.lat)) * KM_PER_DEGREE;
        // Wrap the shorter way around the date line.
        let mut dlon = (lon - f64::from(city.lon)).abs();
        if dlon > 180.0 {
            dlon = 360.0 - dlon;
        }
        let dx = dlon * scale * KM_PER_DEGREE;
        let falloff = (dx * dx + dy * dy) / radius_squared;
        total += era.city_weight(city.population) / (1.0 + falloff * falloff);
    }
    total
}

/// City population summed into provinces, in two flavours.
struct CityWeights {
    /// Straight sums, for the modern scenario.
    modern: Vec<f64>,
    /// Compressed sums, for 1836. See [`HISTORIC_CITY_EXPONENT`].
    historic: Vec<f64>,
    placed: usize,
    dropped: usize,
}

impl CityWeights {
    fn assign(cities: &[City], raster: &ProvinceRaster, hierarchy: &Hierarchy) -> Self {
        let mut modern = vec![0.0; hierarchy.provinces().len()];
        let mut historic = vec![0.0; hierarchy.provinces().len()];
        let (mut placed, mut dropped) = (0, 0);

        for city in cities {
            match place(city, raster, hierarchy) {
                Some(id) => {
                    modern[id.index()] += Era::Modern.city_weight(city.population);
                    historic[id.index()] += Era::Historic.city_weight(city.population);
                    placed += 1;
                }
                None => dropped += 1,
            }
        }
        Self {
            modern,
            historic,
            placed,
            dropped,
        }
    }
}

/// Resolves a city to a province, preferring one in the city's own country.
fn place(city: &City, raster: &ProvinceRaster, hierarchy: &Hierarchy) -> Option<ProvinceId> {
    let country_of = |id: ProvinceId| -> Option<&str> {
        let province = hierarchy.province(id)?;
        if province.is_water {
            return None;
        }
        hierarchy.state(province.state)?.country.as_deref()
    };

    let direct = raster.at_world(city.lon, city.lat);
    if let Some(id) = direct
        && country_of(id) == Some(city.country.as_str())
    {
        return Some(id);
    }

    // Spiral outward for a nearby province of the right country: a port whose
    // coordinates fall just offshore, or just across a border.
    let (x, y) = raster.world_to_pixel(city.lon, city.lat)?;
    let mut fallback = direct.filter(|&id| country_of(id).is_some());
    for radius in 1..=SNAP_RADIUS {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                // Only the ring just added, not the filled square again.
                if dx.abs() != radius && dy.abs() != radius {
                    continue;
                }
                let (Ok(sx), Ok(sy)) = (u32::try_from(x as i32 + dx), u32::try_from(y as i32 + dy))
                else {
                    continue;
                };
                let Some(id) = raster.at_pixel(sx, sy) else {
                    continue;
                };
                match country_of(id) {
                    Some(country) if country == city.country => return Some(id),
                    Some(_) => fallback = fallback.or(Some(id)),
                    None => {}
                }
            }
        }
    }
    // Better in a neighbouring country than nowhere: the alternative is losing
    // the city's people from the world entirely.
    fallback
}

// --- Filling the gaps in the 1836 table --------------------------------------

/// Estimates 1836 totals for countries the authored table does not list.
///
/// The estimate is the country's modern population scaled by the median ratio
/// of 1836 to modern population among the countries that *are* listed on the
/// same continent. Growth since 1836 varies enormously by region — Europe grew
/// about fourfold, Africa about twentyfold — so a single world-wide ratio would
/// be far worse than a continental one, and a continental one is still only
/// good enough for the small territories that fall through.
fn fill_missing_historic(
    hierarchy: &Hierarchy,
    modern: &HashMap<String, u64>,
    mut historic: HashMap<String, u64>,
) -> HashMap<String, u64> {
    let continents = country_continents(hierarchy);

    // Ratios of the countries we do have a figure for, grouped by continent.
    let mut ratios: HashMap<Continent, Vec<f64>> = HashMap::new();
    for (country, &authored) in &historic {
        let (Some(&continent), Some(&now)) = (continents.get(country), modern.get(country)) else {
            continue;
        };
        if now > 0 && authored > 0 {
            ratios
                .entry(continent)
                .or_default()
                .push(authored as f64 / now as f64);
        }
    }
    let medians: HashMap<Continent, f64> = ratios
        .into_iter()
        .map(|(continent, mut values)| {
            values.sort_by(f64::total_cmp);
            (continent, values[values.len() / 2])
        })
        .collect();

    // The world as a whole, for a continent with nothing authored at all.
    let mut all: Vec<f64> = medians.values().copied().collect();
    all.sort_by(f64::total_cmp);
    let world = all.get(all.len() / 2).copied().unwrap_or(0.15);

    let mut estimated = Vec::new();
    for (country, &continent) in &continents {
        if historic.contains_key(country) {
            continue;
        }
        let ratio = medians.get(&continent).copied().unwrap_or(world);
        let now = modern.get(country).copied().unwrap_or(0);
        let value = (now as f64 * ratio).round() as u64;
        historic.insert(country.clone(), value);
        estimated.push((country.clone(), value));
    }

    if !estimated.is_empty() {
        estimated.sort_by(|a, b| b.1.cmp(&a.1));
        let shown: Vec<String> = estimated
            .iter()
            .take(8)
            .map(|(code, value)| format!("{code} {value}"))
            .collect();
        log::info!(
            "1836 estimated for {} countries not in the table (largest: {})",
            estimated.len(),
            shown.join(", ")
        );
    }
    historic
}

/// The continent each country has most of its states on.
fn country_continents(hierarchy: &Hierarchy) -> HashMap<String, Continent> {
    let mut tally: HashMap<String, HashMap<Continent, usize>> = HashMap::new();
    for state in hierarchy.states() {
        let Some(country) = state.country.as_deref() else {
            continue;
        };
        let Some(region) = hierarchy.region(state.region) else {
            continue;
        };
        *tally
            .entry(country.to_owned())
            .or_default()
            .entry(region.continent)
            .or_default() += 1;
    }
    tally
        .into_iter()
        .filter_map(|(country, counts)| {
            counts
                .into_iter()
                // Ties broken by the continent's fixed order, so the result
                // does not depend on hash iteration order.
                .max_by_key(|&(continent, count)| (count, std::cmp::Reverse(continent)))
                .map(|(continent, _)| (country, continent))
        })
        .collect()
}

// --- Distribution ------------------------------------------------------------

/// How much of a country's modern population the listed cities account for.
///
/// This is derived rather than chosen, and it is the correction that keeps the
/// modern figures sane. The populated-places layer accounts for about 2.4 of
/// the world's 7.6 billion people, so treating city size as *the* distribution
/// hands every country's rural majority to whichever province holds its
/// capital — that is how a first attempt put a hundred million people in Delhi.
/// Weighting the city term by the share it genuinely covers, and putting the
/// rest on habitable land, is both more accurate and self-correcting when the
/// city list changes.
fn modern_city_weight(city_total: f64, country_total: u64) -> f64 {
    if country_total == 0 {
        return MODERN_CITY_WEIGHT_RANGE.0;
    }
    (city_total / country_total as f64)
        .clamp(MODERN_CITY_WEIGHT_RANGE.0, MODERN_CITY_WEIGHT_RANGE.1)
}

/// Spreads every country's total over its provinces, country to state to
/// province, honouring any sub-national figures that were authored by hand.
fn distribute(
    hierarchy: &Hierarchy,
    land: &[f64],
    city: &[f64],
    totals: &HashMap<String, u64>,
    overrides: &HashMap<String, u64>,
    era: Era,
) -> Vec<u32> {
    let mut population = vec![0u32; hierarchy.provinces().len()];

    for country in hierarchy.countries() {
        let states = hierarchy.states_of_country(country);
        let Some(&total) = totals.get(country) else {
            continue;
        };
        if total == 0 || states.is_empty() {
            continue;
        }

        let weight = match era {
            Era::Historic => HISTORIC_CITY_WEIGHT,
            Era::Modern => {
                let covered: f64 = states
                    .iter()
                    .map(|&id| sum(city, hierarchy, id))
                    .sum::<f64>();
                modern_city_weight(covered, total)
            }
        };

        // Group the country's states by the most specific hand-authored figure
        // covering them; everything unauthored shares the remainder.
        let mut groups: Vec<(Option<u64>, Vec<StateId>)> = Vec::new();
        let mut by_key: HashMap<&str, usize> = HashMap::new();
        let mut rest: Vec<StateId> = Vec::new();
        let mut carved = 0u64;
        for &id in states {
            let Some(state) = hierarchy.state(id) else {
                continue;
            };
            let region = hierarchy.region(state.region).map(|r| r.key.as_str());
            let key = [Some(state.key.as_str()), region]
                .into_iter()
                .flatten()
                .find(|key| overrides.contains_key(*key));
            match key {
                Some(key) => {
                    let slot = *by_key.entry(key).or_insert_with(|| {
                        carved += overrides[key];
                        groups.push((Some(overrides[key]), Vec::new()));
                        groups.len() - 1
                    });
                    groups[slot].1.push(id);
                }
                None => rest.push(id),
            }
        }

        if carved > total {
            log::warn!(
                "{country}: hand-authored sub-totals come to {carved}, more than the national {total}"
            );
        }
        let remainder = total.saturating_sub(carved);
        if !rest.is_empty() {
            groups.push((Some(remainder), rest));
        } else if remainder > 0 {
            log::warn!(
                "{country}: every part is authored, so {remainder} people from the national total have nowhere to go"
            );
        }

        for (figure, states) in groups {
            let Some(figure) = figure else { continue };
            spread(
                hierarchy,
                land,
                city,
                weight,
                figure,
                &states,
                &mut population,
            );
        }
    }
    population
}

/// Spreads one figure over a set of states, then over their provinces.
fn spread(
    hierarchy: &Hierarchy,
    land: &[f64],
    city: &[f64],
    weight: f64,
    total: u64,
    states: &[StateId],
    population: &mut [u32],
) {
    if total == 0 || states.is_empty() {
        return;
    }

    let state_land: Vec<f64> = states.iter().map(|&id| sum(land, hierarchy, id)).collect();
    let state_city: Vec<f64> = states.iter().map(|&id| sum(city, hierarchy, id)).collect();
    let by_state = apportion(total, &shares(&state_land, &state_city, weight));

    for (slot, &state) in states.iter().enumerate() {
        let allotted = by_state[slot];
        if allotted == 0 {
            continue;
        }
        let provinces = hierarchy.provinces_of_state(state);
        let province_land: Vec<f64> = provinces.iter().map(|&id| land[id.index()]).collect();
        let province_city: Vec<f64> = provinces.iter().map(|&id| city[id.index()]).collect();
        let share = shares(&province_land, &province_city, weight);
        for (&id, count) in provinces.iter().zip(apportion(allotted, &share)) {
            population[id.index()] = count.min(u64::from(u32::MAX)) as u32;
        }
    }
}

/// A state's total of some per-province quantity.
fn sum(values: &[f64], hierarchy: &Hierarchy, state: StateId) -> f64 {
    hierarchy
        .provinces_of_state(state)
        .iter()
        .map(|id| values[id.index()])
        .sum()
}

/// Blends habitable land and city weight into shares summing to one.
///
/// The two are blended rather than one being chosen because each fails alone.
/// Pure land puts a third of Russia's population in Siberia. Pure city weight
/// puts nobody at all in a state with no listed settlement, of which there are
/// many — 7,342 cities do not reach 3,782 states evenly.
fn shares(land: &[f64], city: &[f64], city_weight: f64) -> Vec<f64> {
    let land_total: f64 = land.iter().sum();
    let city_total: f64 = city.iter().sum();

    // Nowhere habitable and no cities: nowhere to put anybody.
    if land_total <= 0.0 && city_total <= 0.0 {
        return vec![0.0; land.len()];
    }

    let normalise = |values: &[f64], total: f64| -> Vec<f64> {
        if total > 0.0 {
            values.iter().map(|value| value / total).collect()
        } else {
            // With no land anywhere, an even split is the only honest answer.
            vec![1.0 / values.len() as f64; values.len()]
        }
    };
    let land_share = normalise(land, land_total);
    // With no city in the whole group the city term has no meaning, and land
    // carries the full weight rather than everything collapsing to zero.
    if city_total <= 0.0 {
        return land_share;
    }
    let city_share = normalise(city, city_total);

    (0..land.len())
        .map(|index| (1.0 - city_weight) * land_share[index] + city_weight * city_share[index])
        .collect()
}

/// Splits a whole number by shares so the parts add back to exactly the total.
///
/// Rounding each share independently loses or gains people — over 200 countries
/// and 30,000 provinces, enough to make the world total visibly wrong. The
/// largest-remainder method gives the leftover units to whoever was rounded
/// down hardest, which keeps the sum exact.
fn apportion(total: u64, shares: &[f64]) -> Vec<u64> {
    let sum: f64 = shares.iter().sum();
    if sum <= 0.0 {
        return vec![0; shares.len()];
    }

    let exact: Vec<f64> = shares
        .iter()
        .map(|share| share / sum * total as f64)
        .collect();
    let mut counts: Vec<u64> = exact.iter().map(|value| value.floor() as u64).collect();
    let assigned: u64 = counts.iter().sum();

    let mut order: Vec<usize> = (0..shares.len()).collect();
    order.sort_by(|&a, &b| {
        let remainder = |index: usize| exact[index] - exact[index].floor();
        remainder(b)
            .total_cmp(&remainder(a))
            // Ties by index, so the result does not depend on sort stability.
            .then(a.cmp(&b))
    });
    for index in order
        .into_iter()
        .take(total.saturating_sub(assigned) as usize)
    {
        counts[index] += 1;
    }
    counts
}

// --- Reporting ---------------------------------------------------------------

/// Prints the largest provinces and the continental totals, which is how an
/// obviously wrong distribution is caught by eye.
fn report(hierarchy: &Hierarchy, historic: &[u32], modern: &[u32]) {
    let mut largest: Vec<(u32, &str)> = modern
        .iter()
        .zip(hierarchy.provinces())
        .map(|(&count, province)| (count, province.name.as_str()))
        .collect();
    largest.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    log::info!("largest provinces in 2016:");
    for (count, name) in largest.iter().take(8) {
        log::info!("    {name}: {count}");
    }

    log::info!("continental totals, 1836 then 2016:");
    for continent in Continent::ALL {
        let provinces = hierarchy.provinces_of_continent(continent);
        let then: u64 = provinces
            .iter()
            .map(|id| u64::from(historic[id.index()]))
            .sum();
        let now: u64 = provinces
            .iter()
            .map(|id| u64::from(modern[id.index()]))
            .sum();
        log::info!("    {:>14}: {:>12} {:>12}", continent.name(), then, now);
    }
}
