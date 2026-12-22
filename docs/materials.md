# Lumber, steel, glass, bricks and cement

Buildings that turn what is felled, dug and smelted into what other things are built from.

```text
forest ──► lumber camp ──► wood ──► sawmill ──► lumber
iron mine ──► smelter ──► iron ──► industrial mill (steel) ──► steel   (with coal, or electricity)
quarry ──► sand ──► kiln (glass) ──► glass
quarry ──► clay ──► kiln (brick) ──► bricks
quarry ──► limestone ──► kiln (cement) ──► cement
```

## Sawmill

Its one building subtype is **lumber**: six tenths of a unit from a unit of wood. Two choices of production method:

* **The saws:** pit saws (plain), water-powered, steam, electric band saws, computer-guided sawing.
* **Seasoning:** air drying (plain), kiln drying, pressure treating, engineered timber.

## Industrial Mill

Heavy industry on a great scale. Its building subtype says what it turns out:

| Building subtype | From | Makes per unit | Needs |
| --- | --- | --- | --- |
| Steel | iron | 0.85 | |
| Tools | iron | 1.2 | |
| Machinery | steel | 0.7 | Watt Steam Engine |

All burn coal. Two choices:

* **The furnace or forge:** small furnaces and forges (plain, shared). The rest are personal to a building subtype:
  Bessemer, open hearth, electric arc (electricity in place of coal), basic oxygen and continuous casting for steel;
  trip hammers, steam hammers, drop forging and computer-run forging for tools; engine lathes, standard parts, assembly
  lines and robot cells for machinery.
* **The alloy:** carbon steel (plain), manganese, tungsten tool steel, nickel and stainless steel. Each makes more (a
  better steel is worth more of the plain kind) and uses a metal that had no buyer before.

Every method beyond the plain ones has to be built (`docs/production-modes.md`).

## Kiln

One building with three building subtypes:

| Building subtype | From | Makes per unit | Needs |
| --- | --- | --- | --- |
| Glass | sand | 0.7 glass | |
| Bricks | clay | 0.8 bricks | |
| Cement | limestone | 0.6 cement | Portland cement |

Each has two choices of production method, the firing and the finishing. The plain ways (small wood-fired kilns,
worked by hand) are shared; the rest are personal to a building subtype: regenerative tanks and float glass for glass,
ring and tunnel kilns for bricks, rotary and precalciner kilns and ball mills for cement.

## Building with them

Every building takes money and construction labour, and most also take **materials** (`materials.csv`), by building or
by building subtype. It is a pyramid: a tier needs only what the tiers under it make, so a country with nothing can
always begin.

| Tier | Takes | Buildings |
| --- | --- | --- |
| Ground | labour only | fields, pastures, hunting posts, lumber camps, fisheries, quarries, public works |
| First | wood, stone | mines, bore wells, sawmills, oil presses, flour and spinning mills, food works, bakeries, leaven works, schools, mobile homes |
| Second | lumber, stone, iron | kilns, industrial mills, dry docks, ports, oil wells, substations |
| Third | bricks, cement, glass, steel, gravel | smelters, textile mills, power plants, industrial bakeries, every home from a single-family house up |
| Fourth | tools, machinery | dry docks (tools); textile mills, oil wells, power plants, substations, industrial bakeries, skyscrapers (machinery) |

A single-family house takes lumber and bricks; towers take cement and gravel (concrete) with their steel and glass.

* A site **draws its materials from the country's market as it is built**, imports included. It goes no faster than the
  scarcest of them arrives, and stops if there is none; the Build screen says what it is short of.
* The treasury pays nothing more for them: the price of the building already covers it. What the draw does is raise
  demand, so prices rise and making materials pays.
* Switching a building subtype takes the same share of the new one's bill as of its price. Putting a production method
  into a standing building takes none.
* The computer's countries do not lay out what nothing is there to build.

## Repairs

Every standing building draws a thousandth of its bill each week (`UPKEEP_SHARE`): a plank now and then for a house,
about a unit of steel a year for a skyscraper. Going short does no harm yet. It keeps the sawmills, steel mills and
kilns in business when nothing new is going up.

## Homesteaders, where nothing can build

A state with no public works and no capital can still begin: if at least fifty of its people are homesteaders, they can
be hired to raise a first **Public Works**. It costs three times the price, moves at 4 labour a week, and there is one
at a time. After that the works builds as usual. Construction labour is pooled by state.

## Who buys them

* **Construction and repairs**, above.
* **Households** buy steel and tools as part of **metalware**. What a home is built of goes into building it, so
  they no longer buy lumber on its own.
* **Dry docks** have a new choice for the hull: *sawn frames* (lumber) for wooden ships and *steel hulls* (steel) for
  metal ones, each building more ship.
* Like flour and bread, they are **wanted only once made**: before anyone saws or makes them, households do not ask.

## At the start of 2016

No list of the real world's mills is in the game yet, so each country is given them by what feeds them
(`STAND-IN(mills-by-supply)` in `moc-app/src/world.rs`): a sawmill for every 20 lumber camps, a steel mill for every 4
iron smelters, a tool works for every 8, a machine works for every 2 steel mills, a glass kiln for every 4 sand quarries, a brick kiln for every 4 clay quarries, a cement works for
every 8 limestone quarries, and a sugar mill for every 40 cane fields or 30 beet fields (`docs/food-works.md`).
