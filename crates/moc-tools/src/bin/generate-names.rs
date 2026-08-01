//! Names every province after its largest city, and records the handful whose
//! name was different at the grand campaign's start.
//!
//! `generate-map` gives a province a placeholder name — `Pennsylvania 5` — for
//! the same reason the province boundaries themselves are a placeholder: there
//! is no dataset of 30,000 city-sized administrative names to draw on, so
//! something has to stand in until the map is hand-painted. This tool does
//! better than a placeholder without hand-painting anything: it resolves the
//! populated-places layer against the province raster exactly the way
//! `generate-population` does, and names each province after whichever city
//! landed inside it with the largest population. A province with no listed
//! city keeps its placeholder name, because there is nothing truer to call it.
//!
//! Two corrections sit on top of that:
//!
//! - **Common names.** A handful of cities are catalogued under a name nobody
//!   uses — [`COMMON_NAME_OVERRIDES`] — because Natural Earth's `NAME` field is
//!   an official or legal name rather than the one people actually say.
//! - **Historical names.** [`HISTORICAL_RENAMES`] is a curated list of cities
//!   that were called something else in 1836, written to `historical_names.csv`
//!   for the game to read at scenario start. It is necessarily incomplete —
//!   nobody has published the 1836 name of every settlement on Earth — and
//!   grows by hand as more are checked.
//!
//! Two different cities can share a name — several dozen American towns are
//! called Springfield — so after naming, any collision is disambiguated by
//! appending the province's state, and failing that a number.
//!
//! ```text
//! ./tools/fetch-map-data.sh --with-places
//! cargo run --release --bin generate-names -- \
//!     --places ne_10m_populated_places.geojson \
//!     --map assets/map
//! ```

use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use moc_map::names::HistoricalName;
use moc_map::{Hierarchy, ProvinceRaster, ProvinceRow, RegionRow, StateRow};
use moc_tools::{City, place, read_cities};

/// Cities catalogued under a name nobody uses.
///
/// The clearest case: Las Vegas's Strip, and almost the entire city as
/// visitors picture it, is unincorporated and is technically the community of
/// Paradise, Nevada — but every player who has ever heard of Nevada has heard
/// of Las Vegas, and nobody has heard of Paradise. Keys are the raw `NAME`
/// field from the populated-places layer.
const COMMON_NAME_OVERRIDES: &[(&str, &str)] = &[("Paradise", "Las Vegas")];

/// Cities whose name at the start of the grand campaign, 1 January 1836,
/// differed from the one on the map today.
///
/// Curated by hand, not derived: no dataset gives the 1836 name of every
/// settlement on Earth, so this covers only the renamings that are widely
/// documented and unambiguous — a national capital changing name at a known
/// date, mostly. A province absent here is not confirmed to have kept its
/// modern name in 1836; it simply has not been checked yet. Extending this
/// list is the way to check one.
///
/// Keys are the resolved modern display name (after [`COMMON_NAME_OVERRIDES`]
/// has already been applied), so a rename here always matches what actually
/// ends up in `provinces.csv`.
const HISTORICAL_RENAMES: &[(&str, &str)] = &[
    ("Istanbul", "Constantinople"),
    ("Oslo", "Christiania"),
    ("Tokyo", "Edo"),
    ("Ho Chi Minh City", "Saigon"),
    ("Yangon", "Rangoon"),
    ("Chennai", "Madras"),
    ("Mumbai", "Bombay"),
    ("Kolkata", "Calcutta"),
    ("Beijing", "Peking"),
    ("Guangzhou", "Canton"),
    ("Xiamen", "Amoy"),
    ("Nanjing", "Nanking"),
    ("Ankara", "Angora"),
    ("Bratislava", "Pressburg"),
    ("Ljubljana", "Laibach"),
    ("Volgograd", "Tsaritsyn"),
    ("Jakarta", "Batavia"),
    ("Thiruvananthapuram", "Trivandrum"),
    ("Puducherry", "Pondicherry"),
    ("Kochi", "Cochin"),
    ("Varanasi", "Benares"),
];

struct Options {
    places: PathBuf,
    map: PathBuf,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            places: PathBuf::from("ne_10m_populated_places.geojson"),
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

    let cities = read_cities(&options.places)?;
    log::info!("{} settlements with a population figure", cities.len());

    let overrides: HashMap<&str, &str> = COMMON_NAME_OVERRIDES.iter().copied().collect();
    let renames: HashMap<&str, &str> = HISTORICAL_RENAMES.iter().copied().collect();

    let dominant = dominant_city_per_province(&cities, &raster, &hierarchy, &overrides);
    log::info!(
        "{} of {} provinces have a listed city",
        dominant.iter().filter(|c| c.is_some()).count(),
        hierarchy.provinces().len()
    );

    let (province_rows, state_rows, region_rows) = rebuild_definition_rows(&hierarchy);
    let mut province_rows = province_rows;
    let state_names: Vec<String> = hierarchy
        .provinces()
        .iter()
        .map(|province| hierarchy.state(province.state).unwrap().name.clone())
        .collect();

