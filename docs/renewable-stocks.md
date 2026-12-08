# Forests and game: stocks that grow back

Most of what the ground gives is there for good: a coal seam is a fixed size and a field
is the same field every year. A forest and a herd are different. They are living stocks,
and each province has only so much of either, which grows back at a rate of its own and
which the buildings working it can use up.

Two buildings live on such a stock:

- the **Lumber Camp** fells **wood** from standing forest;
- the **Hunting Post** takes game (deer, bison, bears, tigers and the rest of the list in
  `goods.csv`).

## Where it is

- **Forest** is a pool per province, in lumber camps' worth: 2,500 km² of standing forest
  to a slot. It comes from the climate's `forest` column in `climate_crops.csv` (a
  rainforest is nearly all trees, a steppe has hardly any, a desert and an ice cap none),
  against the province's area, and is written to `province_resources.csv` by
  `generate-resources` (`--resources-only` rewrites just that table). Wood is no longer a
  crop grown in a field.
- **Game** is the wilderness pool the hunting post always had, per species in range.

A province can have as many camps as it has slots. Hunting posts can go to twice the
slots, which is how over-hunting is built.

## The stock

Each province keeps, for every forest and herd that has been used, how much is left as a
fraction of what it started with. Each week:

```
level  +=  regrowth * level * (1 - level)  -  effort * level
```

`regrowth` is in `stocks.csv`: a forest 1% of itself a week, game 2% (a deer 3%, a wild
boar 4.5%, a tiger 0.6%). `effort` is how hard the buildings are working it, and it is
what the ways of working decide:

```
effort = 0.05 * (buildings / slots) * output * (1 - renewal) * staffing
```

where `output` is the product of the output multiples of the ways the camps are worked
and `renewal` is the share of what they take that is put back.

What follows from that:

- **Effort below regrowth**: the stock settles at `1 - effort / regrowth` and stays
  there for ever. That is "never runs out".
- **Effort above regrowth**: the stock only falls, and when too little is left it is
  **gone for good**. Taking the trees or the animals away does not bring it back.
- A thinned stock grows back by itself once it is left alone.
- **What is left is what a building can reach.** Output is full while the stock is above
  40% and falls in proportion below that, to nothing when it is gone.
- A camp or a post with nobody to work it takes nothing, so only a staffed one wears the
  stock down.

## Ways of harvesting

Both buildings have the same three ways to harvest, each taking less than the one before
(`modes.csv`, axis `harvest`):

| Lumber camp | Hunting post | Takes | Puts back |
| --- | --- | --- | --- |
| Total harvesting | Open hunting | 100% | none |
| Semi-harvesting | Tag limit | 70% | 60% |
| Regenerative forestry | Hunting seasons | 35% | 97% |

- **Total / open** quickly or slowly, but eventually, removes all of it. Every building
  built on it is more effort than it can ever grow back.
- **Semi / tag limit** replants (or limits the bag) but is still too hard on the stock if
  the buildings are built out: it only holds up with room to spare. A fifth of the camps a
  forest has room for can keep it; every camp cannot.
- **Regenerative / seasons** takes so little that the stock always grows back faster than
  it is cut, however many buildings: wood and game become an effectively infinite
  resource. The price is a third of the wood.

Hunting seasons do not set any seasons. It is only a way of taking much less, and the
herd cannot be hunted out.

A war can make the unsustainable choice the right one: with the coal province taken and
only coal and wood plants left, a country can switch to total harvesting, burn the forest
for the power it needs, and worry about the consequences later.

## Tools

A lumber camp also has a second, independent choice: what it fells with
(`modes.csv`, axis `tools`). Like every ladder it is more wood, fewer people, and
something to feed it.

| Tool | Needs | Output | Workers | Uses |
| --- | --- | --- | --- | --- |
| Axes and saws (plain) | | | | |
| Steam donkey engines | Compound Steam Engine | +70% | -20% | 0.6 coal, 0.2 iron |
| Chainsaws | Tractor Mechanisation | +160% | -55% | 0.5 oil, 0.2 iron |

The tool and the harvest method are chosen separately and stack: output and jobs
multiply, and what each uses is added. A faster tool is also a bigger bite, so it takes
more of the stock, which is how a chainsaw with semi-harvesting empties a forest in a few
years where hand tools would have taken decades.

## Data

| File | What |
| --- | --- |
| `economy/stocks.csv` | Regrowth per week, by good or category. |
| `economy/modes.csv` | The `axis` and `renewal` columns. |
| `economy/climate_crops.csv` | The `forest` column. |
| `map/province_resources.csv` | The `forest` column. |

The remaining stock is kept in the game state and saved. How much room each province has
is read from the map when a game starts or loads.

## Limits

- A 2016 campaign starts with every forest and herd whole; Europe's lost forests and
  hunted-out game are not modelled.
- The pool is forest by climate, not a forest map, so a province's forest is an estimate.
- A species that is gone does not return, and nothing re-introduces it.
