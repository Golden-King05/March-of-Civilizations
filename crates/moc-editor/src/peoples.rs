//! The Peoples layer: the World Ancestry Dots map, drawn over the canvas to
//! draw provinces against.
//!
//! [World Ancestry Dots](https://peoples.theojaffee.net/) is a dot map of the
//! world's peoples, one dot for about two thousand people, each dot belonging
//! to a people in a tree that runs from broad families (Turkic, Mongolic and
//! Siberian) down through groups to peoples. Seeing where people actually live
//! is exactly what is wanted when deciding where a province's border should
//! go, so the editor can show it as a layer: switch it on and the dots appear
//! under the outlines, coloured by family, group or people, and the picker
//! narrows them to whichever families, groups or single peoples are being
//! worked on.
//!
//! **Nothing is bundled.** The dots are derived from sources with their own
//! licences, so none of the data ships with this repository. The layer reads
//! it live from the site, the way the Satellite base map reads Esri's tiles:
//! `meta.json` (the tree and its colours) and a handful of PMTiles archives
//! that hold the dots as vector tiles, fetched one tile at a time with HTTP
//! range requests and kept in memory for the session. It needs the network and
//! stays empty without it; it never writes anything.
//!
//! The archives, in the order the site itself uses them:
//!
//! - `dots_low` — zoom 0 to 8, a thin sample of every twentieth dot;
//! - `dots_west` and `dots_east` — zoom 9 to 11, still thinned, split at 30°E;
//! - `dots_full_0` … `dots_full_7` — zoom 12, every dot, split into eight
//!   pieces by region.
//!
//! A PMTiles v3 archive is a header, a gzip-compressed directory of
//! `(tile id, offset, length)` runs — a root and, for big archives, leaves —
//! and the tiles themselves, here gzip-compressed Mapbox vector tiles whose
//! one layer, `dots`, holds points with a single integer property `g`: the id
//! of the node in the tree the dot belongs to. This module reads exactly that,
//! with no protobuf or PMTiles dependency: a directory is a few varints, and a
//! point layer is a small enough corner of the vector tile format to decode by
//! hand.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::sync::{Arc, Condvar, Mutex};

use eframe::egui;

/// Where the site keeps its data. `MOC_PEOPLES_SITE` points the layer at a
/// mirror or a local copy instead.
const SITE: &str = "https://peoples.theojaffee.net/site/";

fn site() -> String {
    std::env::var("MOC_PEOPLES_SITE").unwrap_or_else(|_| SITE.to_owned())
}

/// The zoom at which the archives hold every dot, and the deepest they go.
pub const FULL_ZOOM: u8 = 12;

/// The archives, low zoom to high.
const ARCHIVES: &[&str] = &[
    "dots_low",
    "dots_west",
    "dots_east",
    "dots_full_0",
    "dots_full_1",
    "dots_full_2",
    "dots_full_3",
    "dots_full_4",
    "dots_full_5",
    "dots_full_6",
    "dots_full_7",
];

/// How many fetches run at once.
const WORKERS: usize = 6;

/// Automatic uses every dot when this few tiles cover the view.
const AUTO_FULL_TILES: usize = 120;

/// The most tiles one view asks for; a wider view is drawn at a coarser zoom.
const MAX_VIEW_TILES: usize = 260;

/// More dots than this on screen are thinned, so a view of the whole world
/// stays responsive.
const MAX_DRAWN_DOTS: usize = 120_000;

/// The cache is trimmed to what is on screen once it grows past this.
const CACHE_TILES: usize = 2_500;

// ---------------------------------------------------------------------------
// The tree of peoples
// ---------------------------------------------------------------------------

/// One node of the tree: a region, a family, a group, a people or a sub-people.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub gid: u32,
    pub name: String,
    pub parent: u32,
    /// 0 for a region, 1 a family, 2 a group, 3 a people, 4 a sub-people.
    pub level: u8,
    pub color: [u8; 3],
    pub people: u64,
}

/// The whole tree, read from `meta.json`.
#[derive(Debug, Clone, Default)]
pub struct Meta {
    pub nodes: Vec<Node>,
    index: HashMap<u32, usize>,
    children: HashMap<u32, Vec<usize>>,
    /// How many people one dot stands for.
    pub people_per_dot: u64,
}

impl Meta {
    pub fn parse(bytes: &[u8]) -> Result<Meta, String> {
        let json: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let nodes = json
            .get("nodes")
            .and_then(|nodes| nodes.as_array())
            .ok_or("meta.json has no nodes")?;
        let mut meta = Meta {
            people_per_dot: json
                .get("people_per_dot")
                .and_then(|n| n.as_u64())
                .unwrap_or(2000),
            ..Meta::default()
        };
        for node in nodes {
            let (Some(gid), Some(name)) = (
                node.get("g").and_then(|g| g.as_u64()),
                node.get("n").and_then(|n| n.as_str()),
            ) else {
                continue;
            };
            meta.nodes.push(Node {
                gid: gid as u32,
                name: name.to_owned(),
                parent: node.get("p").and_then(|p| p.as_u64()).unwrap_or(0) as u32,
                level: node.get("lv").and_then(|l| l.as_u64()).unwrap_or(0) as u8,
                color: node
                    .get("h")
                    .and_then(|h| h.as_str())
                    .and_then(parse_hex)
                    .unwrap_or([160, 160, 160]),
                people: node.get("c").and_then(|c| c.as_u64()).unwrap_or(0),
            });
        }
        for (position, node) in meta.nodes.iter().enumerate() {
            meta.index.insert(node.gid, position);
            meta.children.entry(node.parent).or_default().push(position);
        }
        let Meta {
            nodes, children, ..
        } = &mut meta;
        for list in children.values_mut() {
            list.sort_by(|a, b| {
                nodes[*b]
                    .people
                    .cmp(&nodes[*a].people)
                    .then_with(|| nodes[*a].name.cmp(&nodes[*b].name))
            });
        }
        if meta.nodes.is_empty() {
            return Err("meta.json lists no peoples".to_owned());
        }
        Ok(meta)
    }

    pub fn node(&self, gid: u32) -> Option<&Node> {
        self.index.get(&gid).map(|&i| &self.nodes[i])
    }

    /// The nodes directly under `gid`, the biggest first.
    pub fn children_of(&self, gid: u32) -> impl Iterator<Item = &Node> {
        self.children
            .get(&gid)
            .into_iter()
            .flatten()
            .map(|&i| &self.nodes[i])
    }

    /// The families, the first level a person would pick from.
    pub fn families(&self) -> Vec<&Node> {
        let mut families: Vec<&Node> = self.nodes.iter().filter(|n| n.level == 1).collect();
        families.sort_by(|a, b| b.people.cmp(&a.people).then_with(|| a.name.cmp(&b.name)));
        families
    }

    /// `gid` and every node above it, nearest first.
    pub fn lineage(&self, gid: u32) -> Vec<&Node> {
        let mut out = Vec::new();
        let mut next = Some(gid);
        while let Some(current) = next {
            let Some(node) = self.node(current) else {
                break;
            };
            if out.len() > 8 {
                break;
            }
            out.push(node);
            next = (node.level > 0).then_some(node.parent);
        }
        out
    }

