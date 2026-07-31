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
| `moc-render` | wgpu device and swapchain, 2D map camera, map render passes. |
| `moc-app` | Window, event loop, screens, input. The executable. |

The dependency graph runs strictly one way: `moc-app` → `moc-render` → `moc-geo`,
with `moc-core` underneath. The simulation never depends on the renderer, which
is what lets it be tested without a display and driven headlessly later.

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

- **Provinces.** Countries are currently the smallest map unit. Sub-national
  geometry is the foundation everything else needs.
- **Selection and hit-testing.** Clicking a country, and a panel describing it.
- **The simulation.** `GameState::tick_day` is the single seam every system will
  hang off — population, economy, politics, diplomacy.
- **Historical setup data.** Country populations for 1836 are deliberately left
  empty rather than filled with present-day estimates that would be wrong by two
  orders of magnitude.
