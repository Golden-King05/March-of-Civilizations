# Production modes

A building is put up, **specialised** to something (a mineshaft to coal, a field to
wheat) and then **worked** in some way. That second choice is a *production mode*,
and it is a different thing from the specialisation: the coal is the same coal
whether it is carried out in baskets or hauled on rails. Modes are how a building
gets better over the centuries without ever being replaced. The data is
`assets/economy/modes.csv`.

## The plain way and the ladder

Every building that has modes starts with a **plain way** of working: the way it
always was. It needs no technology, costs nothing and changes nothing; it is neither
good nor bad, only the lowest of the low denominators. Everything after it is an
upgrade that waits on a technology and does at least one of three things:

| Goal | What it does |
| --- | --- |
| **More** | Output goes up. A building that makes things out of other things takes proportionally more of them. |
| **New** | Something else comes out alongside what the building makes. |
| **Fewer** | The same work takes fewer people, workers and managers alike. Each one left is paid more, and the rest are free for other work. |

Most upgrades also **cost something to run**: goods the building must be fed with for
as long as it works that way (iron for carts, coal for a steam winder, electricity for
an electric one). So whether a better way pays is a question about prices, and a mode
that costs more than it earns is one nobody should choose.

## A mode belongs to a building, or to one thing it makes

A mode applies to every specialisation of a building, or to one alone. Gas drainage
is a way of working a *coal* mineshaft; in-situ leaching is a way of working a
*uranium* surface mine. A mode that is for one good is offered for that good and for
nothing else.

Choosing changes how every building of that kind set to
that thing in a province is worked: they are one workplace. Different goods in the
same province, or the same good in different provinces, are worked independently.

## Putting a method in

Some ways need something built: rails for mine carts, a winding engine, a new oven. The `build` column of `modes.csv`
is what that costs for one building, in GSC and as much construction labour. Rules and habits (a hunting season, a
harvest method, personal boats), and every plain way, have none.

* Such a method is **paid for, then built**. The buildings **go on working the old way** until it is in.
* A method with no `build` price, and going back to a plain way, are done at once. Going back calls off what was on its
  way on the same choice and pays back the part not built. The same happens if the building is switched, let go or
  pulled down.
* Underground methods cost more than open-pit ones: in a pit you largely just start digging.
* A method already in a building stays in it when its building subtype is switched, and is not paid for again.

## What a new building comes with

A new building of the **player's** follows their habits: the methods the country uses most for that building subtype
(or, with none yet, for that building), priced into the order. A new mine is likewise offered in the form, open pit or
underground, the country has most of, where the ore can be dug that way. **Settings → Game → Build new ones the way I
usually do** turns this off: then it is the building's default form and the plain ways. It does not change what other
countries do; theirs join their neighbours of the same subtype in the province, and pay for the methods too.

## What there is so far

**Mineshaft**, for any ore:

| Mode | Needs | Output | Workers | Uses |
| --- | --- | --- | --- | --- |
| Hand carrying (plain) | | | | |
| Mine carts | Puddling Furnace | +40% | | 0.3 iron |
| Steam winding | Compound Steam Engine | +80% | -10% | 0.8 coal, 0.3 iron |
| Electric haulage | Alternating Current | +60% | -40% | 2 electricity |
| Continuous mining | Automated Machine Tools | +140% | -65% | 5 electricity, 0.3 iron |
| Gas drainage (coal only) | Natural Gas Pipelines | +40% | | 0.5 iron; also makes 0.25 natural gas |

**Surface mine**, for any ore:

| Mode | Needs | Output | Workers | Uses |
| --- | --- | --- | --- | --- |
| Hand digging (plain) | | | | |
| Horse teams | Canal Networks | +30% | | 0.6 oats |
| Steam shovels | Railway Networks | +80% | -30% | 1 coal, 0.3 iron |
| Diesel shovels | Diesel Engine | +120% | -55% | 0.6 oil, 0.3 iron |
| Autonomous haulage | Autonomous Vehicles | +160% | -75% | 3 electricity, 0.2 iron |
| In-situ leaching (uranium only) | Solution Mining | +50% | -50% | 0.4 sulphur |

Electricity is a good with a price in every province and does not travel, so the
electric ways of working need a power plant in the same province or a grid to it (see
`electricity.md`).

## Buildings with more than one choice

Some buildings have several independent choices, each with a plain way of its own and a
ladder above it. A lumber camp has the **tool** it fells with and the **method** it
harvests by. Each is an *axis* in `modes.csv`. Rows of the same axis are alternatives;
rows of different axes stack: output and jobs multiply, and what each uses and makes is
added. The Building panel lists the axes separately, and choosing a way replaces only
what was chosen on its own axis. The harvest methods also carry a `renewal` column, for
the buildings that live on a stock that grows back. See `renewable-stocks.md`.

## How it is built

- The choice is kept in the ledger beside what each building is set to, so it is
  saved with the game, and a save from before modes load worked the plain way.
- The market turns it into numbers when it builds the week's work: the output
  multiple scales what a building makes (and what a processing building eats), extra
  inputs and outputs are added per building, and a `jobs_scale` on the workplace
  shrinks its jobs and managers.
- The Building panel's *Modes* button lists, for each thing the buildings in the
  province are set to, the ways of working: the one in use is marked, what each does
  is on hover, and a way the country lacks the technology for is greyed with the
  technology it needs.
- Other buildings will get ladders of their own by adding rows to the file.

## A smelter's fuel

A smelter has one choice, and it is not an upgrade: what it burns (axis `fuel`, `modes.csv`). The plain way is the
metal's usual fuel; the others swap it for cordwood, gas, oil or electricity, burning as much as gives the same heat
(`fuels.csv`). Which a metal may take is in its recipe (`docs/ores-and-smelting.md`).
