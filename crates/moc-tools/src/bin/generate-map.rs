//! Generates `provinces.png` and the map definition files from Natural Earth.
//!
//! There is no public dataset of city-sized provinces for the whole world, so
//! the map is built in two steps:
//!
//! 1. Natural Earth's admin-1 layer — 4,596 real sub-national units — is
//!    rasterised to become the **state** tier. Real states where reality has
//!    them; microstates too small to resolve are merged into the neighbour they
//!    share the most border with, which is how Liechtenstein ends up inside a
//!    larger state rather than being one pixel of its own.
//! 2. Each state is subdivided into contiguous **provinces** by growing regions
//!    outward from evenly spaced seeds, so provinces come out roughly uniform in
//!    size and always follow their state's real outline.
//!
//! The result is a starting point, not a finished map: `provinces.png` is
//! artwork and is meant to be repainted by hand. Running this tool again
//! overwrites it, so edit the output, not the generator, once you start.
//!
//! ```text
//! cargo run --release --bin generate-map -- \
//!     --admin1 ne_10m_admin_1_states_provinces.geojson \
//!     --admin0 assets/map/ne_10m_admin_0_countries.geojson \
//!     --out assets/map
//! ```

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use moc_map::{ProvinceRow, RegionRow, Rgb, StateRow};

/// Marks a pixel belonging to no state.
const NO_STATE: u16 = u16::MAX;
const NO_PROVINCE: u32 = u32::MAX;

/// Countries lifted out of Asia into their own continents.
///
/// Geography would put all of these in Asia, but one Asia would dwarf every
/// other continent on the map, so it is split into the spheres that actually
/// behave differently.
const MIDDLE_EAST: &[&str] = &[
    "SAU", "YEM", "OMN", "ARE", "QAT", "BHR", "KWT", "IRQ", "IRN", "SYR", "LBN", "JOR", "ISR",
    "PSX", "TUR", "CYP", "CYN", "ARM", "AZE", "GEO",
];

/// The Indian subcontinent.
/// `KAS` is Natural Earth's Siachen Glacier, disputed between India, Pakistan
/// and China; geography puts it on the subcontinent's side of the Karakoram.
const INDIA: &[&str] = &["IND", "PAK", "BGD", "NPL", "BTN", "LKA", "MDV", "KAS"];

/// The Turkic and Persianate steppe. `KAB` is the Baykonur lease, which sits
/// inside Kazakhstan whoever is renting it.
const CENTRAL_ASIA: &[&str] = &["KAZ", "UZB", "TKM", "KGZ", "TJK", "AFG", "MNG", "KAB"];

struct Options {
    admin1: PathBuf,
    admin0: PathBuf,
    out: PathBuf,
    width: u32,
    height: u32,
    /// Target pixels per province. Smaller means more, finer provinces.
    province_pixels: u32,
    /// States smaller than this many pixels are merged into a neighbour.
    min_state_pixels: u32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            admin1: PathBuf::from("ne_10m_admin_1_states_provinces.geojson"),
            admin0: PathBuf::from("assets/map/ne_10m_admin_0_countries.geojson"),
            out: PathBuf::from("assets/map"),
            width: 8192,
            height: 4096,
            province_pixels: 700,
            min_state_pixels: 40,
        }
    }
}

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let options = parse_options()?;
    let continents = load_continents(&options.admin0)?;
    let mut units = load_admin1(&options.admin1)?;
    log::info!("loaded {} admin-1 units", units.len());

    // Rasterise the states, then let the raster decide which are too small to
    // survive as states of their own.
    let mut states = rasterise_states(&units, &options);
    let merged = merge_tiny_states(&mut states, &mut units, options.min_state_pixels);
    log::info!("merged {merged} states too small to resolve into their neighbours");

    let provinces = subdivide(&states, &units, &options);
    log::info!(
        "subdivided {} states into {} provinces",
        units.len(),
        provinces.count
    );

    write_image(&options, &provinces)?;
    write_definitions(&options, &units, &states, &provinces, &continents)?;

    log::info!("wrote the province map to {}", options.out.display());
    Ok(())
}

