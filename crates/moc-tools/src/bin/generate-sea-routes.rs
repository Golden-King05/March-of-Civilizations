//! Works out how far it is by sea between the world's coasts (`docs/shipping.md`).
//!
//! ```text
//! provinces.png, province_resources.csv, canals.csv, sea_passages.csv  ->  generate-sea-routes  ->  sea_routes.csv
//! ```
//!
//! The sea is a grid of quarter degrees: a cell is water where the province map is mostly unpainted, then the narrows
//! and barriers of `sea_passages.csv` are applied. Coasts are gathered into **anchorages** about 600 km of water apart,
//! each province with a harbour knows which lie off it, and the shortest way over open water is measured between every
//! pair of anchorages and canal ends. Canals are not part of the water: the game puts them in, with their tolls.
//!
//! ```text
//! cargo run --release -p moc-tools --bin generate-sea-routes -- --assets assets
//! ```

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::path::PathBuf;

use anyhow::{Context, Result, anyhow, bail};
use moc_map::{NO_PROVINCE, ProvinceId, ProvinceRaster, ResourceTable};
use rayon::prelude::*;

/// Cells round the world and from pole to pole.
const WIDE: usize = 1440;
const HIGH: usize = 720;
/// A cell's side, in degrees.
const CELL: f64 = 360.0 / WIDE as f64;
/// The share of a cell that must be unpainted for a ship to use it: low, so that narrow seas stay open.
const SEA_SHARE: f32 = 0.35;
/// Anchorages are about this far apart by water, in kilometres.
const ANCHORAGE_REACH: u32 = 600;
/// A sea of fewer cells than this is a pond no merchant ship sails: no anchorage is put on it.
const SMALLEST_SEA: usize = 10;
/// Steps to a neighbour wander from the straight line, so measured ways are shortened by this.
const STRAIGHTEN: f64 = 0.95;
/// Marks no way.
const FAR: u32 = u32::MAX;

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
    let resources = ResourceTable::load(&map, &hierarchy);
    let canals = moc_core::canal::parse(&std::fs::read_to_string(map.join("canals.csv"))?)
        .map_err(|error| anyhow!(error))?;
    let passages = std::fs::read_to_string(map.join("sea_passages.csv"))?;

    // The water, from the province map.
    let (width, height) = (raster.width() as usize, raster.height() as usize);
    let mut open = vec![0u32; WIDE * HIGH];
    let mut all = vec![0u32; WIDE * HIGH];
    let mut shore: Vec<BTreeSet<u16>> = vec![BTreeSet::new(); WIDE * HIGH];
    for (at, &id) in raster.ids().iter().enumerate() {
        let cell = (at / width * HIGH / height) * WIDE + (at % width) * WIDE / width;
        all[cell] += 1;
        if id == NO_PROVINCE {
            open[cell] += 1;
        } else {
            shore[cell].insert(id);
        }
    }
    let mut sea: Vec<bool> = (0..WIDE * HIGH)
        .map(|cell| open[cell] as f32 >= SEA_SHARE * all[cell].max(1) as f32)
        .collect();

    // What the map cannot show.
    let mut named: Vec<String> = Vec::new();
    let mut shapes: Vec<(&str, Vec<[f64; 2]>)> = Vec::new();
    let mut lines = passages
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'));
    lines.next();
    for line in lines {
        let fields: Vec<&str> = line.trim().split(',').collect();
        let [kind, key, points] = fields[..] else {
            bail!("sea_passages.csv: expected three columns in `{line}`");
        };
        if kind == "canal" {
            named.push(key.to_owned());
            continue;
        }
        let points = points
            .split(';')
            .map(|point| {
                let (x, y) = point
                    .trim()
                    .split_once(' ')
                    .context("a point needs two numbers")?;
                Ok([x.parse()?, y.parse()?])
            })
            .collect::<Result<Vec<[f64; 2]>>>()
            .with_context(|| format!("sea_passages.csv: {key}"))?;
        shapes.push((kind, points));
    }
    for (_, points) in shapes.iter().filter(|(kind, _)| *kind == "close") {
        for cell in along(points) {
            sea[cell] = false;
        }
    }
    for (_, points) in shapes.iter().filter(|(kind, _)| *kind == "open") {
        for cell in along(points) {
            sea[cell] = true;
        }
    }
    for (kind, points) in &shapes {
        match *kind {
            "ice" => {
                let [a, b] = points[..] else {
                    bail!("an ice box has two corners");
                };
                for (cell, water) in sea.iter_mut().enumerate() {
                    let [lon, lat] = middle(cell);
                    if (a[0]..=b[0]).contains(&lon) && (a[1]..=b[1]).contains(&lat) {
                        *water = false;
                    }
                }
            }
            "open" | "close" => {}
            other => bail!("sea_passages.csv: no such kind `{other}`"),
        }
    }

    // Which sea every cell belongs to.
    let mut basin = vec![0usize; WIDE * HIGH];
    let mut sizes = vec![0usize];
    for start in 0..WIDE * HIGH {
        if !sea[start] || basin[start] != 0 {
            continue;
        }
        let label = sizes.len();
        sizes.push(0);
        basin[start] = label;
        let mut stack = vec![start];
        while let Some(at) = stack.pop() {
            sizes[label] += 1;
            for (next, _) in neighbours(&sea, at) {
                if basin[next] == 0 {
                    basin[next] = label;
                    stack.push(next);
                }
            }
        }
    }
    let navigable = |cell: usize| sea[cell] && sizes[basin[cell]] >= SMALLEST_SEA;

    // Each harbour province's own water: the cells off its shore, in separate stretches.
    let mut off: BTreeMap<u16, Vec<usize>> = BTreeMap::new();
    for (cell, _) in sea.iter().enumerate().filter(|&(cell, _)| navigable(cell)) {
        let mut near: BTreeSet<u16> = shore[cell].clone();
        for (next, _) in around(cell) {
            near.extend(&shore[next]);
        }
        for id in near {
            off.entry(id).or_default().push(cell);
        }
    }
    let islands: BTreeSet<ProvinceId> = resources.islands().map(|(id, _, _)| id).collect();
    let harbour = |id: u16| {
        let id = ProvinceId(u32::from(id));
        resources.marine_space(id) > 0 || islands.contains(&id)
    };
    let mut ports: Vec<u16> = off.keys().copied().filter(|&id| harbour(id)).collect();
    ports.sort_by_key(|&id| {
        (
            Reverse(resources.marine_space(ProvinceId(u32::from(id)))),
            id,
        )
    });

    let mut anchorages: Vec<usize> = Vec::new();
    // The nearest anchorage to each cell that has one within reach, and how far it is.
    let mut covered: Vec<(u32, usize)> = vec![(FAR, 0); WIDE * HIGH];
    let mut at_port: BTreeMap<u16, BTreeSet<usize>> = BTreeMap::new();
    for &id in &ports {
        for stretch in stretches(&off[&id]) {
            let best = stretch
                .iter()
                .filter(|&&cell| covered[cell].0 != FAR)
                .min_by_key(|&&cell| covered[cell].0);
            let anchorage = match best {
                Some(&cell) => covered[cell].1,
                None => {
                    // The most open of its cells.
                    let cell = *stretch
                        .iter()
                        .max_by_key(|&&cell| (around(cell).filter(|&(n, _)| sea[n]).count(), cell))
                        .context("a stretch of water has a cell")?;
                    let index = anchorages.len();
                    anchorages.push(cell);
                    for (near, far) in ways(&sea, cell, ANCHORAGE_REACH).into_iter().enumerate() {
                        if far < covered[near].0 {
                            covered[near] = (far, index);
                        }
                    }
                    index
                }
            };
            at_port.entry(id).or_default().insert(anchorage);
        }
    }

    // The canals that join waters, each with a cell at either end.
    let mut nodes = anchorages.clone();
    let mut passes: Vec<(String, f64, usize)> = Vec::new();
    for key in &named {
        let canal = canals
            .iter()
            .find(|canal| &canal.key == key)
            .with_context(|| format!("canals.csv has no `{key}`"))?;
        let route: Vec<[f64; 2]> = canal
            .route
            .iter()
            .map(|&[x, y]| [f64::from(x), f64::from(y)])
            .collect();
        let length: f64 = route
            .windows(2)
            .map(|pair| distance(pair[0], pair[1]))
            .sum();
        let (first, last) = (route[0], route[route.len() - 1]);
        passes.push((key.clone(), length, nodes.len()));
        for (end, other) in [(first, last), (last, first)] {
            // Look a little beyond the end, away from the other, so that the two ends of a short canal land in the
            // two waters it joins.
            let (dx, dy) = (end[0] - other[0], end[1] - other[1]);
            let size = dx.hypot(dy).max(1e-6);
            let toward = [end[0] + dx / size * 0.25, end[1] + dy / size * 0.25];
            let cell = (0..WIDE * HIGH)
                .filter(|&cell| navigable(cell))
                .min_by(|&a, &b| {
                    distance(toward, middle(a)).total_cmp(&distance(toward, middle(b)))
                })
                .context("no water at all")?;
            if distance(toward, middle(cell)) > 150.0 {
                bail!("{key}: no water within reach of an end");
            }
            nodes.push(cell);
        }
    }

    log::info!(
        "{} anchorages off {} harbour provinces; measuring {} ways",
        anchorages.len(),
        at_port.len(),
        nodes.len() * (nodes.len() - 1) / 2
    );
    let table: Vec<Vec<u32>> = nodes
        .par_iter()
        .enumerate()
        .map(|(i, &from)| {
            let far = ways(&sea, from, FAR - 1);
            nodes[i + 1..]
                .iter()
                .map(|&to| match far[to] {
                    FAR => FAR,
                    km => (f64::from(km) * STRAIGHTEN).round() as u32,
                })
                .collect()
        })
        .collect();

    let mut out = String::from(
        "# How far it is by sea, worked out by `generate-sea-routes` (docs/shipping.md). Do not edit by hand.\n\
         #   anchorage,id,lon,lat                a place off a coast.\n\
         #   port,hex,ids                        the anchorages off a harbour province.\n\
         #   canal,key,km,node_a,node_b          a canal's length and the nodes at its ends.\n\
         #   dist,node,km...                     kilometres of open water to every later node; -1 where there is no way.\n",
    );
    for (index, &cell) in anchorages.iter().enumerate() {
        let [lon, lat] = middle(cell);
        out.push_str(&format!("anchorage,{index},{lon:.3},{lat:.3}\n"));
    }
    for (&id, near) in &at_port {
        let Some(province) = hierarchy.province(ProvinceId(u32::from(id))) else {
            continue;
        };
        let ids: Vec<String> = near.iter().map(usize::to_string).collect();
        out.push_str(&format!(
            "port,{},{}\n",
            province.color.to_hex(),
            ids.join(";")
        ));
    }
    for (key, length, node) in &passes {
        out.push_str(&format!("canal,{key},{length:.0},{node},{}\n", node + 1));
    }
    for (index, row) in table.iter().enumerate() {
        out.push_str(&format!("dist,{index}"));
        for &km in row {
            match km {
                FAR => out.push_str(",-1"),
                km => out.push_str(&format!(",{km}")),
            }
        }
        out.push('\n');
    }
    let path = map.join("sea_routes.csv");
    std::fs::write(&path, &out).with_context(|| format!("writing {}", path.display()))?;
    println!("{} bytes -> {}", out.len(), path.display());
    Ok(())
}

