# Trade and ports

Each country has a market of its own. What is here is the shipping a country needs before it can trade, the number that
says how much it can (trade capacity), and, at the end, the trades themselves: imports and exports, with the world
market or with another country.

## Ships

Two goods, both made by a **dry dock** (`recipes.csv`):

| Good | Made from | Needs |
|---|---|---|
| Wooden ship | a unit of wood | nothing; as old as boats |
| Metal ship | a quarter of a unit of iron, and as much coal to forge it | `steam_shipping_lines` |

A dry dock is set to one of them, like a press is set to an oil. A wooden-ship yard employs ordinary workers; a metal-ship yard needs high-school graduates (`jobs.csv`). A ship costs
more than anything else a country makes, so the price runs high until there are yards enough.

### Who uses ships

- **Fisheries need boats every week.** The way a fishery is worked has a new axis, `vessel`: the plain way is *wooden
  boats* (`wooden_ship:0.03` a week), and *steel trawlers* (`metal_ship:0.04`, `steam_shipping_lines`) catch 1.7 times as
  much with 0.7 times the hands. Ships are an ordinary input, so a fishery with no yard in its country does not stop; it
  pays the going price for ships, which is the price ceiling, and stops only when that makes it lose money.
- **Ports** burn ships too (below): *wooden merchantmen* (`wooden_ship:0.2`) or *steamers* (`metal_ship:0.25`, four
  times the capacity).

### Past coal

Steam ships burn coal every week (*steel trawlers* 0.06, *steamers* 0.4). Technology takes them past it: with
`diesel_engine` a fishery can fish from *diesel trawlers* (twice the catch of boats, 0.55 the hands, `oil:0.04`) and a port
can run *motor ships* (six times the capacity, `oil:0.25`). Oil is worth more than coal, so a diesel ship burns a good deal
less fuel for more work. These are ways of working on the same `vessel` axis, so a building is switched between them like
any other way.

The dry dock moves off coal too. Hull-forging burns a fuel (`fuels` in the recipe), and a dry dock set to metal ships has
the same fuel ways as a smelter: charcoal, gas, oil or electricity, each as much as gives the coal's heat (`fuels.csv`).
### Nuclear and electric

- **Nuclear merchant ships** (`civil_nuclear_shipping`, 1962, an expensive technology) are possible but out of reach for
  nearly everyone, as in the world, where almost every reactor afloat is a warship's. A port can run *nuclear merchant
  ships*: eight times a sailing ship's capacity, for a hull twice the price of a steamer's and a weekly
  ration of uranium (`uranium:0.02`), which is among the dearest goods in the economy. A country without a uranium mine
  of its own, a yard that can make metal ships, and a great deal of money does not run one. There is no nuclear trawler: a
  reactor is not what a fishing fleet needs.
- **Electric ships** (`electric_ships`, 2034) are a technology of the future, gated behind grid-scale storage and the
  hydrogen economy. They run on electricity alone: *electric trawlers* (twice the catch and the least crew of any
  way of fishing) and *electric ships* for a port (6.5, a little over a motor ship), whose electricity has to be made in the
  port's own province, like the cobalt smelter's.
- **The very rich** buy ships for pleasure. Needs now have two new columns in `needs.csv`: `tier`, the lowest income
  tier (1 to 9) whose people want it at all, and `requires`, a technology. *Pleasure craft* (tier 8, either ship) and
  *yachts* (tier 9, mostly metal ships) are bought by the richest few, as luxuries, after everything else.

The Homestead (people living off their own land) never makes or sells ships.

## Ports and trade capacity

A **port** needs water: its province must have a harbour (about half its coast, `Pools::harbour`). Its input is ships
(either) and its output is **trade capacity**.

Trade capacity is not a good. It is never bought or sold. It is a number the port's province makes each week, and the
market keeps it by province (`Market::trade_capacity_in`). A state's trade capacity is its provinces' added together
(`GameSession::trade_capacity_by_state`; the console command `trade [tag]` lists it). **A province without a port has
none, and a state trades through whichever of its ports it has.**

A port makes 20 trade capacity a week the plain way (`TRADE_CAPACITY_PER_PORT`), and its ways of working multiply that
(steamers 4, motor ships 6, nuclear 8). A port carries what its ships let it carry. After a week's yards have turned out their ships, a port gets the share of
what it asked for that was there: half the ships it wanted, half the capacity.

