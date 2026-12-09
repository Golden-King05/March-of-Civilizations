//! Says which province each point of a table is in.
//!
//! ```text
//! points.csv   lat, lon, ...   (any other columns are carried along)
//!      ↓  locate-provinces
//! located.csv  the same rows with a `hex` column: the province the point is in
//! ```
//!
//! A point a little offshore, or on a lake, is given to the nearest land province, as
//! `place-deposits` does. It is how the table of real industries in
//! `assets/economy/start_industry_2016.csv` is built from datasets of plants and mines
//! that know only latitudes and longitudes (see `tools/build-start-industry.py`).
//!
//! ```text
//! cargo run --release --bin locate-provinces -- --assets assets points.csv located.csv
//! ```

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use moc_map::ProvinceRaster;
use moc_tools::deposits;

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let mut assets = PathBuf::from("assets");
    let mut files: Vec<PathBuf> = Vec::new();
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--assets" => {
                assets = arguments
                    .next()
                    .map(PathBuf::from)
                    .context("`--assets` needs a path after it")?;
            }
            other if other.starts_with("--") => bail!("unrecognised argument `{other}`"),
            other => files.push(PathBuf::from(other)),
        }
    }
    let [input, output] = files.as_slice() else {
        bail!("usage: locate-provinces [--assets assets] <points.csv> <located.csv>");
    };

    let map = assets.join(moc_map::MAP_DIRECTORY);
    let hierarchy = moc_map::load_hierarchy(&map).context("loading the map hierarchy")?;
    let raster = ProvinceRaster::load(&map.join("provinces.png"), &hierarchy)
        .context("loading the province raster")?;

    let mut reader = csv::ReaderBuilder::new()
        .from_path(input)
        .with_context(|| format!("reading {}", input.display()))?;
    let headers = reader.headers()?.clone();
    let column = |name: &str| {
        headers
            .iter()
            .position(|header| header == name)
            .with_context(|| format!("{} has no `{name}` column", input.display()))
    };
    let (lat, lon) = (column("lat")?, column("lon")?);
    let mut writer =
        csv::Writer::from_path(output).with_context(|| format!("writing {}", output.display()))?;
    let mut header: Vec<&str> = headers.iter().collect();
    header.push("hex");
    writer.write_record(&header)?;
    let (mut placed, mut lost) = (0usize, 0usize);
    for record in reader.records() {
        let record = record?;
        let (Ok(la), Ok(lo)) = (record[lat].parse::<f32>(), record[lon].parse::<f32>()) else {
            lost += 1;
            continue;
        };
        let Some(province) = deposits::province_at(&hierarchy, &raster, la, lo) else {
            lost += 1;
            continue;
        };
        let Some(row) = hierarchy.province(province) else {
            lost += 1;
            continue;
        };
        let mut out: Vec<String> = record.iter().map(str::to_owned).collect();
        out.push(row.color.to_hex());
        writer.write_record(&out)?;
        placed += 1;
    }
    writer.flush()?;
    log::info!("{placed} points placed, {lost} had nowhere near them to go");
    Ok(())
}
