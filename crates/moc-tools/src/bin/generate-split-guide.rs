//! Writes the "areas that need splitting" guide layer for the map editor.
//!
//! The province map is a first version, and the places that most need more
//! provinces are the ones where one province hides real differences: a whole
//! metro in a single province, a whole state, or a large province where several
//! peoples overlap. `moc_tools::split_guide` decides which; this tool runs it
//! over the shipped map and writes the flagged provinces' outlines as GeoJSON,
//! which `moc-editor` loads from `<map>/guides/` as a toggleable layer.
//!
//! ```text
//! cargo run --release --bin generate-split-guide -- --map assets/map
//! ```

use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use moc_map::{CultureTable, PopulationTable, ProvinceRaster, TraceOptions};
use moc_tools::split_guide::{Candidate, assess, feature};

/// The year the guide reads peoples and population for.
const YEAR: i32 = 2016;

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let mut map = PathBuf::from("assets/map");
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--map" => map = PathBuf::from(arguments.next().context("`--map` needs a directory")?),
            "--help" | "-h" => {
                println!("generate-split-guide --map <dir>");
                return Ok(());
            }
            other => bail!("unrecognised argument `{other}`"),
        }
    }

    let hierarchy = moc_map::load_hierarchy(&map)
        .with_context(|| format!("loading the map definitions in {}", map.display()))?;
    let image = map.join(moc_map::definitions::PROVINCE_IMAGE);
    let raster = ProvinceRaster::load(&image, &hierarchy)
        .with_context(|| format!("loading {}", image.display()))?;
    let population = PopulationTable::load(&map, &hierarchy).context("loading population.csv")?;
    let cultures = CultureTable::load(&map, &hierarchy);

    let pixel_area = (360.0 / raster.width() as f32) * (180.0 / raster.height() as f32);
    let area_of = |id| {
        raster
            .shape(id)
            .map_or(0.0, |shape| shape.pixels as f32 * pixel_area)
    };

    // A state's land area, to tell a whole-state province from a county.
    let mut state_area: HashMap<_, f32> = HashMap::new();
    for province in hierarchy.provinces().iter().filter(|p| !p.is_water) {
        *state_area.entry(province.state).or_default() += area_of(province.id);
    }

    let mut candidates = Vec::new();
    for province in hierarchy.provinces().iter().filter(|p| !p.is_water) {
        let state = hierarchy.state(province.state).context("province state")?;
        // The guide is about the 2016 peoples map, which only covers the US.
        if state.country.as_deref() != Some("USA") {
            continue;
        }
        let area = area_of(province.id);
        let total = state_area.get(&province.state).copied().unwrap_or(area);
        candidates.push(Candidate {
            name: province.name.clone(),
            state: state.key.clone(),
            hex: province.color.to_hex(),
            population: u64::from(population.get(YEAR, province.id)),
            area,
            state_share: if total > 0.0 { area / total } else { 0.0 },
            state_area: total,
            shares: cultures
                .of(province.id, YEAR)
                .into_iter()
                .filter(|share| share.culture != "other")
                .map(|share| (share.culture, share.share))
                .collect(),
        });
    }

    let outlines = moc_map::trace(
        &raster,
        hierarchy.provinces().len(),
        &TraceOptions::default(),
    );
    let mut flagged: Vec<(Candidate, moc_tools::split_guide::Flag, Vec<Vec<[f32; 2]>>)> =
        Vec::new();
    for candidate in candidates {
        let Some(flag) = assess(&candidate) else {
            continue;
        };
        let Some(id) = hierarchy.province_by_color(
            moc_map::Rgb::parse_hex(&candidate.hex).context("candidate colour")?,
        ) else {
            continue;
        };
        let rings = outlines
            .iter()
            .find(|outline| outline.province == id)
            .map(|outline| outline.rings.clone())
            .unwrap_or_default();
        if rings.is_empty() {
            continue;
        }
        flagged.push((candidate, flag, rings));
    }
    // Most urgent first, then the biggest.
    flagged.sort_by(|a, b| {
        a.1.priority
            .cmp(&b.1.priority)
            .then(b.0.population.cmp(&a.0.population))
    });

    let features: Vec<serde_json::Value> = flagged
        .iter()
        .map(|(candidate, flag, rings)| feature(candidate, flag, rings))
        .collect();
    let document = serde_json::json!({
        "type": "FeatureCollection",
        "name": "Areas that need splitting",
        "features": features,
    });
    let directory = map.join("guides");
    std::fs::create_dir_all(&directory)?;
    let path = directory.join("split_guide.geojson");
    std::fs::write(&path, serde_json::to_string(&document)?)?;
    for priority in 1..=3u8 {
        log::info!(
            "priority {priority}: {} provinces",
            flagged.iter().filter(|f| f.1.priority == priority).count()
        );
    }
    log::info!("wrote {} ({} features)", path.display(), flagged.len());
    Ok(())
}
