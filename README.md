# March of Civilizations

A grand strategy game in the spirit of Victoria, built as a native PC title on
an in-house renderer. This is the framework: it boots, shows a menu, loads a
real world map from GIS data, runs a calendar, and saves and loads campaigns.
The simulation itself is not written yet.

## Current state

- **Two start scenarios.** *The Grand Campaign* opens on 1 January 1836; *Modern
  Day* opens on 1 January 2016. Each has an end date that stops the clock, and
  an option on the new game screen to switch that off and keep playing.
  Another option folds Somaliland, Kosovo and Palestine into the country each
  is claimed by, for players who would rather not deal with them as separate
  nations.
- **Menu screens.** Main menu, new game (the time periods sit in the middle of the screen; picking one
  sends it up to the top, with a back button to see them all again, a short paragraph on what is going
  on in the world then, and a Start button), an options popup, and a save browser with per-save
  metadata and delete confirmation.
- **Choosing a nation.** Start opens the world with the clock stopped and nobody in charge. Click any
  country on the map, or open the Countries list at the top right and search it for one, and the
  campaign carries on as that country; there is also a way to just watch. The list scrolls through every
  country, and three round buttons sit under it: the middle one, a gear, opens the game's settings.
- **Game settings.** A window over a dimmed world, from the gear under the country list, with switches for the game
  about to be played rather than for the program: whether the campaign ends on its end date, disputed
  countries, tastes and taxes, and which goods the game is played with: good types (the default) or **expanded goods**,
  where beef, pork, chicken, venison and turkey are goods of their own instead of kinds of meat
  (`docs/expanded-goods.md`). They are saved with the game (`docs/game-settings.md`).
- **Country AI.** Every country nobody plays runs its own economy: it builds what will earn it the most, sets what
  each building makes and how it is worked, and pulls down what loses money, through the doors a player has
  (`docs/country-ai.md`). It is a game setting.
- **Ores and smelting.** A mine digs ore, not metal: iron, copper, tin, lead, zinc, nickel, gold, silver and the new
  cobalt each come out of the ground as an ore of their own, and a smelter set to that metal burns its fuel (coal for
  most, electricity for cobalt, lithium and aluminium) to make the metal, as much fuel as that metal takes to win
  (`docs/ores-and-smelting.md`).
- **Ships, dry docks and ports.** A dry dock builds wooden or metal ships; fisheries and ports use them up every
  week, and the very richest buy them for pleasure. A port, which needs a coast, turns ships into trade capacity, a
  number kept on its province and added up by state (`docs/trade-and-ports.md`).
- **Trade between markets.** Standing orders to import and export, at the world market's price or a named country's,
  all drawing on one pool of trade capacity (an import and an export both use it). The world market is a price for each
  good that rises and falls with what is put in against what is taken out. A Trade screen under Market, console
  commands, and countries that trade by a personality: conservative (sells as little as it must), frugal (sells all its
  spare) or protective (buys to keep prices down). Parts of a country the sea divides (Alaska, Hawaii) need ports to move
  goods to and from the rest, out of the same trade capacity, and so does a province made of several islands (the map
  marks them), between its own. Every cut-off island starts with a port, and a port can be worked with *personal boats*
  that need no ships (up to five to a province) for the smallest places (`docs/trade-and-ports.md`).
- **Diplomacy: transit access.** Click another country: a panel opens down the left with Info and Diplomacy tabs. A country
  with no coast can ask one with ports for a share of its trade capacity, for a price a week, and the two negotiate (accept,
  reject, or counter with new terms); the share is then the requester's to trade with. Countries nobody plays answer by
  their personality and ask for access themselves when they have no ports.
- **Diplomacy: opinion, embargoes, trade restrictions.** Every country has an opinion of you, which you can campaign to
  raise or lower. You can embargo a country (they cannot trade to you, you cannot trade to them, or both), at a cost to
  its opinion, and a country that thinks badly enough of you may do the same. Lifting your own embargo is free; getting
  one lifted that they laid means paying them and promising not to embargo them for a time. A transit agreement can apply
  trade restrictions, so that the goods of a country using another's ports are bound by the host's embargoes.
- **Tariffs and subsidies.** A country can put a tariff (a share of the price, up to 300%) on one good or every good, from
  one country or everywhere: less comes in, the treasury has the duty, and the people pay in dearer goods. Subsidies are the
  other side of the coin: the treasury pays toward the output of some or all of a group of buildings, helping people and
  costing the treasury. A 2016 game starts with every country charging what it really did (the World Bank's applied
  tariff means, sector rules such as Japan's rice, and the customs unions that trade free: the EU, NAFTA, ASEAN and more).
  The AI uses both, and a tariff before it will embargo (`docs/trade-and-ports.md`).
- **Mills.** A flour mill grinds ten grains and roots into flours, a spinning mill spins six fibres into yarn, thread
  and twine, and a textile mill weaves five cloths from the yarn; each is set to one good and each good has ways of
  working of its own, from the quern and the hand loom to the robotic mill (`docs/mills.md`).
- **Lumber and steel.** A sawmill cuts wood into lumber, and an industrial mill set to steel makes it from iron, each
  with ladders of machinery, and alloy steels that use manganese, nickel, chromium and tungsten. A glass kiln melts
  sand into glass, and fires bricks from clay and cement from limestone. The industrial mill also makes tools and
  machinery, which households buy and modern buildings are built with (`docs/materials.md`).
- **Prices by province.** A good is cheapest where it is made and dearer the farther it has to travel; a country's price
  is the average of its provinces' (`docs/prices-and-delivery.md`).
- **Freight depots.** Goods are hauled over land by semi-trucks, pickups, cars or horse and cart, by depots that open
  on their own, hire drivers and burn fuel. A campaign opens with them staffed, and horse and cart gives way to
  trucks a little at a time once those are sold. What depots cannot haul is carried by hand at four times the cost
  (`docs/logistics.md`).
- **Oil refineries.** Crude is refined into gasoline, diesel, jet fuel, kerosene, bottled gas, fuel oil, lubricants,
  paraffin wax and petroleum jelly, and vehicles, lamps and furnaces burn those instead of crude (`docs/oil.md`).
- **Pipelines.** Lay a crude, gas or fuel line from one province to another by clicking it on the map; what it carries
  then goes both ways without hauling (`docs/pipelines.md`).
- **Canals.** Eighteen real canals are on the map along their true routes and employ people in every
  province they cross. You can dig your own through your own land, from water to water: very dear, about a year a
  province, dug from both ends (`docs/canals.md`).
- **Trade distance and canal tolls.** The farther goods sail, the more trade capacity they take, so canals make trade
  cheaper. A canal's holder sets its tolls, or shuts it, for everyone or by country and good, and can bar countries of its choosing
  from the canal's card; ships go round if it asks too much.
  Canals open at what they charged in 1836 or 2016 (`docs/shipping.md`).
- **Bans.** A country can ban any good from coming in or going out, with every country or one
  (`docs/trade-and-ports.md`).
- **Water and sea floor.** On every map style the lakes, rivers and canals are the colour of the sea by the shore, and
  the ocean is shaded by its real depth.
- **Food Works.** Sugar mills for cane, beet, corn, coconut and agave turn crops into sugar (`docs/food-works.md`).
- **Cannery, butter and cheese.** Meat, fish, beans and milk are canned; farmhouse and factory creameries make butter
  and cheeses, some only in their home region; and every household wants salt (`docs/food-works.md`). A 2016 game starts with each
  country's real herds (`docs/start-industry.md`).
- **Vehicles and horses.** Parts Works make engines, tyres and batteries; Vehicle Plants put them together into
  motorcycles, cars, SUVs, pickups and semi-trucks, petrol or electric; horse pastures raise horses to ride and pull,
  or for meat. A 2016 game starts with each country's car industry standing (`docs/vehicles.md`).
- **Beehives and candles.** Hives give honey and beeswax without taking ground, and a candle maker turns beeswax or soy
  into candles, for light where there is no electricity and as a luxury (`docs/candles.md`).
- **Building materials.** Building takes wood, stone, lumber, iron, steel and glass drawn from the market, in a pyramid
  that starts from labour alone, and standing buildings draw a little for repairs. A state with nothing to build with
  can hire its homesteaders to raise a first works (`docs/materials.md`).
- **Housing.** Homes are a building with eight building subtypes, from mobile homes to skyscrapers. Housing stays in
  its province, everyone needs it, and households pay for it right after food (`docs/housing.md`).
- **Building subtypes.** Every building is chosen by subtype, each with its own price and build time, and switching
  takes construction. The mine and the bakery are one building each (`docs/building-subtypes.md`).
- **Bakeries.** A bakery, neighbourhood or industrial, bakes nine breads, each with a sourdough counterpart (baguette, loaf,
  croissant, flatbread, rye, corn, barley, oat and millet), raised with yeast or a sourdough starter from the leaven works; bread feeds more than the flour, and the flour more than the grain (`docs/bakeries.md`).
- **World view.** The whole world as triangulated vector geometry, with
  pan, zoom-to-cursor, keyboard panning and a five-speed simulation clock.
- **A four-tier administrative map.** 30,192 provinces in 3,782 states, 508
  regions and 11 continents, with map modes for each tier and one for the culture of each province.
- **Province sidebar.** Clicking a province opens a panel on the left taking
  three eighths of the window, showing its name — renameable for the campaign —
  with three tabs under it. **Overview** is the quick look: population, culture,
  language and schooling, and the state it belongs to. **Buildings** lists every
  building (built here, can build, no room; the mine and the bakery are one each);
  clicking one opens that building's own page in place of the tabs, with what is
  standing (groups, ways of working, split), the building work under way, and how
  to build more of a building subtype, and a back bar to return. **Stats** has everything
  known in full and a lookup for any other province. The Building button on the bottom
  bar opens the Buildings tab. The console's `place <building> <n>` puts buildings up
  without cost, for testing.
- **Births and deaths by age.** People are held in five-year age bands, so young countries grow and old ones
  shrink: Nigeria at 5.3 children per woman and 52 years of life expectancy adds about 2.5% a year (Niger, at 7.0, 3.7%), Japan at
  1.4 and 84 loses about 0.4%, the United States at 1.8 and 78.5 gains 0.4%. Both start at their real 2016 figures (World Bank / UN World Population
  Prospects), deaths follow a standard curve of mortality by age that medical technology moves, and fertility
  falls as a province's schooling rises. The placeholders in it (what stands in for income, towns, food and
  the rest until they exist) are all listed, with what each is waiting for, in `docs/population-growth.md`.
- **Migration between countries.** Migration is economic: people paid where they are do not move. Each
  country starts at its real 2016 net migration (the US and Germany take in about a person per thousand a
  year; Syria and Saudi Arabia lose people), and from there its jobless share and what its earners are paid
  decide how many leave and arrive, and it is the jobless who go. Migrants go to the countries and then the
  provinces where their own people already live, by culture (a people and its diaspora,
  `assets/culture/diaspora.csv`) and by language, and to the provinces beside those. They keep their culture
  and language, and so change the makeup of the province they settle in: its peoples and languages, and the
  culture and language maps, follow. Mostly young adults go, only people without a homestead, and a
  province is never emptied (`docs/population-growth.md`, `assets/economy/immigration.csv`).
- **A modern campaign starts with the real world's industry.** The dams, wind farms, solar parks,
  geothermal fields and power stations of the Global Power Plant Database (scaled to each country's real 2016
  generation), logging camps and fisheries and farms in proportion to the real FAO figures, and mines, oil and
  gas wells and quarries in proportion to real production, are standing on the first day in the provinces
  they are really in, and hire and work like any building you put up
  (`docs/start-industry.md`, `assets/economy/start_industry_2016.csv`, `tools/build-start-industry.py`).
- **Tastes.** What peoples and faiths will not buy (taboos, for good) or cannot get enough of
  (fixations, for good), and what a country takes to for a while (fads) or drops (disfavours): a framework
  for cultures and religions, with the Old Order Amish and their taboo on electricity as the first. A taboo can be
  on one source of a good (the pork in meat, sold at one price). Fads can be started from the console (`docs/tastes.md`, `crates/moc-core/src/taste.rs`).
