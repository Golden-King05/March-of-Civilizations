//! Generates what each state can farm and how much land it has to farm with.
//!
//! Climate is a geographic fact, so it is sampled per *province* — every
//! province centroid takes the Köppen class of the nearest grid point. Fields
//! and pastures are built against a *state's* pool of productive land, so the
//! per-province answers are rolled up into one per-state row here, once, at
//! generation time. The game then reads a table and runs no climate model at
//! all.
//!
//! Rolling up is a union rather than a vote: a state grows a crop if any of its
//! provinces can. A state spanning a coast and a mountain range really can farm
//! both, and taking only the dominant climate would lose whichever half was
//! smaller.
//!
//! ```text
//! climate_crops.csv    30 climates × what grows and grazes  (authored)
//! species_range.csv    species tied to a continent          (authored)
//!         ↓  generate-resources
//! state_crops.csv      3,782 states × what they can farm    (generated)
//! ```
//!
//! `state_crops.csv` is meant to be edited. It is the file the game reads, so
//! correcting one state is a one-line change — and correcting every state that
//! shares a climate is a one-line change to `climate_crops.csv` followed by a
//! regeneration.
//!
//! ```text
//! ./tools/fetch-map-data.sh --with-climate
//! cargo run --release --bin generate-resources -- \
//!     --climate Koeppen-Geiger-ASCII.txt --assets assets
//! ```

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use moc_map::{Continent, Hierarchy, ProvinceId, ProvinceRaster};

/// Spacing of the Köppen grid, in degrees.
const GRID_STEP: f64 = 0.5;

/// Share of a state's area a climate must cover before it contributes crops.
///
/// The roll-up is a union, because a state spanning a coast and a mountain
/// range really can farm both halves. Left unbounded, though, one small
/// province of mild weather hands its whole state that weather's entire crop
/// list — which is how Alaska ends up growing grapes off a sliver of oceanic
/// panhandle. A climate has to be a real part of the state, not merely present
/// in it.
const CLIMATE_SHARE_THRESHOLD: f64 = 0.10;

/// One climate's rules.
struct ClimateRule {
    name: String,
    arable: f64,
    crops: Vec<String>,
    pastures: Vec<String>,
}

struct Options {
    climate: PathBuf,
    assets: PathBuf,
}

impl Options {
    fn parse() -> Result<Self> {
        let mut options = Options {
            climate: PathBuf::from("Koeppen-Geiger-ASCII.txt"),
            assets: PathBuf::from("assets"),
        };
        let mut arguments = std::env::args().skip(1);
        while let Some(flag) = arguments.next() {
            let mut value = || {
                arguments
                    .next()
                    .map(PathBuf::from)
                    .with_context(|| format!("`{flag}` needs a path after it"))
            };
            match flag.as_str() {
                "--climate" => options.climate = value()?,
                "--assets" => options.assets = value()?,
                other => bail!("unrecognised argument `{other}`"),
            }
        }
        Ok(options)
    }
}

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let options = Options::parse()?;
    let map = options.assets.join(moc_map::MAP_DIRECTORY);
    let economy = options.assets.join("economy");

    // The catalogue is the authority on what a crop is, so every name in the
    // authored files is checked against it rather than trusted.
    let catalogue =
        moc_core::Catalogue::load(&options.assets).context("loading the goods catalogue")?;

    let rules = read_climate_rules(&economy.join("climate_crops.csv"), &catalogue)?;
    let ranges = read_species_range(&economy.join("species_range.csv"), &catalogue)?;
    let grid = read_climate_grid(&options.climate)?;

    let hierarchy = moc_map::load_hierarchy(&map).context("loading the map hierarchy")?;
    let raster = ProvinceRaster::load(&map.join("provinces.png"), &hierarchy)
        .context("loading the province raster")?;

    let province_climate = classify_provinces(&hierarchy, &raster, &grid);
    write_state_crops(
        &map.join("state_crops.csv"),
        &hierarchy,
        &raster,
        &province_climate,
        &rules,
        &ranges,
    )?;
    Ok(())
}