    /// The colour a dot of `gid` is drawn in when colouring at `level`: the
    /// colour of its ancestor at that level, or of the node itself when the
    /// node is already higher up.
    pub fn colour_at(&self, gid: u32, level: u8) -> [u8; 3] {
        let lineage = self.lineage(gid);
        lineage
            .iter()
            .find(|node| node.level <= level)
            .or(lineage.last())
            .map_or([160, 160, 160], |node| node.color)
    }

    /// Nodes whose name contains `needle`, any level but regions, biggest first.
    pub fn search(&self, needle: &str, limit: usize) -> Vec<&Node> {
        let needle = needle.trim().to_lowercase();
        if needle.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<&Node> = self
            .nodes
            .iter()
            .filter(|n| n.level >= 1 && n.name.to_lowercase().contains(&needle))
            .collect();
        found.sort_by(|a, b| a.level.cmp(&b.level).then(b.people.cmp(&a.people)));
        found.truncate(limit);
        found
    }
}

fn parse_hex(text: &str) -> Option<[u8; 3]> {
    let text = text.trim_start_matches('#');
    if text.len() != 6 {
        return None;
    }
    let value = u32::from_str_radix(text, 16).ok()?;
    Some([(value >> 16) as u8, (value >> 8) as u8, value as u8])
}

// ---------------------------------------------------------------------------
// PMTiles v3
// ---------------------------------------------------------------------------

/// One run of a directory: tiles `id .. id + run` all live at `offset`; a run
/// of zero points at a leaf directory instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Entry {
    id: u64,
    run: u32,
    offset: u64,
    len: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Header {
    root_offset: u64,
    root_len: u64,
    leaf_offset: u64,
    data_offset: u64,
    internal_compression: u8,
    tile_compression: u8,
    min_zoom: u8,
    max_zoom: u8,
    /// `[min lon, min lat, max lon, max lat]`.
    bounds: [f64; 4],
}

const HEADER_LEN: usize = 127;

fn parse_header(bytes: &[u8]) -> Result<Header, String> {
    if bytes.len() < HEADER_LEN || &bytes[0..7] != b"PMTiles" || bytes[7] != 3 {
        return Err("not a PMTiles v3 archive".to_owned());
    }
    let u64_at = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
    let i32_at = |at: usize| i32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as f64 / 1e7;
    Ok(Header {
        root_offset: u64_at(8),
        root_len: u64_at(16),
        leaf_offset: u64_at(40),
        data_offset: u64_at(56),
        internal_compression: bytes[97],
        tile_compression: bytes[98],
        min_zoom: bytes[100],
        max_zoom: bytes[101],
        bounds: [i32_at(102), i32_at(106), i32_at(110), i32_at(114)],
    })
}

struct Bytes<'a> {
    buf: &'a [u8],
    at: usize,
}

impl<'a> Bytes<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Bytes { buf, at: 0 }
    }

    fn done(&self) -> bool {
        self.at >= self.buf.len()
    }

    fn varint(&mut self) -> Option<u64> {
        let mut value = 0u64;
        let mut shift = 0;
        loop {
            let byte = *self.buf.get(self.at)?;
            self.at += 1;
            value |= u64::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                return Some(value);
            }
            shift += 7;
            if shift > 63 {
                return None;
            }
        }
    }

    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let slice = self.buf.get(self.at..self.at.checked_add(len)?)?;
        self.at += len;
        Some(slice)
    }
}

/// A decompressed directory: a count, then the tile ids as running deltas, the
/// run lengths, the lengths and the offsets, each its own block of varints. An
/// offset of zero means "straight after the previous entry".
fn parse_directory(bytes: &[u8]) -> Option<Vec<Entry>> {
    let mut reader = Bytes::new(bytes);
    let count = reader.varint()? as usize;
    if count > 50_000_000 {
        return None;
    }
    let mut entries = vec![
        Entry {
            id: 0,
            run: 0,
            offset: 0,
            len: 0
        };
        count
    ];
    let mut id = 0u64;
    for entry in &mut entries {
        id += reader.varint()?;
        entry.id = id;
    }
    for entry in &mut entries {
        entry.run = reader.varint()? as u32;
    }
    for entry in &mut entries {
        entry.len = reader.varint()? as u32;
    }
    for index in 0..count {
        let stored = reader.varint()?;
        entries[index].offset = if stored == 0 && index > 0 {
            entries[index - 1].offset + u64::from(entries[index - 1].len)
        } else {
            stored.checked_sub(1)?
        };
    }
    Some(entries)
}

/// The entry covering `id`, if any.
fn find_entry(directory: &[Entry], id: u64) -> Option<Entry> {
    let after = directory.partition_point(|entry| entry.id <= id);
    let entry = *directory.get(after.checked_sub(1)?)?;
    if entry.run == 0 || id < entry.id + u64::from(entry.run) {
        Some(entry)
    } else {
        None
    }
}

/// The position of a tile along the archive's Hilbert curve: every tile of the
/// zoom levels above it first, then this one's place on its own level.
fn tile_id(z: u8, x: u32, y: u32) -> u64 {
    let above: u64 = (0..z).map(|level| 4u64.pow(u32::from(level))).sum();
    let n = 1u64 << z;
    let (mut x, mut y) = (u64::from(x), u64::from(y));
    let mut distance = 0u64;
    let mut s = n / 2;
    while s > 0 {
        let rx = u64::from(x & s > 0);
        let ry = u64::from(y & s > 0);
        distance += s * s * ((3 * rx) ^ ry);
        if ry == 0 {
            if rx == 1 {
                x = n - 1 - x;
                y = n - 1 - y;
            }
            std::mem::swap(&mut x, &mut y);
        }
        s /= 2;
    }
    above + distance
}

fn decompress(bytes: &[u8], compression: u8) -> Result<Vec<u8>, String> {
    match compression {
        // None, or unknown, which the spec treats the same.
        0 | 1 => Ok(bytes.to_vec()),
        2 => {
            let mut out = Vec::new();
            flate2::read::GzDecoder::new(bytes)
                .read_to_end(&mut out)
                .map_err(|e| format!("bad gzip data: {e}"))?;
            Ok(out)
        }
        other => Err(format!("unsupported compression {other}")),
    }
}

fn range(url: &str, from: u64, len: u64) -> Result<Vec<u8>, String> {
    let mut request = ehttp::Request::get(url);
    request
        .headers
        .insert("Range", format!("bytes={}-{}", from, from + len.max(1) - 1));
    let response = ehttp::fetch_blocking(&request)?;
    if !response.ok {
        return Err(format!(
            "{} {}: {}",
            response.status, response.status_text, url
        ));
    }
    // A server that ignores Range sends the whole file back; take our slice.
    if response.status == 200 && response.bytes.len() as u64 > len {
        let start = from as usize;
        return response
            .bytes
            .get(start..start + len as usize)
            .map(<[u8]>::to_vec)
            .ok_or_else(|| "short response".to_owned());
    }
    Ok(response.bytes)
}

struct Archive {
    url: String,
    header: Header,
    root: Vec<Entry>,
    leaves: Mutex<HashMap<u64, Arc<Vec<Entry>>>>,
}

