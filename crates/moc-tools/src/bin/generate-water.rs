//! Generates the water layer: lakes, rivers, and what each province touches.
//!
//! Water is deliberately *not* part of `provinces.png`. At 8192 pixels across,
//! one pixel is about 4.9km at the equator, which makes even the Mississippi
//! roughly a fifth of a pixel wide — a river cannot be a province because a
//! river cannot be a pixel. Lakes could have been provinces, but there is no
//! reason for them to be: marine resources are carried by the *land* province
//! that fishes them, so a water body never needs an owner, a population or a
//! building slot. So water stays vector geometry, drawn over the map, and the
//! province raster is never touched.
//!
//! Three files come out of this:
//!
//! ```text
//! water.geojson       lake outlines and river centrelines, trimmed to the
//!                     properties the game reads. Generated; not hand-edited.
//! water_bodies.csv    one row per body: what it is, how salty, whether it can
//!                     be navigated, and what year it came into existence.
//!                     Hand-editable — this is where the Dead Sea is told to
//!                     yield nothing.
//! province_water.csv  per land province: whether it reaches the sea and which
//!                     one, and which lake and river it touches. This is what
//!                     the marine and freshwater resource pools are built from.
//! ```
//!
//! ```text
//! ./tools/fetch-map-data.sh --with-water
//! cargo run --release --bin generate-water -- \
//!     --lakes ne_10m_lakes.geojson \
//!     --rivers ne_10m_rivers_lake_centerlines.geojson \
//!     --rivers-na ne_10m_rivers_north_america.geojson \
//!     --marine ne_10m_geography_marine_polys.geojson \
//!     --map assets/map
//! ```

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use moc_map::{Hierarchy, NO_PROVINCE, ProvinceRaster};

/// Rivers at or below this Natural Earth scale rank are treated as navigable.
///
/// Scale rank is how early a river appears as a map is zoomed out, which is a
/// good proxy for how big it is: rank 0 is the Amazon, and by rank 6 the layer
/// is into tributaries. The cut lands 264 rivers worldwide on the navigable
/// side — the Mississippi, Rhine, Danube, Yangtze and Volga among them — and
/// leaves headwaters out, which is the distinction that matters for whether a
/// boat can carry cargo on it.
const NAVIGABLE_SCALE_RANK: f64 = 5.0;

/// How salty a body of water is, which decides what can live in it.
///
/// Four grades rather than a fresh/salt flag because the interesting cases are
/// all in between: the Caspian is a third the salinity of seawater and full of
/// sturgeon, the Great Salt Lake supports brine shrimp and nothing else, and
/// the Dead Sea is named for what it supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Salinity {
    Fresh,
    Brackish,
    /// Ordinary seawater — the open ocean and most seas.
    Saline,
    /// Far saltier than the sea. A few specialised species and no fishery.
    Hypersaline,
    Dead,
}

impl Salinity {
    fn as_str(self) -> &'static str {
        match self {
            Salinity::Fresh => "fresh",
            Salinity::Brackish => "brackish",
            Salinity::Saline => "saline",
            Salinity::Hypersaline => "hypersaline",
            Salinity::Dead => "dead",
        }
    }
}

