//! Generates what each province can farm and how much land it has to farm with.
//!
//! Climate is a geographic fact, so it is sampled per *province* — every
//! province centroid takes the Köppen class of the nearest grid point — and
//! that answer stands for the province. Nothing is rolled up to the state:
//! the province is the unit the game's economy is built on, and a state is
//! only a label over its provinces.
//!
//! ```text
//! climate_crops.csv    30 climates × what grows, grazes and runs wild
//!                                                           (authored)
//! species_range.csv    species tied to a continent or a country (authored)
//! herds_kept.csv       animals a country keeps despite its climate (authored)
//!         ↓  generate-resources
//! province_farming.csv one row per province: what it can farm and hunt
//!                                                          (generated)
//! ```
//!
//! `province_farming.csv` is meant to be edited. It is the file the game
//! reads, so correcting one province is a one-line change — and correcting
//! every province that shares a climate is a one-line change to
//! `climate_crops.csv` followed by a regeneration.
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

/// Square kilometres of wilderness per unit of the hunting pool.
///
/// Five times the acreage a field unit asks for, because that is the honest
/// ratio: a hunting range feeds a fraction of what the same ground would feed
/// under the plough. Hunting posts are meant to be few, and this is what makes
/// them so. (A slot is a quarter of what it once was, and so is a hunting post:
/// see `Building::slot_share`.)
const KM2_PER_WILD_UNIT: f64 = 1_250.0;

/// Square kilometres of standing forest per unit of the lumber pool: a lumber camp's
/// worth. A forest province of ordinary size has a few; the Siberian and Amazonian ones
/// have hundreds, and a patch of woodland in a desert province, none.
const KM2_PER_FOREST_UNIT: f64 = 625.0;

/// One climate's rules.
struct ClimateRule {
    name: String,
    arable: f64,
    /// Fraction of the ground that is wilderness worth hunting. Not one minus
    /// `arable`: an ice cap is neither farmed nor hunted, and taiga is nearly
    /// all wilderness and full of game.
    wild: f64,
    /// Fraction of the ground that is standing forest.
    forest: f64,
    crops: Vec<String>,
    pastures: Vec<String>,
    game: Vec<String>,
}

/// Where one species is allowed to appear.
///
/// Both halves are optional and both are ANDed. Continents answer the common
/// case — llamas are American, yaks are Asian. Countries answer the endemic
/// one, where a continent is far too coarse: the dodo was on Mauritius and
/// nowhere else on Earth, and "Africa" would hand it to the Congo.
#[derive(Default)]
struct SpeciesRange {
    continents: HashSet<Continent>,
    countries: HashSet<String>,
    /// Whether the state has to reach the sea. Seals haul out on beaches and
    /// the great auk bred on offshore rocks; neither has any business in
    /// Slovenia, which shares its climate with half the coast of Europe.
    coastal: bool,
}

impl SpeciesRange {
    fn allows(&self, continent: Option<Continent>, country: Option<&str>, coastal: bool) -> bool {
        let by_continent =
            self.continents.is_empty() || continent.is_some_and(|c| self.continents.contains(&c));
        let by_country = self.countries.is_empty()
            || country.is_some_and(|tag| self.countries.contains(&tag.to_uppercase()));
        by_continent && by_country && (!self.coastal || coastal)
    }

    /// Whether this species belongs to one country and nothing else — no
    /// continent, no shoreline, just an island.
    ///
    /// These are the only rows allowed to ignore the climate table. No climate
    /// rule lists the dodo, because no climate is Mauritius; every other row
    /// here narrows what a climate already offered rather than adding to it.
    fn is_endemic(&self) -> bool {
        !self.countries.is_empty() && self.continents.is_empty() && !self.coastal
    }
}

struct Options {
    climate: PathBuf,
    assets: PathBuf,
    /// Write only `province_resources.csv`, leaving the farming and deposit tables as
    /// they are. They are partly random and a change that only touches the endowment
    /// should not reshuffle them.
    resources_only: bool,
}