impl Archive {
    fn open(name: &str) -> Result<Archive, String> {
        let url = format!("{}{name}.pmtiles", site());
        let header = parse_header(&range(&url, 0, HEADER_LEN as u64)?)?;
        let root = parse_directory(&decompress(
            &range(&url, header.root_offset, header.root_len)?,
            header.internal_compression,
        )?)
        .ok_or_else(|| format!("{name}: bad root directory"))?;
        Ok(Archive {
            url,
            header,
            root,
            leaves: Mutex::new(HashMap::new()),
        })
    }

    /// Whether a tile could be in here: its zoom is in range and it touches the
    /// archive's bounds.
    fn may_hold(&self, key: TileKey) -> bool {
        if key.z < self.header.min_zoom || key.z > self.header.max_zoom {
            return false;
        }
        let [west, south, east, north] = tile_bounds(key);
        let [min_lon, min_lat, max_lon, max_lat] = self.header.bounds;
        west <= max_lon + 0.01
            && east >= min_lon - 0.01
            && south <= max_lat + 0.01
            && north >= min_lat - 0.01
    }

    /// The tile's bytes, decompressed, or `None` if the archive has no such tile.
    fn tile(&self, key: TileKey) -> Result<Option<Vec<u8>>, String> {
        let id = tile_id(key.z, key.x, key.y);
        let mut directory: Arc<Vec<Entry>> = Arc::new(self.root.clone());
        for _ in 0..4 {
            let Some(entry) = find_entry(&directory, id) else {
                return Ok(None);
            };
            if entry.run > 0 {
                let bytes = range(
                    &self.url,
                    self.header.data_offset + entry.offset,
                    u64::from(entry.len),
                )?;
                return decompress(&bytes, self.header.tile_compression).map(Some);
            }
            let cached = self.leaves.lock().unwrap().get(&entry.offset).cloned();
            directory = match cached {
                Some(leaf) => leaf,
                None => {
                    let bytes = range(
                        &self.url,
                        self.header.leaf_offset + entry.offset,
                        u64::from(entry.len),
                    )?;
                    let leaf = Arc::new(
                        parse_directory(&decompress(&bytes, self.header.internal_compression)?)
                            .ok_or("bad leaf directory")?,
                    );
                    self.leaves
                        .lock()
                        .unwrap()
                        .insert(entry.offset, Arc::clone(&leaf));
                    leaf
                }
            };
        }
        Err("directories nest too deeply".to_owned())
    }
}

// ---------------------------------------------------------------------------
// Vector tiles
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TileKey {
    pub z: u8,
    pub x: u32,
    pub y: u32,
}

/// One dot, in world degrees, and the node of the tree it belongs to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dot {
    pub lon: f32,
    pub lat: f32,
    pub gid: u32,
}

/// `[west, south, east, north]` of a Web Mercator tile, in degrees.
fn tile_bounds(key: TileKey) -> [f64; 4] {
    let (west, north) = tile_corner(key.z, f64::from(key.x), f64::from(key.y));
    let (east, south) = tile_corner(key.z, f64::from(key.x) + 1.0, f64::from(key.y) + 1.0);
    [west, south, east, north]
}

fn tile_corner(z: u8, x: f64, y: f64) -> (f64, f64) {
    let n = 2f64.powi(i32::from(z));
    let lon = x / n * 360.0 - 180.0;
    let lat = (std::f64::consts::PI * (1.0 - 2.0 * y / n))
        .sinh()
        .atan()
        .to_degrees();
    (lon, lat)
}

fn zigzag(value: u64) -> i64 {
    ((value >> 1) as i64) ^ -((value & 1) as i64)
}

/// One field of a protobuf message.
enum Field<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
}

fn fields(buf: &[u8]) -> impl Iterator<Item = (u32, Field<'_>)> {
    let mut reader = Bytes::new(buf);
    std::iter::from_fn(move || {
        if reader.done() {
            return None;
        }
        let key = reader.varint()?;
        let field = (key >> 3) as u32;
        let value = match key & 7 {
            0 => Field::Varint(reader.varint()?),
            1 => Field::Bytes(reader.take(8)?),
            2 => {
                let len = reader.varint()? as usize;
                Field::Bytes(reader.take(len)?)
            }
            5 => Field::Bytes(reader.take(4)?),
            _ => return None,
        };
        Some((field, value))
    })
}

fn packed(buf: &[u8]) -> Vec<u64> {
    let mut reader = Bytes::new(buf);
    let mut out = Vec::new();
    while let Some(value) = reader.varint() {
        out.push(value);
    }
    out
}

/// Every point in a Mapbox vector tile, turned into world degrees, with the
/// integer property `g` as its node. Features without one are skipped.
fn decode_tile(bytes: &[u8], key: TileKey) -> Vec<Dot> {
    let mut dots = Vec::new();
    let n = 2f64.powi(i32::from(key.z));
    for (field, value) in fields(bytes) {
        let (3, Field::Bytes(layer)) = (field, value) else {
            continue;
        };
        let mut keys: Vec<String> = Vec::new();
        let mut values: Vec<Option<u32>> = Vec::new();
        let mut features: Vec<&[u8]> = Vec::new();
        let mut extent = 4096.0f64;
        for (field, value) in fields(layer) {
            match (field, value) {
                (3, Field::Bytes(name)) => keys.push(String::from_utf8_lossy(name).into_owned()),
                (4, Field::Bytes(message)) => {
                    // A Value: int_value, uint_value and sint_value are the numbers.
                    let mut found = None;
                    for (kind, inner) in fields(message) {
                        if let Field::Varint(raw) = inner {
                            found = match kind {
                                4 | 5 => Some(raw as u32),
                                6 => Some(zigzag(raw) as u32),
                                _ => found,
                            };
                        }
                    }
                    values.push(found);
                }
                (5, Field::Varint(size)) if size > 0 => extent = size as f64,
                (2, Field::Bytes(feature)) => features.push(feature),
                _ => {}
            }
        }
        let wanted = keys.iter().position(|name| name == "g");
        for feature in features {
            let mut tags = Vec::new();
            let mut geometry = Vec::new();
            for (field, value) in fields(feature) {
                match (field, value) {
                    (2, Field::Bytes(list)) => tags = packed(list),
                    (4, Field::Bytes(list)) => geometry = packed(list),
                    _ => {}
                }
            }
            let gid = tags.chunks_exact(2).find_map(|pair| {
                (Some(pair[0] as usize) == wanted)
                    .then(|| values.get(pair[1] as usize).copied().flatten())
                    .flatten()
            });
            let Some(gid) = gid else {
                continue;
            };
            let (mut x, mut y) = (0i64, 0i64);
            let mut at = 0;
            while at < geometry.len() {
                let command = geometry[at];
                at += 1;
                let (id, count) = (command & 7, (command >> 3) as usize);
                if id == 7 {
                    continue;
                }
                for _ in 0..count {
                    let (Some(dx), Some(dy)) = (geometry.get(at), geometry.get(at + 1)) else {
                        break;
                    };
                    at += 2;
                    x += zigzag(*dx);
                    y += zigzag(*dy);
                    if id == 1 {
                        let lon = (f64::from(key.x) + x as f64 / extent) / n * 360.0 - 180.0;
                        let merc = std::f64::consts::PI
                            * (1.0 - 2.0 * (f64::from(key.y) + y as f64 / extent) / n);
                        dots.push(Dot {
                            lon: lon as f32,
                            lat: merc.sinh().atan().to_degrees() as f32,
                            gid,
                        });
                    }
                }
            }
        }
    }
    dots
}

