//! Finds the provinces that are made of more than one island.
//!
//! ```text
//! provinces.png  ->  generate-islands  ->  province_islands.csv
//! ```
//!
//! A province is a colour on the map, and a colour can be in several pieces: the Aleutians are one province, and so
//! are the Michigan Islands, and Malta with Gozo. A piece is a set of pixels of one province that touch one another
//! (the map wraps at the date line). Specks smaller than `MIN_PIECE` pixels are not counted: they are the artefacts of
//! drawing a coast, not islands anybody lives on.
//!
//! One row per province that has two pieces or more:
//!
//! ```text
//! hex,pieces,main_share
//! ```
//!
//! `main_share` is the share of the province's land (the pieces that count) that is in its biggest piece, which the game
//! takes to be the island that has the province's main port; the rest it takes to be the outlying islands, and what
//! has to be carried between them (`docs/trade-and-ports.md`).
//!
//! ```text
//! cargo run --release --bin generate-islands -- --assets assets
//! ```

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use moc_map::NO_PROVINCE;
use moc_map::ProvinceRaster;

/// The fewest pixels a piece has to have to be an island. At 8192 pixels round the world, one pixel is about
/// five kilometres of the equator, so two is a few dozen square kilometres.
const MIN_PIECE: u32 = 2;

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let mut assets = PathBuf::from("assets");
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--assets" => {
                assets = arguments
                    .next()
                    .map(PathBuf::from)
                    .context("`--assets` needs a path after it")?;
            }
            other => bail!("unrecognised argument `{other}`"),
        }
    }
    let map = assets.join(moc_map::MAP_DIRECTORY);
    let hierarchy = moc_map::load_hierarchy(&map).context("loading the map hierarchy")?;
    let raster = ProvinceRaster::load(&map.join("provinces.png"), &hierarchy)
        .context("loading the province raster")?;
    let (width, height) = (raster.width() as usize, raster.height() as usize);
    let ids = raster.ids();

    // Flood fill every piece, one province at a time, with a stack and a visited map.
    let mut seen = vec![false; ids.len()];
    let mut pieces: Vec<Vec<u32>> = vec![Vec::new(); hierarchy.provinces().len().max(65536)];
    let mut stack: Vec<usize> = Vec::new();
    for start in 0..ids.len() {
        let id = ids[start];
        if id == NO_PROVINCE || seen[start] {
            continue;
        }
        let mut area = 0u32;
        seen[start] = true;
        stack.push(start);
        while let Some(at) = stack.pop() {
            area += 1;
            let (x, y) = (at % width, at / width);
            let mut visit = |other: usize| {
                if ids[other] == id && !seen[other] {
                    seen[other] = true;
                    stack.push(other);
                }
            };
            visit(y * width + (x + 1) % width);
            visit(y * width + (x + width - 1) % width);
            if y > 0 {
                visit((y - 1) * width + x);
            }
            if y + 1 < height {
                visit((y + 1) * width + x);
            }
        }
        pieces[id as usize].push(area);
    }

    let mut rows = Vec::new();
    for province in hierarchy.provinces() {
        // Lakes and seas are not made of islands: the islands in them are somebody else's.
        if province.is_water {
            continue;
        }
        let id = province.id.0 as usize;
        let mut counted: Vec<u32> = pieces[id]
            .iter()
            .copied()
            .filter(|area| *area >= MIN_PIECE)
            .collect();
        if counted.len() < 2 {
            continue;
        }
        counted.sort_unstable_by(|a, b| b.cmp(a));
        let total: u32 = counted.iter().sum();
        rows.push((
            province.color.to_hex(),
            counted.len(),
            f64::from(counted[0]) / f64::from(total),
        ));
    }
    let path = map.join("province_islands.csv");
    let mut out = String::from(
        "# Provinces made of more than one island, found by `generate-islands` from provinces.png.\n\
         #   hex         the province.\n\
         #   pieces      how many islands (pieces of the province that touch one another) it is in.\n\
         #   main_share  the share of its land that is on its biggest island.\n\
         hex,pieces,main_share\n",
    );
    for (hex, count, share) in &rows {
        out.push_str(&format!("{hex},{count},{share:.3}\n"));
    }
    std::fs::write(&path, out).with_context(|| format!("writing {}", path.display()))?;
    println!("{} island provinces -> {}", rows.len(), path.display());
    Ok(())
}