- **Companies.** Farms, mines and works start in the hands of companies (parodies of real ones, and others
  named after their states); the state keeps schools, public works, power and transport. Companies build for
  themselves with the share of construction labour you allow (countrywide, or state by state), found new firms to
  fill shortages, buy from each other and go bust. You can buy their buildings or sell them the state's. The Market
  panel lists them and a building shows its owners (`docs/companies.md`).
- **Stock exchanges.** Companies go public on exchanges (parodies of the real ones, and any you open for 100,000
  GSC), with graphs of every price and of each exchange over up to five years. Share prices follow what each company has and earns, dividends go to whoever holds the shares, households
  and investment companies trade them, shares change hands every week, and you can hold up to 49% of a company
  and tax the trades.
- **Taxes.** Every country takes a fifth of every wage. The share it takes of its own buildings' profit and
  the company tax are yours to set, a fifth of each to begin with. The top bar opens with the treasury: its
  balance, the week's surplus or deficit, and on hover where the money came from (`docs/taxes.md`,
  `crates/moc-core/src/tax.rs`).
- **Sub-provinces.** A second layer of coloured parts inside provinces (`subprovinces.png` and
  `subprovinces.csv`), a Sub-provinces map mode, a Sub-provinces tab in the map editor, a generated starter map
  that gives every city of 500,000 or more its own part, and the rule for splitting one off: one of five takes a
  fifth of the people, buildings, land and deposits. Nothing in a running game splits one off yet
  (`docs/sub-provinces.md`).
- **Population map modes.** Migration, Birth rate, Death rate and Growth colour every province red, grey or
  green by how its people are changing (red losing, green gaining, grey level, a mix in between), with a
  key in the corner and a figure per thousand people a year (`docs/population-growth.md`).
- **Births, deaths and migration.** Every week each province's births, deaths, people who left the
  country and people who moved between provinces are counted, and kept as running yearly figures
  (`crates/moc-core/src/demography.rs`, `docs/population-growth.md`). A province's overview shows a Growth
  card (the rate, and births, deaths and migration in people a year); its Stats tab shows birth and
  death rates per thousand side by side, the natural increase, and each kind of migration; and the
  Population button on the bottom bar shows the same for the whole country, with the rate in the
  tooltip of the country's name at the top.
- **Population, on provinces.** Every province carries a head-count for each
  scenario, and every total above it is summed from those.
- **A technology tree of 330 technologies**, one tree spanning 1836 to 2040,
  with every nation starting at a different point on it and research that
  actually ticks.
- **Provinces named after their largest city**, dynamically per scenario — the
  province at the mouth of the Bosphorus is Constantinople in 1836 and Istanbul
  in 2016.
- **Save and load.** A versioned, compressed save format with a readable header. A world from an
  older version is carried forward and rewritten at once; one from a newer game stays in the list,
  greyed out, and is never silently downgraded.
- **A launcher and versioned releases.** `moc-launcher` installs and starts game versions side by
  side, with instances, an optional dev build and self-update, and opens the map editor that ships in each version
  (see below).

## Installing and running

**With the launcher (Windows and Linux).** Download `MarchOfCivilizationsSetup.exe` from the
[latest release](https://github.com/Golden-King05/March-of-Civilizations/releases) on Windows (it
installs the launcher, with Start Menu and Desktop shortcuts, per user and with no administrator
rights), or the `moc-launcher-<platform>` archive from a `launcher-v…` release on Linux. The launcher
downloads game versions from GitHub, keeps as many as you like side by side, starts any of them,
offers an optional rolling dev build, and updates itself. Your worlds are shared by every version and
never touched when you install, switch or remove one. How it all works is in
[docs/launcher-and-versions.md](docs/launcher-and-versions.md).

**From source.** The game can also be built with Cargo, which is the normal way to run a Rust
project during development.