// ---------------------------------------------------------------------------
// Fetching, in the background
// ---------------------------------------------------------------------------

enum Tile {
    Loading,
    Ready(Arc<Vec<Dot>>),
    Failed,
}

struct Inner {
    meta: Option<Arc<Meta>>,
    archives: Vec<Arc<Archive>>,
    ready: bool,
    init_started: bool,
    problem: Option<String>,
    tiles: HashMap<TileKey, Tile>,
    stack: Vec<TileKey>,
    ctx: Option<egui::Context>,
    shutdown: bool,
}

struct Shared {
    inner: Mutex<Inner>,
    wake: Condvar,
}

enum Job {
    Init,
    Tile(TileKey),
}

impl Shared {
    fn run(self: Arc<Self>) {
        loop {
            let job = {
                let mut inner = self.inner.lock().unwrap();
                loop {
                    if inner.shutdown {
                        return;
                    }
                    if !inner.init_started {
                        inner.init_started = true;
                        break Job::Init;
                    }
                    if inner.ready
                        && let Some(key) = inner.stack.pop()
                    {
                        break Job::Tile(key);
                    }
                    inner = self.wake.wait(inner).unwrap();
                }
            };
            match job {
                Job::Init => self.init(),
                Job::Tile(key) => self.fetch(key),
            }
        }
    }

    fn init(&self) {
        let result = (|| -> Result<(Meta, Vec<Archive>), String> {
            let response =
                ehttp::fetch_blocking(&ehttp::Request::get(format!("{}meta.json", site())))?;
            if !response.ok {
                return Err(format!(
                    "meta.json: {} {}",
                    response.status, response.status_text
                ));
            }
            let meta = Meta::parse(&response.bytes)?;
            let mut archives = Vec::new();
            for name in ARCHIVES {
                archives.push(Archive::open(name)?);
            }
            Ok((meta, archives))
        })();
        let mut inner = self.inner.lock().unwrap();
        match result {
            Ok((meta, archives)) => {
                inner.meta = Some(Arc::new(meta));
                inner.archives = archives.into_iter().map(Arc::new).collect();
                inner.ready = true;
            }
            Err(problem) => inner.problem = Some(problem),
        }
        if let Some(ctx) = &inner.ctx {
            ctx.request_repaint();
        }
        drop(inner);
        self.wake.notify_all();
    }

    fn fetch(&self, key: TileKey) {
        let archives: Vec<Arc<Archive>> = self
            .inner
            .lock()
            .unwrap()
            .archives
            .iter()
            .filter(|archive| archive.may_hold(key))
            .cloned()
            .collect();
        let mut dots = Vec::new();
        let mut failure = None;
        for archive in archives {
            match archive.tile(key) {
                Ok(Some(bytes)) => dots.extend(decode_tile(&bytes, key)),
                Ok(None) => {}
                Err(problem) => failure = Some(problem),
            }
        }
        let mut inner = self.inner.lock().unwrap();
        let state = match failure {
            Some(problem) => {
                inner.problem = Some(problem);
                Tile::Failed
            }
            None => Tile::Ready(Arc::new(dots)),
        };
        inner.tiles.insert(key, state);
        if let Some(ctx) = &inner.ctx {
            ctx.request_repaint();
        }
    }
}

// ---------------------------------------------------------------------------
// The layer
// ---------------------------------------------------------------------------

/// How finely the dots are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detail {
    /// Whatever the zoom suggests: a thin sample far out, every dot close in.
    Auto,
    /// Every dot, wherever there are few enough tiles to fetch.
    Full,
}

/// Where the canvas is on screen, which is all the layer needs to know to
/// place a dot.
pub struct View {
    pub canvas: egui::Rect,
    pub screen_origin: egui::Pos2,
    pub image_size: egui::Vec2,
    pub zoom: f32,
}

impl View {
    fn to_screen(&self, lon: f32, lat: f32) -> egui::Pos2 {
        self.screen_origin
            + egui::vec2(
                (lon + 180.0) / 360.0 * self.image_size.x,
                (90.0 - lat) / 180.0 * self.image_size.y,
            ) * self.zoom
    }

    fn to_world(&self, point: egui::Pos2) -> [f32; 2] {
        let image = (point - self.screen_origin) / self.zoom;
        [
            image.x / self.image_size.x * 360.0 - 180.0,
            90.0 - image.y / self.image_size.y * 180.0,
        ]
    }
}

pub struct PeoplesLayer {
    pub enabled: bool,
    pub opacity: f32,
    pub dot_size: f32,
    /// 1 colours by family, 2 by group, 3 by people.
    pub colour_level: u8,
    pub detail: Detail,
    /// Draw what the picker leaves out as faint grey, instead of not at all.
    pub show_others: bool,
    /// The nodes picked; empty means everything.
    selected: HashSet<u32>,
    search: String,
    shared: Arc<Shared>,
    workers_started: bool,
    /// Per node id: whether it is drawn, and what colour. Rebuilt when the
    /// picker or the colouring changes.
    table: Vec<(bool, [u8; 3])>,
    table_key: Option<(u64, u8)>,
    selection_version: u64,
    dots_on_screen: usize,
}

impl Default for PeoplesLayer {
    fn default() -> Self {
        PeoplesLayer {
            enabled: false,
            opacity: 0.85,
            dot_size: 2.0,
            colour_level: 1,
            detail: Detail::Auto,
            show_others: false,
            selected: HashSet::new(),
            search: String::new(),
            shared: Arc::new(Shared {
                inner: Mutex::new(Inner {
                    meta: None,
                    archives: Vec::new(),
                    ready: false,
                    init_started: false,
                    problem: None,
                    tiles: HashMap::new(),
                    stack: Vec::new(),
                    ctx: None,
                    shutdown: false,
                }),
                wake: Condvar::new(),
            }),
            workers_started: false,
            table: Vec::new(),
            table_key: None,
            selection_version: 0,
            dots_on_screen: 0,
        }
    }
}

impl Drop for PeoplesLayer {
    fn drop(&mut self) {
        self.shared.inner.lock().unwrap().shutdown = true;
        self.shared.wake.notify_all();
    }
}

impl PeoplesLayer {
    fn meta(&self) -> Option<Arc<Meta>> {
        self.shared.inner.lock().unwrap().meta.clone()
    }

    /// Starts the background threads the first time the layer is shown.
    fn start(&mut self, ctx: &egui::Context) {
        if self.workers_started {
            return;
        }
        self.workers_started = true;
        self.shared.inner.lock().unwrap().ctx = Some(ctx.clone());
        for _ in 0..WORKERS {
            let shared = Arc::clone(&self.shared);
            std::thread::spawn(move || shared.run());
        }
    }

