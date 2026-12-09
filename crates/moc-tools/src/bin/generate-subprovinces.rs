//! Writes a starter sub-province map: the big cities cut out of the provinces they stand in.
//!
//! ```text
//! ne_10m_populated_places.geojson + provinces.png
//!         ↓  generate-subprovinces
//! subprovinces.png   one painted colour per sub-province (black is none)
//! subprovinces.csv   hex, name, province
//! ```
//!
//! Every place with a million people or more (and the larger half-million ones) is cut out of its province: a disc
//! round the city, as wide as a metro area of that size, which never takes more than most of the province and
//! never less than a sliver. What the discs leave is one more sub-province, the rest of the province, so the
//! sub-provinces of a province always cover all of it. A province with no such city is left whole, which is one
//! sub-province, itself. This is only where the map starts: it is meant to be repainted in the map editor.
//!
//! ```text
//! cargo run --release --bin generate-subprovinces -- \
//!     --assets assets --places ne_10m_populated_places.geojson
//! ```

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use moc_map::{NO_PROVINCE, ProvinceRaster};

/// A place of at least this many people is cut out of its province.
const MINIMUM_PEOPLE: f64 = 500_000.0;
/// The most cities cut out of one province.
const MOST_PER_PROVINCE: usize = 5;
/// A city's piece is never less than this share of its province, nor more than this.
const LEAST_SHARE: f64 = 0.02;
const MOST_SHARE: f64 = 0.7;