/// Reads the authored climate rules, checking every crop against the catalogue.
fn read_climate_rules(
    path: &Path,
    catalogue: &moc_core::Catalogue,
) -> Result<HashMap<String, ClimateRule>> {
    let mut reader = csv_reader(path)?;
    let mut rules = HashMap::new();

    for (index, record) in reader.records().enumerate() {
        let line = index + 2;
        let record = record?;
        let climate = field(&record, 0);
        if climate.is_empty() {
            continue;
        }
        let arable: f64 = field(&record, 2).parse().with_context(|| {
            format!(
                "{} line {line}: `{}` is not a number",
                path.display(),
                field(&record, 2)
            )
        })?;
        if !(0.0..=1.0).contains(&arable) {
            bail!(
                "{} line {line}: arable {arable} is outside 0.0 to 1.0",
                path.display()
            );
        }

        let check = |column: usize, what: &str| -> Result<Vec<String>> {
            let mut names = Vec::new();
            for name in field(&record, column).split_whitespace() {
                // An unknown name here is a typo that would otherwise become a
                // crop nobody can ever plant, discovered months later.
                if catalogue.by_key(name).is_none() {
                    bail!(
                        "{} line {line}: `{name}` is not a good ({what} of {climate})",
                        path.display()
                    );
                }
                names.push(name.to_owned());
            }
            Ok(names)
        };
        let crops = check(3, "crop")?;
        let pastures = check(4, "pasture")?;

        rules.insert(
            climate.to_owned(),
            ClimateRule {
                name: field(&record, 1).to_owned(),
                arable,
                crops,
                pastures,
            },
        );
    }
    let barren: Vec<&str> = rules
        .values()
        .filter(|rule| rule.crops.is_empty() && rule.pastures.is_empty())
        .map(|rule| rule.name.as_str())
        .collect();
    log::info!(
        "read {} climate rules from {}{}",
        rules.len(),
        path.display(),
        if barren.is_empty() {
            String::new()
        } else {
            format!(" ({} supports nothing at all)", barren.join(", "))
        }
    );
    Ok(rules)
}

/// Reads the continent restrictions.
fn read_species_range(
    path: &Path,
    catalogue: &moc_core::Catalogue,
) -> Result<HashMap<String, HashSet<Continent>>> {
    let mut reader = csv_reader(path)?;
    let mut ranges: HashMap<String, HashSet<Continent>> = HashMap::new();

    for (index, record) in reader.records().enumerate() {
        let line = index + 2;
        let record = record?;
        let good = field(&record, 0);
        if good.is_empty() {
            continue;
        }
        if catalogue.by_key(good).is_none() {
            bail!("{} line {line}: `{good}` is not a good", path.display());
        }
        let mut continents = HashSet::new();
        for key in field(&record, 1).split_whitespace() {
            let continent = Continent::from_key(key).with_context(|| {
                format!("{} line {line}: `{key}` is not a continent", path.display())
            })?;
            continents.insert(continent);
        }
        if continents.is_empty() {
            bail!(
                "{} line {line}: `{good}` lists no continents, so it could never \
                 appear anywhere; remove the row instead",
                path.display()
            );
        }
        ranges.insert(good.to_owned(), continents);
    }
    log::info!("read {} range restrictions", ranges.len());
    Ok(ranges)
}

/// Reads the Köppen table into a lookup keyed by half-degree cell.
fn read_climate_grid(path: &Path) -> Result<HashMap<(i32, i32), String>> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("reading the climate table {}", path.display()))?;
    let mut grid = HashMap::new();

    for line in text.lines().skip(1) {
        let mut parts = line.split_whitespace();
        let (Some(lat), Some(lon), Some(class)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let (Ok(lat), Ok(lon)) = (lat.parse::<f64>(), lon.parse::<f64>()) else {
            continue;
        };
        grid.insert((cell(lat), cell(lon)), class.to_owned());
    }
    if grid.is_empty() {
        bail!("{} contained no climate points", path.display());
    }
    log::info!("read {} climate grid points", grid.len());
    Ok(grid)
}

/// The grid cell a coordinate falls in.
fn cell(degrees: f64) -> i32 {
    (degrees / GRID_STEP).floor() as i32
}

/// The climate of every province, by its centre of mass.
///
/// The grid is land-only and half a degree coarse, so a small island or a
/// narrow coastal province can easily fall in a cell the table never sampled.
/// Those spiral outward to the nearest classified cell rather than being left
/// blank, because a province with no climate could farm nothing at all.
fn classify_provinces(
    hierarchy: &Hierarchy,
    raster: &ProvinceRaster,
    grid: &HashMap<(i32, i32), String>,
) -> Vec<Option<String>> {
    let mut climates = vec![None; hierarchy.provinces().len()];
    let (mut direct, mut snapped, mut missing) = (0usize, 0usize, 0usize);

    for province in hierarchy.provinces() {
        let Some(shape) = raster.shape(province.id) else {
            missing += 1;
            continue;
        };
        let [lon, lat] = shape.center;
        let (x, y) = (cell(f64::from(lon)), cell(f64::from(lat)));

        if let Some(class) = grid.get(&(y, x)) {
            climates[province.id.index()] = Some(class.clone());
            direct += 1;
            continue;
        }
        // Search outward before giving up. The radius is generous because the
        // grid is land-only: an oceanic island can sit hundreds of kilometres
        // from the nearest classified cell, and Bermuda taking its climate
        // from the Carolinas is a far better answer than Bermuda being unable
        // to grow anything at all.
        let mut found = None;
        'search: for radius in 1i32..=40 {
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    if dx.abs() != radius && dy.abs() != radius {
                        continue;
                    }
                    if let Some(class) = grid.get(&(y + dy, x + dx)) {
                        found = Some(class.clone());
                        break 'search;
                    }
                }
            }
        }
        if found.is_some() {
            snapped += 1;
        } else {
            missing += 1;
        }
        climates[province.id.index()] = found;
    }

    log::info!(
        "classified {direct} provinces directly, {snapped} by nearest cell, {missing} unresolved"
    );
    climates
}

