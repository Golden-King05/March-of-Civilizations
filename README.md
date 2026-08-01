# March of Civilizations

A grand strategy game in the spirit of Victoria, built as a native PC title on
an in-house renderer. This is the framework: it boots, shows a menu, loads a
real world map from GIS data, runs a calendar, and saves and loads campaigns.
The simulation itself is not written yet.

## Current state

- **Two start scenarios.** *The Grand Campaign* opens on 1 January 1836; *Modern
  Day* opens on 1 January 2016.
- **Menu screens.** Main menu, new game (scenario and nation selection), and a
  save browser with per-save metadata and delete confirmation.
- **World view.** The whole world as triangulated vector geometry, with
  pan, zoom-to-cursor, keyboard panning and a five-speed simulation clock.
- **A four-tier administrative map.** 30,191 provinces in 3,782 states, 506
  regions and 11 continents, with map modes for each tier.
- **Province sidebar.** Clicking a province opens a panel taking three eighths
  of the window, showing its name — renameable for the campaign — and
  everything it belongs to, from its state up to its continent.
- **Save and load.** A versioned, compressed save format with a readable header.

## Building

Requires a recent Rust toolchain (edition 2024, MSRV 1.92) and a GPU with Vulkan
or DirectX 12.

```sh
cargo run --release
```

`cargo run` without `--release` works but the map takes noticeably longer to
tessellate at startup.

## Controls

| Input | Action |
| --- | --- |
| Left or middle drag | Pan the map |
| Scroll wheel | Zoom toward the cursor |
| `W` `A` `S` `D` / arrows | Pan the map |
| `Space` | Pause / resume |
| `1`–`5` | Set simulation speed |
| `+` / `-` | Speed up / slow down |
| `Home` | Zoom out to the whole world |
| Left click | Select the province under the cursor, opening its sidebar |
| `Esc` | Menu |

## Technology

**Rust with a custom wgpu renderer**, targeting Vulkan and DirectX 12. No game
engine: the renderer, camera and map pipeline are written here. wgpu was chosen
over raw Vulkan for the same reason a PC title would pick DX12 over both — it
gives direct control of the GPU while remaining maintainable — and Rust removes
a category of memory bugs that a tick-heavy simulation is otherwise prone to,
without a garbage collector's pauses.

The map is **real GIS data, triangulated at load**, not a pre-rendered image.
Country geometry comes from Natural Earth's 1:10m admin-0 layer, is projected
onto a flat plane, and is ear-clipped into one shared triangle mesh. Because it
is vector geometry, it stays sharp at any zoom level, and any individual country
can be recoloured by writing a single entry in a GPU buffer.

### Crates

| Crate | Responsibility |
| --- | --- |
| `moc-core` | Calendar, game state, clock, save format. Knows nothing about graphics — it runs headless. |
| `moc-geo` | Geometry sources, projections, tessellation. Three independent stages. |
| `moc-map` | The administrative hierarchy, province artwork indexing, boundary tracing and overlay geometry. |
| `moc-render` | wgpu device and swapchain, 2D map camera, map render passes. |
| `moc-app` | Window, event loop, screens, input. The executable. |
| `moc-tools` | Offline tools, currently the province map generator. |

The dependency graph runs strictly one way: `moc-app` → `moc-render` → `moc-map`
→ `moc-geo`, with `moc-core` underneath. The simulation never depends on the renderer, which
is what lets it be tested without a display and driven headlessly later.

## The administrative map

The world is divided into four tiers:

| Tier | What it is | Count |
| --- | --- | --- |
| Continent | See below | 11 |
| Region | A group of states, e.g. the Midwest, Occitanie | 506 |
| State | A group of provinces, usually a real administrative division | 3,782 |
| Province | The smallest unit, roughly one city and its hinterland | 30,191 |

Only provinces own anything. Every tier above is literally a list of the tier
below, so a figure for a state is summed from its provinces rather than stored
separately and allowed to drift. Membership is recorded once, on the child,
which makes a province belonging to two states unrepresentable.

### Continents

Europe, North America, South America, Africa, Oceania, Antarctica — and the old
Asia broken into five, because one Asia would dwarf every other continent and
lump the Arab world, the Indian subcontinent, the Turkic steppe, Siberia and the
Sinosphere into a single meaningless block:

| Continent | What it is |
| --- | --- |
| **Middle East** | Arabia, the Levant, Mesopotamia, Iran, Anatolia, the Caucasus |
| **India** | The subcontinent: India, Pakistan, Bangladesh, Nepal, Bhutan, Sri Lanka, the Maldives |
| **Central Asia** | The Turkic and Persianate steppe: the five 'stans, Afghanistan, Mongolia. It belongs to none of its neighbours — not East Asian, not Middle Eastern, not Indian — which is exactly why it stands alone. In 1836 it is the Khanates of Khiva, Bukhara and Kokand, and the Great Game. |
| **Siberia** | Asian Russia, east of the Urals |
| **Asia** | The eastern remainder: China, Korea, Japan, Southeast Asia |

**Continents are geographic, not political.** A country that straddles a
continental boundary is split by it, so the boundary is drawn where geography
puts it rather than wherever the nearest national border happens to run:

