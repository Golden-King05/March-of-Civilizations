//! Puts the deposits in `point_deposits.csv` into the table the game reads.
//!
//! ```text
//! point_deposits.csv      good, latitude, longitude, size, access, note   (authored)
//!         ↓  place-deposits
//! province_deposits.csv   hex, good, size, access, note                   (the game's)
//! ```
//!
//! Each deposit is dropped into the province its coordinates are in. Nothing else in
//! the table is touched, and a deposit already there is left alone, so this can be run
//! again whenever a line is added. The table is the truth: once a deposit is in it, it
//! can be edited in the map editor like any other, and this tool will not move it back.
//!
//! ```text
//! cargo run --release --bin place-deposits -- --assets assets
//! ```
//!
//! Pass `--check` to change nothing and fail if any deposit in the file is not in the
//! table where its coordinates say it should be.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use moc_map::ProvinceRaster;
use moc_tools::deposits;

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let mut assets = PathBuf::from("assets");
    let mut check = false;
    let mut arguments = std::env::args().skip(1);
    while let Some(flag) = arguments.next() {
        match flag.as_str() {
            "--assets" => {
                assets = arguments
                    .next()
                    .map(PathBuf::from)
                    .context("`--assets` needs a path after it")?;
            }
            "--check" => check = true,
            other => bail!("unrecognised argument `{other}`"),
        }
    }

    let map = assets.join(moc_map::MAP_DIRECTORY);
    let catalogue = moc_core::Catalogue::load(&assets).context("loading the goods catalogue")?;
    let hierarchy = moc_map::load_hierarchy(&map).context("loading the map hierarchy")?;
    let raster = ProvinceRaster::load(&map.join("provinces.png"), &hierarchy)
        .context("loading the province raster")?;

    let points = deposits::read_points(&assets.join("economy/point_deposits.csv"), &catalogue)?;
    let wanted = deposits::resolve(&points, &hierarchy, &raster)?;
    let path = map.join("province_deposits.csv");
    let mut table = deposits::read_table(&path)?;
    let before = table.clone();
    let merged = deposits::merge(&mut table, &wanted);

    if check {
        if merged.added > 0 {
            bail!(
                "{} deposit(s) in point_deposits.csv are not in province_deposits.csv \
                 where their coordinates put them; run place-deposits",
                merged.added
            );
        }
        log::info!("all {} placed deposits are in the table", wanted.len());
        return Ok(());
    }
    if table != before {
        deposits::write_table(&path, &table)?;
    }
    log::info!(
        "{} deposits placed: {} added, {} already there",
        wanted.len(),
        merged.added,
        merged.present
    );
    Ok(())
}