/// Writes the per-state table: what each state can farm, and its arable share.
fn write_state_crops(
    path: &Path,
    hierarchy: &Hierarchy,
    raster: &ProvinceRaster,
    province_climate: &[Option<String>],
    rules: &HashMap<String, ClimateRule>,
    ranges: &HashMap<String, HashSet<Continent>>,
) -> Result<()> {
    let mut writer = csv::Writer::from_path(path)?;
    writer.write_record(["state", "climate", "arable", "crops", "pastures"])?;

    let mut unknown_climates: BTreeSet<String> = BTreeSet::new();
    let (mut with_crops, mut barren) = (0usize, 0usize);

    for state in hierarchy.states() {
        let provinces = hierarchy.provinces_of_state(state.id);
        let continent = provinces
            .first()
            .and_then(|&id| hierarchy.continent_of_province(id));

        let (mut arable_area, mut total_area) = (0.0f64, 0.0f64);
        let mut crops: BTreeSet<&str> = BTreeSet::new();
        let mut pastures: BTreeSet<&str> = BTreeSet::new();
        let mut climates: BTreeSet<&str> = BTreeSet::new();

        // First pass: how much of the state each climate actually covers.
        // Arable share is weighted by area throughout, so a state that is nine
        // parts desert and one part river valley reads as mostly desert.
        let mut area_by_climate: HashMap<&str, f64> = HashMap::new();
        for &province in provinces {
            let Some(class) = province_climate[province.index()].as_deref() else {
                continue;
            };
            let Some(rule) = rules.get(class) else {
                unknown_climates.insert(class.to_owned());
                continue;
            };
            let area = province_area(raster, province);
            total_area += area;
            arable_area += area * rule.arable;
            *area_by_climate.entry(class).or_default() += area;
        }

        // Second pass: only climates covering a real share of the state get to
        // say what it farms. A state with one climate always qualifies, however
        // small it is, since that climate is the whole of it.
        let allowed = |good: &str| match ranges.get(good) {
            Some(allowed) => continent.is_some_and(|c| allowed.contains(&c)),
            None => true,
        };
        for (class, area) in &area_by_climate {
            let share = if total_area > 0.0 {
                area / total_area
            } else {
                0.0
            };
            if area_by_climate.len() > 1 && share < CLIMATE_SHARE_THRESHOLD {
                continue;
            }
            let Some(rule) = rules.get(*class) else {
                continue;
            };
            climates.insert(class);
            crops.extend(rule.crops.iter().map(String::as_str).filter(|g| allowed(g)));
            pastures.extend(
                rule.pastures
                    .iter()
                    .map(String::as_str)
                    .filter(|g| allowed(g)),
            );
        }

        let arable = if total_area > 0.0 {
            arable_area / total_area
        } else {
            0.0
        };
        if crops.is_empty() && pastures.is_empty() {
            barren += 1;
        } else {
            with_crops += 1;
        }

        writer.write_record([
            state.key.clone(),
            climates.into_iter().collect::<Vec<_>>().join(" "),
            format!("{arable:.3}"),
            crops.into_iter().collect::<Vec<_>>().join(" "),
            pastures.into_iter().collect::<Vec<_>>().join(" "),
        ])?;
    }
    writer.flush()?;

    if !unknown_climates.is_empty() {
        bail!(
            "the climate table has no rule for: {}",
            unknown_climates.into_iter().collect::<Vec<_>>().join(", ")
        );
    }
    log::info!(
        "wrote {}: {with_crops} states can farm something, {barren} cannot",
        path.display()
    );
    Ok(())
}

/// A province's area in square kilometres.
///
/// Pixels are equal in longitude and latitude but not in area: the projection
/// is equirectangular, so a pixel at 60° north covers half the ground of one at
/// the equator. Without the cosine correction, Siberia and Canada would each
/// come out roughly twice the size they are.
fn province_area(raster: &ProvinceRaster, province: ProvinceId) -> f64 {
    const EQUATORIAL_KM_PER_DEGREE: f64 = 111.32;
    let Some(shape) = raster.shape(province) else {
        return 0.0;
    };
    let degrees_per_pixel = 360.0 / f64::from(raster.width());
    let latitude = f64::from(shape.center[1]).to_radians();
    let width_km = degrees_per_pixel * EQUATORIAL_KM_PER_DEGREE * latitude.cos().max(0.01);
    let height_km = degrees_per_pixel * EQUATORIAL_KM_PER_DEGREE;
    f64::from(shape.pixels) * width_km * height_km
}

fn csv_reader(path: &Path) -> Result<csv::Reader<std::fs::File>> {
    csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .comment(Some(b'#'))
        .flexible(true)
        .from_path(path)
        .with_context(|| format!("reading {}", path.display()))
}

fn field(record: &csv::StringRecord, index: usize) -> &str {
    record.get(index).unwrap_or_default().trim()
}