**1. Install Rust**, if you don't already have it. The one-line installer from
[rustup.rs](https://rustup.rs) works on Linux, macOS and Windows and gives you
`cargo`:

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

(Windows users can instead grab `rustup-init.exe` from the same page.) A recent
toolchain is required — the project targets the 2024 edition, MSRV 1.92 — so if
`rustup` was installed a while ago, run `rustup update` first.

**2. A GPU with Vulkan or DirectX 12 support.** Almost any GPU from the last
decade qualifies. On Linux, make sure your distro's Vulkan drivers are
installed (e.g. `mesa-vulkan-drivers` on Debian/Ubuntu, or the proprietary
NVIDIA driver, which ships its own). Windows 10/11 has DirectX 12 built in.
macOS is not currently targeted — the renderer speaks Vulkan and DX12, not
Metal — so it will not run there without a translation layer.

**3. Clone the repository:**

```sh
git clone https://github.com/Golden-King05/March-of-Civilizations.git
cd March-of-Civilizations
```

**4. Build and run:**

```sh
cargo run --release --bin march-of-civilizations
```

This is a workspace with several binaries in it — the game itself plus a
handful of offline map-generation tools (`generate-map`, `generate-names`,
and so on, covered later in this README) — so `--bin march-of-civilizations`
is required; a bare `cargo run` will not know which one you mean.

The first build compiles the whole dependency tree, including the renderer and
the map tessellation pipeline, so expect it to take a few minutes. Every build
after that is incremental and much faster. `--release` matters: a debug build
works but the province map takes noticeably longer to tessellate at startup,
which is felt every time the app launches, not just once.

You should land on the main menu. From there, **New Game** lets you pick a
time period (1836 or 2016) and press Start, which drops you into the world view,
where you click a country (or find it in the Countries list at the top right) to
play as it — see
[Controls](#controls) below for how to move around once you're in.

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
| `T` | Technology screen |
| `` ` `` | Debug console |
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
| `moc-core` | Calendar, game state, clock, technology tree, save format. Knows nothing about graphics — it runs headless. |
| `moc-geo` | Geometry sources, projections, tessellation. Three independent stages. |
| `moc-map` | The administrative hierarchy, province artwork indexing, boundary tracing and overlay geometry. |
| `moc-render` | wgpu device and swapchain, 2D map camera, map render passes. |
| `moc-app` | Window, event loop, screens, input. The executable. |
| `moc-tools` | Offline tools: the province map, population and naming generators. |

The dependency graph runs strictly one way: `moc-app` → `moc-render` → `moc-map`
→ `moc-geo`, with `moc-core` underneath. The simulation never depends on the renderer, which
is what lets it be tested without a display and driven headlessly later.

## The administrative map

The world is divided into four tiers:

| Tier | What it is | Count |
| --- | --- | --- |
| Continent | See below | 11 |
| Region | A group of states, e.g. the Midwest, Occitanie | 508 |
| State | A group of provinces, usually a real administrative division | 3,782 |
| Province | The smallest unit, roughly one city and its hinterland | 30,192 |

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
| The Jordan and the Karakoram | The West Bank is in the Middle East and the Siachen Glacier on the subcontinent, rather than both being filed under Asia by default |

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

### Province names

A freshly generated province is named `Pennsylvania 5` — its state, and its
number within it — because the generator has no idea what is actually there.
`generate-names` does better without painting anything: it resolves the
populated-places layer against the province raster the same way population is
distributed, and renames each province after whichever city landed inside it
with the largest population. A province with no listed city keeps its
placeholder name.

```sh
./tools/fetch-map-data.sh --with-places
cargo run --release --bin generate-names -- \
    --places ne_10m_populated_places.geojson \
    --map assets/map
```

Two corrections sit on top of the raw city name, both curated by hand inside
the tool rather than drawn from any dataset:

- **Common names.** A handful of settlements are catalogued under a name
  nobody uses — Las Vegas's Strip is, technically, the unincorporated
  community of Paradise, Nevada — so a short override table fixes the ones
  that have been noticed.
- **Historical names**, for the 1836 scenario. Istanbul was Constantinople,
  Oslo was Christiania, Mumbai was Bombay: a curated list of well-documented
  renamings is written to `assets/map/historical_names.csv`, keyed by
  province and year, and read at scenario start instead of the modern name.
  It is necessarily incomplete — nobody has published the 1836 name of every
  settlement on Earth — and a province absent from it is not confirmed to
  have kept its name; it simply has not been checked yet. Extending
  `HISTORICAL_RENAMES` in `generate-names.rs` is how to check one.

Two different cities can share a name — several dozen American towns are
called Springfield — so any collision is disambiguated by appending the
province's state, and failing that a number: `Las Vegas (Nevada)` against
`Las Vegas (New Mexico)`, which is a real ambiguity in the source data rather
than a bug in the disambiguation.

## Population

Provinces are the only tier that owns anything, so population sits on them.
`assets/map/population.csv` gives every province a head-count for every scenario
start year:

```text
hex,pop_1836,pop_2016
```

Keyed by the province's colour, like every other definition file, so the figures
stay attached to the artwork when it is repainted. Adding a scenario means adding
a `pop_<year>` column — the game asks for the year its scenario opens in and
takes whichever column answers. A state's, region's, continent's or country's
population is summed from its provinces on demand and stored nowhere, so none of
them can drift out of agreement.

Once a campaign starts, the figures move into the save and belong to that
campaign; the file describes the opening day only.

### Where the numbers come from

Nobody publishes population for 30,000 provinces we invented, so it is derived
from three things that are published, by `generate-population`:

| Input | Gives |
| --- | --- |
| Natural Earth `POP_EST` | The 2016 national totals |
| `assets/map/population_1836.csv` | The 1836 national totals, hand-authored |
| Natural Earth populated places | Where inside a country the people are |
| The province raster | How much land each province has, and how settled it is |

Each country's total is spread over its states and then over their provinces, by
a blend of habitable land and the settlements the places layer records. Both
halves are needed: weighting purely by land puts a third of Russia's people in
Siberia, and weighting purely by cities puts a country's entire rural majority
in whichever province holds the capital — a first attempt put a hundred million
people in Delhi.

Land is therefore weighted by *how settled its surroundings are*, measured as
the settlements near it faded out by the fourth power of distance. Somebody built
a town there, so people can live there; nobody built one for six hundred
kilometres, so — desert, ice, rainforest or steppe — few people do. And the city
term is weighted by the share of the country's population the listed cities
genuinely account for, rather than by a number picked to look right.

### The 1836 figures

`population_1836.csv` is the one file here with no dataset behind it. Natural
Earth's historical series only reaches back to 1950, so the alternative was for
the grand campaign to have no population at all. The figures are round estimates
read off the standard historical demography — McEvedy & Jones, the Maddison
Project, and national censuses taken near the date — for the people living in
1836 *inside present-day borders*, which is the only definition that can be
applied consistently to a map drawn with modern countries. They are estimates,
they get looser the further from Europe they go, and they are meant to be argued
with. Editing a number and re-running the generator is how to argue.

A row may also name a region or a state rather than a country, carving a figure
out of the national total. That exists for the handful of places where the modern
distribution of people is not merely a rough guide to the old one but an actively
misleading one — Siberia holds a fifth of Russia now and held a twentieth then —
and no transform of modern data will discover that on its own. The United States
is authored state by state from the census of 1840, because it is the scenario's
headline nation and because for once the data exists.

To regenerate:

```sh
./tools/fetch-map-data.sh --with-places
cargo run --release --bin generate-population -- \
    --places ne_10m_populated_places.geojson \
    --admin0 assets/map/ne_10m_admin_0_countries.geojson \
    --map assets/map
```

## The technology tree

One tree, 330 technologies, from the eve of the industrial revolution to a
plausible 2040. A campaign starting in 2016 does not get a different tree from
one starting in 1836 — it starts much further along the same one, which is what
makes "the Victorian technology is already researched in the modern start" fall
out of the design rather than needing a special case.

```text
assets/tech/technologies.csv   key,name,category,year,months,requires,description
assets/tech/tech_levels.csv    country,tech_1836,tech_2016
```

| Era | Years | Technologies |
| --- | --- | --- |
| Foundations | 1700–1835 | 18 |
| The Industrial Dawn | 1836–1869 | 48 |
| The Age of Steel | 1870–1899 | 45 |
| The Machine Age | 1900–1929 | 48 |
| The Atomic Age | 1930–1959 | 45 |
| The Information Age | 1960–1989 | 49 |
| The Digital Age | 1990–2015 | 46 |
| The Near Future | 2016–2040 | 29 |

Split four ways between industry, military, society and science, at roughly
eighty each. Two thirds take **six months**; the rest are deliberate exceptions,
scaling up to three years for fusion power, a crewed Mars mission and general
artificial intelligence — a tree that hands those over in half a year is not
describing them honestly.

### What a year means

A technology's `year` is when it arrived in our history, and it does exactly two
things: it decides what a nation has already researched when a scenario opens,
and it groups the tree into eras. **It is not a gate on research.** Prerequisites
are the only gate, so a nation that pours everything into one branch reaches it
early, which is the entire point of playing.

That freedom makes one invariant load-bearing: a prerequisite may never be dated
later than the technology needing it. Otherwise a start date could grant a
nation something while withholding its foundation. The loader rejects any file
that breaks it, along with duplicate keys, dangling prerequisites and cycles.

### Where each nation starts

`tech_levels.csv` gives each nation the year of technology it commands at each
scenario's start; it begins holding everything dated at or before that year.
Britain is the frontier in 1836 with 22 technologies; China has 9 and Somalia 7.
In 2016 the United States, Japan and Germany hold 300 of 330, Russia 288,
Nigeria 251 and Somalia 199.

One number per nation is a crude instrument, and the file says so at the top: it
cannot express a country advanced in one field and backward in another, which is
a real and common shape. Per-category columns are the obvious next refinement.
Nations the file does not name fall back to its `*` row.

The tree traces the industrial revolution and what followed, so it takes a
European starting point as its origin. That is an editorial stance rather than a
claim about who was advanced — a tree tracing agronomy or navigation would rank
the world of 1700 very differently.

### Research

Every nation researches continuously. With nothing chosen it takes the earliest
available technology, deterministically, so a campaign left running visibly
progresses and two runs of one save never diverge. Six months per technology
over 180 years is roughly the length of the whole tree, so a nation that never
idles can just about finish it — which is the pacing the tree was built around
and which a test pins.

Nothing has an **effect** yet. A researched technology changes no number
anywhere; the system exists, runs, saves and displays, and the effects hang off
it later.

## The economy

Everything a country produces starts by coming out of the ground, the water or a
herd. Eight buildings do that, and what limits each one is the whole design:

| Building | Limited by |
| --- | --- |
| Field, Pasture | the province's **productive land** |
| Fishery | the province's **marine space** |
| Hunting Post | the province's **wilderness** |
| Mine (open pit or underground), Bore Well, Oil Well, Quarry | the **deposits** in the province it can work |
| Oil Press, Smelter, Public Works, the power plants, Substation | its **inputs** — nothing on the map at all (a geothermal plant also needs a heat source in the province) |

A mine's room is the combined size (1 to 10) of every deposit under the province
that its kind of building can reach: a size-4 iron seam and a size-2 coal seam
give a province room for six mines, and a limestone seam under it adds
none, because only a quarry can get at limestone. The seam itself is a fixed
quantity, shared by everything that digs it — a surface mine and a mineshaft
working the same iron draw on the same four — so a building can only be set to
a good while some of that deposit is still unworked. Oil Press and Public Works
run on what is brought to them rather than on anything in the ground, so the
map puts no ceiling on either.

A building is ordered as a **building subtype** (a wheat field, an iron mine), and
each subtype has its own price and build time. Switching a standing building to
another subtype is a construction job at half price; it makes nothing meanwhile.
Mines are one building, dug as an open pit or underground as the deposit allows
(`docs/building-subtypes.md`). Fields and pastures draw on one pool between them,
so fifty wheat fields and ten of corn is not a rule anywhere — it is sixty
allocations of one pool, split however the player likes.

### A building produces things, not itself

For most of the map the specialisation and the product are the same and
`outputs.csv` is silent: a wheat field produces wheat, an iron mine produces
iron, and a source with no rows there yields itself one for one. Writing four
hundred identity rows would say nothing.

Animals are where it comes apart. A sheep pasture is not a pile of sheep — it is
wool, mutton and tallow, in that order, and the first of those is the whole
reason to keep sheep rather than cattle. A hunting post set to beaver is a fur
trade with a little meat attached. Neither can be said by a building that
produces its own name.

One column exists for a single real case. A kept elephant is worked and a hunted
one is killed for its ivory, so `outputs.csv` rows may name a building; those
win over rows that name none.

### Some things are made rather than gathered

The **Oil Press** is the first building in the game that consumes a good to make
a different one, and `recipes.csv` is where that lives. An Oil Press specialised
to olive oil *is* an olive press, so the recipe doubles as the specialisation
list and the press appears in the Building panel like anything else.

It is also the first building limited by nothing on the map. A field is bounded
by acreage and a mine by the deposit under it; a press is bounded by how much
fruit arrives at the door, which is `Resource::Inputs` in the code and no pool
at all. The per-unit figures are roughly the real oil fractions, and that is the
whole economics of the trade: two thirds of a dried coconut is oil and four
fifths of an olive is water, which is why copra was worth shipping across an
ocean and olives were pressed where they grew.

The field grows the fruit and the press makes the oil, so those are two goods:
`oil_palm` is a crop and `palm_oil` is not.

The **Smelter** works the same way with one addition: a recipe may also burn a
fuel. Its first specialisation is **aluminium**, made from bauxite (about four and
a half units of ore to one of metal) and a great deal of coal (eight), because the
cell that does it is one of the hungriest machines of its age. The fuel bill is
larger than the ore bill, which is why a smelter goes beside coal and not beside
bauxite, and why it stands idle in a country that has the ore and cannot afford
the fuel. The smelter itself is anyone's to build, but it cannot be set to
aluminium until the country has researched the **Hall-Héroult Process** (1886, on
top of the Electric Power Grid). The `energy` and `energy_per_unit` columns of
`recipes.csv` say what is burned; a power-plant building will replace the coal
later. Households buy the metal as `metalware` in `needs.csv`, where it competes on price with iron, copper and zinc.

Aluminium's power now comes from **electricity**, which is a good with a price in
every province and cannot be carried between them. Three plants make it (Fossil
Fuel, Renewable and Nuclear, each set to a fuel or a force), and wherever a
province's homes are supplied with it they stop buying lamp oil. See
`docs/electricity.md`.

Power only crosses a province border along a grid of **substations**. Building one
asks which neighbouring province its wire runs to (you click it on the map), each
level lets 100 units a week through its province in and out together, and a link
needs a substation at both ends, so moving a dam's power across several provinces
takes substations all the way and is limited by the narrowest.

### Buildings are worked in ways

A specialisation says *what* a building makes; a **production mode** says *how* it is
worked. Every building with modes starts with a plain way that needs no technology and
changes nothing, then climbs a ladder of upgrades, each of which waits on a technology
and does more (output up), new (something else comes out alongside) or fewer (the same
work takes fewer people). Most cost something to run, a good the building must be fed
with. A mine's ladder runs from baskets to carts, steam winding, electric haulage and
continuous mining; a coal mine can also drain its methane and sell the gas. See
`docs/production-modes.md` and `modes.csv`.

### Everyone starts schooled the way their province is

The 2016 campaign does not start with everyone uneducated: each province gets its own
split of uneducated, high school, college and university. It follows the people there
(Amish far below, Asian Americans well above the country), the state (a New York or a
Massachusetts above a West Virginia or a Mississippi), and the size of the province (a
city runs ahead of its countryside), and it is calibrated so that a place's people come
out at its real share of graduates. A map mode for each level (Uneducated, High School, College, University) shades the world by it, so country borders and city/countryside show up. See `docs/attainment.md` and the four
`attainment_*.csv` files in `assets/culture/`.

### Splitting buildings

The buildings of one kind in a province are divided into groups, and a group is the buildings
set to one thing and worked one way. A **Groups** view on each building card splits a group
(two of five oil presses move to a different oil), or works one product two ways at once
(three logging camps stay on coal-fired steam donkeys and one goes to oil chainsaws, because
there is not enough oil for more). Buildings can be adjusted a building at a time, released to
idle, or merged back. A move is free, and is refused, with nothing changed, if the new thing or
way of working is not allowed there. See `docs/splitting-buildings.md`.

### Forests and game that can be used up

Wood is felled from forest by **lumber camps**, not grown in a field, and the game a
hunting post takes is a stock too. Each province keeps how much of either is left. It
grows back at a rate of its own, and the buildings working it take it down by how they
are worked. A lumber camp has a choice of tool (axes, a coal-fired steam donkey,
chainsaws that burn oil) and a choice of harvest: **total** (all of it, nothing planted,
so the forest goes), **semi** (felled and replanted, which still empties it if every
camp is built) and **regenerative** (a third of the wood, and the forest never runs out).
Hunting posts have **open hunting**, a **tag limit** and **hunting seasons** on the same
ladder. A stock that is used up is gone for good. See `docs/renewable-stocks.md`.

### Nothing may be unreachable

Two guards, both of which caught real bugs the day they were written.

The catalogue refuses to load if any good has no path to it at all — not
extracted, not the output of anything, not made by a recipe. Before products
existed the rule was simply "every good needs an extraction method", which
products broke: wool is never dug up, and demanding a method for it would be
demanding a wool mine.

`generate-resources` refuses to run if a crop, herd or quarry of game appears in
no climate. A good can be in the catalogue, have a method, carry a range, and
still be plantable nowhere on Earth, because what a *province* may grow comes from
the climate table and nothing else. That failure is invisible — the good simply
never appears anywhere. Rubber, oil palm, ducks and geese were all in exactly
that state and nobody would have noticed for months.

### Capitals, and why they are not decoration

Every country has a capital and every **holding** — one country's share of one
state — has one too, so a state split between two powers has a seat on each side
of the line. Both are seeded at load: the authored `capitals.csv` wins where it
has an opinion, and everywhere else the rule is the largest *named* place in the
holding. About a fifth of the map's provinces carry real city names and the rest
are numbered filler, so a named province beats a slightly larger unnamed one —
"Indiana 7" governing while Fort Wayne sits next door reads as a bug whatever
the head-count says.

That default is right far more often than not, because most capitals in the
world are also their country's largest city. Indianapolis needs no override.
Albany and Sacramento do, and so does every country capital: no amount of
counting heads produces Canberra.

**Capitals move, and the interesting ones moved inside this game's own span.**
Each authored row carries the year it takes effect from, and a scenario takes
the latest row at or before its own start date:

| | 1836 | 2016 |
| --- | --- | --- |
| Brazil | Rio de Janeiro | Brasília |
| Russia | Saint Petersburg | Moscow |
| Turkey | Constantinople | Ankara |
| India | Calcutta | Delhi |
| Australia | Melbourne | Canberra |
| Japan | Kyoto | Tokyo |

A campaign opening in 1836 that ran Brazil from Brasília — a city built from
nothing in the middle of a continent in the 1950s — would be a plain
anachronism, and the year column is what prevents it.

The largest-place rule is emphatically **not** a substitute for the table. It is
what answers when a war splits a state and the real seat is on the other side of
the line, which is a question no authored table can be asked.

A player may move either seat at any time, free. Where a country sits is a
decision, not an expense.

Two gaps worth knowing. The map has no District of Columbia, so the United
States defaults to New York — wrong, and fixable by painting one province. And
a dozen American state capitals are deliberately small towns the map has never
heard of (Annapolis, Olympia, Carson City), so those states fall back to their
largest city until someone paints them.

### Building things takes labour, and labour does not travel

Construction is the one thing in the economy that is **not** national. It pools
per holding — one country's share of one state — because bricklayers and carts
and scaffolding are where they are: a works yard in Indiana builds nothing in
Ohio. This is the one place a state still does any work. The buildings
themselves stand in a particular province, but the labour behind them is shared
by every province the holding has, so a Public Works anywhere in Indiana speeds
up building everywhere in Indiana.

Labour comes from **Public Works**. But a Public Works is a building, and
buildings need labour — a deadlock, and the capital is the answer to it. **A
capital counts as one Public Works that nobody built.** It appears in no list,
cannot be demolished, and is the entire reason a country can put up its first
anything. It gives less than a real works: enough to escape with, not enough to
stay on.

A holding's labour is a *rate*, and the queue divides it:

```text
one site   → all of it        → a field in ten weeks
five sites → a fifth each     → nothing at all for fifty, then five at once
```

That is the whole decision the system poses. Build one thing and have it next
month, or start five and have nothing for a year and then everything. Neither is
wrong, and a player who wants both should build more Public Works — which is
exactly the compounding the design asks for.

A holding with no capital and no works has no labour, and laying out a site
in any of its provinces is refused outright rather than leaving a foundation
that could never be finished. Space is reserved when the site is laid out rather than when it
finishes, or a player could queue a hundred fields onto ten fields' worth of
land.

### The weekly pulse

The week's work is shared out over its seven days (`GameState::tick_day`), so
that no one day takes much longer than the rest. The markets still settle on
every seventh day; the other steps happen around it, each once a week:

| Day | Step |
|---|---|
| 3 before | building work and canals |
| 2 before | the count: who lives where, what every building will make and use |
| 1 before | earnings, and shipping between a country's separated lands |
| market day | trade, prices, pay |
| 1 after | companies and exchanges, forests and herds, births and deaths |
| 2 after | people move within their countries |
| 3 after | people move between countries |

So a building finished or changed after the count is taken shows up in the
following week's market. What one day hands to the next is saved with the game.

On market day each country resolves one week of its economy, in
`moc-core::market`. Three steps, in this order:

1. **Decide what runs**, at *last* week's prices. A building covers its input
   bill and its upkeep or it does not run at all.
2. **Sum supply and demand.** Running buildings add their outputs to supply and
   their inputs to demand; the population adds its needs to demand.
3. **Move prices** toward whatever would have balanced the week.

Using last week's prices in step 1 is what stops the whole thing chasing its own
tail — profitability depends on prices, prices depend on what ran, and what ran
depends on profitability, so the loop has to be cut somewhere. Cutting it at
"the prices everyone could see on Monday" is stable, and it means a shortage
takes a week to bite, which is right for a world of carts and ledgers.

A day would be too fine to be worth simulating and far too expensive across two
hundred countries for a century. Prices are also *eased* toward their target
rather than snapped to it — a quarter of the gap each week — so what a player
watches between pulses is a trend rather than a staircase.

Nothing is stockpiled. A week's production meets a week's demand and the
difference shows up as a price, not a warehouse.

### What a thing is worth, and what it costs today

Every good has a **value**, worked out from what goes into it. What is grown, dug,
herded or caught is worth 10 GSC a unit. What is made is worth the work, the
building and the materials that go into one, by the cheapest way of making it, so
a car is worth more than its engine and the engine more than the metal in it.

Supply and demand then move the **price** around that value:

```text
scarcity = clamp(demand / supply, 0.1, 10)
target   = value × √scarcity
price    += (target − price) × 0.25      (snapped outright on the first trade)
```

A thing twice as wanted as it is made costs about 1.4 times its value; a glut of
ten to one brings it to about a third. A good is worth **zero** until some market
produces it or wants it.

### Only what sells is paid for

A workplace is paid for the share of its good that found a buyer last week. What
nobody buys earns nothing and is not kept, so a building that makes too much
loses workers. Money that is not spent (savings, and what owners and the state
keep out of profits) is lent on and spent the next week, by people in proportion
to what they earn. A works that needs materials or fuel, where there are none at
all to be had, makes nothing it can sell. Power sent over the grid to another
province counts as sold.

What a way of working uses up (a saw's iron, a shovel's coal) is written in
`modes.csv` as so much of a good worth 10. Of a dearer good less is got through,
so it costs the same money. A port's ships are as written.

**Somebody has to go first.** Nothing has a price until it is traded, so
demanding a profit before the first week would deadlock the whole economy — no
price, so no profit, so nothing runs, so no price. A building whose product has
never been sold anywhere runs its first week on spec and finds out.

**A building that cannot pay stops.** A press turns five olives into one oil; if
olives get dear enough that five are worth more than the oil, the press stands
idle rather than running at a loss — and in stopping it stops bidding for
olives, which is what lets their price come back down. The Market panel names
whatever idled and why, because otherwise the only symptom is that nothing came
out.

Whether a recipe is worth running is therefore not a fact about the recipe. It
is a fact about the country the building stands in, and it changes week to week.
That deleted an invariant: there used to be a test demanding every output be
priced above its input, because otherwise the building could never run. It had
already caught olive oil shipping below the price of olives. With prices
discovered, the market finds that out in a week and the test is unnecessary.

### What people want, and what they will take instead

`needs.csv` gives each need a per-capita weekly rate and the list of goods that
satisfy it. Within a need, demand splits **in inverse proportion to price**, so
the cheapest acceptable good takes the largest share.

That one rule is the substitution behaviour. If the deer are hunted out and meat
doubles, demand does not sit there paying double — it moves to grain and fish.
A famine in one staple lifts every staple. And a need with only one good in it
has nowhere to go, which is exactly the position a monoculture should be in.

### Markets are national, and nothing crosses a border

Each country has its own market and there is no trade at all yet, so a country
that grows no food starves next to one throwing grain away. That is wrong, it is
what trade is for, and a test pins it so the wrongness stays visible rather than
being quietly averaged away.

### Pools belong to a province *and an owner*

The map's endowment sits on provinces, and so do the pools: a field built in a
province draws on that province's own acreage, a fishery on its own coast, a
hunting post on its own wild country. Nothing is pooled across a state, because
a state is only a label over its provinces. That makes the awkward cases
disappear rather than need handling — half a state taken by another country, or
a province redrawn across a state line, is just two provinces with two owners,
and an inland province has no marine space because it has no coast.

The owner is part of the key because buildings belong to a country, not to the
ground: what one country built in a province stays on its books if the province
changes hands.

### Where the numbers come from

Thirty Köppen climates are authored by hand in `assets/economy/climate_crops.csv`
— what grows, what grazes, what runs wild, and what fraction of the ground is
worth ploughing or worth hunting. `generate-resources` expands that over the map
into generated tables the game reads directly, one row per province:

```text
climate_crops.csv    30 climates x what grows, grazes and runs wild  (authored)
species_range.csv    species tied to a continent, country or coast   (authored)
        v  generate-resources
province_farming.csv    every province x what it can farm and hunt      (generated)
province_resources.csv  every province x land, coast and wilderness       (generated)
```

Climate cannot answer everything. It cannot tell the Andes from the Tibetan
plateau — same class, and they have never shared an animal — so
`species_range.csv` narrows a species by continent, by country, or by whether
the province reaches the sea. Llamas are American and yaks are Asian; the dodo was
on Mauritius and nowhere else; the great auk bred on North Atlantic rocks and
not in landlocked Slovenia, which shares its climate with half the coast of
Europe.

### Technology gates what can be built

`buildings.csv` and `extraction.csv` each carry a `requires` column naming a
technology. A country without it cannot build the building and **is not shown
it** — it appears in the tech tree, where it can be researched towards, and
nowhere else. Nobody drills for oil in 1836, so the Oil Well is simply absent
from the Building panel until petroleum drilling is in hand in 1859.

Which of the two files carries the gate is the distinction worth keeping. A
gate on the **building** says the whole industry is missing; a gate on the
**method** says the building exists and one use of it does not. Drilling is the
case that needs both. Boring a hole and pumping brine back up it is Han dynasty
work, so the **Bore Well** needs no technology and is buildable on the first day
of any campaign — but what a well may *reach* is gated one method at a time:
sulphur waits for Frasch in 1894, potash for solution mining in 1940, and
petroleum has its own building entirely. Having an ancient technique early must
not hand a player a modern capability.

The petroleum branch runs from kerosene refining (1854 — the market that made
anyone bother to drill) through petroleum drilling, and out into oil tankers,
gas pipelines, rotary drilling and depth, refining, cracking, petrochemicals
and the plastics and synthetic rubber past that. Refined goods — petrol, diesel,
kerosene as *products* — are not in `goods.csv`, because nothing in this game is
yet made from anything else. They arrive with production recipes.

The year columns on `goods.csv` say something different: not that a thing is
un-invented but that it is not in the world. The moa was gone by about 1440 and
the dodo by 1662, so neither appears in a campaign starting in 1836 — and both
will appear, with no further code, in one starting earlier.

### Hunting is the one pool that can be spent

Every other pool is a wall: there is no fifty-first field's worth of acreage.
Wilderness is a **threshold**, because what limits hunting is not how much
ground there is but how fast the animals breed. A country can put up more
hunting posts than the land will bear — that is what over-hunting *is* — and it
will take more game for as long as there is game to take. The panel shows the
sustainable figure plainly and the cost of exceeding it beside it:

```text
Hunting Post
0 built
room for 8 more
then 8 more, against the herd
```

Past twice the sustainable level there is simply no country left to hunt.
The consequence — the herd actually thinning, and the pressure spreading to
neighbouring provinces — waits on production existing, since no building yields
anything yet. The threshold, the ledger and the warning are in place for it.

A few species can be both hunted and herded, and where both are possible the
pasture is better: a farmed animal is bred for the purpose and does not have to
be found first. The ostrich is the clearest case in the game, taken from the
wild for its feathers until the trade got large enough that people started
keeping them instead.

## Cultures and languages

A province holds as many peoples as it holds, and one of them may be a hundred
people. That is the point rather than a tolerance: a minority small enough to
round away is exactly the kind worth representing, because the interesting thing
that happens to a hundred-person minority is that somebody decides what to do
about it.

**A province's population is made of groups, one per people.** A thousand people
might be five hundred of one culture and five hundred of another, or five
hundred, two hundred and fifty and two hundred and fifty. They are authored as
relative weights in `assets/map/province_cultures.csv` (`hex,year,culture,share`) —
500 and 500 means the same as 1 and 1 — and applied to whatever population the
province actually has, so the same rows mean a different head-count in a city
than in a village. The sidebar lists each group with its size. It is the
province, not the state, that carries them, so two provinces of one state can be
different peoples altogether. Each scenario year has its own rows, so who lives in a
province in 2016 is a separate fact from who lived there in 1836, and a campaign
reads the year it opens in; a year with no rows is the placeholder rather than
borrowing another era's answer. The groups are worked out from the shares each
time they are asked for; they are not yet stored as things that grow, migrate or
assimilate, which is what will make them real pops later.

**Culture and language are separate tables**, and the difference carries most of
the weight. Québécois, Acadian and Cajun are three peoples — a continent apart,
with a deportation between two of them — and they share a language. Cherokee and
Yankee share a language and share nothing else. Folding either into the other
would lose both halves.

Language is also the half that *moves*. A people does not stop being itself when
its grandchildren stop speaking the old tongue at home, so a culture carries up
to three **primary** languages (what it speaks among itself) and any number of
**secondary** ones (what it speaks to everyone else, or is losing, or has not
finished learning). Three is a real ceiling: a people with four everyday
languages is a people the model should be splitting in two.

All North American so far, bar one from Vietnam, and Canada's are listed after the American ones. The first twelve are 1836's; the 2016
American cultures follow the table.


| | |
| --- | --- |
| **Yankee, Dixie (shown as Southerner), Midwesterner** | Not one American culture, because in 1836 there is not one. Within thirty years they settle it by war. They carry on into 2016: Yankee as the old English-descended ruling class (and, through Mormon settlement, the people of Utah), Southerner across the South and into Texas and eastern New Mexico, Midwesterner as the one people of the whole Midwest and Plains: German, Norwegian, Swedish and Danish American are all Midwesterner in the game, with their languages kept as its heritage languages, running on into Montana, the Dakotas and the Idaho panhandle. |
| **Texan, Tejano** | Independent for eight months, and the divide the revolution opened between the Anglo colonists and the Spanish-speaking Tejanos who were there under Spain and Mexico first is sharp rather than settling — neither speaks the other's language as a matter of course any more. |
| **African American** | Enslaved and free Black Americans, the plantation South's majority population in several states, and the labour the whole cotton economy runs on. A sizable oversight in the original twelve, fixed rather than left. |
| **Québécois, Acadian, Cajun** | One empire lost this continent in 1763 and left French speakers at both ends of it. |
| **Canadian** | Loyalists who left the revolution, and the British and Irish who followed. |
| **Cherokee, Miami, Seminole** | Cherokee and Miami are both being removed from their own country as the game opens — the Trail of Tears is two years out, the Miami removal ten. Seminole is a nation the United States is presently at war with instead, one made of Muscogee and Mikasuki speakers together with escaped slaves rather than of one people speaking one tongue — the Second Seminole War is a year old in 1836. |
| **Navajo, Ute** | The Diné and the Numic-speaking bands of the Rockies and Great Basin, both still entirely their own country in 1836 — neither the United States nor Mexico governs so much as a mile of it. |
| **Mohawk, Oneida, Onondaga, Cayuga, Seneca, Tuscarora** | The Six Nations of the Haudenosaunee — the Iroquois Confederacy — under one council fire but not one people, the same distinction the Francophone cultures above draw for themselves. Most of their old New York territory is already sold or leased away by 1836, and a substantial share of several nations now lives in Canada. |
| **Ojibwe, Odawa, Potawatomi** | The Council of Three Fires: close kin and long allies, and still three nations. The Potawatomi specifically are under direct removal pressure the other two are not yet facing — the Trail of Death is two years away. |
| **Appalachian** | *2016.* The mountain South, poorer than the plantation South beside it and usually Scots-Irish and Irish by descent. |
| **Italian American** | *2016.* The south Italian migration of 1880–1920, centred on New York. |
| **West Coaster** | *2016.* The white majority of California, Oregon and Washington — a mutt of every people who moved west — and of the interior West, running east until it meets the Germans of Montana, the Dakotas and Idaho, the Yankees of Utah and southeast Idaho, and the Southerners of Texas and eastern New Mexico. |
| **Asian American, Chinese American, Korean American** | *2016.* The live question in the Asian cultures: whether to stay tied to the old country's own culture, as the Chinese and especially the Korean communities of Los Angeles do, or merge into one American Asian identity. The game keeps both — the specific cultures for those who stay tied, the merged one for those who do not. |
| **Mexican American, Hispano, Tejano, Puerto Rican, Cuban American, Dominican American, Central American** | *2016.* The Latino peoples as the separate communities they are rather than one block: Tejanos of the Rio Grande border (older than Texas), the Hispano villages of northern New Mexico (here since the 1590s), Mexican Americans from the Central Valley to Chicago, Puerto Ricans from Spanish Harlem to Springfield and Orlando, Cubans in Miami, Dominicans in Washington Heights and Lawrence. |
| **Irish, Polish, Franco-American, Portuguese, Amish, Basque, Armenian, Russian, Jewish American** | *2016.* The European-descended communities that still hold towns or neighbourhoods of their own: Lancaster's and Holmes County's Amish, Boise's Basques, Fresno's Armenians, New Bedford's Azoreans, Maine's Franco-Americans. The Germans, Norwegians, Swedes, Danes, Dutch, Finns and Czechs of the Midwest and Plains are not here: they are all the Midwesterner, with their languages kept as its heritage languages. |
| **Arab, Vietnamese, Indian, Filipino, Hmong and Japanese American, Haitian American, Native Hawaiian, Samoan** | *2016.* Dearborn, Little Saigon, Edison, Daly City, Wausau, Gardena, Little Haiti, Honolulu. |
| **Lakota, Apache, Pueblo, Choctaw, Muscogee (Creek), Chickasaw, Osage, Comanche, Crow, Blackfeet, Cheyenne, Arapaho, Shoshone, Nez Perce, Salish and Kootenai, Tohono O'odham, Lumbee, Wabanaki** | *2016.* Native nations placed where their reservations and homelands actually are, with Navajo, Cherokee, Ute, Seminole, the Six Nations, Ojibwe and the Three Fires carried over from 1836. |
| **Iñupiat, Yup'ik, Athabaskan, Tlingit and Haida, Aleut** | *2016.* Alaska's five Native peoples hold most of its five hundred provinces: the North Slope and Kotzebue Sound, the Yukon-Kuskokwim delta, the interior rivers, the Southeast coast and the Aleutian chain. |
| **Californian, Cascadian, Texan** | *2016.* The regional peoples the catalogue defined for a later era, now placed: the native-born Californian of the coast and valleys, the Cascadian of western Oregon and Washington, the Texan of the whole state outside the border and the newcomers' cities. Each is a part of a bigger people that has taken a name — West Coaster, West Coaster, Southerner — and takes its share out of that parent where it lives, so the parent drops to a runner-up on the coasts and in Texas instead of staying a wall. |
| **Gullah Geechee, Louisiana Creole, Paiute** | *2016.* Gullah Geechee of the Sea Islands, Louisiana Creoles of New Orleans and Cane River, and the Paiute of the Great Basin. |
| **Rục** | *2016.* A small Vietic people of the limestone forests of Minh Hóa district in Quảng Bình, near the Lao border, counted with the other Chứt: cave and rock-shelter hunter-gatherers until they were resettled in villages in the second half of the twentieth century, a few hundred people now. The first culture written for Vietnam. They are placed at their real size (about 700 in 1.1 million) inside Quảng Bình's single province, so they are a speck on the map until Minh Hóa is split out of it; the rest of Vietnam is still Unwritten. 2016 only. |
| **Cree, Innu, Inuit, Dene, Métis** | *2016, Canada.* Canada's northern peoples: the Cree from the Rockies to Labrador and the James Bay Cree of Quebec, the Innu of the Côte-Nord and Labrador, the Inuit of Inuit Nunangat (Nunavut, Nunavik, Nunatsiavut, the Inuvialuit), the Dene of the Mackenzie, Athabasca and Yukon, and the Métis Nation of the Red River and the plains. |
| **Northwest Coast First Nations, Coast Salish, Interior Salish** | *2016, Canada.* The peoples of British Columbia: Haida, Tsimshian, Nisga'a, Gitxsan, Heiltsuk, Kwakwaka'wakw and Nuu-chah-nulth on the coast, the Musqueam, Squamish, Stó:lō and Cowichan of the south, and the Secwepemc, Nlaka'pamux, St'át'imc and Syilx of the interior. |
| **Newfoundlander, Prairie Canadian, Franco-Ontarian, Cape Breton Gael, Icelandic Canadian** | *2016, Canada.* The regional peoples inside English and French Canada: the outports, the grain and oil provinces, French Ontario, Cape Breton's Highland Gaels and New Iceland at Gimli. Québécois, Acadian and Canadian are older and already defined; Cascadian now stretches into British Columbia. |
| **Ukrainian, Chinese, Punjabi, Filipino, Italian, Portuguese, Tamil, Jewish, Arab and Black Canadian** | *2016, Canada.* The immigrant communities with places of their own: the prairie Ukrainian bloc, Richmond and Markham, Surrey and Brampton, Winnipeg's Filipinos, Woodbridge and Saint-Léonard, Little Portugal, Scarborough, Côte-Saint-Luc, Windsor and Montréal's Lebanese and Maghrebis, and the Black Nova Scotians and the Caribbean, Haitian and African communities of Toronto and Montréal. |
| **Mennonite** | *2016, both countries.* The Anabaptists of Manitoba, Waterloo Region, Lancaster and Goshen, with the Hutterites. The Latter-day Saints are not a culture of their own: they are New Englanders by origin and are written as Yankee across Utah, southeast Idaho, Mesa, Star Valley and Cardston, Alberta, with the faith as a heritage inside the same people, as German is inside the Midwesterner. |
| **Greek, Ukrainian, Iranian, Assyrian and Chaldean, West Indian, West African, Somali and Cambodian American** | *2016, United States.* More immigrant communities with places of their own: Tarpon Springs and Astoria, Ukrainian Village, Tehrangeles, Detroit's Chaldeans and San Diego's El Cajon, Flatbush and Miami-Dade, the Bronx and Houston's Alief, Cedar-Riverside and Columbus, and Long Beach and Lowell. |
| **Hopi, Dakota, California Indian** | *2016, United States.* The Hopi mesas of Arizona, the Dakota of Minnesota, Lake Traverse, Spirit Lake and Santee, and the dozens of California's nations from the Hoopa and Yurok on the Klamath to the Cahuilla and Kumeyaay. |

**The rest of the world.** Below the Americas, `cultures.csv` carries one entry for each of about 1,790 other peoples, from the Yoruba and the Han to the Mapuche, the Sámi and the Tày: every people in the tree behind the [World Ancestry Dots](https://peoples.theojaffee.net/) map, taken at its "peoples" level (its families, groups and sub-peoples are not entries). The catalogue uses that tree for the *names* of peoples, their endonyms, alternate names and how they group, and nothing else: its population figures and dot data come from sources with licences of their own (some non-commercial) and are not copied. These entries are placeholders and say so: each description is written from the name and group alone, and the homeland, history and ways are still to be authored. Left out are the tree's buckets ("Other Bantu", "ethnic group not stated"), its mixed-race census categories (Mulato, Pardo), and the peoples the catalogue already writes by hand above, so Cree, Navajo, Puerto Rican and the rest are not duplicated.

Each has a language of its own, written group by group: a people speaks the language named after it (the Yoruba speak Yoruba, the Baganda Luganda, the Mossi Mooré) unless it is known to speak another. National and regional identities speak the country's language, so a Scot speaks English with Scots and Scottish Gaelic behind it, a Jamaican English with Patois, a Haitian Creole with French; the peoples of the Caribbean and Latin America speak English, Spanish, French, Portuguese or Dutch, with their creoles; a people a lot of whom speak the country's language at home lists it beside its own as a primary language, the way the Cherokee are `english cherokee` (some speak Cherokee and a lot speak English): the Native nations of the United States and Canada, the Indigenous peoples of Mexico and the Andes, and the minorities of Russia and China are written so, with the old language a secondary one only where it has nearly gone; and a few peoples with no language left (the Muisca, the Chorotega) speak the country's. About 1,560 languages were generated for this, each with just a name and a family, so their descriptions say little; the families are the nearest sensible label, not a classification. This is the de facto language of the culture and is what the game uses for now. A later model will let each pop speak a language of its own, so a person may speak something other than their culture's, and these entries are the starting point for that. None of these peoples is placed on a province yet, so the rest of the world still reads as Unwritten on the culture map until each is placed; the Rục, already placed, are one of the Chứt, who are catalogued as the larger people they belong to. The map editor's autocomplete offers all of them.

**Californian and Cascadian** are written too — a Mexican-and-Spanish-speaking
rancho society on the Pacific coast, and a fur-trade culture forming ahead of
any border in the jointly-occupied Columbia country — but neither is placed
anywhere on the 1836 map. Both are how those places read later in the
nineteenth century, once a rancho society has had time to exist and a
jointly-occupied territory has had time to settle into one culture; in 1836
they are not yet who California or the Columbia country are, so `cultures.csv`
defines them and `province_cultures.csv` leaves them unplaced until a scenario
is written for the era they belong to. The reasoning behind where each 1836
people was placed is kept in `assets/culture/placement_notes_1836.txt`, and for 2016 in `assets/culture/placement_notes_2016.txt`. Defining a culture and placing it are two
different files for exactly this reason.

**Culture map mode.** One of the map modes colours each province by the culture with the most people in it, in the colour its row in `cultures.csv` gives it. Where the leader has no majority, or the runner-up has at least 15% and is within 60% of the leader's size, widely spaced lines of the runner-up's colour run across the province. It is only ever the runner-up, never a third culture, so a province is at most two colours and reads at a glance. The lines are drawn in screen space and keep one weight at every zoom. Province outlines are faded to a sixth of their usual strength in this mode, so neighbouring provinces of one culture read as one region instead of a grid of blocks. Names are written over the big blocks, and only over majority ground: a block is a run of touching provinces that all have the same culture holding more than half their people, so a plurality or a close second is never labelled. Like an atlas, a name follows its block instead of sitting on its middle: each block gets a spine, a curve along its long axis bent through its provinces, and the name is set letter by letter along it, spaced out edge to edge and as tall as the block's thickness allows, so "Midwesterner" arcs across the whole Midwest from Montana to Michigan and "Southerner" bends down through the South. A name is sized to fit its block on screen, so it scales with the zoom, growing the whole way in and shrinking as you pull out, fading in as it passes the smallest size that reads rather than popping into view, and dropped below it. From orbit only the largest blocks (the Midwest, the Alaska Native homelands, the Southern and Appalachian cores) carry their names, and zooming in grows them and lets smaller ones appear. The smallest block that is ever named is about the size of the Navajo Nation; anything smaller is never labelled.

**Language map mode.** Another map mode colours each province by the language most of its people speak, with the same rule for a close second (stripes of the runner-up's colour), the same faded borders and the same curved names over the big blocks. It is not the culture map in other colours, because a language belongs to the people in a place and not to their culture. A culture lists the languages it speaks (`primary` and `secondary` in `cultures.csv`), and a province speaks its cultures' *home* languages by default: the primary ones, weighted by the order they are written, so a people written `english cherokee` is two-thirds English and a third Cherokee. Where that is wrong a province says otherwise in `assets/map/province_languages.csv` (`hex,year,culture,language,share`): the rows for one province, year and culture are weights that replace the culture's default there, and the language need not be one of the culture's own. So the Cherokee of Oklahoma can speak English and some Cherokee while those of North Carolina speak nearly all English; the Cajun of Acadiana speak some French and the Cajun of Houston almost none; the Mexican Americans of the Rio Grande speak mostly Spanish and those of the Midwest mostly English; the Acadians of New Brunswick speak French and those of Nova Scotia English; the Amish speak Pennsylvania German. The rules are in `assets/culture/placement_languages_2016.txt` (a culture, a scope of states or a zone, and a mix) and cover the whole of the Americas written so far in 2016, and the Atlantic islands: the United States, Canada, Central America, the Caribbean, Mexico and South America, Iceland, Greenland, the Azores, Madeira, the Canaries, Cape Verde and French Guiana (a scope is a list of states, a `country` code or a zone), for the provinces where the culture is at least 1% of the people. A culture with no rule speaks its own languages; the placeholder culture speaks nothing known, so the language map is as unwritten as the culture map wherever the cultures are. The selected province's sidebar lists its languages beside its peoples. This is the grain a pop will carry once a province is made of pops: a pop has a culture and a language, and the language need not be one its culture lists. Languages are coloured automatically: the continent-sized ones (English, Spanish, French, Portuguese, German, Russian, Arabic, Chinese, Hindi, Japanese, Korean) have fixed colours, and the rest take a hue from their family.

Every province not written is the placeholder, which is named **Unwritten** so it
cannot be mistaken for a people while the authoring catches up. The sidebar dims
it and says so. For now only the provinces of North American states carry
shares: 1836's were copied down from the state-level table they were first
written in, and 2016's are authored for the Americas, from Canada to Cape Horn, with blended borders, mixed big cities, the Black Belt, and about five hundred researched enclaves of peoples living well outside their home range (Italian American mill towns and Sicilian ports, Texas Germans, Okies, the Hillbilly Highway, Delta Chinese, Golden Triangle Cajuns, Californians in the mountains and so on; see `placement_notes_2016.txt` and `placement_enclaves_2016.txt`) (Canada is written too, from `placement_canada_2016.txt`: Québécois and Acadians, Franco-Ontarians, Newfoundlanders, the Prairies' own people, a dozen First Nations, Métis and Inuit, and the cities' Chinese, Punjabi, Black, Italian, Filipino and Tamil communities.) So are Central America and the Caribbean, from `placement_central_america_caribbean_2016.txt`, keyed by country: the ladinos and the K'iche', Kaqchikel, Q'eqchi' and Mam of Guatemala, the national mestizos of the isthmus with their Afro-Caribbean coasts and indigenous peoples (Miskitu, Garifuna, Ngäbe, Emberá, Guna, Lenca and the rest), the Cubans, Haitians and Dominicans, and the island peoples from Jamaica to Curaçao, with the national peoples stopping at their own border while the Maya, Garifuna and Miskitu cross it. Mexico and South America are written from `placement_latin_america_2016.txt`, keyed by state: Brazil as its regional peoples (Paulistas, Cariocas, Mineiros, Baianos, Nordestinos, Gaúchos, Caboclos, Goianos) with the German, Italian, Japanese and Polish settlements of the south, Mexico's north, Gulf coast and peninsula, Argentina's pampa, Cuyo and Patagonia, the paisa hills and Caribbean coast of Colombia, the highland Quechua and Aymara and the lowland Camba of the Andes, the Mapuche, the Guaraní and the peoples of the Amazon one by one (about 165 of them, from the Yanomami and the Xingu nations to the Marubo of the Javari, the Tukanoan peoples of the Vaupés and the Tsimané of the Beni, each with a language of its own), with national peoples that stop at their border and indigenous peoples written as homelands that ignore it. The Atlantic islands are written from `placement_atlantic_islands_2016.txt`: Iceland, the Faroes and Greenland (its Inuit, East Greenlanders and Polar Inuit with their Danes), the Azores, Madeira and the Canary Islands, the Badiu and Sampadjudu of Cape Verde, the Forros and Angolares of São Tomé, Bermuda and the South Atlantic, and the French Antilles and French Guiana. North Africa is written from `placement_north_africa_2016.txt`: the Arab nations of the Maghreb, Egypt and Sudan, the Amazigh peoples (Kabyle, Chaoui, Riffian, Shilha, Tuareg and the rest), the Copts and Upper Egyptians, the Moors and Sahrawi, the Nubians and Beja and the peoples of Darfur and the Nuba Mountains. Central Africa is written from `placement_central_africa_2016.txt`: Cameroon, the Central African Republic, Chad, the two Congos, Gabon, Equatorial Guinea, Angola, Burundi and Rwanda, with the Bamileke, Fang, Banda, Gbaya, Sara, Kongo, Luba, Mongo, Bangala, Mbundu, Ovimbundu and the Pygmy peoples, 144 of them with new descriptions. Southern Africa is written from `placement_southern_africa_2016.txt`: South Africa, Namibia, Botswana, Lesotho, Eswatini, Zimbabwe, Zambia, Malawi, Mozambique, Madagascar and the Comoros, with the Zulu, Xhosa, Sotho, Tswana, Coloured, Afrikaner, Shona, Bemba, Chewa, Makhuwa and the nineteen peoples of Madagascar. West Africa (`placement_west_africa_2016.txt`) and East Africa and the Horn (`placement_east_africa_2016.txt`) complete the continent. Africa is written as homelands that ignore borders: the Hausa across Niger and Nigeria, the Somali across five states, the Akan, Ewe, Yoruba, Oromo, Kongo and Tuareg on both sides of the lines drawn through them, so a people is its homeland and not its country, and the whole continent is seeded together so nothing stops at a frontier. The last 217 catalogue-only peoples of Africa and the Americas (the Kutin and Longuda of the Middle Belt, the Omo valley peoples, the Tlingit, Haida, Blackfoot, Mi'kmaq and Lenape, the Úza and the Aónikenk, and the rest) are placed from `placement_gaps_2016.txt` as small homelands laid over the finished map. The Middle East is written from `placement_middle_east_2016.txt`: Turkey, the Caucasus, Iran, Iraq, Syria, Lebanon, Israel and Palestine, Jordan, Cyprus, the Arabian peninsula and Afghanistan, with the Turks, Kurds, Persians, Azerbaijanis, Arabs (Najdi, Hijazi, Iraqi Shia, Alawite, Maronite and a dozen more), Jews, Pashtuns, Tajiks and Hazaras as homelands that cross borders, and the Gulf's foreign workers written in. The Latino peoples of the United States are written province by province from the World Ancestry Dots (see the notes), so Spanish speakers are in every state and not only on the border: Mexican American, Tejano and Hispano, Puerto Rican, Cuban, Dominican, and Salvadoran, Guatemalan, Honduran, Colombian, Ecuadorian, Peruvian and Venezuelan Americans as peoples of their own, each state close to its real 2016 share. Central Asia, Mongolia, Siberia and the Chinese north and west are written from `placement_central_asia_2016.txt`: Kazakhstan, Uzbekistan, Turkmenistan, Kyrgyzstan, Tajikistan, Mongolia, Xinjiang, Tibet, Qinghai, Gansu, Ningxia, Inner Mongolia and the Chinese northeast, and Russia from the northern republics and the Volga and Urals to the Pacific, with the Kazakhs, Uyghurs, Mongols, Tibetans, Tatars, Bashkirs, Sakha and some forty small Siberian peoples as homelands that cross borders. Australia, New Zealand and the Pacific are written from `placement_pacific_2016.txt`: Australia with its sixteen Aboriginal nations and Torres Strait Islanders, its Anglo-Celtic majority and its Greek, Italian, Chinese, Lebanese, Vietnamese and Indian communities; New Zealand with its Māori and Pacific peoples; Papua New Guinea as some forty named peoples and five regional groups; and the islands of Melanesia, Micronesia and Polynesia, down to the Banabans, the Moriori and the Pitcairn Islanders. Indonesia, the Philippines, Japan and the rest of Asia are not part of it. Island Southeast Asia is written from `placement_island_southeast_asia_2016.txt`: Indonesia from Aceh to Papua, the Philippines, Malaysia, Singapore, Brunei and East Timor, with the Javanese, Sundanese, Minangkabau, Bugis, Batak, Balinese, Tagalog, Cebuano, Ilocano, Maranao, Iban, Kadazan-Dusun and the Tetum, a hundred and fifty smaller peoples, the Chinese, Indian and Arab merchant communities, and the Javanese and Bugis migrants of the outer islands, as homelands that cross borders. South Asia is written from `placement_south_asia_2016.txt`: India, Pakistan, Bangladesh, Nepal, Bhutan, Sri Lanka and the Maldives, with the Hindi belt as a score of peoples (Hindi, Haryanvi, Braj, Awadhi, Bhojpuri, Maithili, Magahi, Rajasthani and the rest), the Punjabis, Sikhs, Sindhis, Saraiki, Pashtuns, Baloch and Kashmiris, the Bengalis with the Sylhetis and Chittagonians, the Marathi, Gujarati, Tamil, Telugu, Kannada, Malayali and Odia nations, some ninety Adivasi, Himalayan and north-eastern peoples (Santal, Gond, Bhil, Newar, Tamang, Naga, Mizo, Khasi and the Arunachal tribes), and Sri Lanka's Sinhalese and Tamils, as homelands that cross borders. Mainland Southeast Asia is written from `placement_mainland_southeast_asia_2016.txt`: Vietnam, Laos, Cambodia, Thailand and Myanmar, with the Viet, Thai, Lao and Isan, Khmer, Bamar, Shan, Karen, Mon, Chin, Kachin and Rakhine, the Tay, Nung, Muong, Hmong, Jarai, Rade, Cham and the highland peoples of the Annamite range one by one, the Chinese and Indian merchant communities, and the hill tribes of the north, as homelands that cross borders. East Asia is written from `placement_east_asia_2016.txt`: the rest of China, Hong Kong, Taiwan, Korea and Japan with the Ryukyu islands, with the Han as the many peoples they are (Mandarin, Wu, Cantonese, Hakka, Hoklo, Teochew, Fuzhounese, Hunanese, Gan and Jin), the Hongkongers and Waishengren, the Zhuang, Yi, Miao, Dong, Tujia, Bai and Dai of the south-west, Taiwan's thirteen indigenous nations, Korea's regions (Honam, Yeongnam, Hoseo, Gangwon, Jeju, P'yongan and Hamgyong), and Japan's regions with the Ainu, the Ryukyuans and the Zainichi Koreans, as homelands that cross borders. Northern and Eastern Europe is written from `placement_northern_eastern_europe_2016.txt`: Norway, Sweden, Denmark, Finland, Estonia, Latvia, Lithuania, Belarus, Ukraine and the rest of Russia, with the Nordic regions (Scanians, Norrlanders, North and West Norwegians, Jutlanders, Savonians, Ostrobothnians, Finland Swedes), the Sámi, Kven and Tornedalians, the Baltic regional peoples and their Russian-speaking populations, Ukraine's regions from the Galicians and Hutsuls to the Azov Greeks, the Cossacks, Kalmyks, Mordvins and the peoples of the North Caucasus one by one, as homelands that cross borders. The Balkans, Italy, Romania and Moldova are written from `placement_balkans_italy_romania_2016.txt`: Italy as its regional peoples (Piedmontese, Lombards, Venetians, Tuscans, Romans, Neapolitans, Sicilians, Sardinians and the Alpine minorities), the peoples of the former Yugoslavia (Slovenes, Croats, Serbs, Bosniaks, Montenegrins, Macedonians), the Albanians as Gheg and Tosk, Bulgaria, Greece as its Cretans, Macedonians, Epirotes and island peoples, Romania as Wallachia, Moldavia, Transylvania and the Banat with its Hungarians and Szeklers, and Moldova with Gagauzia and Transnistria, as homelands that cross borders. France, Spain and Portugal are written from `placement_france_spain_portugal_2016.txt`: France as its regional peoples (Bretons, Normans, Picards, Lorrainers, Alsatians, Burgundians, Occitans, Gascons, Provençals, Savoyards, Corsicans and the Réunionnais and Mahorais of the Indian Ocean), Spain as its nations and regions (Basques, Catalans, Galicians, Asturians, Aragonese, Valencians, Andalusians, Castilians and the rest), Portugal by province, Andorra and the Åland Islands, with the Algerian, Moroccan and Portuguese communities of the French cities and the Moroccans, Romanians and Latin Americans of Spain, as homelands that cross borders. The British Isles and the Benelux are written from `placement_british_isles_benelux_2016.txt`: the United Kingdom with England's regional peoples (Yorkshiremen, Lancastrians, Scousers, Geordies, West Countrymen, Midlanders, Londoners and the Cornish), the Scots, Highlanders, Orcadians and Shetlanders, the Welsh, and Northern Ireland's Irish and Ulster Scots; the Republic of Ireland by province with its Gaeltacht; the Isle of Man, Jersey and Guernsey; the Netherlands as its Hollanders, Brabanders, Limburgers, Frisians and Low Saxons; Belgium as Flemings, Walloons and Brusselers; and Luxembourg, with the immigrant communities of the cities, as homelands that cross borders. Central Europe is written from `placement_central_europe_2016.txt`: Germany as its regional peoples (Bavarians, Franconians, Swabians, Badeners, Palatines, Rhinelanders, Hessians, Westphalians, Saxons, Thuringians, Brandenburgers, Berliners and the North Germans, with the Sorbs, Danes and Frisians of the borders), Austria (Viennese, Tyroleans, Vorarlbergers, Carinthians, Styrians, Burgenlanders and the Slovenes and Croats), Switzerland as its cantonal peoples, Romands, Ticinesi and Romansh, Poland (Masovians, Greater and Lesser Poles, Górale, Mazurians, Pomeranians, Kashubians and Silesians), Czechia (Bohemians, Moravians, Silesians), Slovakia with its Hungarians, Roma and Rusyns, and Hungary as its Palóc, Transdanubians, Alföld Hungarians and Budapesters, with the Turks, Russian Germans, Poles, Syrians, Serbs, Italians, Portuguese and Ukrainians of the cities, as homelands that cross borders. The last provinces are written from `placement_last_provinces_2016.txt`: Mauritius as its Indo-Mauritians, Creoles, Muslims, Franco-Mauritians and Sino-Mauritians district by district with the Rodriguans of Rodrigues, the Seychelles as the Seychellois, Socotra as the Soqotri, the Kashmir border, the Baikonur lease, the French southern lands, Heard Island, Clipperton, the Spratly Islands, and Antarctica, where each station is the people of the country that runs it beside the international research community. Every province of the 2016 map is now written, and every people in the catalogue is on it, down to the Parsis of Udvada, the Dom of the Levant, the Besermyan of Udmurtia, the Chu Ru of Lam Dong, the Añu of Lake Maracaibo, the Monégasques and the Liechtensteiners. The peoples that live in many countries are brought to their real size everywhere in `placement_communities_2016.txt`: the Roma of Europe and the Americas with the Sinti and Manouche, Calé and Romanichal, the Kurds with their three dialects and their diaspora, the Yazidis of Sinjar and Germany, the Ashkenazi, Sephardi and Mizrahi Jews from France, Britain and Argentina to Australia and South Africa, and the Romansh, Occitans and Basques with their valleys and diasporas. The whole map was then checked people by people against the World Ancestry Dots tree (`placement_source_qa_2016.txt`): two missing peoples written, and about 500 small peoples lifted into the provinces where the source places them. Nothing on the 2016 map reads as Unwritten any more. Californian, Cascadian and Texan are placed in 2016 as the regional peoples of the
Pacific coast and Texas (Cascadian reaching into British Columbia), and not in 1836. The map
editor's Provinces tab is where a province gets its own, with a switch between the
two years.

Three guards, because this is content spread over three files that cannot check
each other: a culture with no everyday language is rejected, a language listed
as both primary and secondary is rejected, and a test asserts that every culture
the map places is one the catalogue actually defines — the distribution loader
takes any string, since it has no way to know what a culture is.

## Disputed countries

The base map carries Somaliland, Kosovo and Palestine as their own countries,
separate from Somalia, Serbia and Israel — the countries that claim them.
Whether they start that way is a new game option, on by default.

Turning it off does not touch the map's geometry — the underlying polygons
are exactly the same either way — but three things about how they are drawn
change. Seeding skips the disputed country entirely and folds its population
into its claimant's. The political map mode paints its territory the
claimant's colour, lightened along with the rest of the player's own country
if the claimant is who the player is. And the border line between the two is
no longer drawn, so the merged territory reads as one country rather than two
identically-coloured ones glued together. A nation the option removes is not
in the country list either, because the list is of the countries the campaign
actually started with.

The border-hiding is not special-cased to these three countries by name. At
load, every pair of adjacent map features has its shared edge — if it has one
— found from the geometry alone, independent of who owns anything. Whether a
found edge is actually hidden is decided separately, from which country each
side currently belongs to: today that is only ever true for a disputed
country and its claimant, because merging is the only thing in the game that
lets two map features end up under one owner. If a future mechanic — conquest,
a unification event — lets any other pair of countries merge, the same border
logic already knows what to do with it; it only needs to learn who now owns
what, not to be taught how to draw the seam.

Nothing about the scenario's own start date changes: 1836 and 2016 both carry
population and technology figures for all six countries, merged or not.

## The debug console

The `` ` `` key opens a command line over the world view, for testing and
content work rather than for a player. It answers to the toggle key even while
its own input field has focus, so it can always be closed the same way it was
opened.

| Command | Effect |
| --- | --- |
| `alltech` | Completes the player's own nation's technology tree instantly |
| `alltech <tag>` | The same, for a named nation — `alltech USA` |
| `provinceselector` | Toggles a tool for picking provinces off the map |
| `annex <tag>` | Removes a country and hands everything it holds to the player |
| `annex continent\|region\|state\|province <id>` | Annexes just that one unit |
| `tag <tag>` | Switches control to a different country mid-campaign |
| `observer` | Gives up control of any country |
| `error` | Lists every error the game has logged this session |
| `copyerrorlog` | Copies that same list to the clipboard |
| `clearerrorlog` | Empties the error log itself |
| `help` | Lists the commands |

The province selector is independent of the console panel itself: closing the
console with another press of `` ` `` leaves the tool running, so the map is
unobstructed while picking. Clicking a province adds it to the selection,
shown in blue over a dimmed map regardless of the current map mode; clicking
it again removes it. A bar at the bottom of the screen tracks how many are
selected and copies them — as a comma-separated list of province ids, in the
order they were clicked — to the system clipboard.

**Ctrl+R**, while the console is open, clears its history — a fresh log
without closing and reopening the panel.

### The error log

`log::error!` calls throughout the game — a save that failed to write, a
window that failed to open — normally only reach the terminal, which a
release build launched from a shortcut does not have. A small wrapper around
the logger installed at startup keeps every error-level record it sees in a
capped, in-memory buffer alongside sending it to the terminal exactly as
before; nothing about existing logging changes.

`error` lists everything currently in that buffer, oldest first — empty at
the start of a clean session, and growing as things actually go wrong.
`copyerrorlog` copies the same list to the clipboard as plain text, ready to
paste into a bug report, without needing a terminal to have been open to
capture it from in the first place.

`clearerrorlog` empties the buffer itself, distinct from Ctrl+R above which
only clears what the console panel is showing on screen. Useful before
reproducing one specific bug, so a subsequent `error` shows just that.

### Annexation

`annex` is the one command here that actually moves territory rather than
just revealing it. `annex USA` removes the United States outright and hands
every province it held to the player; `annex state 12` (or `region`,
`continent`, `province`) moves only that one administrative unit, leaving
whoever held it otherwise untouched. A continent or region can span more than
one country, and every province on it changes hands the same way.

Ownership is tracked per province as a campaign-level override — the same
pattern renaming a province already uses — layered over the map's own static
data rather than editing it, so a different campaign on the same map still
starts from the map's own borders. A country annexed down to nothing is
removed from the campaign outright; anything that still asks about its tag
(the political map, chiefly) is redirected to whoever annexed it, the same
way a merged disputed country already redirects to its claimant. Every
country's population figure is recomputed from its current territory after
an annex, so it never goes stale.

Two shortcuts avoid typing tags out by hand. `tag <tag>` switches control to
a different country mid-campaign; `observer` gives up control of any country.
And while the console is open, **Ctrl-click** a country on the map to switch
to playing as it directly — a shortcut for `tag` that reads the province
under the cursor rather than asking for a code.

## Map data

`assets/map/ne_10m_admin_0_countries.geojson` is
[Natural Earth](https://www.naturalearthdata.com/) 1:10m Cultural Vectors,
admin-0 countries. Natural Earth is in the **public domain** — no attribution is
required, though it is given here gladly.

To refresh it:

```sh
./tools/fetch-map-data.sh
```

The map editor's Satellite and Labelled map base maps are live tiles fetched
from Esri's `World_Imagery` and `World_Street_Map` services rather than a
file in this repository — see [The map editor](#the-map-editor) below.

Adding another source — an OpenStreetMap extract for a region needing more
detail than Natural Earth carries — means implementing `moc_geo::FeatureSource`.
Projection, tessellation and rendering are unchanged by it. Note that OSM data
is ODbL-licensed, which carries attribution and share-alike obligations that
Natural Earth does not; keep any OSM-derived assets in their own directory so
the licensing stays clear.

## The map editor

`crates/moc-editor` is a standalone tool, not part of the game itself, for
authoring `provinces.png` and its companion CSVs by hand instead of in a raw
image editor and a spreadsheet. Run it with:

```sh
cargo run --release -p moc-editor
```

It finds `assets/map` the same way the game finds `assets` — walking up from
the working directory — or an **"Open assets/map folder…"** button picks one.

On Windows, a release build launches as a plain window with no console box
alongside it — `map-editor.exe` double-clicked from Explorer, or the
CI-built download, both open clean. A debug build (`cargo run` with no
`--release`) keeps its console, since that is also where `cargo run`
already prints `log` output during development.

The right-hand panel has three tabs, one per tier of the administrative
hierarchy this tool covers, and a fourth, **Sub-provinces**, for the parts a
province is cut into (see `docs/sub-provinces.md`):

**Provinces**

- **Six tools, one each**, rather than one mouse button doing three
  different things depending on how it's clicked: **Paint** lays down the
  brush colour, **Erase** paints back to pure black — `moc_map::bitmap`'s
  "no province" colour, so an erased pixel reads as ocean or unpainted
  exactly as if it had never been touched — **Pick colour** samples a pixel
  into the brush without touching the raster (and opens that province in the
  details panel at once, with its state made the active one, so there is no need
  to paint with a colour just to see what it is), **Fill** is a bucket, **Set state** assigns states, and
  **Select** clicks a province into the details panel without painting over
  it. Left-drag or click acts through whichever tool is active; right-drag pans
  and scroll zooms regardless of it.
- **The fill bucket** has two modes. **Connected** fills only the pieces joined
  to the clicked pixel (up, down, left, right; touching diagonally does not
  count), so it recolours one province or fills in a gap. **All of colour**
  replaces every pixel on the map that has the clicked pixel's colour, joined or
  not, which is how to merge one province into another or recolour it across
  its separate pieces. Either fills with the brush colour (fill with black to
  erase an area), is one undo step, and refuses, changing nothing, if it would
  touch more than six million pixels, which is what filling the open ocean
  would do.
- **Guards a province's identity.** A province's colour *is* its identity
  (see `moc-map::bitmap`), so painting with a colour nobody uses yet creates
  a brand new province automatically, selected and ready to name. Painting
  with a colour already claimed by another province extends that province
  instead. Erasing never does either — pure black is never registered as a
  province. The brush shows a live "unused" / "already used by …" status,
  and a **🎲 New province colour** button jumps straight to a free one.
- **Undo and redo**, one stroke at a time, up to 60 strokes back — `Ctrl+Z`
  and `Ctrl+Y`, or the buttons in the tools panel. A fresh stroke clears
  whatever could have been redone, the same way any other editor's undo
  history works.
- **Five base maps to trace against**, one active at a time, with its own
  opacity and a plain **Off**:
  - **Countries**, on from the moment a folder opens, rasterises the same
    `ne_10m_admin_0_countries.geojson` the game itself loads at startup —
    nothing to find or load by hand, and pixel-for-pixel aligned to
    `provinces.png` since both are rasterised at its exact size.
  - **State boundaries** traces this map's *own* state borders straight off
    whatever is currently painted and assigned in `states.csv`; nothing else
    makes them visible, since two neighbouring provinces get unrelated
    colours regardless of which state either belongs to. It builds itself
    the first time it's selected, and a **↻ Rebuild** button retraces it
    after repainting or reassigning states — it does not update on its own.
  - **Satellite** and **Labelled map** are live tiles fetched from Esri's
    World Imagery and World Street Map services as the view pans and
    zooms — real aerial photography and a labelled reference map, both
    needing an internet connection and neither ever saved. A raster image
    baked into the repository has a fixed pixel count and turns to mush
    past it; live tiles fetch sharper ones as the view zooms in instead, the
    same way any web map does. Esri's tile endpoint is used for the
    labelled map too, in place of OpenStreetMap's own tile servers, because
    OSM's tile usage policy explicitly excludes this kind of embedded, bulk
    use from a distributed application. A tile is served in Web Mercator,
    not this editor's plain equirectangular projection, but Mercator's x
    depends only on longitude and its y only on latitude, so a tile's fixed
    edges still land on an axis-aligned longitude/latitude rectangle —
    which is exactly as axis-aligned here, so every tile is still one
    stretched quad, just one of many instead of one for the whole world.
    Esri's required attribution is drawn in the corner of the canvas
    whenever either is active, and a **Clear tile cache** button drops
    everything fetched so far.
  - **Custom image** is the exception and the only one that needs a file:
    an arbitrary reference, loaded from disk and never saved, with its own
    scale and offset for whatever isn't already aligned.
- **States** colours every province by its state, so a province in the wrong
  state, or in none, stands out. Tick **Show states over the map** under
  States in the left panel. Each state gets a colour from a hash of its key, so
  it never changes between sessions; provinces with no state, or a key that
  `states.csv` does not have, are hot pink (stateless water is left clear). The
  panel counts them. Three views: **All states**, **Active state only**
  (brightens one state and dims everything else, as a filter) and **Unassigned
  only**. Hovering a province names it and its state.

  Pick the **active state** by searching its name or key and clicking a
  suggestion. The **🏷 Set state** tool then puts every province you click or
  drag across into that state, live in the overlay, and a whole drag is one
  step for **Undo state change**. Ctrl+click with the tool takes the active
  state from the province under the cursor, to copy a state onto its
  neighbours. The overlay follows painting, filling and undo as they happen. A
  state change is saved with **Save All** like any other edit, and does not
  change the province's colour or its raster.
- **Guides** are GeoJSON outlines drawn over the canvas to work from, and they
  are never saved into the map. Every `.geojson` in the map folder's `guides/`
  directory loads when the map opens, switched on. Each guide has an on/off
  checkbox, an opacity slider, a checkbox per priority (red P1, orange P2,
  yellow P3) and a list of its areas; click an area in the list to fly to it and
  select its province, or hover one on the canvas for a tooltip saying why it is
  there. **Add GeoJSON…** loads any other file of polygons in world degrees, and
  **Reload** re-reads a guide after it has been regenerated. A feature may carry
  `name`, `note`, `priority` (1 to 3), `hex` (a province colour, so the list can
  select it), `population_2016` and `peoples`; all are optional.

  **`split_guide.geojson`** ships with the map and marks the provinces that
  should be cut into several, across the whole world, because the current
  provinces are a first version and some hide real differences (908 areas today).
  **P1** is a province with a hand-written note, or one of ten million people or
  more: the New York metro in one province, Los Angeles, the whole of New Jersey
  and of Connecticut as single provinces, Lancaster's Amish sharing Harrisburg,
  and Quảng Bình, whose north-western Minh Hóa district holds the Rục and has to
  be cut out for them to show. **P2** is five million people or more, a province
  that is most of its state or country (Saxony, say), or a large province in
  which four or more peoples each hold a tenth or more. **P3** is two and a half
  million or more, or a large province whose biggest people has under 35%. The
  peoples tests need peoples written, which today is the United States in 2016;
  the rest of the world is flagged on population and size, and gains the others
  as its peoples are written. Each guide has a **filter box** that narrows both
  the list and the outlines by name, state key (`vnm_` for Vietnam), country tag
  or the note's text. Regenerate it after the map or the peoples change with
  `cargo run --release --bin generate-split-guide -- --map assets/map`. The
  criteria, with their thresholds and the curated notes, are in
  `crates/moc-tools/src/split_guide.rs` and are unit tested.
- **Peoples** is the [World Ancestry Dots](https://peoples.theojaffee.net/) map
  as a layer to draw provinces against: one dot for about two thousand people,
  where people actually live, drawn over the canvas under the guides. Switch it
  on in the side panel and the dots appear, coloured by **family**, **group** or
  **people** (the tree runs from broad families such as Turkic, Mongolic and
  Siberian down through groups to peoples and sub-peoples). The picker narrows
  them: tick a family to see all its peoples, open it and tick a single group or
  people, or search by name; pick several, and the **Show the rest faintly**
  option keeps everything else as a pale grey ghost so the picked peoples read
  against where everyone else is. Hover a dot to read its family, group and
  people. **Detail** is *Automatic* (a thin sample far out, every dot once the
  view is small enough, about a degree across) or *Every dot* (as deep as the
  tile limit allows). Nothing is bundled: the data comes from licences of its
  own, so the layer reads the site live (`meta.json` for the tree and its
  colours, and PMTiles archives of vector tiles, fetched one tile at a time with
  HTTP range requests and kept in memory), needs the network, and writes
  nothing. `MOC_PEOPLES_SITE` points it at a mirror. The reader is
  `crates/moc-editor/src/peoples.rs`; its parsers are unit tested, and
  `cargo test -p moc-editor -- --ignored live` checks it against the real site.
- **Details**: name, state key (search-as-you-type suggestions against
  `states.csv` when the key isn't recognised, plus a jump straight to that
  state's tab once it is), water flag, population for both scenarios, its
  peoples (which cultures its population is made of in 1836 and in 2016, with a
  year switch, as relative weights, with autocomplete against
  `assets/culture/cultures.csv`), its
  `province_farming.csv` row — climate code (autocompleted against
  `climate_crops.csv`, with a one-click **fill crops from defaults** once a
  recognised climate is set), arable fraction, and space-separated crop /
  pasture / game lists — land / coast / marine / wilderness endowment, and a
  list of named deposits (good key plus size) with autocomplete against
  `goods.csv`.

**States**

Search or create a state, then edit its name, region key (with the same
suggestion pattern as a province's state key) and country tag. That is all a
state is: a label over its provinces. What grows, what can be fished and what
lies underground are each a fact about one province, and are edited on the
Provinces tab. A scrollable list of the state's member provinces sits
underneath, each one a button back to the Provinces tab with that province
selected — this is also how a province gets *moved* to a different state:
edit its `state key` field from either side.

**Regions**

Search or create a region, edit its name and continent (a fixed dropdown of
the eleven the game recognises — continents themselves aren't editable
content), and see its member states the same way a state shows its member
provinces.

**Save All** writes every file above back in place: `provinces.png`,
`provinces.csv`, `population.csv`, `province_cultures.csv`,
`province_farming.csv`, `province_resources.csv`, `province_deposits.csv`,
`states.csv`, and `regions.csv`.
It does not touch `capitals.csv`, the `assets/economy` catalogue
(`goods.csv`, `climate_crops.csv`) or `assets/culture/cultures.csv` — all are
read for validation and autocomplete only. Anything pointing at a key this tool doesn't recognise
yet — a province's state, a state's region, a province's climate, a deposit's good —
still saves as typed, with a note that the matching row needs adding
elsewhere; the same "warn, don't reject" rule the game's own loaders use for
content that's mid-edit.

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

- **Province data.** Provinces carry population; industry, terrain and culture
  all belong on them too, and the sidebar has the room set aside for them.
- **Hand-authored geography.** The generated provinces are evenly sized rather
  than drawn around real cities, rivers and passes. Repainting `provinces.png`
  region by region is what turns this from a partition into a map.
- **Overseas territories.** Continent splits currently cover the countries that
  straddle a land boundary. France's overseas departments, the Canaries and
  similar are still filed under their parent country's continent.
- **The simulation.** `GameState::tick_day` is the single seam every system will
  hang off — population, economy, politics, diplomacy.
- **Technology effects.** The tree runs, seeds, saves and displays, but a
  researched technology changes no number anywhere yet. Effects, research
  speed and letting the player choose a target are the next three pieces.
- **The grand campaign's length.** It still ends in 1936 by default, so a
  little over half the tree is out of reach unless the player switches off the
  end date at the new game screen. Whether 1936 is the right default is a real
  design decision and is left alone here; the toggle just means it no longer
  has to be the final word.
- **Historical setup data.** 1836 has population, names and technology. Which
  countries even exist in 1836 is the next question the grand campaign has to
  answer, and the map currently answers it with the countries of today.
- **Better 1836 distributions.** Only the United States, Russia and Canada are
  authored below the national level. Everywhere else the 1836 spread inside a
  country is modelled from modern settlement, which is a reasonable guess in
  Europe and a poor one in Brazil, Australia and the Chinese west.
- **More historical province names.** `historical_names.csv` covers a few
  dozen well-documented renamings. Every province whose dominant city was
  founded, or founded under a different name, after 1836 is still showing its
  modern name in the grand campaign, because nobody has checked it yet.