fn parse_options() -> Result<Options> {
    let mut options = Options::default();
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let mut value = || -> Result<String> {
            args.next()
                .with_context(|| format!("`{flag}` needs a value"))
        };
        match flag.as_str() {
            "--admin1" => options.admin1 = PathBuf::from(value()?),
            "--admin0" => options.admin0 = PathBuf::from(value()?),
            "--out" => options.out = PathBuf::from(value()?),
            "--width" => options.width = value()?.parse()?,
            "--height" => options.height = value()?.parse()?,
            "--province-pixels" => options.province_pixels = value()?.parse()?,
            "--min-state-pixels" => options.min_state_pixels = value()?.parse()?,
            "--help" | "-h" => {
                println!(
                    "generate-map --admin1 <geojson> --admin0 <geojson> --out <dir>\n\
                     \n\
                       --width, --height        province map size (default 8192x4096)\n\
                       --province-pixels        target pixels per province (default 700)\n\
                       --min-state-pixels       merge states smaller than this (default 40)"
                );
                std::process::exit(0);
            }
            other => bail!("unknown argument `{other}`; try --help"),
        }
    }
    if options.width == 0 || options.height == 0 {
        bail!("the province map must have a non-zero size");
    }
    Ok(options)
}

// --- Source data -------------------------------------------------------------

/// One admin-1 unit, which becomes one state.
struct Unit {
    name: String,
    country: String,
    /// The country's display name, used when a unit has no region of its own.
    country_name: String,
    /// Raw region name from the source, where it has one.
    region: Option<String>,
    polygons: Vec<Vec<Vec<[f64; 2]>>>,
    /// Set when this unit was merged into another; it then owns no pixels.
    merged_into: Option<usize>,
}

fn load_admin1(path: &Path) -> Result<Vec<Unit>> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("could not read admin-1 data from {}", path.display()))?;
    let document: serde_json::Value = serde_json::from_str(&text)?;
    let features = document["features"]
        .as_array()
        .context("admin-1 data has no `features` array")?;

    let mut units = Vec::with_capacity(features.len());
    for feature in features {
        let properties = &feature["properties"];
        let polygons = read_polygons(&feature["geometry"]);
        if polygons.is_empty() {
            continue;
        }
        units.push(Unit {
            name: string_or(&properties["name"], "Unnamed"),
            country: string_or(&properties["adm0_a3"], "XXX"),
            country_name: string_or(&properties["admin"], "Unknown"),
            region: properties["region"].as_str().and_then(|value| {
                let trimmed = value.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_owned())
            }),
            polygons,
            merged_into: None,
        });
    }
    Ok(units)
}

/// Maps a country code to one of the game's continents.
fn load_continents(path: &Path) -> Result<HashMap<String, &'static str>> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("could not read admin-0 data from {}", path.display()))?;
    let document: serde_json::Value = serde_json::from_str(&text)?;
    let features = document["features"]
        .as_array()
        .context("admin-0 data has no `features` array")?;

    let mut map = HashMap::new();
    for feature in features {
        let properties = &feature["properties"];
        let code = string_or(&properties["ADM0_A3"], "");
        if code.is_empty() {
            continue;
        }
        let continent = if MIDDLE_EAST.contains(&code.as_str()) {
            "middle_east"
        } else if INDIA.contains(&code.as_str()) {
            "india"
        } else if CENTRAL_ASIA.contains(&code.as_str()) {
            "central_asia"
        } else {
            match properties["CONTINENT"].as_str().unwrap_or("") {
                "Europe" => "europe",
                "North America" => "north_america",
                "South America" => "south_america",
                "Africa" => "africa",
                "Asia" => "asia",
                "Antarctica" => "antarctica",
                // Oceania, plus the scattered open-ocean islands Natural Earth
                // files under "Seven seas", which have nowhere better to go.
                _ => "oceania",
            }
        };
        map.insert(code, continent);
    }
    Ok(map)
}