struct City {
    name: String,
    people: f64,
    x: f64,
    y: f64,
    lat: f64,
}

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let mut assets = PathBuf::from("assets");
    let mut places = PathBuf::from("ne_10m_populated_places.geojson");
    let mut arguments = std::env::args().skip(1);
    while let Some(flag) = arguments.next() {
        let mut value = |what: &str| {
            arguments
                .next()
                .map(PathBuf::from)
                .with_context(|| format!("`{flag}` needs {what} after it"))
        };
        match flag.as_str() {
            "--assets" => assets = value("a path")?,
            "--places" => places = value("a file")?,
            other => bail!("unrecognised argument `{other}`"),
        }
    }

    let map = assets.join(moc_map::MAP_DIRECTORY);
    let hierarchy = moc_map::load_hierarchy(&map).context("loading the map hierarchy")?;
    let raster = ProvinceRaster::load(&map.join("provinces.png"), &hierarchy)
        .context("loading the province raster")?;
    let (width, height) = (raster.width() as usize, raster.height() as usize);

    // Cities, by the province they are in.
    let text = std::fs::read_to_string(&places)
        .with_context(|| format!("reading {}", places.display()))?;
    let json: serde_json::Value = serde_json::from_str(&text)?;
    let mut by_province: BTreeMap<u16, Vec<City>> = BTreeMap::new();
    for feature in json["features"].as_array().context("no features")? {
        let properties = &feature["properties"];
        let people = properties["POP_MAX"].as_f64().unwrap_or(0.0);
        if people < MINIMUM_PEOPLE {
            continue;
        }
        let (Some(lon), Some(lat)) = (
            feature["geometry"]["coordinates"][0].as_f64(),
            feature["geometry"]["coordinates"][1].as_f64(),
        ) else {
            continue;
        };
        let Some((x, y)) = raster.world_to_pixel(lon as f32, lat as f32) else {
            continue;
        };
        let Some(province) = moc_tools::deposits::nearest_land_province(&hierarchy, &raster, x, y)
        else {
            continue;
        };
        by_province
            .entry(province.0 as u16)
            .or_default()
            .push(City {
                name: properties["NAME"].as_str().unwrap_or("City").to_owned(),
                people,
                x: f64::from(x),
                y: f64::from(y),
                lat,
            });
    }

    let ids = raster.ids();
    let mut painted = vec![0u8; width * height * 3];
    let mut rows: Vec<(String, String, String)> = Vec::new();
    let mut used: HashSet<u32> = HashSet::new();
    let mut next = 0u32;
    let mut colour = || loop {
        next += 1;
        // Spread the colours out so neighbours read apart, and never black or a repeat.
        let key = next.wrapping_mul(0x9E37_79B1) >> 8 & 0x00FF_FFFF;
        if key != 0 && used.insert(key) {
            return key;
        }
    };

    for (province, mut cities) in by_province {
        cities.sort_by(|a, b| b.people.total_cmp(&a.people));
        cities.truncate(MOST_PER_PROVINCE);
        let id = moc_map::ProvinceId(u32::from(province));
        let (Some(shape), Some(row)) = (raster.shape(id), hierarchy.province(id)) else {
            continue;
        };
        let total = f64::from(shape.pixels);
        // How wide a city is: about 20 km for a million people, wider for a bigger one (and the pixel is about
        // 4.9 km high and as wide at the equator).
        let reach = |city: &City| {
            let km = 8.0 + 12.0 * (city.people / 1.0e6).sqrt();
            let across = (km / 4.88).max(2.0);
            (across, across / city.lat.to_radians().cos().abs().max(0.2))
        };
        // Which city, if any, each pixel of the province belongs to.
        let mut owner: Vec<(usize, usize, usize)> = Vec::new();
        let mut size = vec![0u32; cities.len()];
        for y in shape.min[1] as usize..=shape.max[1] as usize {
            for x in shape.min[0] as usize..=shape.max[0] as usize {
                if ids[y * width + x] != province {
                    continue;
                }
                let mut best: Option<(usize, f64)> = None;
                for (at, city) in cities.iter().enumerate() {
                    let (down, along) = reach(city);
                    let dy = (y as f64 - city.y) / down;
                    let dx = (x as f64 - city.x) / along;
                    let distance = dx * dx + dy * dy;
                    if distance <= 1.0 && best.is_none_or(|(_, nearest)| distance < nearest) {
                        best = Some((at, distance));
                    }
                }
                if let Some((at, _)) = best {
                    owner.push((x, y, at));
                    size[at] += 1;
                }
            }
        }
        // A city whose piece is a sliver or nearly the lot is not a part of the province: leave it out.
        let keep: Vec<bool> = size
            .iter()
            .map(|&pixels| {
                let share = f64::from(pixels) / total;
                (LEAST_SHARE..=MOST_SHARE).contains(&share)
            })
            .collect();
        if !keep.iter().any(|keep| *keep) {
            continue;
        }
        let parent_hex = row.color.to_hex();
        let mut colours: Vec<Option<u32>> = vec![None; cities.len()];
        for (at, city) in cities.iter().enumerate() {
            if keep[at] {
                let key = colour();
                colours[at] = Some(key);
                rows.push((format!("{key:06X}"), city.name.clone(), parent_hex.clone()));
            }
        }
        let rest = colour();
        rows.push((
            format!("{rest:06X}"),
            format!("Rest of {}", row.name),
            parent_hex,
        ));
        // The province, painted: the cities' pieces and the rest.
        let mut taken: HashSet<(usize, usize)> = HashSet::new();
        for (x, y, at) in owner {
            if let Some(key) = colours[at] {
                put(&mut painted, width, x, y, key);
                taken.insert((x, y));
            }
        }
        for y in shape.min[1] as usize..=shape.max[1] as usize {
            for x in shape.min[0] as usize..=shape.max[0] as usize {
                if ids[y * width + x] == province && !taken.contains(&(x, y)) {
                    put(&mut painted, width, x, y, rest);
                }
            }
        }
    }
    let _ = NO_PROVINCE;

    let image = map.join("subprovinces.png");
    let file = std::io::BufWriter::new(std::fs::File::create(&image)?);
    let mut encoder = png::Encoder::new(file, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder.write_header()?.write_image_data(&painted)?;

    rows.sort();
    let mut writer = csv::Writer::from_path(map.join("subprovinces.csv"))?;
    writer.write_record(["hex", "name", "province"])?;
    for (hex, name, province) in &rows {
        writer.write_record([hex, name, province])?;
    }
    writer.flush()?;
    log::info!("{} sub-provinces written", rows.len());
    Ok(())
}

fn put(image: &mut [u8], width: usize, x: usize, y: usize, key: u32) {
    let at = (y * width + x) * 3;
    image[at] = (key >> 16) as u8;
    image[at + 1] = (key >> 8) as u8;
    image[at + 2] = key as u8;
}
