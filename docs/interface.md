# The interface

The game has three looks, a rail of icons down the left edge, and panels that open beside it.

## Looks

| Look | Colours | Headings | Used by default for |
|---|---|---|---|
| Brass & ink | dark navy, brass trim | serif | the menus |
| Parchment | cream paper, sepia ink, oxblood | serif | the 1836 campaign |
| Modern | graphite and blue | sans | the 2016 campaign |

**Interface** in the main menu and the pause menu picks one, or *By period*, which follows the campaign. The choice is
kept in `interface.txt` in the data directory (`theme = auto | brass | parchment | modern`). The map follows the look:
the sea, the neutral land and the borders (`ui::theme::map_style`).

Screens never name a colour: they ask `ui::theme` (`theme::text()`, `theme::accent()` …) and so change with it. The
shared pieces — panel frames and headers, tabs, section titles, figure rows, pills, buttons, the rail button — are in
`ui::kit`, and the icons, drawn from shapes because the fonts have none, in `ui::icons`.

Fonts are bundled in `assets/fonts` (Inter and Caladea, both under the SIL Open Font License).

## Layout

- **Top bar**: menu, the nation, the treasury (hover for where it came from), the date and the speed cells.
- **Rail**: Country, People, Market, Trade, Diplomacy (with a count of offers waiting), Build and Tech.
- **Haulage**: the Goods tab says what share of the country's hauling freight depots did last week, with a line
  about the rest being carried by hand when it is under 90%. Freight depots appear in a province's building list
  where they stand, with no controls: they open and close on their own (`docs/logistics.md`).
- **Prices**: the Market screen's price is the country's average; hovering a good shows where it is cheapest and
  dearest and what it costs in the picked province (`docs/prices-and-delivery.md`).
- **Companies**: the Economy panel's Companies tab lists the country's companies, biggest owners first, with a search,
  what each made last week (signed, as well as coloured) and, under Details, its cash, tax and holdings by building
  subtype, and **Lately**, a folded feed of what companies have founded, built, bought and closed. A building's page
  lists its **Owners** for each subtype and for all together, with a folded **Buy or sell** section in the player's
  own provinces (a price box and offer buttons for each company, and buttons to put state buildings up for sale).
  The Budget tab has the two tax sliders and the **Construction** setting: a share or a weekly amount of labour for
  companies (`docs/companies.md`).
- **Stock exchanges**: the Economy panel's fifth tab. A button to open one (100,000 GSC; the next click on a
  province of the player's places it, with a card over the map saying so and a Cancel button), then graphs and
  each exchange. Three chips set how far back every graph goes (3 months, 1 year, 5 years). At the top is what all
  the country's listed shares are worth, how far that moved over the time shown and its graph; each exchange is a
  fold with a graph of its own and the companies on it, the most valuable first: price and last week's change
  (signed, as well as coloured), a small graph of the price, worth, what it pays a year, what the government and households hold, who controls it, and Buy 5% and
  Sell 5% buttons. The Companies tab says which exchange each company is on. A province's Buildings tab names the
  exchanges standing in it. The Budget tab has the slider for the tax on share trades. Graphs are
  `kit::line_chart`: a line with the ground filled under it, the highest and lowest written in the corners of the
  large ones, and the figure and how many weeks ago it was under the pointer.
- **Construction**: the top bar reads the country's construction labour a week and what companies may use of it;
  clicking it opens the Budget tab. A province's Buildings tab can give its state a limit of its own, and lists
  what companies are building in the province.
- **Panels**: Economy (Goods, People, Budget, Companies, Stock exchanges), Trade (Orders, Tariffs & bans, Canals, World market), Diplomacy, the player's Country,
  and the province panel (Overview, Buildings, Stats).
- **Map mode** is the pill at the foot of the free map; it opens the list of modes.

On the Trade panel, **Tariffs & bans** ends with the bans: what is banned (each with Lift), other countries' bans that fall
on the player, and a form (import or export, good, country). A banned order says so. **Canals** has a card for each canal
(holder, toll, traffic, cargoes that went round); the player's own cards add takings, the best price and the toll form: a
price, a share of the gain, or not let through, for every country or one, on every good or one. Above the form the holder's card
lists the **countries not let through**, each with Let back in, and a searchable choice of another country with **Shut
them out**. A starting toll says it follows the cost of sailing until the holder sets one.
Long lists (countries, goods) are all `kit::search_combo`: listed by name, with a search box, open until a choice or a
click outside.

## The Buildings tab

A list with one row to a building (built here, can build, no room). The Mine and the Bakery are one row each. A row's
page shows, from the top: what stands (open pit and underground separately for a mine), with its groups and ways of
working; **building work** under way, with a bar for each and what is being switched to what; and **Build more**, where
the form (open pit or underground, neighbourhood or industrial, preset to what you usually build) and the building
subtype are picked, with price, weeks and room, what it comes worked with, then how many. A way of working that has
to be built shows its price and weeks, and appears under building work while it is put in. Choosing something else for standing or idle buildings says the price and weeks of the switch,
which is construction (`docs/building-subtypes.md`).