fn string_or(value: &serde_json::Value, fallback: &str) -> String {
    value.as_str().unwrap_or(fallback).trim().to_owned()
}

/// Reads Polygon and MultiPolygon geometry as a list of ringed polygons.
fn read_polygons(geometry: &serde_json::Value) -> Vec<Vec<Vec<[f64; 2]>>> {
    let read_ring = |value: &serde_json::Value| -> Vec<[f64; 2]> {
        value
            .as_array()
            .map(|points| {
                points
                    .iter()
                    .filter_map(|point| {
                        let parts = point.as_array()?;
                        Some([parts.first()?.as_f64()?, parts.get(1)?.as_f64()?])
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let read_polygon = |value: &serde_json::Value| -> Vec<Vec<[f64; 2]>> {
        value
            .as_array()
            .map(|rings| {
                rings
                    .iter()
                    .map(&read_ring)
                    .filter(|r| r.len() >= 3)
                    .collect()
            })
            .unwrap_or_default()
    };

    match geometry["type"].as_str().unwrap_or("") {
        "Polygon" => vec![read_polygon(&geometry["coordinates"])]
            .into_iter()
            .filter(|p: &Vec<Vec<[f64; 2]>>| !p.is_empty())
            .collect(),
        "MultiPolygon" => geometry["coordinates"]
            .as_array()
            .map(|polygons| {
                polygons
                    .iter()
                    .map(&read_polygon)
                    .filter(|p: &Vec<Vec<[f64; 2]>>| !p.is_empty())
                    .collect()
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

// --- Rasterising -------------------------------------------------------------

struct StateRaster {
    width: u32,
    height: u32,
    ids: Vec<u16>,
    /// Pixel count per state.
    pixels: Vec<u32>,
    /// Centre of each state in world degrees, used to decide which side of a
    /// continental boundary it falls on.
    centroids: Vec<[f64; 2]>,
}

/// Paints every admin-1 unit into a state index per pixel.
///
/// Later units overwrite earlier ones where they overlap, which is what makes
/// slivers of disputed border land deterministically resolve rather than
/// leaving holes.
fn rasterise_states(units: &[Unit], options: &Options) -> StateRaster {
    let (width, height) = (options.width, options.height);
    let mut ids = vec![NO_STATE; (width as usize) * (height as usize)];

    for (index, unit) in units.iter().enumerate() {
        let id = index as u16;
        for polygon in &unit.polygons {
            fill_polygon(polygon, width, height, &mut ids, id);
        }
    }

    let pixels = count_pixels(&ids, units.len());
    let centroids = state_centroids(&ids, &pixels, width, height);

    let painted = pixels.iter().map(|p| *p as u64).sum::<u64>();
    log::info!(
        "rasterised {} states onto {} land pixels ({:.1}% of the map)",
        units.len(),
        painted,
        painted as f64 / (width as f64 * height as f64) * 100.0
    );

    StateRaster {
        width,
        height,
        ids,
        pixels,
        centroids,
    }
}

fn count_pixels(ids: &[u16], states: usize) -> Vec<u32> {
    let mut pixels = vec![0u32; states];
    for &id in ids {
        if id != NO_STATE {
            pixels[id as usize] += 1;
        }
    }
    pixels
}

/// Mean position of each state's pixels, in world degrees.
fn state_centroids(ids: &[u16], pixels: &[u32], width: u32, height: u32) -> Vec<[f64; 2]> {
    let mut sum_x = vec![0u64; pixels.len()];
    let mut sum_y = vec![0u64; pixels.len()];
    for (index, &id) in ids.iter().enumerate() {
        if id == NO_STATE {
            continue;
        }
        let slot = id as usize;
        sum_x[slot] += (index % width as usize) as u64;
        sum_y[slot] += (index / width as usize) as u64;
    }

    (0..pixels.len())
        .map(|slot| {
            if pixels[slot] == 0 {
                return [0.0, 0.0];
            }
            let count = f64::from(pixels[slot]);
            [
                (sum_x[slot] as f64 / count + 0.5) / f64::from(width) * 360.0 - 180.0,
                90.0 - (sum_y[slot] as f64 / count + 0.5) / f64::from(height) * 180.0,
            ]
        })
        .collect()
}

/// Scanline fill of a polygon and its holes, using the even-odd rule.
///
/// Sampling at pixel centres is what keeps adjacent polygons from both claiming
/// a shared edge, so borders come out one pixel wide rather than two.
fn fill_polygon(rings: &[Vec<[f64; 2]>], width: u32, height: u32, ids: &mut [u16], id: u16) {
    let (mut min_y, mut max_y) = (f64::INFINITY, f64::NEG_INFINITY);
    for ring in rings {
        for point in ring {
            min_y = min_y.min(point[1]);
            max_y = max_y.max(point[1]);
        }
    }
    if !min_y.is_finite() || !max_y.is_finite() {
        return;
    }

    // Latitude runs north to south down the image.
    let to_row = |lat: f64| (90.0 - lat) / 180.0 * f64::from(height);
    let first_row = to_row(max_y).floor().max(0.0) as u32;
    let last_row = to_row(min_y).ceil().min(f64::from(height)) as u32;

    let mut crossings: Vec<f64> = Vec::new();
    for row in first_row..last_row.min(height) {
        // Latitude at the centre of this row of pixels.
        let lat = 90.0 - (f64::from(row) + 0.5) / f64::from(height) * 180.0;
        crossings.clear();

        for ring in rings {
            for index in 0..ring.len() {
                let a = ring[index];
                let b = ring[(index + 1) % ring.len()];
                // Half-open test: a vertex counts for the edge below it only,
                // so a scanline through a vertex is not counted twice.
                if (a[1] > lat) == (b[1] > lat) {
                    continue;
                }
                let t = (lat - a[1]) / (b[1] - a[1]);
                crossings.push(a[0] + t * (b[0] - a[0]));
            }
        }
        if crossings.len() < 2 {
            continue;
        }
        crossings.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

        let row_start = (row as usize) * (width as usize);
        for span in crossings.chunks_exact(2) {
            let from = ((span[0] + 180.0) / 360.0 * f64::from(width) - 0.5).ceil();
            let to = ((span[1] + 180.0) / 360.0 * f64::from(width) - 0.5).floor();
            if !from.is_finite() || !to.is_finite() || to < from {
                continue;
            }
            let from = from.max(0.0) as u32;
            let to = (to as i64).min(i64::from(width) - 1);
            for x in from..=(to.max(0) as u32) {
                ids[row_start + x as usize] = id;
            }
        }
    }
}

/// Folds states too small to resolve into the neighbour they border most.
///
/// A state occupying a handful of pixels cannot hold provinces and would show
/// up as noise, so microstates become part of a larger neighbour instead — the
/// same treatment a grand strategy map gives Liechtenstein or San Marino.
fn merge_tiny_states(raster: &mut StateRaster, units: &mut [Unit], minimum: u32) -> usize {
    let width = raster.width as usize;
    let height = raster.height as usize;

    // Shared border length between each small state and its neighbours.
    let small: HashSet<u16> = (0..units.len() as u16)
        .filter(|id| {
            let count = raster.pixels[*id as usize];
            count > 0 && count < minimum
        })
        .collect();
    if small.is_empty() {
        return 0;
    }

    let mut shared: HashMap<(u16, u16), u32> = HashMap::new();
    for y in 0..height {
        for x in 0..width {
            let here = raster.ids[y * width + x];
            if here == NO_STATE {
                continue;
            }
            for (nx, ny) in [(x + 1, y), (x, y + 1)] {
                if nx >= width || ny >= height {
                    continue;
                }
                let other = raster.ids[ny * width + nx];
                if other == NO_STATE || other == here {
                    continue;
                }
                if small.contains(&here) {
                    *shared.entry((here, other)).or_insert(0) += 1;
                }
                if small.contains(&other) {
                    *shared.entry((other, here)).or_insert(0) += 1;
                }
            }
        }
    }

    // Pick each small state's most-shared neighbour that is not itself being
    // merged away, so merges cannot chain into a removed state.
    let mut target: HashMap<u16, u16> = HashMap::new();
    for (&(from, into), &length) in &shared {
        if small.contains(&into) {
            continue;
        }
        let better = target
            .get(&from)
            .map(|current| shared.get(&(from, *current)).copied().unwrap_or(0) < length)
            .unwrap_or(true);
        if better {
            target.insert(from, into);
        }
    }

    for (&from, &into) in &target {
        units[from as usize].merged_into = Some(into as usize);
        log::debug!(
            "merging `{}` into `{}`",
            units[from as usize].name,
            units[into as usize].name
        );
    }

    for id in raster.ids.iter_mut() {
        if let Some(&into) = target.get(id) {
            *id = into;
        }
    }
    raster.pixels = count_pixels(&raster.ids, raster.pixels.len());
    raster.centroids = state_centroids(&raster.ids, &raster.pixels, raster.width, raster.height);

    target.len()
}

// --- Subdividing into provinces ---------------------------------------------

struct ProvinceRasterOut {
    width: u32,
    height: u32,
    ids: Vec<u32>,
    count: usize,
    /// The state each province belongs to.
    owner: Vec<u16>,
}

/// Splits every state into contiguous, roughly equal provinces.
///
/// Seeds are laid on a regular grid inside the state and then grown outward in
/// breadth-first order, which keeps every province connected and shaped by its
/// state's real outline rather than by a rectangle.
fn subdivide(raster: &StateRaster, units: &[Unit], options: &Options) -> ProvinceRasterOut {
    let width = raster.width as usize;
    let height = raster.height as usize;
    let mut ids = vec![NO_PROVINCE; width * height];
    let mut owner: Vec<u16> = Vec::new();

    // Pixels belonging to each state, gathered in one pass rather than by
    // rescanning the raster once per state.
    let mut members: Vec<Vec<u32>> = vec![Vec::new(); units.len()];
    for (index, &id) in raster.ids.iter().enumerate() {
        if id != NO_STATE {
            members[id as usize].push(index as u32);
        }
    }

    let mut next_province = 0u32;
    for (state, pixels) in members.iter().enumerate() {
        if pixels.is_empty() {
            continue;
        }
        let wanted = ((pixels.len() as u32) / options.province_pixels).clamp(1, 4000) as usize;
        let seeds = place_seeds(pixels, wanted, width, raster);

        // Multi-source breadth-first growth: every pixel joins whichever seed
        // reaches it first, so provinces meet along a natural midline.
        let mut queue: std::collections::VecDeque<u32> = std::collections::VecDeque::new();
        for &seed in &seeds {
            ids[seed as usize] = next_province;
            owner.push(state as u16);
            next_province += 1;
            queue.push_back(seed);
        }

        while let Some(index) = queue.pop_front() {
            let province = ids[index as usize];
            let x = (index as usize) % width;
            let y = (index as usize) / width;
            let mut visit = |nx: usize, ny: usize, queue: &mut std::collections::VecDeque<u32>| {
                let neighbour = ny * width + nx;
                if raster.ids[neighbour] as usize == state && ids[neighbour] == NO_PROVINCE {
                    ids[neighbour] = province;
                    queue.push_back(neighbour as u32);
                }
            };
            if x > 0 {
                visit(x - 1, y, &mut queue);
            }
            if x + 1 < width {
                visit(x + 1, y, &mut queue);
            }
            if y > 0 {
                visit(x, y - 1, &mut queue);
            }
            if y + 1 < height {
                visit(x, y + 1, &mut queue);
            }
        }

        // A state made of disconnected islands can leave pixels unreached; give
        // each leftover blob its own province so no land goes unclaimed.
        for &pixel in pixels {
            if ids[pixel as usize] != NO_PROVINCE {
                continue;
            }
            let province = next_province;
            next_province += 1;
            owner.push(state as u16);
            ids[pixel as usize] = province;
            queue.push_back(pixel);
            while let Some(index) = queue.pop_front() {
                let x = (index as usize) % width;
                let y = (index as usize) / width;
                for (nx, ny) in neighbours(x, y, width, height) {
                    let neighbour = ny * width + nx;
                    if raster.ids[neighbour] as usize == state && ids[neighbour] == NO_PROVINCE {
                        ids[neighbour] = province;
                        queue.push_back(neighbour as u32);
                    }
                }
            }
        }
    }

    ProvinceRasterOut {
        width: raster.width,
        height: raster.height,
        ids,
        count: next_province as usize,
        owner,
    }
}

fn neighbours(x: usize, y: usize, width: usize, height: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::with_capacity(4);
    if x > 0 {
        out.push((x - 1, y));
    }
    if x + 1 < width {
        out.push((x + 1, y));
    }
    if y > 0 {
        out.push((x, y - 1));
    }
    if y + 1 < height {
        out.push((x, y + 1));
    }
    out
}

/// Chooses evenly spaced starting pixels inside a state.
fn place_seeds(pixels: &[u32], wanted: usize, width: usize, raster: &StateRaster) -> Vec<u32> {
    if wanted <= 1 {
        return vec![pixels[pixels.len() / 2]];
    }

    // Grid spacing that yields roughly `wanted` cells over the state's area.
    let spacing = ((pixels.len() as f64) / (wanted as f64)).sqrt().max(1.0) as usize;
    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    let mut seeds = Vec::with_capacity(wanted);

    for &pixel in pixels {
        let x = (pixel as usize) % width;
        let y = (pixel as usize) / width;
        let cell = (x / spacing, y / spacing);
        if seen.insert(cell) {
            seeds.push(pixel);
        }
    }

    // A long thin state can produce more cells than asked for; that is fine and
    // better than provinces that straddle a strait.
    if seeds.is_empty() {
        seeds.push(pixels[0]);
    }
    let _ = raster;
    seeds
}

// --- Output ------------------------------------------------------------------

/// Turns a province index into a distinct colour.
///
/// Multiplying by an odd constant modulo 2^24 is a bijection, so every province
/// is guaranteed a unique colour, and consecutive provinces land far apart in
/// colour space — which matters because the result has to be editable by eye.
fn province_color(index: u32) -> Rgb {
    let key = (index.wrapping_add(1).wrapping_mul(0x009E_3779)) & 0x00FF_FFFF;
    // Zero is reserved for "no province"; the multiplier cannot produce it for
    // any index below 2^24, but guard anyway.
    Rgb::from_key(if key == 0 { 1 } else { key })
}

fn write_image(options: &Options, provinces: &ProvinceRasterOut) -> Result<()> {
    std::fs::create_dir_all(&options.out)?;
    let path = options.out.join("provinces.png");

    let mut rgb = vec![0u8; (provinces.width as usize) * (provinces.height as usize) * 3];
    let palette: Vec<Rgb> = (0..provinces.count as u32).map(province_color).collect();
    for (index, &province) in provinces.ids.iter().enumerate() {
        if province == NO_PROVINCE {
            continue; // stays black, which the loader reads as ocean
        }
        let color = palette[province as usize].0;
        rgb[index * 3..index * 3 + 3].copy_from_slice(&color);
    }

    let file = std::fs::File::create(&path)
        .with_context(|| format!("could not create {}", path.display()))?;
    let mut encoder = png::Encoder::new(
        std::io::BufWriter::new(file),
        provinces.width,
        provinces.height,
    );
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    // The image is flat colour regions, so filtering costs time and saves
    // nothing; compression does the work.
    encoder.set_filter(png::Filter::NoFilter);
    encoder.set_compression(png::Compression::High);

    let mut writer = encoder.write_header()?;
    writer.write_image_data(&rgb)?;
    writer.finish()?;

    let size = std::fs::metadata(&path)?.len();
    log::info!(
        "wrote {} ({:.1} MiB)",
        path.display(),
        size as f64 / (1024.0 * 1024.0)
    );
    Ok(())
}

fn write_definitions(
    options: &Options,
    units: &[Unit],
    states: &StateRaster,
    provinces: &ProvinceRasterOut,
    continents: &HashMap<String, &'static str>,
) -> Result<()> {
    // Region keys, from the source's own region names where it has them and
    // from the country itself where it does not.
    let mut region_rows: Vec<RegionRow> = Vec::new();
    let mut region_keys: HashSet<String> = HashSet::new();

    let mut state_rows: Vec<StateRow> = Vec::new();
    let mut state_keys: Vec<Option<String>> = vec![None; units.len()];
    let mut used_state_keys: HashSet<String> = HashSet::new();

    // Only states that actually own provinces get defined; a state with no
    // provinces would fail hierarchy validation.
    let mut owns_provinces = vec![false; units.len()];
    for &owner in &provinces.owner {
        owns_provinces[owner as usize] = true;
    }

    for (index, unit) in units.iter().enumerate() {
        if unit.merged_into.is_some() || !owns_provinces[index] {
            continue;
        }
        // The country's continent is only a default; a state that falls on the
        // far side of a continental boundary is assigned by geography instead.
        let default = continents.get(&unit.country).copied().unwrap_or("oceania");
        let continent =
            continent_for_state(&unit.country, &unit.name, states.centroids[index], default);

        let (region_key, region_name) = match &unit.region {
            Some(region) => (
                format!("{}_{}", slug(&unit.country), slug(region)),
                region.clone(),
            ),
            // No region in the source: the country stands as its own region.
            None => (slug(&unit.country), unit.country_name.clone()),
        };
        // A region belongs to exactly one continent, so a country split by a
        // continental boundary needs one region per side rather than a single
        // region that straddles it.
        let (region_key, region_name) = if continent == default {
            (region_key, region_name)
        } else {
            (
                format!("{region_key}_{continent}"),
                format!("{region_name} ({})", continent.replace('_', " ")),
            )
        };
        if region_keys.insert(region_key.clone()) {
            region_rows.push(RegionRow {
                key: region_key.clone(),
                name: region_name,
                continent: continent.to_owned(),
            });
        }

        let mut key = format!("{}_{}", slug(&unit.country), slug(&unit.name));
        let mut suffix = 2;
        while !used_state_keys.insert(key.clone()) {
            key = format!("{}_{}_{suffix}", slug(&unit.country), slug(&unit.name));
            suffix += 1;
        }

        state_keys[index] = Some(key.clone());
        state_rows.push(StateRow {
            key,
            name: unit.name.clone(),
            region: region_key,
            country: Some(unit.country.clone()),
        });
    }

    // Provinces are numbered per state so their names read sensibly.
    let mut per_state: HashMap<u16, u32> = HashMap::new();
    let mut province_rows = Vec::with_capacity(provinces.count);
    for index in 0..provinces.count {
        let owner = provinces.owner[index];
        let Some(state_key) = state_keys[owner as usize].clone() else {
            continue;
        };
        let ordinal = per_state.entry(owner).or_insert(0);
        *ordinal += 1;
        province_rows.push(ProvinceRow {
            color: province_color(index as u32),
            name: format!("{} {}", units[owner as usize].name, ordinal),
            state: state_key,
            is_water: false,
        });
    }

    moc_map::write_definitions(&options.out, &province_rows, &state_rows, &region_rows)?;
    log::info!(
        "wrote {} provinces, {} states and {} regions across {} continents",
        province_rows.len(),
        state_rows.len(),
        region_rows.len(),
        region_rows
            .iter()
            .map(|region| region.continent.clone())
            .collect::<HashSet<_>>()
            .len()
    );
    Ok(())
}

/// The continent a single state belongs to.
///
/// Continents are geographic, so a country that straddles a continental
/// boundary is split by it rather than being assigned wholesale to whichever
/// side its capital happens to sit on. The country's own continent is only the
/// default, used for the great majority of states that do not straddle
/// anything.
///
/// The boundaries here are the conventional ones, tested against each state's
/// centroid. That is an approximation — a state whose centroid falls on the
/// wrong side of the line is misassigned — but at admin-1 granularity it lands
/// every Russian and Turkish division on the correct side.
fn continent_for_state(
    country: &str,
    state_name: &str,
    centroid: [f64; 2],
    default: &'static str,
) -> &'static str {
    let (lon, lat) = (centroid[0], centroid[1]);
    match country {
        // Europe ends at the Urals. Everything east of them is Siberia, which
        // puts Yekaterinburg and Chelyabinsk in Asia and Perm and Komi in
        // Europe, as the conventional line does.
        "RUS" => {
            if lon < 60.0 {
                "europe"
            } else {
                "siberia"
            }
        }
        // European Turkey is Eastern Thrace: west of the Bosphorus *and* north
        // of the Sea of Marmara. Longitude alone is not enough — it would hand
        // over Izmir, Aydin and the rest of the Aegean coast, which is
        // Anatolia and lies west of the Bosphorus only by accident of the
        // coastline's shape.
        "TUR" => {
            if lon < 29.5 && lat > 40.5 {
                "europe"
            } else {
                "middle_east"
            }
        }
        // New Guinea is one island and belongs to Oceania whole, but the
        // border across it puts the western half inside Indonesia, whose
        // continent is otherwise Asia.
        "IDN" => {
            if state_name.contains("Papua") || state_name.contains("Irian") {
                "oceania"
            } else {
                "asia"
            }
        }
        // Kazakhstan west of the Ural River is conventionally Europe.
        "KAZ" => {
            if lon < 52.0 {
                "europe"
            } else {
                "central_asia"
            }
        }
        // The Isthmus of Panama. Two conventions exist: most atlases put the
        // divide at the Darién watershed on the Colombia border, leaving all
        // of Panama in North America, while the Panama Canal is the other
        // recognised line. The canal is used here because a waterway is a
        // divide a player can see, and it puts the Darién on the southern side
        // where its geography and its isolation both belong.
        "PAN" => {
            if lon < -79.6 {
                "north_america"
            } else {
                "south_america"
            }
        }
        // The Sinai is in Asia; the rest of Egypt is African. Matched by name
        // because a longitude test cannot separate Sinai from the Red Sea
        // governorate on the African side of the Gulf of Suez.
        "EGY" => {
            if state_name.contains("Sina") {
                "middle_east"
            } else {
                "africa"
            }
        }
        _ => default,
    }
}

/// Turns a display name into a stable lowercase key.
///
/// Accented letters are folded to their ASCII base rather than dropped, so
/// `Entre Ríos` becomes `entre_rios` and not `entre_r_os`.
fn slug(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last_dash = true;
    for character in text.chars() {
        let folded = fold_accent(character);
        if folded.is_ascii_alphanumeric() {
            out.push(folded.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            out.push('_');
            last_dash = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() { "x".to_owned() } else { out }
}

/// Maps a Latin letter with a diacritic to its base letter.
///
/// Only the ranges that actually appear in place names are covered; anything
/// else falls through and is treated as a separator.
fn fold_accent(character: char) -> char {
    match character {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'ī' | 'į' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' | 'ō' | 'ő' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' => 'u',
        'ç' | 'ć' | 'č' => 'c',
        'ñ' | 'ń' | 'ň' => 'n',
        'ş' | 'š' | 'ś' => 's',
        'ž' | 'ź' | 'ż' => 'z',
        'ý' | 'ÿ' => 'y',
        'ğ' => 'g',
        'ł' => 'l',
        'ř' => 'r',
        'ť' | 'ţ' => 't',
        'đ' => 'd',
        other if other.is_ascii() => other,
        other => other.to_lowercase().next().unwrap_or(other),
    }
}