/// Bodies whose salinity cannot be read off the source data.
///
/// Natural Earth marks 69 Australian salt pans as `Alkaline Lake`, which is
/// handled generically below, but says nothing about the rest. Everything here
/// is a body where guessing from the layer alone would get it wrong, and each
/// one is a case a player would notice.
const SALINITY_OVERRIDES: &[(&str, Salinity)] = &[
    // The saltiest water on Earth at roughly ten times the sea. Nothing lives
    // in it, which is the whole point of the name.
    ("Dead Sea", Salinity::Dead),
    // Around five times the sea. Brine shrimp and brine flies, no fishery.
    ("Great Salt Lake", Salinity::Hypersaline),
    // Endorheic and salt-crusted; the lake is seasonal brine, not water.
    ("Lake Urmia", Salinity::Hypersaline),
    ("Qinghai Hu", Salinity::Hypersaline),
    ("Lake Van", Salinity::Hypersaline),
    // About a third of seawater. This is the Caspian's whole significance to a
    // player: brackish enough for sturgeon, and so for caviar.
    ("Caspian Sea", Salinity::Brackish),
    // In 1836 the Aral was a brackish, productive fishery. Its collapse into
    // hypersaline remnants is a twentieth-century event and does not belong in
    // a Victorian start.
    ("Aral Sea", Salinity::Brackish),
    ("South Aral Sea", Salinity::Brackish),
    ("North Aral Sea", Salinity::Brackish),
    // Genuinely brackish seas: enclosed, heavily fed by rivers, and much less
    // salty than the ocean they connect to.
    ("Baltic Sea", Salinity::Brackish),
    ("Sea of Azov", Salinity::Brackish),
    // Fed by the Danube, Dnieper and Don, and about half the salinity of the
    // Mediterranean it drains into.
    ("Black Sea", Salinity::Brackish),
];

/// Opening years for the dug waterways in the rivers layer.
///
/// Natural Earth files canals as rivers, which would put the Suez and the
/// Panama on an 1836 map. Reservoirs carry a dam year in the source and are
/// handled from it; canals carry nothing, and there are only ten of them, so
/// they are dated here by hand. The ones already open in 1836 are listed too,
/// so the table reads as a record rather than as a blocklist.
const CANAL_OPENED: &[(&str, i64)] = &[
    ("Suez Canal", 1869),
    ("Ismailiya Canal", 1863),
    ("Panama Canal", 1914),
    ("Caloosahatchee Canal", 1884),
    ("Ninemile Canal", 1915),
    // Open before the Grand Campaign begins, and so always present.
    ("Caledonian Canal", 1822),
    ("Erie Canal", 1825),
    ("Oneida River - Erie Canal", 1825),
    ("Welland Canal", 1829),
];

/// What kind of thing a water body is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Lake,
    River,
    /// A named stretch of ocean. Seas are never drawn — the ocean is already
    /// the map's background — but they are what gives a coastal province the
    /// name of the water it fishes.
    Sea,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::Lake => "lake",
            Kind::River => "river",
            Kind::Sea => "sea",
        }
    }
}

struct WaterBody {
    id: String,
    name: String,
    kind: Kind,
    salinity: Salinity,
    navigable: bool,
    /// The year the body came into existence, for reservoirs that were dammed
    /// into being. `None` for anything natural, which is to say almost
    /// everything. 183 of Natural Earth's 230 reservoirs postdate 1836, so a
    /// Grand Campaign that drew them all would open with Lake Mead and Lake
    /// Nasser already full.
    from_year: Option<i64>,
    /// Rings, for a lake or sea. Outer ring first, then holes.
    polygons: Vec<Vec<Vec<[f64; 2]>>>,
    /// Centrelines, for a river.
    polylines: Vec<Vec<[f64; 2]>>,
}

struct Options {
    lakes: PathBuf,
    rivers: PathBuf,
    rivers_na: PathBuf,
    marine: PathBuf,
    map: PathBuf,
}