Under the price, the build card says what each one takes (`Each takes: …`) and warns if nothing supplies one of them;
a site that is short says so under its bar. Where a state has nothing to build with, the Public Works page offers its
homesteaders, at three times the price (`docs/materials.md`).

The Housing row sits in the **Living** category and says what the province needs, what is built and the price
(`docs/housing.md`).

The Pipeline row sits with trade. Its page has no quantity: pick the building subtype (which line), then **Lay to
another province…** and click that province on the map. Under the button are the lines that start or end in this
province, each with its state in words (carrying, sections up, or cut) and a Remove button. Lines are drawn over the
map, solid, dashed or dotted by which line it is, and faint while they carry nothing (`docs/pipelines.md`).

**Canals** show on the map at every zoom, as plain water the colour of the lakes along their real routes (where
one runs through a lake, the lake is the way), named once you zoom in. A province with a canal lists it under
Buildings, with the year it opened and how many work on it; and offers **Dig a canal from here** in your own provinces
on the water (`docs/canals.md`). While a way is picked, a card at the top of the free map shows its price and time with
**Dig it**, **Step back** and **Cancel**; clicks, or a drag from the end of the way, take it on (a drag elsewhere still
moves the map). Canals being dug are listed there and on Trade → Canals, each with a progress bar and **Give up**, which
asks again first.

## The map