/// The middle of a cell, longitude and latitude.
fn middle(cell: usize) -> [f64; 2] {
    [
        (cell % WIDE) as f64 * CELL - 180.0 + CELL / 2.0,
        90.0 - (cell / WIDE) as f64 * CELL - CELL / 2.0,
    ]
}

/// The cell a place falls in.
fn cell_at([lon, lat]: [f64; 2]) -> usize {
    let x = ((lon + 180.0).rem_euclid(360.0) / CELL) as usize % WIDE;
    let y = (((90.0 - lat) / CELL) as usize).min(HIGH - 1);
    y * WIDE + x
}

/// Every cell a line through the points touches, with no gaps at the corners.
fn along(points: &[[f64; 2]]) -> Vec<usize> {
    let mut cells: Vec<usize> = Vec::new();
    for pair in points.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        let steps = ((b[0] - a[0]).abs().max((b[1] - a[1]).abs()) / CELL * 8.0)
            .ceil()
            .max(1.0) as usize;
        for i in 0..=steps {
            let t = i as f64 / steps as f64;
            let cell = cell_at([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
            if let Some(&last) = cells.last()
                && last % WIDE != cell % WIDE
                && last / WIDE != cell / WIDE
            {
                cells.push(last / WIDE * WIDE + cell % WIDE);
            }
            cells.push(cell);
        }
    }
    cells
}

/// Kilometres over the globe.
fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    let (lat_a, lat_b) = (a[1].to_radians(), b[1].to_radians());
    let half = ((lat_b - lat_a) / 2.0).sin().powi(2)
        + lat_a.cos() * lat_b.cos() * ((b[0] - a[0]).to_radians() / 2.0).sin().powi(2);
    2.0 * 6371.0 * half.sqrt().min(1.0).asin()
}