impl Options {
    fn parse() -> Result<Self> {
        let mut options = Options {
            lakes: PathBuf::from("ne_10m_lakes.geojson"),
            rivers: PathBuf::from("ne_10m_rivers_lake_centerlines.geojson"),
            rivers_na: PathBuf::from("ne_10m_rivers_north_america.geojson"),
            marine: PathBuf::from("ne_10m_geography_marine_polys.geojson"),
            map: PathBuf::from("assets/map"),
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
                "--lakes" => options.lakes = value()?,
                "--rivers" => options.rivers = value()?,
                "--rivers-na" => options.rivers_na = value()?,
                "--marine" => options.marine = value()?,
                "--map" => options.map = value()?,
                other => bail!("unrecognised argument `{other}`"),
            }
        }
        Ok(options)
    }
}

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let options = Options::parse()?;

    let mut bodies = Vec::new();
    bodies.extend(read_lakes(&options.lakes)?);
    bodies.extend(read_seas(&options.marine)?);
    bodies.extend(read_rivers(&options.rivers, &options.rivers_na)?);
    assign_ids(&mut bodies);

    log::info!(
        "{} water bodies: {} lakes, {} rivers, {} seas",
        bodies.len(),
        bodies.iter().filter(|b| b.kind == Kind::Lake).count(),
        bodies.iter().filter(|b| b.kind == Kind::River).count(),
        bodies.iter().filter(|b| b.kind == Kind::Sea).count(),
    );

    write_geometry(&options.map.join("water.geojson"), &bodies)?;
    write_bodies(&options.map.join("water_bodies.csv"), &bodies)?;

    let hierarchy = moc_map::load_hierarchy(&options.map).context("loading the map hierarchy")?;
    let raster = ProvinceRaster::load(&options.map.join("provinces.png"), &hierarchy)
        .context("loading the province raster")?;
    let access = resolve_province_water(&raster, &bodies);
    write_province_water(
        &options.map.join("province_water.csv"),
        &hierarchy,
        &bodies,
        &access,
    )?;

    Ok(())
}

/// Reads a GeoJSON feature collection's features array.
fn features(path: &Path) -> Result<Vec<serde_json::Value>> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("reading the water layer {}", path.display()))?;
    let document: serde_json::Value = serde_json::from_str(&text)?;
    Ok(document["features"]
        .as_array()
        .with_context(|| format!("{} has no `features` array", path.display()))?
        .clone())
}

fn name_of(properties: &serde_json::Value) -> Option<String> {
    let name = properties["name"]
        .as_str()
        .or_else(|| properties["name_en"].as_str())?
        .trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// The salinity of a named body, from the override table first and the layer's
/// own classification second.
fn salinity_of(name: &str, featurecla: &str, default: Salinity) -> Salinity {
    if let Some((_, salinity)) = SALINITY_OVERRIDES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(name))
    {
        return *salinity;
    }
    // Natural Earth's own flag for the Australian salt pans and their like.
    if featurecla.eq_ignore_ascii_case("Alkaline Lake") {
        return Salinity::Hypersaline;
    }
    default
}

fn read_lakes(path: &Path) -> Result<Vec<WaterBody>> {
    let mut bodies = Vec::new();
    for feature in features(path)? {
        let properties = &feature["properties"];
        let Some(name) = name_of(properties) else {
            continue;
        };
        let polygons = read_polygons(&feature["geometry"]);
        if polygons.is_empty() {
            continue;
        }
        let featurecla = properties["featurecla"].as_str().unwrap_or_default();
        bodies.push(WaterBody {
            id: String::new(),
            salinity: salinity_of(&name, featurecla, Salinity::Fresh),
            name,
            kind: Kind::Lake,
            // A lake is navigable if it is big enough to appear early as the
            // map zooms out. The Great Lakes carried freight from the outset;
            // a tarn does not.
            navigable: properties["scalerank"].as_f64().unwrap_or(99.0) <= NAVIGABLE_SCALE_RANK,
            // Only reservoirs have a meaningful year — it is the year the dam
            // was finished, and before it the lake simply was not there.
            // Natural Earth writes -99 for a reservoir whose date it does not
            // know, which has to be read as "no year" rather than as a year.
            from_year: featurecla
                .eq_ignore_ascii_case("Reservoir")
                .then(|| properties["year"].as_i64())
                .flatten()
                .filter(|year| *year > 0),
            polygons,
            polylines: Vec::new(),
        });
    }
    Ok(bodies)
}

fn read_seas(path: &Path) -> Result<Vec<WaterBody>> {
    let mut bodies = Vec::new();
    for feature in features(path)? {
        let properties = &feature["properties"];
        let Some(name) = name_of(properties) else {
            continue;
        };
        let polygons = read_polygons(&feature["geometry"]);
        if polygons.is_empty() {
            continue;
        }
        bodies.push(WaterBody {
            id: String::new(),
            salinity: salinity_of(&name, "", Salinity::Saline),
            name,
            kind: Kind::Sea,
            // Open water: navigable by definition.
            navigable: true,
            from_year: None,
            polygons,
            polylines: Vec::new(),
        });
    }
    Ok(bodies)
}