    // Which provinces need a `historical_names.csv` entry, keyed by index so
    // the disambiguating suffix can be attached to them below without a
    // colour round trip.
    let mut historic_index: HashMap<usize, String> = HashMap::new();
    for (index, base_name) in dominant.iter().enumerate() {
        let Some(base_name) = base_name else { continue };
        province_rows[index].name = base_name.clone();
        if let Some(&historic_name) = renames.get(base_name.as_str()) {
            historic_index.insert(index, historic_name.to_owned());
        }
    }

    let renamed = disambiguate(&mut province_rows, &state_names);
    log::info!("{renamed} province names needed disambiguation");

    // A disambiguated modern name must carry its suffix into the historical
    // entry too, or "Constantinople" and "Istanbul (Fatih)" would name the same
    // province two different ways depending on the scenario.
    let mut historic: Vec<HistoricalName> = historic_index
        .into_iter()
        .map(|(index, mut name)| {
            let base = dominant[index]
                .as_deref()
                .expect("historic entries only come from a dominant city");
            if let Some(suffix) = province_rows[index].name.strip_prefix(base) {
                name.push_str(suffix);
            }
            HistoricalName {
                color: province_rows[index].color,
                year: 1836,
                name,
            }
        })
        .collect();

    moc_map::write_definitions(&options.map, &province_rows, &state_rows, &region_rows)
        .context("writing the renamed province definitions")?;

    let names_path = options.map.join(moc_map::names::HISTORICAL_NAMES_FILE);
    historic.sort_by(|a, b| a.color.key().cmp(&b.color.key()).then(a.year.cmp(&b.year)));
    moc_map::names::write(&names_path, &historic)
        .with_context(|| format!("writing {}", names_path.display()))?;

    log::info!(
        "wrote {} province names and {} historical overrides to {}",
        province_rows.len(),
        historic.len(),
        options.map.display()
    );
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
            "--map" => options.map = PathBuf::from(value()?),
            "--help" | "-h" => {
                println!("generate-names --places <places.geojson> --map <dir>");
                std::process::exit(0);
            }
            other => bail!("unrecognised argument `{other}`"),
        }
    }
    Ok(options)
}

/// The largest city landing in each province, common-name corrected.
///
/// `None` for a province no listed settlement falls in, which keeps its
/// placeholder name rather than being forced into a name it has no claim to.
fn dominant_city_per_province(
    cities: &[City],
    raster: &ProvinceRaster,
    hierarchy: &Hierarchy,
    overrides: &HashMap<&str, &str>,
) -> Vec<Option<String>> {
    let mut best: Vec<Option<(f64, &str)>> = vec![None; hierarchy.provinces().len()];
    for city in cities {
        let Some(id) = place(city, raster, hierarchy) else {
            continue;
        };
        let slot = &mut best[id.index()];
        if slot.is_none_or(|(population, _)| city.population > population) {
            *slot = Some((city.population, city.name.as_str()));
        }
    }
    best.into_iter()
        .map(|entry| entry.map(|(_, name)| overrides.get(name).copied().unwrap_or(name).to_owned()))
        .collect()
}

/// Rebuilds the three definition row sets from an already-assembled
/// hierarchy, faithfully — same order, same content — so that renaming
/// provinces does not also reshuffle or rewrite the states and regions files.
fn rebuild_definition_rows(
    hierarchy: &Hierarchy,
) -> (Vec<ProvinceRow>, Vec<StateRow>, Vec<RegionRow>) {
    let region_rows = hierarchy
        .regions()
        .iter()
        .map(|region| RegionRow {
            key: region.key.clone(),
            name: region.name.clone(),
            continent: region.continent.key().to_owned(),
        })
        .collect();

    let state_rows = hierarchy
        .states()
        .iter()
        .map(|state| StateRow {
            key: state.key.clone(),
            name: state.name.clone(),
            region: hierarchy
                .region(state.region)
                .expect("a state's region always resolves")
                .key
                .clone(),
            country: state.country.clone(),
        })
        .collect();

    let province_rows = hierarchy
        .provinces()
        .iter()
        .map(|province| ProvinceRow {
            color: province.color,
            name: province.name.clone(),
            state: hierarchy
                .state(province.state)
                .expect("a province's state always resolves")
                .key
                .clone(),
            is_water: province.is_water,
        })
        .collect();

    (province_rows, state_rows, region_rows)
}

/// Appends a disambiguating suffix to any province name used more than once.
///
/// Tried in two passes: first the province's state, which resolves the common
/// case of two identically named towns in different states of the same
/// country; then, for the rare case two provinces of the *same* state still
/// collide, a running count. Returns how many rows were touched.
fn disambiguate(rows: &mut [ProvinceRow], state_names: &[String]) -> usize {
    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, row) in rows.iter().enumerate() {
        by_name.entry(row.name.clone()).or_default().push(index);
    }

    let mut touched = 0;
    for indices in by_name.values() {
        if indices.len() < 2 {
            continue;
        }
        for &index in indices {
            rows[index].name = format!("{} ({})", rows[index].name, state_names[index]);
            touched += 1;
        }
    }

    let mut seen: HashMap<String, u32> = HashMap::new();
    for row in rows.iter_mut() {
        let count = seen.entry(row.name.clone()).or_insert(0);
        *count += 1;
        if *count > 1 {
            row.name = format!("{} ({})", row.name, *count);
        }
    }
    touched
}
