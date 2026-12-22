# Lumber, steel and glass

Buildings that turn what is felled, dug and smelted into what other things are built from.

```text
forest ──► lumber camp ──► wood ──► sawmill ──► lumber
iron mine ──► smelter ──► iron ──► industrial mill (steel) ──► steel   (with coal, or electricity)
quarry ──► sand ──► kiln (glass) ──► glass
```

## Sawmill

Its one building subtype is **lumber**: six tenths of a unit from a unit of wood. Two choices of production method:

* **The saws:** pit saws (plain), water-powered, steam, electric band saws, computer-guided sawing.
* **Seasoning:** air drying (plain), kiln drying, pressure treating, engineered timber.

## Industrial Mill

Heavy industry on a great scale. Its building subtype says what it turns out; the first is the **steel mill**: 0.85 of a
unit of steel from a unit of iron, burning coal. Two choices:

* **The furnace:** crucible steel (plain), Bessemer converters, open hearth, electric arc (electricity in place of
  coal), basic oxygen, continuous casting. The better ones use limestone as a flux.
* **The alloy:** carbon steel (plain), manganese, tungsten tool steel, nickel and stainless steel. Each makes more (a
  better steel is worth more of the plain kind) and uses a metal that had no buyer before.

Every method beyond the plain ones has to be built (`docs/production-modes.md`).

## Kiln

Its first building subtype is the **glass kiln**: 0.7 of a unit of glass from a unit of sand. Two choices:

* **The furnace:** clay pots (plain), regenerative tank, gas-fired tank, electric melting, float glass (on a bath of
  tin).
* **Finishing:** by hand (plain), cast plate, drawn sheet, lead crystal, laminated safety glass.

## Building with them

Every building takes money and construction labour, and most also take **materials** (`materials.csv`), by building or
by building subtype. It is a pyramid: a tier needs only what the tiers under it make, so a country with nothing can
always begin.

| Tier | Takes | Buildings |
| --- | --- | --- |
| Ground | labour only | fields, pastures, hunting posts, lumber camps, fisheries, quarries, public works |
| First | wood, stone | mines, bore wells, sawmills, oil presses, flour and spinning mills, bakeries, leaven works, schools, mobile homes |
| Second | lumber, stone, iron | smelters, kilns, textile and industrial mills, dry docks, ports, oil wells, power plants, substations, houses, row houses, multiplexes |
| Third | steel, glass | industrial bakeries, nuclear plants, apartments, mid-rises, high-rises, skyscrapers |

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
* **Households** buy steel as one of the metals of **metalware**. What a home is built of goes into building it, so
  they no longer buy lumber on its own.
* **Dry docks** have a new choice for the hull: *sawn frames* (lumber) for wooden ships and *steel hulls* (steel) for
  metal ones, each building more ship.
* Like flour and bread, they are **wanted only once made**: before anyone saws or makes them, households do not ask.

## At the start of 2016

No list of the real world's mills is in the game yet, so each country is given them by what feeds them
(`STAND-IN(material-mills)` in `moc-app/src/world.rs`): a sawmill for every 20 lumber camps, a steel mill for every 4
iron smelters and a glass kiln for every 4 sand quarries.