/// Reads the global river layer, then tops it up from the North America
/// supplement.
///
/// A river arrives as many features sharing one name — Natural Earth splits it
/// at confluences and wherever it runs through a lake — so features are merged
/// by name into a single body carrying every segment. Merging rather than
/// picking one matters: taking only the first feature of each name would reduce
/// the Mississippi to whichever reach happened to be listed first.
///
/// The two layers overlap by only 74 names, so the supplement is very nearly
/// all new: 1,450 rivers the global layer is too coarse to carry, the Maumee
/// among them. Where a name appears in both, the global geometry wins, because
/// taking both would draw the same river twice, slightly offset.
fn read_rivers(global: &Path, north_america: &Path) -> Result<Vec<WaterBody>> {
    let mut bodies: Vec<WaterBody> = Vec::new();
    let mut by_name: HashMap<String, usize> = HashMap::new();
    // Names claimed by the global layer, so the supplement can tell what is
    // genuinely new rather than a second rendering of a river already drawn.
    let mut claimed_by_global: HashSet<String> = HashSet::new();

    for (path, is_supplement) in [(global, false), (north_america, true)] {
        let before = bodies.len();
        for feature in features(path)? {
            let properties = &feature["properties"];
            let Some(name) = name_of(properties) else {
                continue;
            };
            // `Lake Centerline` features trace a river's path *through* a lake.
            // The lake polygon already covers that water, so drawing them would
            // run a line across the middle of every lake a river passes through.
            if properties["featurecla"]
                .as_str()
                .unwrap_or_default()
                .eq_ignore_ascii_case("Lake Centerline")
            {
                continue;
            }
            let polylines = read_polylines(&feature["geometry"]);
            if polylines.is_empty() {
                continue;
            }
            let key = name.to_lowercase();
            if is_supplement && claimed_by_global.contains(&key) {
                continue;
            }
            let navigable =
                properties["scalerank"].as_f64().unwrap_or(99.0) <= NAVIGABLE_SCALE_RANK;

            match by_name.get(&key) {
                Some(&index) => {
                    let body: &mut WaterBody = &mut bodies[index];
                    body.polylines.extend(polylines);
                    // Any reach of a river being navigable makes the river
                    // navigable; the headwaters do not disqualify the mouth.
                    body.navigable |= navigable;
                }
                None => {
                    by_name.insert(key.clone(), bodies.len());
                    let from_year = CANAL_OPENED
                        .iter()
                        .find(|(canal, _)| canal.eq_ignore_ascii_case(&name))
                        .map(|(_, year)| *year);
                    bodies.push(WaterBody {
                        id: String::new(),
                        name,
                        kind: Kind::River,
                        // Rivers are fresh by definition; a tidal reach is a
                        // detail well below the resolution of anything here.
                        salinity: Salinity::Fresh,
                        navigable,
                        from_year,
                        polygons: Vec::new(),
                        polylines,
                    });
                }
            }
            if !is_supplement {
                claimed_by_global.insert(key);
            }
        }
        log::info!(
            "{}: {} rivers",
            if is_supplement {
                "North America supplement"
            } else {
                "global rivers"
            },
            bodies.len() - before
        );
    }
    Ok(bodies)
}