| Boundary | Effect |
| --- | --- |
| The Urals, at 60°E | Russia is 58 European states and 27 Siberian ones — exactly its Ural, Siberian and Far Eastern federal districts |
| The Bosphorus and the Sea of Marmara | Turkey is 4 European states in Eastern Thrace and 76 in Anatolia |
| The Ural River, at 52°E | Western Kazakhstan is Europe |
| The Gulf of Suez | The Sinai is Asian; the rest of Egypt is African |
| The Panama Canal, at 79.6°W | Panama is 8 North American states and 4 South American ones, the Darién among them |
| The island of New Guinea | Indonesian Papua joins Papua New Guinea in Oceania rather than following Indonesia into Asia |

Each rule tests a state's centroid, so it resolves at state granularity rather
than following a coastline exactly. Adding another straddling country is one
arm of a `match` in the generator.

Panama is a deliberate choice rather than the default: most atlases put the
boundary between the Americas at the Darién watershed on the Colombia border,
which would leave all of Panama in North America. The canal is the other
recognised line, and it is used here because a waterway is a divide a player
can see.

### Province artwork

Province shapes are authored the way Victoria 3 authors them: `assets/map/provinces.png`
paints each province a unique RGB, and **that colour is the province's identity**.
Reshape a province in an image editor and it keeps everything attached to it;
nothing needs to be kept in sync by hand. Three CSVs alongside it say which
province belongs to which state, region and continent.

The province layer is an **overlay**, not the base map. The base map keeps its
crisp vector coastline and country borders; provinces are drawn on top and
clipped to land by a stencil mask the land pass writes, so a province whose
artwork spills into the sea is trimmed by the GPU rather than showing up as
land in the water.

Painted pixels would give stair-stepped borders, so the raster is traced back
into vector outlines and smoothed. That is done with some care: simplification
is not a local operation, so two provinces simplifying the border they share
would arrive at slightly different lines and the map would be webbed with
hairline cracks. Instead the boundary is decomposed once into *arcs* — chains of
pixel edges separating a fixed pair of provinces — and each arc is simplified
and smoothed exactly once. Both provinces then use the identical line, one
forwards and one backwards, so shared borders match by construction. This is
TopoJSON's shared-arc idea applied to a raster.

### Regenerating the province map

`provinces.png` is artwork meant to be repainted by hand; the generator exists
to give that painting somewhere to start. To rebuild it from scratch:

```sh
./tools/fetch-map-data.sh --with-admin1
cargo run --release --bin generate-map -- \
    --admin1 ne_10m_admin_1_states_provinces.geojson \
    --admin0 assets/map/ne_10m_admin_0_countries.geojson \
    --out assets/map
```

This rasterises Natural Earth's admin-1 layer into the state tier, folds
microstates into the neighbour they share the most border with, and subdivides
each state into provinces. **It overwrites the artwork**, so once you start
editing the map by hand, edit the output rather than re-running the generator.

## Map data

`assets/map/ne_10m_admin_0_countries.geojson` is
[Natural Earth](https://www.naturalearthdata.com/) 1:10m Cultural Vectors,
admin-0 countries. Natural Earth is in the **public domain** — no attribution is
required, though it is given here gladly.

To refresh it:

```sh
./tools/fetch-map-data.sh
```

Adding another source — an OpenStreetMap extract for a region needing more
detail than Natural Earth carries — means implementing `moc_geo::FeatureSource`.
Projection, tessellation and rendering are unchanged by it. Note that OSM data
is ODbL-licensed, which carries attribution and share-alike obligations that
Natural Earth does not; keep any OSM-derived assets in their own directory so
the licensing stays clear.

## Save files

Saves live in the platform's per-user data directory:

- Windows: `%APPDATA%\MarchOfCivilizations\saves`
- Linux: `$XDG_DATA_HOME/MarchOfCivilizations/saves`

The format is a small uncompressed header followed by a gzip-compressed body:

```text
offset  size  contents
0       8     magic  b"MOCSAVE\x1a"
8       4     u32 LE  format version
12      4     u32 LE  metadata length N
16      N     metadata, JSON, uncompressed
16+N    ...   game state, JSON, gzip-compressed
```

Keeping the metadata uncompressed and up front is what lets the save browser
list campaigns — with dates, scenarios and play length — by reading a few
hundred bytes per file rather than inflating whole game states. The body is JSON
because a readable, diffable save is worth more than a compact one at this
stage; `FORMAT_VERSION` exists so switching to a binary encoding later is a
migration rather than a break.

## Testing

```sh
cargo test --workspace
```

The suite runs without a GPU or a display. That includes the shaders: `moc-render`
compiles and validates both WGSL files through naga — the same front end wgpu
uses — so shader errors surface in `cargo test` rather than at pipeline creation
on a player's machine. `moc-geo`'s integration tests run the full pipeline over
the shipped 13 MB map and check the result against real geography.

## What comes next

The framework is deliberately hollow. The obvious next pieces:

- **Province data.** Provinces exist and are selectable, but carry no simulation
  data yet — population, industry and terrain all belong on them, and the
  sidebar has the room set aside for them.
- **Hand-authored geography.** The generated provinces are evenly sized rather
  than drawn around real cities, rivers and passes. Repainting `provinces.png`
  region by region is what turns this from a partition into a map.
- **Overseas territories.** Continent splits currently cover the countries that
  straddle a land boundary. France's overseas departments, the Canaries and
  similar are still filed under their parent country's continent.
- **The simulation.** `GameState::tick_day` is the single seam every system will
  hang off — population, economy, politics, diplomacy.
- **Historical setup data.** Country populations for 1836 are deliberately left
  empty rather than filled with present-day estimates that would be wrong by two
  orders of magnitude.