    /// Forgets every tile, failed or not, so they are asked for again.
    pub fn reload(&mut self) {
        let mut inner = self.shared.inner.lock().unwrap();
        inner.tiles.clear();
        inner.stack.clear();
        inner.problem = None;
    }

    /// Whether `gid` or something above it has been picked.
    fn is_picked(&self, meta: &Meta, gid: u32) -> bool {
        self.selected.is_empty()
            || meta
                .lineage(gid)
                .iter()
                .any(|node| self.selected.contains(&node.gid))
    }

    fn rebuild_table(&mut self, meta: &Meta) {
        let key = (self.selection_version, self.colour_level);
        if self.table_key == Some(key) {
            return;
        }
        let top = meta.nodes.iter().map(|n| n.gid).max().unwrap_or(0) as usize;
        let mut table = vec![(false, [160, 160, 160]); top + 1];
        for node in &meta.nodes {
            table[node.gid as usize] = (
                self.is_picked(meta, node.gid),
                meta.colour_at(node.gid, self.colour_level),
            );
        }
        self.table = table;
        self.table_key = Some(key);
    }

    fn pick(&mut self, gid: u32) {
        if !self.selected.remove(&gid) {
            self.selected.insert(gid);
        }
        self.selection_version += 1;
    }

    fn clear_picks(&mut self) {
        self.selected.clear();
        self.selection_version += 1;
    }

    /// The tiles to draw for this view, and at which zoom.
    fn tiles_for(&self, view: &View) -> (u8, Vec<TileKey>) {
        let [west, north] = view.to_world(view.canvas.left_top());
        let [east, south] = view.to_world(view.canvas.right_bottom());
        let (west, east) = (west.clamp(-180.0, 180.0), east.clamp(-180.0, 180.0));
        let (south, north) = (south.clamp(-85.0, 85.0), north.clamp(-85.0, 85.0));
        if west >= east || south >= north {
            return (0, Vec::new());
        }
        let pixels_per_degree = f64::from(view.image_size.x * view.zoom) / 360.0;
        // A tile is 512 screen pixels across at the zoom the view suggests.
        let suggested = (pixels_per_degree * 360.0 / 512.0)
            .max(1.0)
            .log2()
            .round()
            .clamp(0.0, f64::from(FULL_ZOOM)) as u8;
        let span = |z: u8| {
            let n = 1u32 << z;
            let x_of = |lon: f32| {
                (((f64::from(lon) + 180.0) / 360.0 * f64::from(n)).floor() as i64)
                    .clamp(0, i64::from(n) - 1) as u32
            };
            let y_of = |lat: f32| {
                let merc =
                    (1.0 - f64::from(lat).to_radians().tan().asinh() / std::f64::consts::PI) / 2.0;
                ((merc * f64::from(n)).floor() as i64).clamp(0, i64::from(n) - 1) as u32
            };
            (x_of(west), x_of(east), y_of(north), y_of(south))
        };
        let count = |z: u8| {
            let (x0, x1, y0, y1) = span(z);
            (x1 - x0 + 1) as usize * (y1 - y0 + 1) as usize
        };
        // Every dot lives at the deepest zoom; the shallower ones are thinned.
        // Close enough in that few tiles cover the view, use every dot even
        // in Automatic; "Every dot" goes as deep as the tile limit allows.
        let mut z = match self.detail {
            Detail::Full => FULL_ZOOM,
            Detail::Auto if count(FULL_ZOOM) <= AUTO_FULL_TILES => FULL_ZOOM,
            Detail::Auto => suggested,
        };
        while z > 0 && count(z) > MAX_VIEW_TILES {
            z -= 1;
        }
        let (x0, x1, y0, y1) = span(z);
        let mut tiles = Vec::with_capacity(count(z));
        for y in y0..=y1 {
            for x in x0..=x1 {
                tiles.push(TileKey { z, x, y });
            }
        }
        (z, tiles)
    }

    /// Draws the dots over the canvas and returns a description of the
    /// nearest dot under the pointer, if there is one.
    pub fn paint(
        &mut self,
        ctx: &egui::Context,
        painter: &egui::Painter,
        view: &View,
        pointer: Option<egui::Pos2>,
    ) -> Option<String> {
        if !self.enabled {
            return None;
        }
        self.start(ctx);
        let meta = self.meta()?;
        self.rebuild_table(&meta);
        let (_, wanted) = self.tiles_for(view);

        // Ask for what is missing, the middle of the view last so it is first
        // off the stack; draw what has arrived.
        let mut ready: Vec<Arc<Vec<Dot>>> = Vec::new();
        {
            let mut inner = self.shared.inner.lock().unwrap();
            let mut missing = Vec::new();
            for key in &wanted {
                match inner.tiles.get(key) {
                    Some(Tile::Ready(dots)) => ready.push(Arc::clone(dots)),
                    Some(_) => {}
                    None => missing.push(*key),
                }
            }
            if !missing.is_empty() {
                let centre = view.canvas.center();
                let distance = |key: &TileKey| {
                    let [w, s, e, n] = tile_bounds(*key);
                    let at = view.to_screen(((w + e) / 2.0) as f32, ((s + n) / 2.0) as f32);
                    (at - centre).length_sq() as i64
                };
                missing.sort_by_key(|key| std::cmp::Reverse(distance(key)));
                // What was asked for and not yet fetched is stale by now.
                inner.stack.retain(|key| wanted.contains(key));
                for key in missing {
                    inner.tiles.insert(key, Tile::Loading);
                    inner.stack.push(key);
                }
                self.shared.wake.notify_all();
            }
            if inner.tiles.len() > CACHE_TILES {
                let keep: HashSet<TileKey> = wanted.iter().copied().collect();
                inner
                    .tiles
                    .retain(|key, tile| keep.contains(key) || matches!(tile, Tile::Loading));
            }
        }

        let total: usize = ready.iter().map(|dots| dots.len()).sum();
        let stride = (total / MAX_DRAWN_DOTS).max(0) + 1;
        let alpha = (self.opacity * 255.0) as u8;
        let faint = (self.opacity * 255.0 * 0.18) as u8;
        let radius = self.dot_size.max(0.5);
        let canvas = view.canvas.expand(radius);
        let mut drawn = 0;
        let mut nearest: Option<(f32, Dot)> = None;
        for dots in &ready {
            for (index, dot) in dots.iter().enumerate() {
                if index % stride != 0 {
                    continue;
                }
                let Some(&(picked, [r, g, b])) = self.table.get(dot.gid as usize) else {
                    continue;
                };
                if !picked && !self.show_others {
                    continue;
                }
                let at = view.to_screen(dot.lon, dot.lat);
                if !canvas.contains(at) {
                    continue;
                }
                if picked {
                    painter.circle_filled(
                        at,
                        radius,
                        egui::Color32::from_rgba_unmultiplied(r, g, b, alpha),
                    );
                    if let Some(pointer) = pointer {
                        let distance = (at - pointer).length();
                        if distance <= radius + 6.0
                            && nearest.is_none_or(|(best, _)| distance < best)
                        {
                            nearest = Some((distance, *dot));
                        }
                    }
                } else {
                    painter.circle_filled(
                        at,
                        radius,
                        egui::Color32::from_rgba_unmultiplied(150, 150, 150, faint),
                    );
                }
                drawn += 1;
            }
        }
        self.dots_on_screen = drawn;
        nearest.map(|(_, dot)| describe(&meta, dot.gid))
    }