impl Options {
    fn parse() -> Result<Self> {
        let mut options = Options {
            climate: PathBuf::from("Koeppen-Geiger-ASCII.txt"),
            assets: PathBuf::from("assets"),
            resources_only: false,
        };
        let mut arguments = std::env::args().skip(1);
        while let Some(flag) = arguments.next() {
            if flag == "--resources-only" {
                options.resources_only = true;
                continue;
            }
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
    check_everything_grows_somewhere(&catalogue, &rules, &ranges)?;
    let kept_herds = read_herds_kept(&economy.join("herds_kept.csv"), &catalogue)?;
    let grid = read_climate_grid(&options.climate)?;

    let hierarchy = moc_map::load_hierarchy(&map).context("loading the map hierarchy")?;
    let raster = ProvinceRaster::load(&map.join("provinces.png"), &hierarchy)
        .context("loading the province raster")?;

    let province_climate = classify_provinces(&hierarchy, &raster, &grid);
    // Coastal access is wanted twice — once for the marine pool and once for
    // the shore animals — and the raster sweep that finds it is the most
    // expensive thing in this tool, so it happens once.
    let coast = coastal_pixels(&hierarchy, &raster);
    if !options.resources_only {
        write_province_farming(
            &map.join("province_farming.csv"),
            &hierarchy,
            &province_climate,
            &rules,
            &ranges,
            &kept_herds,
            &catalogue,
            &coast,
        )?;

        let named =
            read_named_deposits(&economy.join("named_deposits.csv"), &hierarchy, &catalogue)?;
        let rates = read_deposit_rates(&economy.join("deposit_rates.csv"), &catalogue)?;
        // Read before the file is rewritten: what was placed by hand stays where it is.
        let kept = read_kept_deposits(&map.join("province_deposits.csv"))?;
        write_province_deposits(
            &map.join("province_deposits.csv"),
            &hierarchy,
            &named,
            &kept,
            &rates,
        )?;
    }

    write_province_resources(
        &map.join("province_resources.csv"),
        &hierarchy,
        &raster,
        &province_climate,
        &rules,
        &coast,
    )?;
    Ok(())
}

/// A deposit placed by hand, resolved to a state.
struct NamedDeposit {
    state: moc_map::StateId,
    good: String,
    size: u8,
    /// The share of the state's provinces the field is spread over, chosen the same
    /// way every time.
    share: f64,
}

fn read_named_deposits(
    path: &Path,
    hierarchy: &Hierarchy,
    catalogue: &moc_core::Catalogue,
) -> Result<Vec<NamedDeposit>> {
    let by_key: HashMap<&str, moc_map::StateId> = hierarchy
        .states()
        .iter()
        .map(|state| (state.key.as_str(), state.id))
        .collect();

    let mut reader = csv_reader(path)?;
    let mut deposits = Vec::new();
    let mut unknown_states: BTreeSet<String> = BTreeSet::new();

    for (index, record) in reader.records().enumerate() {
        let line = index + 2;
        let record = record?;
        let state_key = field(&record, 0);
        if state_key.is_empty() {
            continue;
        }
        let good = field(&record, 1);
        if catalogue.by_key(good).is_none() {
            bail!("{} line {line}: `{good}` is not a good", path.display());
        }
        let size: u8 = field(&record, 2)
            .parse()
            .with_context(|| format!("{} line {line}: size is not a number", path.display()))?;
        if !(1..=10).contains(&size) {
            bail!(
                "{} line {line}: size {size} is outside 1 to 10",
                path.display()
            );
        }
        let Some(&state) = by_key.get(state_key) else {
            // A state key that no longer exists is a broken line rather than a
            // fatal one: the map is regenerated from time to time and names
            // drift, and losing one orefield should not stop the build.
            unknown_states.insert(format!("{state_key} ({good})"));
            continue;
        };
        // How much of the state the field covers. Blank is all of it, which suits a
        // small state; a field in a huge one should say how big it really is.
        let share: f64 = match field(&record, 3) {
            "" => 1.0,
            raw => raw.parse().with_context(|| {
                format!("{} line {line}: share is not a number", path.display())
            })?,
        };
        if !(share > 0.0 && share <= 1.0) {
            bail!(
                "{} line {line}: share {share} is outside 0 to 1",
                path.display()
            );
        }
        deposits.push(NamedDeposit {
            state,
            good: good.to_owned(),
            size,
            share,
        });
    }

    if !unknown_states.is_empty() {
        log::warn!(
            "{} names {} state(s) the map does not have, so those deposits are lost: {}",
            path.display(),
            unknown_states.len(),
            unknown_states.into_iter().collect::<Vec<_>>().join(", ")
        );
    }
    log::info!("placed {} deposits by hand", deposits.len());
    Ok(deposits)
}

fn read_deposit_rates(
    path: &Path,
    catalogue: &moc_core::Catalogue,
) -> Result<Vec<(String, f64, u8)>> {
    let mut reader = csv_reader(path)?;
    let mut rates = Vec::new();

    for (index, record) in reader.records().enumerate() {
        let line = index + 2;
        let record = record?;
        let good = field(&record, 0);
        if good.is_empty() {
            continue;
        }
        let Some(entry) = catalogue.by_key(good) else {
            bail!("{} line {line}: `{good}` is not a good", path.display());
        };
        // A crop here would be placed as though it were an orefield, and then
        // silently never be extractable, because no mine can dig up wheat.
        if !entry.is_deposit() {
            bail!(
                "{} line {line}: `{good}` is not mined or quarried",
                path.display()
            );
        }
        let frequency: f64 = field(&record, 1).parse().with_context(|| {
            format!("{} line {line}: frequency is not a number", path.display())
        })?;
        if !(0.0..=1.0).contains(&frequency) {
            bail!(
                "{} line {line}: frequency {frequency} is outside 0.0 to 1.0",
                path.display()
            );
        }
        let size: u8 = field(&record, 2)
            .parse()
            .with_context(|| format!("{} line {line}: size is not a number", path.display()))?;
        rates.push((good.to_owned(), frequency, size));
    }
    log::info!("read {} procedural deposit rates", rates.len());
    Ok(rates)
}

/// A small deterministic hash, so a province rolls the same deposits on every
/// run and on every machine.
///
/// Seeded from the province's own colour, which is its stable identity, rather
/// than from its index — so inserting a province into the middle of the map
/// does not reshuffle the minerals of every province after it.
fn roll(seed: u32, salt: u32) -> f64 {
    let mut x = seed
        .wrapping_mul(0x9E37_79B9)
        .wrapping_add(salt.wrapping_mul(0x85EB_CA6B));
    x ^= x >> 15;
    x = x.wrapping_mul(0x2545_F491);
    x ^= x >> 13;
    f64::from(x % 1_000_000) / 1_000_000.0
}

/// A deposit somebody placed by hand, read back from the table the game reads.
///
/// `province_deposits.csv` is the truth about what lies under each province, and the
/// map editor and `place-deposits` both write to it. A row that says how it lies or
/// carries a note is a placed one, and is kept exactly as it stands; every other row
/// is regenerated from the rates and the named fields below.
struct KeptDeposit {
    hex: String,
    good: String,
    size: u8,
    access: String,
    note: String,
}

fn read_kept_deposits(path: &Path) -> Result<Vec<KeptDeposit>> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let mut reader = csv_reader(path)?;
    let mut kept = Vec::new();
    for record in reader.records() {
        let record = record?;
        let (access, note) = (field(&record, 3), field(&record, 4));
        if access.is_empty() && note.is_empty() {
            continue;
        }
        kept.push(KeptDeposit {
            hex: field(&record, 0).to_owned(),
            good: field(&record, 1).to_owned(),
            size: field(&record, 2).parse().unwrap_or(1),
            access: access.to_owned(),
            note: note.to_owned(),
        });
    }
    log::info!("kept {} deposits that were placed by hand", kept.len());
    Ok(kept)
}

fn write_province_deposits(
    path: &Path,
    hierarchy: &Hierarchy,
    named: &[NamedDeposit],
    kept: &[KeptDeposit],
    rates: &[(String, f64, u8)],
) -> Result<()> {
    // Hand-placed deposits spread across every province of their state: a real
    // orefield is a district, not a point, and putting the Ruhr in one province
    // would make it a lottery which one a player happened to own.
    let mut by_province: HashMap<u32, Vec<(String, u8, String, String)>> = HashMap::new();
    let mut hand_placed = 0usize;
    for deposit in named {
        // Which provinces a partial field falls on is a fair roll seeded from the
        // province and the good, so it is the same every time the generator runs.
        let salt = 7000 + deposit.good.bytes().map(u32::from).sum::<u32>();
        for &province in hierarchy.provinces_of_state(deposit.state) {
            if deposit.share < 1.0
                && hierarchy
                    .province(province)
                    .is_none_or(|row| roll(row.color.key(), salt) >= deposit.share)
            {
                continue;
            }
            by_province.entry(province.0).or_default().push((
                deposit.good.clone(),
                deposit.size,
                String::new(),
                String::new(),
            ));
            hand_placed += 1;
        }
    }
    let by_hex: HashMap<String, u32> = hierarchy
        .provinces()
        .iter()
        .map(|province| (province.color.to_hex(), province.id.0))
        .collect();
    for deposit in kept {
        // A row whose province is gone is dropped with a warning rather than stopping
        // the build: the map is redrawn from time to time.
        let Some(&province) = by_hex.get(&deposit.hex) else {
            log::warn!(
                "a placed {} deposit is in province {}, which the map no longer has",
                deposit.good,
                deposit.hex
            );
            continue;
        };
        by_province.entry(province).or_default().push((
            deposit.good.clone(),
            deposit.size,
            deposit.access.clone(),
            deposit.note.clone(),
        ));
        hand_placed += 1;
    }

    let mut writer = csv::Writer::from_path(path)?;
    writer.write_record(["hex", "good", "size", "access", "note"])?;
    let (mut rolled, mut rows, mut empty) = (0usize, 0usize, 0usize);

    for province in hierarchy.provinces() {
        if province.is_water {
            continue;
        }
        let mut here: Vec<(String, u8, String, String)> =
            by_province.remove(&province.id.0).unwrap_or_default();

        for (salt, (good, frequency, size)) in rates.iter().enumerate() {
            // Hand placement wins: never roll something the state already has.
            if here.iter().any(|(present, _, _, _)| present == good) {
                continue;
            }
            if roll(province.color.key(), salt as u32) >= *frequency {
                continue;
            }
            // A little spread either side of the typical size, so a field is
            // not uniformly average everywhere it appears.
            let spread = roll(province.color.key(), 1000 + salt as u32);
            let size = (f64::from(*size) * (0.6 + 0.8 * spread))
                .round()
                .clamp(1.0, 10.0) as u8;
            here.push((good.clone(), size, String::new(), String::new()));
            rolled += 1;
        }

        if here.is_empty() {
            empty += 1;
        }
        here.sort();
        for (good, size, access, note) in here {
            writer.write_record([
                province.color.to_hex(),
                good,
                size.to_string(),
                access,
                note,
            ])?;
            rows += 1;
        }
    }
    writer.flush()?;
    log::info!(
        "wrote {}: {rows} deposits ({hand_placed} hand placed, {rolled} rolled), \
         {empty} provinces with nothing",
        path.display()
    );
    Ok(())
}

/// Per-province endowment: how much land is worth farming, and how much sea.
///
/// Both are per *province* even though farming is pooled per state, and that
/// is deliberate. A state divided between two countries has to divide its land
/// too, and it can only do that if each province carries its own share. The
/// state pool is then the sum of whichever provinces a country actually holds
/// — the same sum whether the state is whole or split.
///
/// Marine space is counted from coastal pixels rather than handed out flat,
/// because a province facing the sea along its whole length can support far
/// more fishing than one touching it at a corner.
/// How many pixels of each province's edge face open water.
///
/// The raster paints land only, so a province pixel next to a no-province pixel
/// is on the coast and no coastline data is needed to know it. Counting the
/// pixels rather than the provinces is what separates a country facing the sea
/// along its whole length from one touching it at a corner.
fn coastal_pixels(hierarchy: &Hierarchy, raster: &ProvinceRaster) -> Vec<u32> {
    let width = raster.width() as usize;
    let height = raster.height() as usize;
    let ids = raster.ids();
    let mut coast = vec![0u32; hierarchy.provinces().len()];

    for y in 0..height {
        for x in 0..width {
            let id = ids[y * width + x];
            if id == moc_map::NO_PROVINCE {
                continue;
            }
            let touches_water = [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|(dx, dy)| {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx < 0 || ny < 0 || nx as usize >= width || ny as usize >= height {
                        return false;
                    }
                    ids[ny as usize * width + nx as usize] == moc_map::NO_PROVINCE
                });
            if touches_water && (id as usize) < coast.len() {
                coast[id as usize] += 1;
            }
        }
    }
    coast
}

fn write_province_resources(
    path: &Path,
    hierarchy: &Hierarchy,
    raster: &ProvinceRaster,
    province_climate: &[Option<String>],
    rules: &HashMap<String, ClimateRule>,
    coast: &[u32],
) -> Result<()> {
    const EQUATORIAL_KM_PER_DEGREE: f64 = 111.32;
    /// Square kilometres of arable land per unit of pool: a field is a quarter of
    /// a thousand, so that a province has several to build and not one or two. A
    /// field a quarter the size employs a quarter the people and makes a quarter
    /// as much (`Building::slot_share`), so a country's farming is what it was.
    const KM2_PER_LAND_UNIT: f64 = 250.0;
    /// Kilometres of coast per unit of marine space.
    const KM_PER_MARINE_UNIT: f64 = 100.0;

    let degrees_per_pixel = 360.0 / f64::from(raster.width());
    let mut writer = csv::Writer::from_path(path)?;
    writer.write_record(["hex", "land", "coast_km", "marine", "wilderness", "forest"])?;
    let (mut coastal, mut total_km, mut total_land) = (0usize, 0.0f64, 0u64);
    let mut total_wild = 0u64;
    let mut total_forest = 0u64;

    for province in hierarchy.provinces() {
        let latitude = raster
            .shape(province.id)
            .map(|shape| f64::from(shape.center[1]).to_radians())
            .unwrap_or(0.0);
        let km_per_pixel = degrees_per_pixel * EQUATORIAL_KM_PER_DEGREE * latitude.cos().max(0.01);

        // Arable share comes from the province's own climate, so a desert
        // province of an otherwise green state contributes almost nothing.
        let rule = province_climate[province.id.index()]
            .as_deref()
            .and_then(|class| rules.get(class));
        let arable = rule.map(|rule| rule.arable).unwrap_or(0.0);
        let area = province_area(raster, province.id);
        let land = (area * arable / KM2_PER_LAND_UNIT).round() as u32;
        // Wilderness is the same sum against a coarser divisor. It is not the
        // leftover of the arable share: taiga is both unploughable and thick
        // with game, and an ice cap is neither. The climate table says which.
        let wilderness =
            (area * rule.map(|rule| rule.wild).unwrap_or(0.0) / KM2_PER_WILD_UNIT).round() as u32;

        // Forest is the same sum from the climate's own forest cover, in its own unit.
        let forest = (area * rule.map(|rule| rule.forest).unwrap_or(0.0) / KM2_PER_FOREST_UNIT)
            .round() as u32;
        total_forest += u64::from(forest);

        let coast_km = f64::from(coast[province.id.index()]) * km_per_pixel;
        // Any coast at all supports a fishery. Rounding alone would give a
        // small island none, which is exactly backwards: being an island is
        // the most maritime thing a province can be, and Aruba reading as
        // landlocked is a plainer error than a small island being generous.
        let marine = if coast[province.id.index()] > 0 {
            ((coast_km / KM_PER_MARINE_UNIT).round() as u32).max(1)
        } else {
            0
        };
        if coast[province.id.index()] > 0 {
            coastal += 1;
            total_km += coast_km;
        }
        total_land += u64::from(land);
        total_wild += u64::from(wilderness);

        writer.write_record([
            province.color.to_hex(),
            land.to_string(),
            format!("{coast_km:.0}"),
            marine.to_string(),
            wilderness.to_string(),
            forest.to_string(),
        ])?;
    }
    writer.flush()?;
    log::info!(
        "wrote {}: {total_land} land units, {total_wild} wilderness units, \
         {total_forest} forest units, {coastal} coastal provinces, {:.0} km of coastline",
        path.display(),
        total_km
    );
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
        let wild: f64 = field(&record, 5).parse().with_context(|| {
            format!(
                "{} line {line}: `{}` is not a number",
                path.display(),
                field(&record, 5)
            )
        })?;
        if !(0.0..=1.0).contains(&wild) {
            bail!(
                "{} line {line}: wild {wild} is outside 0.0 to 1.0",
                path.display()
            );
        }
        let game = check(6, "game")?;
        let forest: f64 = match field(&record, 7) {
            "" => 0.0,
            raw => raw.parse().with_context(|| {
                format!("{} line {line}: `{raw}` is not a number", path.display())
            })?,
        };
        if !(0.0..=1.0).contains(&forest) {
            bail!(
                "{} line {line}: forest {forest} is outside 0.0 to 1.0",
                path.display()
            );
        }

        rules.insert(
            climate.to_owned(),
            ClimateRule {
                name: field(&record, 1).to_owned(),
                arable,
                wild,
                forest,
                crops,
                pastures,
                game,
            },
        );
    }
    let barren: Vec<&str> = rules
        .values()
        .filter(|rule| rule.crops.is_empty() && rule.pastures.is_empty() && rule.game.is_empty())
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

/// Every crop, herd and quarry of game must appear in some climate.
///
/// A good can be in the catalogue, have an extraction method, carry a range and
/// still be plantable nowhere on Earth, because what a *state* may grow comes
/// from the climate table and nothing else. That is not a visible failure: the
/// good simply never appears, and the omission is only noticed when somebody
/// goes looking for the crop they added months ago. Rubber and the oil palm
/// were both in exactly that state.
///
/// Endemics are the one exemption. No climate rule can say "Mauritius", so a
/// species restricted to a country is placed by country and skips this check.
fn check_everything_grows_somewhere(
    catalogue: &moc_core::Catalogue,
    rules: &HashMap<String, ClimateRule>,
    ranges: &HashMap<String, SpeciesRange>,
) -> Result<()> {
    let mut placed: HashSet<&str> = HashSet::new();
    for rule in rules.values() {
        placed.extend(rule.crops.iter().map(String::as_str));
        placed.extend(rule.pastures.iter().map(String::as_str));
        placed.extend(rule.game.iter().map(String::as_str));
    }

    let mut missing: BTreeSet<&str> = BTreeSet::new();
    for good in catalogue.goods() {
        let from_the_land = [
            moc_core::Building::Field,
            moc_core::Building::Pasture,
            moc_core::Building::HuntingPost,
        ]
        .into_iter()
        .any(|building| good.yield_from(building).is_some());
        if !from_the_land || placed.contains(good.key.as_str()) {
            continue;
        }
        // An endemic is placed by country instead, so it is allowed to be
        // absent from every climate.
        if ranges
            .get(&good.key)
            .is_some_and(|range| !range.countries.is_empty())
        {
            continue;
        }
        missing.insert(good.key.as_str());
    }

    if !missing.is_empty() {
        bail!(
            "these can be grown, grazed or hunted by a building but appear in no \
             climate, so no state on Earth could ever have them: {}",
            missing.into_iter().collect::<Vec<_>>().join(", ")
        );
    }
    Ok(())
}

/// Reads the animals each country keeps despite its climate.
fn read_herds_kept(
    path: &Path,
    catalogue: &moc_core::Catalogue,
) -> Result<HashMap<String, HashSet<String>>> {
    let mut kept = HashMap::new();
    for (index, record) in csv_reader(path)?.records().enumerate() {
        let record = record?;
        let good = field(&record, 0);
        if good.is_empty() {
            continue;
        }
        if catalogue.by_key(good).is_none() {
            bail!(
                "{} row {}: `{good}` is not a good",
                path.display(),
                index + 1
            );
        }
        let countries: HashSet<String> = field(&record, 1)
            .split_whitespace()
            .map(str::to_uppercase)
            .collect();
        kept.insert(good.to_owned(), countries);
    }
    Ok(kept)
}

/// Reads the continent and country restrictions.
fn read_species_range(
    path: &Path,
    catalogue: &moc_core::Catalogue,
) -> Result<HashMap<String, SpeciesRange>> {
    let mut reader = csv_reader(path)?;
    let mut ranges: HashMap<String, SpeciesRange> = HashMap::new();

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
        let mut range = SpeciesRange::default();
        for key in field(&record, 1).split_whitespace() {
            let continent = Continent::from_key(key).with_context(|| {
                format!("{} line {line}: `{key}` is not a continent", path.display())
            })?;
            range.continents.insert(continent);
        }
        for tag in field(&record, 2).split_whitespace() {
            if tag.len() != 3 {
                bail!(
                    "{} line {line}: `{tag}` is not a three-letter country tag",
                    path.display()
                );
            }
            range.countries.insert(tag.to_uppercase());
        }
        range.coastal = match field(&record, 3) {
            "" | "no" => false,
            "yes" => true,
            other => bail!(
                "{} line {line}: coastal is `{other}`, which is neither yes nor no",
                path.display()
            ),
        };
        if range.continents.is_empty() && range.countries.is_empty() && !range.coastal {
            bail!(
                "{} line {line}: `{good}` is restricted to nowhere, so it could never \
                 appear anywhere; remove the row instead",
                path.display()
            );
        }
        ranges.insert(good.to_owned(), range);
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

/// Writes the per-province table: what each province can farm, and its arable
/// share.
#[allow(clippy::too_many_arguments)]
fn write_province_farming(
    path: &Path,
    hierarchy: &Hierarchy,
    province_climate: &[Option<String>],
    rules: &HashMap<String, ClimateRule>,
    ranges: &HashMap<String, SpeciesRange>,
    kept_herds: &HashMap<String, HashSet<String>>,
    catalogue: &moc_core::Catalogue,
    coast: &[u32],
) -> Result<()> {
    let mut writer = csv::Writer::from_path(path)?;
    writer.write_record(["hex", "climate", "arable", "crops", "pastures", "game"])?;

    let mut unknown_climates: BTreeSet<String> = BTreeSet::new();
    let (mut with_crops, mut barren) = (0usize, 0usize);
    let mut with_game = 0usize;

    for province in hierarchy.provinces() {
        // Where a province is decides which species are in range of it. The
        // country comes from the state it is filed under, which is the one
        // thing a state is still asked for here.
        let continent = hierarchy.continent_of_province(province.id);
        let country = hierarchy
            .state(province.state)
            .and_then(|state| state.country.as_deref());
        let coastal = coast[province.id.index()] > 0;
        let allowed = |good: &str| match ranges.get(good) {
            Some(range) => range.allows(continent, country, coastal),
            None => true,
        };

        let class = province_climate[province.id.index()].as_deref();
        let rule = match class {
            Some(class) => match rules.get(class) {
                Some(rule) => Some(rule),
                None => {
                    unknown_climates.insert(class.to_owned());
                    None
                }
            },
            None => None,
        };

        let mut crops: BTreeSet<&str> = BTreeSet::new();
        let mut pastures: BTreeSet<&str> = BTreeSet::new();
        let mut game: BTreeSet<&str> = BTreeSet::new();
        if let Some(rule) = rule {
            crops.extend(rule.crops.iter().map(String::as_str).filter(|g| allowed(g)));
            pastures.extend(
                rule.pastures
                    .iter()
                    .map(String::as_str)
                    .filter(|g| allowed(g)),
            );
            game.extend(rule.game.iter().map(String::as_str).filter(|g| allowed(g)));
        }

        // Animals the country keeps whatever the climate says, on its farmed land.
        if !crops.is_empty() {
            for (good, countries) in kept_herds {
                if country.is_some_and(|tag| countries.contains(&tag.to_uppercase())) {
                    pastures.insert(good.as_str());
                }
            }
        }

        // The endemics never come from a climate rule — no climate can say
        // "Mauritius" — so they are added here, to the one country that had
        // them, whatever the weather there is. Whether the year they were lost
        // in has already passed is the game's question at load time, not this
        // file's: it is why `goods.csv` carries the years and this does not.
        for (key, range) in ranges {
            if !range.is_endemic() || !range.allows(continent, country, coastal) {
                continue;
            }
            let Some(good) = catalogue.by_key(key) else {
                continue;
            };
            if good.yield_from(moc_core::Building::Pasture).is_some() {
                pastures.insert(key.as_str());
            }
            if good.yield_from(moc_core::Building::HuntingPost).is_some() {
                game.insert(key.as_str());
            }
        }

        if crops.is_empty() && pastures.is_empty() {
            barren += 1;
        } else {
            with_crops += 1;
        }
        if !game.is_empty() {
            with_game += 1;
        }

        writer.write_record([
            province.color.to_hex(),
            class.unwrap_or_default().to_owned(),
            format!("{:.3}", rule.map_or(0.0, |rule| rule.arable)),
            crops.into_iter().collect::<Vec<_>>().join(" "),
            pastures.into_iter().collect::<Vec<_>>().join(" "),
            game.into_iter().collect::<Vec<_>>().join(" "),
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
        "wrote {}: {with_crops} provinces can farm something, {barren} cannot, \
         {with_game} have game worth hunting",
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