### Ports are public

A port earns little by itself, and most of what it does for a country is the trade it will let through. So, like a school
or a substation, **a port is never let go for want of profit**: it keeps its staff while the country works out how to
value it. How a port is rewarded for the trade it enables is the next piece of work.

## Trading

A **trade** is a standing order, a number of units of one good a week, to **import** it or to **export** it, from or to
the **world market** or (for an import) a named country. Put it in from the **Trade** screen under Market, or by console
(`trade import beef 20 [world|TAG]`, `trade export copper 50`, `trade list`, `trade set <id> <amount>`,
`trade cancel <id>`, `trade world [good]`, `trade capacity [tag]`). The code is `crates/moc-core/src/trade.rs`.

### Capacity is one pool

Imports and exports share the country's trade capacity, and every unit that crosses uses one of it, either way. A country
that imports to its limit has nothing left to export. Orders are served oldest first, so an old import can starve a new
export, and the screen says how much of the pool is spoken for. Capacity counts country-wide for now; the state it is
made in is kept (`trade [capacity]`), because carrying goods between parts of one country that the sea divides (Alaska,
Hawaii, Puerto Rico) will draw on the ports of the states concerned.

### The world market

The world market is not a place. Nobody lives in it and nobody consumes anything there; it is a price for each good and
a meeting point. Countries put goods into it (a world export) and take them out (a world import). Each week, for each
good, what is offered is set against what is asked for:

- **Only what is bought is paid for.** Five thousand offered and three thousand wanted: three thousand change hands, the
  sellers sharing the sale out, and the rest never leaves the country that made it. If more is wanted than offered, the
  buyers share what there is.
- **The price moves a tenth a week, towards the side that was short.** More offered than wanted and it falls; more
  wanted than offered and it rises; nobody buying at all and it decays week on week, and nobody selling and it climbs
  the same way. It stays within ten times either side of where it began (the mean of what the good fetched around the
  world, the week it was first traded).
- **Paid at the price the week opened at.** An import pays that price every week for what was delivered; it can change
  from one week to the next, which is the point of trade.

### Between two countries

An import can name a country. The units come out of that country's own market (its supply, and its own trade
capacity) at its own price, and it is paid for them. This is for now unilateral: the seller is not asked.

### What a trade does at home

What comes in is extra supply in the importer's market; what goes out is extra demand in the exporter's, so prices at
home answer: importing more than is wanted pushes the price down (a way to subsidise a good, at the treasury's
expense), exporting pushes it up. The money goes through the treasury each week.

Every order shows what it earned or lost *against buying and selling at home*: an import is worth the home price less what
was paid, an export what it fetched less the home price. Imported beef at 20 that sells at 25 at home is 5 a unit.

### The country AI

A country the player does not hold trades by itself: each week it exports to the world market the surplus its market has
(what goes unsold, or is made beyond what is wanted) and imports from it what it is short of, when the world sells for
less than the good costs at home, within its capacity and a small share of its treasury. Its orders are ordinary orders
and show in the screen. It does not yet build ports for the sake of trade.

### Not yet

Landlocked countries have no ports and so no capacity; land routes are not modelled. Nothing carries goods between the
parts of a country the sea divides. A country cannot refuse a trade a named buyer sets up with it. There are no tariffs,
embargoes or shipping lanes.

## Starting position (2016)

Each country with a coast has ports sized to carry about fifteen percent of what it makes (units of weekly output,
against 20 capacity for a port worked the plain way and 120 for one with motor ships), with yards beside them for the
ships they wear out. Steel and diesel ports in countries that make iron and a fuel; wooden merchantmen elsewhere.

`tools/build-start-industry.py` gives each country with a fishing industry dry docks beside its fisheries, sized to the
boats they use (a fifth over). Countries with a middle income or better (over ten thousand dollars a head) that mine
iron and a fuel fish from trawlers (diesel where they mine oil, steam on coal otherwise) and build metal ships, forging
the hulls with oil where there is no coal; everyone else fishes from wooden boats. 

## The country AI

Countries nobody plays build dry docks like any other building that earns: when ships are dear, a yard pays. They do not
build ports (it is a public building, like schools and substations).

## Tests

`crates/moc-core/tests/trade.rs`.