    /// The Peoples section of the side panel.
    pub fn panel(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        ui.heading("Peoples");
        ui.label("The World Ancestry Dots map, as a layer to draw provinces against. Read live, never saved.");
        ui.checkbox(&mut self.enabled, "Show peoples");
        if !self.enabled {
            return;
        }
        let (meta, problem, loading, tiles) = {
            let inner = self.shared.inner.lock().unwrap();
            (
                inner.meta.clone(),
                inner.problem.clone(),
                inner
                    .tiles
                    .values()
                    .filter(|tile| matches!(tile, Tile::Loading))
                    .count(),
                inner.tiles.len(),
            )
        };
        let Some(meta) = meta else {
            match problem {
                Some(problem) => {
                    ui.colored_label(
                        egui::Color32::LIGHT_RED,
                        format!("Could not load the map: {problem}"),
                    );
                    if ui.button("Try again").clicked() {
                        let mut inner = self.shared.inner.lock().unwrap();
                        inner.init_started = false;
                        inner.problem = None;
                        drop(inner);
                        self.shared.wake.notify_all();
                    }
                }
                None => {
                    ui.label("Loading the tree of peoples…");
                }
            }
            return;
        };

        ui.add(egui::Slider::new(&mut self.opacity, 0.1..=1.0).text("Opacity"));
        ui.add(egui::Slider::new(&mut self.dot_size, 0.5..=8.0).text("Dot size"));
        egui::ComboBox::from_label("Colour by")
            .selected_text(match self.colour_level {
                1 => "Family",
                2 => "Group",
                _ => "People",
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.colour_level, 1, "Family");
                ui.selectable_value(&mut self.colour_level, 2, "Group");
                ui.selectable_value(&mut self.colour_level, 3, "People");
            });
        egui::ComboBox::from_label("Detail")
            .selected_text(match self.detail {
                Detail::Auto => "Automatic",
                Detail::Full => "Every dot",
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut self.detail,
                    Detail::Auto,
                    "Automatic (a sample until zoomed in)",
                );
                ui.selectable_value(
                    &mut self.detail,
                    Detail::Full,
                    "Every dot (zoom in to a region)",
                );
            });
        ui.checkbox(&mut self.show_others, "Show the rest faintly");
        ui.horizontal(|ui| {
            ui.label(format!(
                "{} dots drawn · {} tiles ({} loading)",
                self.dots_on_screen, tiles, loading
            ));
            if ui.small_button("Reload").clicked() {
                self.reload();
            }
        });
        if let Some(problem) = problem {
            ui.colored_label(egui::Color32::LIGHT_RED, problem);
        }
        ui.small(format!("One dot is about {} people.", meta.people_per_dot));

        ui.separator();
        ui.horizontal(|ui| {
            ui.strong("Show");
            if self.selected.is_empty() {
                ui.label("everyone");
            } else {
                ui.label(format!("{} picked", self.selected.len()));
                if ui.small_button("Clear").clicked() {
                    self.clear_picks();
                }
            }
        });
        let mut shown: Vec<u32> = self.selected.iter().copied().collect();
        shown.sort_by_key(|gid| meta.node(*gid).map(|n| (n.level, n.name.clone())));
        for gid in shown {
            if let Some(node) = meta.node(gid) {
                ui.horizontal(|ui| {
                    swatch(ui, node.color);
                    ui.label(&node.name);
                    if ui.small_button("✕").clicked() {
                        self.pick(gid);
                    }
                });
            }
        }

        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("Search peoples, groups, families…"),
        );
        if !self.search.trim().is_empty() {
            for node in meta.search(&self.search, 60) {
                self.pick_row(ui, &meta, node);
            }
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("peoples_tree")
            .max_height(360.0)
            .show(ui, |ui| {
                for family in meta.families() {
                    self.tree_node(ui, &meta, family);
                }
            });
    }

    /// One node with a box to pick it, and its children underneath.
    fn tree_node(&mut self, ui: &mut egui::Ui, meta: &Meta, node: &Node) {
        let has_children = meta.children_of(node.gid).next().is_some();
        if !has_children {
            self.pick_row(ui, meta, node);
            return;
        }
        let id = ui.make_persistent_id(("peoples_node", node.gid));
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
            .show_header(ui, |ui| {
                self.pick_row(ui, meta, node);
            })
            .body(|ui| {
                for child in meta.children_of(node.gid) {
                    self.tree_node(ui, meta, child);
                }
            });
    }

    fn pick_row(&mut self, ui: &mut egui::Ui, meta: &Meta, node: &Node) {
        let above = meta
            .lineage(node.gid)
            .iter()
            .skip(1)
            .any(|ancestor| self.selected.contains(&ancestor.gid));
        let mut checked = above || self.selected.contains(&node.gid);
        ui.horizontal(|ui| {
            swatch(ui, node.color);
            let response = ui.add_enabled(!above, egui::Checkbox::new(&mut checked, &node.name));
            if response.clicked() {
                self.pick(node.gid);
            }
            ui.weak(people_text(node.people));
        });
    }
}

fn swatch(ui: &mut egui::Ui, [r, g, b]: [u8; 3]) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, 2.0, egui::Color32::from_rgb(r, g, b));
}

fn people_text(people: u64) -> String {
    match people {
        0 => String::new(),
        1..=9_999 => format!("{people}"),
        10_000..=999_999 => format!("{}k", people / 1_000),
        _ => format!("{:.1}M", people as f64 / 1e6),
    }
}