fn read_polygons(geometry: &serde_json::Value) -> Vec<Vec<Vec<[f64; 2]>>> {
    match geometry["type"].as_str() {
        Some("Polygon") => {
            let rings = read_rings(&geometry["coordinates"]);
            if rings.is_empty() {
                Vec::new()
            } else {
                vec![rings]
            }
        }
        Some("MultiPolygon") => geometry["coordinates"]
            .as_array()
            .map(|polygons| {
                polygons
                    .iter()
                    .map(read_rings)
                    .filter(|rings| !rings.is_empty())
                    .collect()
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn read_rings(value: &serde_json::Value) -> Vec<Vec<[f64; 2]>> {
    value
        .as_array()
        .map(|rings| {
            rings
                .iter()
                .map(read_positions)
                // Fewer than three points encloses no area.
                .filter(|ring| ring.len() >= 3)
                .collect()
        })
        .unwrap_or_default()
}

fn read_polylines(geometry: &serde_json::Value) -> Vec<Vec<[f64; 2]>> {
    match geometry["type"].as_str() {
        Some("LineString") => {
            let line = read_positions(&geometry["coordinates"]);
            if line.len() >= 2 {
                vec![line]
            } else {
                Vec::new()
            }
        }
        Some("MultiLineString") => geometry["coordinates"]
            .as_array()
            .map(|lines| {
                lines
                    .iter()
                    .map(read_positions)
                    .filter(|line| line.len() >= 2)
                    .collect()
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn read_positions(value: &serde_json::Value) -> Vec<[f64; 2]> {
    value
        .as_array()
        .map(|points| {
            points
                .iter()
                .filter_map(|point| Some([point[0].as_f64()?, point[1].as_f64()?]))
                .collect()
        })
        .unwrap_or_default()
}

/// Gives every body a stable, readable identifier derived from its name.
///
/// Derived from the name rather than from Natural Earth's `ne_id` so that the
/// hand-editable CSV reads as prose — `lake_superior`, not `1159122643`. Names
/// repeat (there are a great many Mud Lakes), so collisions take a numeric
/// suffix in the order the layer lists them, which is stable between runs.
fn assign_ids(bodies: &mut [WaterBody]) {
    let mut used: HashMap<String, u32> = HashMap::new();
    for body in bodies.iter_mut() {
        let name = slug(&body.name);
        let kind = body.kind.as_str();
        // Most lake names already say "Lake", and most sea names "Sea", so
        // prefixing unconditionally would give `lake_lake_superior`. Prefix
        // only when the name does not already carry the word.
        let base = if name.starts_with(&format!("{kind}_")) || name.ends_with(&format!("_{kind}")) {
            name
        } else {
            format!("{kind}_{name}")
        };
        let count = used.entry(base.clone()).or_insert(0);
        *count += 1;
        body.id = if *count == 1 {
            base
        } else {
            format!("{base}_{count}")
        };
    }
}

fn slug(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last_dash = true;
    for character in text.chars() {
        if character.is_ascii_alphanumeric() {
            out.push(character.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            out.push('_');
            last_dash = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() {
        "unnamed".to_owned()
    } else {
        out
    }
}

/// Writes the drawable geometry — lakes and rivers, but not seas.
///
/// Trimmed to `id` alone: everything else about a body lives in the CSV beside
/// it, where it can be edited. Natural Earth carries forty-odd translated name
/// fields per feature, and none of them belong in a shipped asset.
fn write_geometry(path: &Path, bodies: &[WaterBody]) -> Result<()> {
    let mut features = Vec::new();
    for body in bodies.iter().filter(|body| body.kind != Kind::Sea) {
        let geometry = if body.polylines.is_empty() {
            serde_json::json!({
                "type": "MultiPolygon",
                "coordinates": body.polygons.iter().map(|rings| rounded_rings(rings)).collect::<Vec<_>>(),
            })
        } else {
            serde_json::json!({
                "type": "MultiLineString",
                "coordinates": rounded_rings(&body.polylines),
            })
        };
        features.push(serde_json::json!({
            "type": "Feature",
            "properties": { "id": body.id, "name": body.name },
            "geometry": geometry,
        }));
    }
    let document = serde_json::json!({
        "type": "FeatureCollection",
        "features": features,
    });
    std::fs::write(path, serde_json::to_string(&document)?)
        .with_context(|| format!("writing {}", path.display()))?;
    log::info!(
        "wrote {} ({} bytes)",
        path.display(),
        std::fs::metadata(path)?.len()
    );
    Ok(())
}

/// Coordinate precision kept in the shipped geometry, in decimal places.
///
/// Natural Earth writes six, which is a claim to 11cm on a map whose pixels are
/// 4.9km across. Four places is 11m — still ten times finer than a pixel, with
/// room for a map several times this resolution — and drops roughly a third of
/// the file.
const COORDINATE_DECIMALS: f64 = 10_000.0;

fn rounded_rings(rings: &[Vec<[f64; 2]>]) -> Vec<Vec<[f64; 2]>> {
    rings
        .iter()
        .map(|ring| {
            ring.iter()
                .map(|point| {
                    [
                        (point[0] * COORDINATE_DECIMALS).round() / COORDINATE_DECIMALS,
                        (point[1] * COORDINATE_DECIMALS).round() / COORDINATE_DECIMALS,
                    ]
                })
                .collect()
        })
        .collect()
}

fn write_bodies(path: &Path, bodies: &[WaterBody]) -> Result<()> {
    let mut writer = csv::Writer::from_path(path)?;
    writer.write_record(["id", "name", "kind", "salinity", "navigable", "from_year"])?;
    for body in bodies {
        writer.write_record([
            &body.id,
            &body.name,
            &body.kind.as_str().to_owned(),
            &body.salinity.as_str().to_owned(),
            &u8::from(body.navigable).to_string(),
            &body.from_year.map(|y| y.to_string()).unwrap_or_default(),
        ])?;
    }
    writer.flush()?;
    log::info!("wrote {}", path.display());
    Ok(())
}

/// What one land province touches.
#[derive(Default, Clone)]
struct WaterAccess {
    coastal: bool,
    sea: Option<usize>,
    lake: Option<usize>,
    river: Option<usize>,
    navigable_river: bool,
}

/// Works out, for every land province, what water it reaches.
///
/// Three passes over the raster, all of them resting on one fact: the province
/// bitmap paints land only, so any pixel with no province in it is water. That
/// makes "is this province on the coast" a question about its neighbours, with
/// no coastline geometry needed at all.
fn resolve_province_water(raster: &ProvinceRaster, bodies: &[WaterBody]) -> Vec<WaterAccess> {
    let width = raster.width() as usize;
    let height = raster.height() as usize;
    let ids = raster.ids();
    let province_count = ids
        .iter()
        .filter(|&&id| id != NO_PROVINCE)
        .map(|&id| id as usize + 1)
        .max()
        .unwrap_or(0);
    let mut access = vec![WaterAccess::default(); province_count];

    // A scratch raster reused by each polygon pass, so only one of these
    // 32-megapixel buffers is alive at a time.
    let mut painted = vec![NO_PROVINCE; width * height];

    // Pass one: seas. Painting them first means a coastal province can be told
    // which sea it faces, not merely that it faces one.
    paint(&mut painted, raster, bodies, Kind::Sea);
    for y in 0..height {
        for x in 0..width {
            let index = y * width + x;
            let id = ids[index];
            if id == NO_PROVINCE {
                continue;
            }
            let entry = &mut access[id as usize];
            for (nx, ny) in neighbours(x, y, width, height) {
                let neighbour = ny * width + nx;
                if ids[neighbour] != NO_PROVINCE {
                    continue;
                }
                // A no-province neighbour is open water, so this is a coast.
                entry.coastal = true;
                if entry.sea.is_none() && painted[neighbour] != NO_PROVINCE {
                    entry.sea = Some(painted[neighbour] as usize);
                }
            }
        }
    }

    // Pass two: lakes. A province touching a lake's pixels fishes that lake.
    painted.fill(NO_PROVINCE);
    paint(&mut painted, raster, bodies, Kind::Lake);
    for y in 0..height {
        for x in 0..width {
            let index = y * width + x;
            let id = ids[index];
            if id == NO_PROVINCE || access[id as usize].lake.is_some() {
                continue;
            }
            if painted[index] != NO_PROVINCE {
                access[id as usize].lake = Some(painted[index] as usize);
                continue;
            }
            for (nx, ny) in neighbours(x, y, width, height) {
                let slot = painted[ny * width + nx];
                if slot != NO_PROVINCE {
                    access[id as usize].lake = Some(slot as usize);
                    break;
                }
            }
        }
    }
    drop(painted);

    // Pass three: rivers. A river is a line, so rather than painting it, walk
    // it and ask the raster which province each step lands in. Sampling at half
    // a pixel guarantees no province is stepped over, however sparse the
    // source vertices are.
    let degrees_per_pixel = 360.0 / raster.width() as f64;
    let step = degrees_per_pixel * 0.5;
    for (index, body) in bodies.iter().enumerate() {
        if body.kind != Kind::River {
            continue;
        }
        for line in &body.polylines {
            for pair in line.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let span = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
                let steps = ((span / step).ceil() as usize).max(1);
                for i in 0..=steps {
                    let t = i as f64 / steps as f64;
                    let lon = a[0] + (b[0] - a[0]) * t;
                    let lat = a[1] + (b[1] - a[1]) * t;
                    let Some(province) = raster.at_world(lon as f32, lat as f32) else {
                        continue;
                    };
                    let entry = &mut access[province.0 as usize];
                    // A navigable river outranks a creek that got there first:
                    // what matters to a province is the best water it has.
                    if entry.river.is_none() || (body.navigable && !entry.navigable_river) {
                        entry.river = Some(index);
                        entry.navigable_river = body.navigable;
                    }
                }
            }
        }
    }

    access
}

/// Burns every body of one kind into the scratch raster, tagged by its index.
fn paint(painted: &mut [u16], raster: &ProvinceRaster, bodies: &[WaterBody], kind: Kind) {
    for (index, body) in bodies.iter().enumerate() {
        if body.kind != kind {
            continue;
        }
        // The scratch raster holds a body index, which must fit the same u16
        // the province raster uses. Far more headroom than 1,355 lakes needs.
        let Ok(tag) = u16::try_from(index) else {
            continue;
        };
        if tag == NO_PROVINCE {
            continue;
        }
        for rings in &body.polygons {
            moc_tools::fill_polygon(rings, raster.width(), raster.height(), painted, tag);
        }
    }
}

fn neighbours(
    x: usize,
    y: usize,
    width: usize,
    height: usize,
) -> impl Iterator<Item = (usize, usize)> {
    let mut found = [(0usize, 0usize); 4];
    let mut count = 0;
    if x > 0 {
        found[count] = (x - 1, y);
        count += 1;
    }
    if x + 1 < width {
        found[count] = (x + 1, y);
        count += 1;
    }
    if y > 0 {
        found[count] = (x, y - 1);
        count += 1;
    }
    if y + 1 < height {
        found[count] = (x, y + 1);
        count += 1;
    }
    found.into_iter().take(count)
}

/// Writes the per-province table, naming water bodies by their identifier.
///
/// By id rather than by index, so that the file stands on its own: a row
/// reading `mississippi` beside a province is checkable by eye against the map,
/// and stays correct if the body list is ever reordered.
fn write_province_water(
    path: &Path,
    hierarchy: &Hierarchy,
    bodies: &[WaterBody],
    access: &[WaterAccess],
) -> Result<()> {
    let mut writer = csv::Writer::from_path(path)?;
    writer.write_record(["hex", "coastal", "sea", "lake", "river", "navigable_river"])?;

    let id_of = |slot: Option<usize>| -> String {
        slot.and_then(|index| bodies.get(index))
            .map(|body| body.id.clone())
            .unwrap_or_default()
    };

    let (mut coastal, mut with_lake, mut with_river) = (0usize, 0usize, 0usize);
    for province in hierarchy.provinces() {
        let entry = access
            .get(province.id.0 as usize)
            .cloned()
            .unwrap_or_default();
        if entry.coastal {
            coastal += 1;
        }
        if entry.lake.is_some() {
            with_lake += 1;
        }
        if entry.river.is_some() {
            with_river += 1;
        }
        writer.write_record([
            province.color.to_hex(),
            u8::from(entry.coastal).to_string(),
            id_of(entry.sea),
            id_of(entry.lake),
            id_of(entry.river),
            u8::from(entry.navigable_river).to_string(),
        ])?;
    }
    writer.flush()?;
    log::info!(
        "wrote {}: {coastal} coastal provinces, {with_lake} on a lake, {with_river} on a river",
        path.display()
    );
    Ok(())
}