The map has a look of its own, picked apart from the interface's in the Interface window (`map = auto | classic |
chart | graphite | realistic` in `interface.txt`):

| Map | |
|---|---|
| Match the interface | Classic for Brass & ink, Old chart for Parchment, Graphite for Modern. |
| Classic | Slate blue sea round paper-coloured land. |
| Old chart | A pale wash of sea round cream land, ruled in sepia. |
| Graphite | Cool grey land on a deep ground. |
| Realistic | The earth as it looks from above, with the countries tinted over it. |

**Shade the mountains and the sea floor** (`terrain = on | off`) lays the earth's relief over the land of any of
them, so that mountains can be seen where they are, and shades the sea by its depth: the shore's colour over the
shelves, darker over the deeps, with the ridges and trenches between.

Each map has one water colour. The sea by the shore, lakes, rivers and canals are all drawn in it, so that they run
into one another without a seam (`theme::water_style`); the deep sea has a darker one of its own.

The pictures are `assets/map/relief_shade.jpg` (shaded relief, grey) and `assets/map/relief_colour.jpg` (the earth,
with its water), from [Natural Earth](https://www.naturalearthdata.com/) (*Shaded Relief* and *Natural Earth I with
Shaded Relief and Water*, 1:50m), which is in the public domain. They are in the map's own projection, so that they
line up with the countries; `moc-render` draws them as one picture over the whole world (`relief.rs`), the shading
multiplied over the land the countries are painted on.

The sea's depth is `assets/map/ocean_depth.jpg`, made by `tools/make-ocean-depth.py` from NOAA's
[ETOPO 2022](https://www.ncei.noaa.gov/products/etopo-global-relief-model) global relief (public domain).

In the map editor the base maps include **Terrain** (Esri's shaded relief) and **Topographic**, read live like the
satellite picture, to draw provinces along the ridges and valleys that really divide them.

## Settings

One **Settings** button (on the title menu and the game menu) opens a window of five tabs. Each change is saved at
once and remembered for every campaign.

- **Interface**: the look of the panels and of the map, as above.
- **Sound**: master, music, sound effects and interface volumes (`audio.txt`), what is playing, and a next-track
  button. Only the music has anything to play yet; the others are kept for when the game has sounds. Music comes
  from two playlists, one for the menus and one for a campaign, listed in `assets/music/music.tsv`. A track on both
  lists is one file: going from the menu into a campaign it plays on rather than starting over, and only a track that
  is not on the new list fades out for one that is. Tracks come in a shuffled order and none twice running. All of it
  is public-domain classical (see `assets/music/README.md`). A machine with no sound device, or a bundle without
  music, is silent and nothing else changes.
- **Graphics**: a cap on the frame rate (unlimited, 30 to 240), vertical sync, full screen and the size of the
  interface (75% to 200%).
- **Controls**: every key of the game can be rebound, two to a bind: click one, press the new key (Escape gives up),
  right-click to clear. A key does one thing, so giving it a new job takes it from the old one. Escape (the menu) and
  the backquote (the console) are fixed. Also how fast the keys move the map and how far the wheel zooms.
- **Controller**: controllers and joysticks. Plugged-in devices are listed and picked up at once. Every bind has a
  controller button (the usual ones are on the screen), the sticks and the dead zone are adjustable, and a joystick or
  flight stick the game has no layout for can be set up by pressing a button or moving an axis when asked. Over the
  map the first stick moves it, the triggers zoom and the D-pad pans; in a menu the second stick (or the first) moves
  a pointer, the click button clicks, and the D-pad goes from one button to the next. The menu button opens the game
  menu.
- **Accessibility**: **colourblind mode**. Turn it on and pick protanopia, deuteranopia, tritanopia or achromatopsia;
  colours that would look alike to that vision are pulled apart (daltonisation; for no colour vision, hue is turned
  into lightness), in the panels, the status colours and everything the map draws. A strip shows eight colours as they
  are and as they will be shown. Saved with the look in `interface.txt`.
- **Game**: pause when the window loses focus; **Build new ones the way I usually do** (on by default: a new mine is
  dug the way most of yours are, and new buildings come with the production methods you use most; off, the default form
  and plain ways); and **Age**: whether the player is 18 or older. The first time the
  game opens it asks, in general terms, because some famous paintings in it and some features of it include 18+
  material; under 18 (or not answered) none of it is shown. Code asks `Behaviour::allows_adult_content()` before
  showing anything for adults; paintings with nudity carry `mature` in `assets/paintings/paintings.tsv`.

Everything but the look and the volumes is in `settings.txt` in the data directory, a `name = value` to a line (the
keys as `key.pause = Space, none`). A missing or unreadable line keeps its default, so a hand-edited file never
stops the game from starting.

## Title screen paintings

The menus sit over a slideshow of public-domain paintings (`assets/paintings`, listed in `paintings.tsv`). Each stays
up for twelve seconds and drifts slowly in as it is shown, so the screen is never still. A new one fades in over the old
with an eased two-second crossfade; as it begins, the credit in the bottom right corner slides off to the right, and
once the painting is mostly there it slides back on with the new title and painter. Clicking the credit opens the
painting's Wikipedia page, and right-clicking it puts the menu out of the way to see the whole painting; right-click
again to bring it back (it also comes back when you leave the title screen). While the menu is away the painting stays up, and for a few seconds after it returns, so one being admired is not whisked off. Paintings marked `mature` in the list are shown only to a player who has said they are 18
or older.

Every painting is tagged with the part of the world it is from or shows (Europe, North America, South America, Africa,
Asia, Oceania), at least five of each. The title screen leans a little towards the part of the world the player last
played in: the continent of the capital of the country they last played (the game's Middle East, India, Central Asia
and Siberia all count as Asia) is remembered in `title_region.txt`, and paintings of that region are drawn about one and
a half times as likely into the shuffled order. It is a leaning, not a rule, and not one a player is likely to notice.

### The Art Gallery

With the menu out of the way (right-click the credit), a small **Art Gallery** chip sits under the painting's name.
It opens `ui/gallery.rs`: a window over the title screen with every painting the player may see (those marked `mature`
only for a player who has said they are 18 or older), as cards that show each picture **whole**, not cropped to the
screen. A search box finds by title or painter (every word must match, case and accents ignored), chips narrow by the
period it was made in (`Period`, worked out from the year) and by style (`style:` in `paintings.tsv`, a `Style`), and
the list sorts oldest first, by title or by painter. Picking a card shows that painting as large as the window allows,
uncropped, with its period, style and part of the world, a button to its Wikipedia page, and arrows (or the left and
right arrow keys) to step through the list as filtered. Escape goes back from a painting to the grid and then closes
the gallery. Pictures for the grid are read on background threads, a few at a time and only for the cards in view; the
big picture is read when one is opened. While it is open the title screen's painting stays put. The credit's chip is
reached with a right-click, so on a controller alone it is out of reach for now.

## Language

Settings has a **Language** tab, the last of eight (Interface, Sound, Graphics, Controls, Controller, Accessibility,
Game, Language). Each language the game has is a card: its name in itself, how much of the game is translated into it
(a bar, the percentage and the phrase counts, and how many phrases need reading again because the English changed since)
and a label on the one in use. English is the language the game is written in and needs no figure. Clicking a card
changes the language at once; phrases a language lacks show in English. The choice is the `language` line of
`settings.txt` (a language code, `en` by default; a code the game does not have means English) and is applied through
`Action::SetLanguage`. With `MOC_PSEUDO=1` a test language is offered too. How text is kept and translated is in
`docs/translation.md`: every word a player can read is a phrase in `assets/lang/en.tsv`, and the names and descriptions
from the data files are phrases in the generated `assets/lang/en_data.tsv`. The coverage on each card counts both. The
interface changes language at once; data names (goods, technologies, peoples) are read again for campaigns started or
loaded afterwards. Numbers and dates follow the language (decimal and group separators, month names). The console, logs
and developer tools are English only, in every language.
Every script has a font: choosing a language reads the fonts it names in `languages.tsv` from `assets/fonts/scripts/` (`docs/translation.md`, "Fonts for every script").