/// The eight cells round one (the map wraps east to west), each with its place among the steps.
fn around(cell: usize) -> impl Iterator<Item = (usize, (i64, i64))> {
    let (x, y) = ((cell % WIDE) as i64, (cell / WIDE) as i64);
    [
        (-1, -1),
        (0, -1),
        (1, -1),
        (-1, 0),
        (1, 0),
        (-1, 1),
        (0, 1),
        (1, 1),
    ]
    .into_iter()
    .filter_map(move |(dx, dy)| {
        let (nx, ny) = ((x + dx).rem_euclid(WIDE as i64), y + dy);
        (0..HIGH as i64)
            .contains(&ny)
            .then(|| (ny as usize * WIDE + nx as usize, (dx, dy)))
    })
}

/// The water next to a water cell. A ship does not slip between two pieces of land that meet at a corner.
fn neighbours(sea: &[bool], cell: usize) -> impl Iterator<Item = (usize, (i64, i64))> + '_ {
    around(cell).filter(move |&(next, (dx, dy))| {
        sea[next]
            && (dx == 0
                || dy == 0
                || sea[cell / WIDE * WIDE + next % WIDE]
                || sea[next / WIDE * WIDE + cell % WIDE])
    })
}

/// Kilometres by water from a cell to every cell no farther than `reach`; [`FAR`] to the rest.
fn ways(sea: &[bool], from: usize, reach: u32) -> Vec<u32> {
    let mut far = vec![FAR; WIDE * HIGH];
    let mut queue = BinaryHeap::new();
    // Measured in hundreds of metres, so that the short steps near the poles are not rounded away.
    let limit = u64::from(reach) * 10;
    let mut exact = vec![u64::MAX; WIDE * HIGH];
    exact[from] = 0;
    queue.push(Reverse((0u64, from)));
    while let Some(Reverse((gone, at))) = queue.pop() {
        if gone > exact[at] {
            continue;
        }
        far[at] = (gone / 10) as u32;
        let here = middle(at);
        for (next, _) in neighbours(sea, at) {
            let step = (distance(here, middle(next)) * 10.0).round() as u64;
            let through = gone + step;
            if through < exact[next] && through <= limit {
                exact[next] = through;
                queue.push(Reverse((through, next)));
            }
        }
    }
    far
}

/// Parts a province's water into stretches that do not touch: the two coasts of an isthmus are two.
fn stretches(cells: &[usize]) -> Vec<Vec<usize>> {
    let mut left: BTreeSet<usize> = cells.iter().copied().collect();
    let mut parts = Vec::new();
    while let Some(start) = left.pop_first() {
        let mut part = vec![start];
        let mut stack = vec![start];
        while let Some(at) = stack.pop() {
            for (next, _) in around(at) {
                if left.remove(&next) {
                    part.push(next);
                    stack.push(next);
                }
            }
        }
        parts.push(part);
    }
    parts
}
