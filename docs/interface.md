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
- **Panels**: Economy (Goods, People, Budget), Trade (Orders, Tariffs, World market), Diplomacy, the player's Country,
  and the province panel (Overview, Buildings, Stats).
- **Map mode** is the pill at the foot of the free map; it opens the list of modes.