/// `Family › Group › People` for a dot, with the people's size.
fn describe(meta: &Meta, gid: u32) -> String {
    let lineage = meta.lineage(gid);
    let mut path: Vec<&str> = lineage
        .iter()
        .rev()
        .filter(|node| node.level >= 1)
        .map(|node| node.name.as_str())
        .collect();
    if path.is_empty() {
        path.push("unknown");
    }
    path.join(" › ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn varint(mut value: u64) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let byte = (value & 0x7f) as u8;
            value >>= 7;
            if value == 0 {
                out.push(byte);
                return out;
            }
            out.push(byte | 0x80);
        }
    }

    fn field(number: u32, wire: u8, payload: &[u8]) -> Vec<u8> {
        let mut out = varint(u64::from(number) << 3 | u64::from(wire));
        if wire == 2 {
            out.extend(varint(payload.len() as u64));
        }
        out.extend_from_slice(payload);
        out
    }

    fn zig(value: i64) -> u64 {
        ((value << 1) ^ (value >> 63)) as u64
    }

    #[test]
    fn tile_ids_follow_the_hilbert_curve() {
        assert_eq!(tile_id(0, 0, 0), 0);
        assert_eq!(tile_id(1, 0, 0), 1);
        assert_eq!(tile_id(1, 0, 1), 2);
        assert_eq!(tile_id(1, 1, 1), 3);
        assert_eq!(tile_id(1, 1, 0), 4);
        assert_eq!(tile_id(2, 3, 0), 20);
        assert_eq!(tile_id(8, 128, 90), 77_499);
        assert_eq!(tile_id(12, 2377, 1535), 19_809_555);
    }

    #[test]
    fn a_directory_decodes_and_is_searched_by_run() {
        // Three entries: tile 0 alone, tile 10 for a run of 3, a leaf at 20.
        let mut bytes = varint(3);
        for delta in [0, 10, 10] {
            bytes.extend(varint(delta));
        }
        for run in [1, 3, 0] {
            bytes.extend(varint(run));
        }
        for len in [100, 50, 70] {
            bytes.extend(varint(len));
        }
        // Offsets: the first at 0 (stored +1), the second straight after (0),
        // the third explicitly at 500.
        for stored in [1, 0, 501] {
            bytes.extend(varint(stored));
        }
        let directory = parse_directory(&bytes).unwrap();
        assert_eq!(directory[1].offset, 100);
        assert_eq!(directory[2].offset, 500);
        assert_eq!(find_entry(&directory, 0).unwrap().len, 100);
        assert_eq!(find_entry(&directory, 12).unwrap().offset, 100);
        assert!(find_entry(&directory, 13).is_none());
        assert_eq!(find_entry(&directory, 25).unwrap().run, 0);
        assert!(parse_directory(&[5]).is_none());
    }

    #[test]
    fn a_header_gives_offsets_zooms_and_bounds() {
        let mut header = vec![0u8; HEADER_LEN];
        header[0..7].copy_from_slice(b"PMTiles");
        header[7] = 3;
        header[8..16].copy_from_slice(&127u64.to_le_bytes());
        header[16..24].copy_from_slice(&40u64.to_le_bytes());
        header[40..48].copy_from_slice(&581u64.to_le_bytes());
        header[56..64].copy_from_slice(&23_728u64.to_le_bytes());
        header[97] = 2;
        header[98] = 2;
        header[100] = 9;
        header[101] = 11;
        header[102..106].copy_from_slice(&(300_000_140i32).to_le_bytes());
        header[106..110].copy_from_slice(&(-469_000_000i32).to_le_bytes());
        header[110..114].copy_from_slice(&(1_799_921_040i32).to_le_bytes());
        header[114..118].copy_from_slice(&(735_000_000i32).to_le_bytes());
        let parsed = parse_header(&header).unwrap();
        assert_eq!((parsed.root_offset, parsed.root_len), (127, 40));
        assert_eq!((parsed.leaf_offset, parsed.data_offset), (581, 23_728));
        assert_eq!((parsed.min_zoom, parsed.max_zoom), (9, 11));
        assert!((parsed.bounds[0] - 30.000014).abs() < 1e-6);
        assert!((parsed.bounds[1] + 46.9).abs() < 1e-6);
        assert!(parse_header(b"nope").is_err());
        header[7] = 2;
        assert!(parse_header(&header).is_err());
    }

    #[test]
    fn a_vector_tile_of_points_decodes_to_world_degrees() {
        // One layer "dots", extent 4096, key "g", value int 2872, and two
        // features: a point at the tile's centre, and a multipoint of two.
        let value = field(4, 0, &varint(2872));
        let feature = |geometry: &[u64]| {
            let mut body = field(2, 2, &[0, 0]);
            body.extend(field(3, 0, &[1]));
            let packed: Vec<u8> = geometry.iter().flat_map(|v| varint(*v)).collect();
            body.extend(field(4, 2, &packed));
            body
        };
        let mut layer = field(1, 2, b"dots");
        layer.extend(field(2, 2, &feature(&[9, zig(2048), zig(2048)])));
        layer.extend(field(
            2,
            2,
            &feature(&[17, zig(0), zig(0), zig(4096), zig(-2048)]),
        ));
        layer.extend(field(3, 2, b"g"));
        layer.extend(field(4, 2, &value));
        layer.extend(field(5, 0, &varint(4096)));
        let tile = field(3, 2, &layer);
        let dots = decode_tile(&tile, TileKey { z: 1, x: 1, y: 0 });
        assert_eq!(dots.len(), 3);
        assert!(dots.iter().all(|dot| dot.gid == 2872));
        // Tile (1, 0) at zoom 1 is the north-east quarter: the centre of it
        // is 90°E and, in Mercator, about 66.5°N.
        assert!((dots[0].lon - 90.0).abs() < 1e-3, "{}", dots[0].lon);
        assert!((dots[0].lat - 66.51).abs() < 0.05, "{}", dots[0].lat);
        assert!((dots[1].lon - 0.0).abs() < 1e-3);
        assert!((dots[2].lon - 180.0).abs() < 1e-3);
        assert!(decode_tile(&[1, 2, 3], TileKey { z: 0, x: 0, y: 0 }).is_empty());
    }

    fn sample_meta() -> Meta {
        Meta::parse(
            br##"{"people_per_dot":2000,"nodes":[
                {"g":70001,"n":"Europe","p":0,"lv":0,"c":100,"h":"#000000"},
                {"g":1,"n":"Turkic, Mongolic and Siberian","p":70001,"lv":1,"c":126707382,"h":"#e34cbb"},
                {"g":2,"n":"Iranian","p":70001,"lv":1,"c":322018504,"h":"#d2bff8"},
                {"g":101,"n":"Central Asian Turkic","p":1,"lv":2,"c":90000000,"h":"#aa33aa"},
                {"g":1001,"n":"Kazakh","p":101,"lv":3,"c":13000000,"h":"#2d8fd5"},
                {"g":10011,"n":"Kazakh of Altai","p":1001,"lv":4,"c":1000,"h":"#2d8fd6"},
                {"g":1002,"n":"Uzbek","p":101,"lv":3,"c":35000000,"h":"#5a6fcf"}
            ]}"##,
        )
        .unwrap()
    }

    #[test]
    fn the_tree_walks_up_and_colours_at_a_level() {
        let meta = sample_meta();
        let lineage: Vec<u32> = meta.lineage(10011).iter().map(|n| n.gid).collect();
        assert_eq!(lineage, vec![10011, 1001, 101, 1, 70001]);
        assert_eq!(meta.colour_at(10011, 1), [0xe3, 0x4c, 0xbb]);
        assert_eq!(meta.colour_at(10011, 3), [0x2d, 0x8f, 0xd5]);
        // A node already above the level keeps its own colour.
        assert_eq!(meta.colour_at(101, 3), [0xaa, 0x33, 0xaa]);
        assert_eq!(
            meta.families().iter().map(|n| n.gid).collect::<Vec<_>>(),
            vec![2, 1]
        );
        let kids: Vec<&str> = meta.children_of(101).map(|n| n.name.as_str()).collect();
        assert_eq!(kids, vec!["Uzbek", "Kazakh"]);
        let found: Vec<u32> = meta.search("kaz", 10).iter().map(|n| n.gid).collect();
        assert_eq!(found, vec![1001, 10011]);
        assert!(meta.search("  ", 10).is_empty());
        assert_eq!(
            describe(&meta, 1001),
            "Turkic, Mongolic and Siberian › Central Asian Turkic › Kazakh"
        );
    }

    #[test]
    fn picking_a_group_shows_its_peoples_and_nothing_else() {
        let meta = sample_meta();
        let mut layer = PeoplesLayer::default();
        assert!(
            layer.is_picked(&meta, 1002),
            "with nothing picked, everyone shows"
        );
        layer.pick(1001);
        assert!(layer.is_picked(&meta, 1001));
        assert!(
            layer.is_picked(&meta, 10011),
            "a sub-people follows its people"
        );
        assert!(!layer.is_picked(&meta, 1002));
        layer.pick(101);
        assert!(
            layer.is_picked(&meta, 1002),
            "a group shows all its peoples"
        );
        assert!(!layer.is_picked(&meta, 2));
        layer.clear_picks();
        assert!(layer.is_picked(&meta, 2));
        assert_eq!(layer.selection_version, 3);
    }

    #[test]
    fn the_view_asks_for_a_few_tiles_at_a_sensible_zoom() {
        let layer = PeoplesLayer::default();
        let view = View {
            canvas: egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1000.0, 700.0)),
            screen_origin: egui::pos2(0.0, 0.0),
            image_size: egui::vec2(2000.0, 1000.0),
            zoom: 1.0,
        };
        let (z, tiles) = layer.tiles_for(&view);
        assert!(z <= 3, "{z}");
        assert!(!tiles.is_empty() && tiles.len() <= MAX_VIEW_TILES);
        // Zoomed far in on one place, every dot is wanted, from few tiles.
        let close = View {
            zoom: 400.0,
            screen_origin: egui::pos2(-400.0 * 1100.0, -400.0 * 300.0),
            ..view
        };
        let (z, tiles) = layer.tiles_for(&close);
        assert_eq!(z, FULL_ZOOM);
        assert!(tiles.len() <= MAX_VIEW_TILES);
        // Asking for every dot over a wide view backs off rather than asking for thousands.
        let mut full = PeoplesLayer::default();
        full.detail = Detail::Full;
        let wide = View {
            canvas: egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1000.0, 700.0)),
            screen_origin: egui::pos2(0.0, 0.0),
            image_size: egui::vec2(2000.0, 1000.0),
            zoom: 1.0,
        };
        let (z, tiles) = full.tiles_for(&wide);
        assert!(
            z < FULL_ZOOM && tiles.len() <= MAX_VIEW_TILES,
            "{z} {}",
            tiles.len()
        );
    }

    /// Reads the real site. Run with `cargo test -p moc-editor -- --ignored live`
    /// (and `MOC_PEOPLES_SITE` set if the site is reached through a mirror).
    #[test]
    #[ignore]
    fn live_site_opens_and_gives_dots() {
        let response =
            ehttp::fetch_blocking(&ehttp::Request::get(format!("{}meta.json", site()))).unwrap();
        let meta = Meta::parse(&response.bytes).unwrap();
        assert!(meta.families().len() >= 15);
        // Istanbul at zoom 12, every dot, from whichever archive holds it.
        let key = TileKey {
            z: 12,
            x: 2377,
            y: 1535,
        };
        let mut dots = Vec::new();
        for name in ARCHIVES {
            let archive = Archive::open(name).unwrap();
            if archive.may_hold(key)
                && let Some(bytes) = archive.tile(key).unwrap()
            {
                dots.extend(decode_tile(&bytes, key));
            }
        }
        assert!(dots.len() > 1000, "{} dots", dots.len());
        let [west, south, east, north] = tile_bounds(key);
        for dot in &dots {
            assert!(f64::from(dot.lon) > west - 0.01 && f64::from(dot.lon) < east + 0.01);
            assert!(f64::from(dot.lat) > south - 0.01 && f64::from(dot.lat) < north + 0.01);
            assert!(meta.node(dot.gid).is_some(), "unknown node {}", dot.gid);
        }
        // The whole world at zoom 0 comes from the low archive.
        let world = Archive::open("dots_low").unwrap();
        let tile = world.tile(TileKey { z: 0, x: 0, y: 0 }).unwrap().unwrap();
        assert!(decode_tile(&tile, TileKey { z: 0, x: 0, y: 0 }).len() > 100_000);
    }

    #[test]
    fn the_panel_and_the_dots_draw_without_a_network() {
        let mut layer = PeoplesLayer::default();
        layer.enabled = true;
        // No threads, no network: the tree and a tile are put straight in.
        layer.workers_started = true;
        let view = View {
            canvas: egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0)),
            screen_origin: egui::pos2(0.0, 0.0),
            image_size: egui::vec2(800.0, 400.0),
            zoom: 1.0,
        };
        let (_, tiles) = layer.tiles_for(&view);
        {
            let mut inner = layer.shared.inner.lock().unwrap();
            inner.meta = Some(Arc::new(sample_meta()));
            inner.ready = true;
            for key in &tiles {
                let [west, south, east, north] = tile_bounds(*key);
                inner.tiles.insert(
                    *key,
                    Tile::Ready(Arc::new(vec![
                        Dot {
                            lon: ((west + east) / 2.0) as f32,
                            lat: ((south + north) / 2.0) as f32,
                            gid: 1001,
                        },
                        Dot {
                            lon: ((west + east) / 2.0) as f32,
                            lat: ((south + north) / 2.0 - 0.01) as f32,
                            gid: 1002,
                        },
                    ])),
                );
            }
        }
        let ctx = egui::Context::default();
        let mut hover = None;
        let pointer = view.to_screen(
            ((tile_bounds(tiles[0])[0] + tile_bounds(tiles[0])[2]) / 2.0) as f32,
            ((tile_bounds(tiles[0])[1] + tile_bounds(tiles[0])[3]) / 2.0) as f32,
        );
        let mut run = |layer: &mut PeoplesLayer, hover: &mut Option<String>| {
            let input = egui::RawInput {
                screen_rect: Some(view.canvas),
                ..Default::default()
            };
            let _ = ctx.run_ui(input, |ui| {
                layer.panel(ui);
                let painter = ui.painter().clone();
                *hover = layer.paint(&ui.ctx().clone(), &painter, &view, Some(pointer));
            });
        };
        run(&mut layer, &mut hover);
        assert!(layer.dots_on_screen > 0, "{}", layer.dots_on_screen);
        assert!(
            hover
                .as_deref()
                .is_some_and(|text| text.contains("Kazakh") || text.contains("Uzbek")),
            "{hover:?}"
        );
        // Picking the Kazakhs leaves only their dots.
        let all = layer.dots_on_screen;
        layer.pick(1001);
        run(&mut layer, &mut hover);
        assert!(layer.dots_on_screen > 0 && layer.dots_on_screen < all);
        // Colouring by group changes the table, and showing the rest brings the others back faint.
        layer.colour_level = 2;
        layer.show_others = true;
        run(&mut layer, &mut hover);
        assert_eq!(layer.dots_on_screen, all);
    }

    #[test]
    fn people_counts_read_short() {
        assert_eq!(people_text(0), "");
        assert_eq!(people_text(800), "800");
        assert_eq!(people_text(45_000), "45k");
        assert_eq!(people_text(2_500_000), "2.5M");
    }
}
