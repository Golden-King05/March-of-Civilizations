# Electricity

Electricity is a good like any other, with one exception that changes everything
about it: **it is province-specific**. It is made where a plant stands and used
where it is wanted, and it has a price of its own in every province. A dam in one
province does nothing for a smelter in the next, unless the two are joined by a
grid of substations (see "Substations and grids" below).

Everything below is data in `assets/economy/` and can be changed without touching
code.

## The three kinds of plant

A plant is set to what it burns or what it works, the same way a field is set to a
crop. Each of those is a good of its own (`goods.csv`, categories `power`, `heat`
and `renewable`) that is never bought or sold, only named. What a plant makes is
always electricity (`outputs.csv`), and what it burns is its recipe
(`recipes.csv`).

### Fossil Fuel Power Plant

1,200 jobs, 30 managers, 900 to build. Makes **30** electricity a week whatever it
burns; the fuels differ in how much of them it takes.

| Set to | Burns | Takes a week | Electricity per unit | Needs |
| --- | --- | --- | --- | --- |
| Coal-fired | coal | 12 | 2.5 | Electric Power Grid |
| Oil-fired | heavy fuel oil | 7.5 | 4 | Oil Refining |
| Gas-fired | natural gas | 6 | 5 | Natural Gas Pipelines |
| Wood-fired | wood | 60 | 0.5 | Electric Power Grid |

Wood is deliberately hopeless: it takes more in fuel than it makes in power
wherever coal can be had, so nobody builds a wood plant who could build another.
It is there because it technically works, and it is felled by lumber camps from
standing forest (see `renewable-stocks.md`) and also warms homes. In a war, with the
coal province gone, a country can fell the forest faster than it grows to keep the
lights on and pay for it later, which is why the harvesting method is a choice.

### Renewable Power Plant

700 jobs, 14 managers, 1,400 to build, and **no input at all** — only labour.

| Set to | Makes a week | Needs |
| --- | --- | --- |
| Hydropower | 40 | Hydroelectric Power |
| Geothermal | 30 | Geothermal Power (new, 1904) |
| Wind | 24 | Renewable Power |
| Solar | 16 | Renewable Power |

Water gives more than anything that burns, and more than the ground does. For now
every province may build hydropower, wind and solar; the map will say where a
river runs and a wind blows later.

**Geothermal is a resource.** It is placed on the map like an orebody
(`named_deposits.csv` for the famous fields, `deposit_rates.csv` for the scatter),
so Iceland has a great deal of it and a province on stable rock has none, and a
renewable plant cannot be set to geothermal where there is nothing to harvest. The
field's size caps how many plants can work it, the way a seam caps its mines.

### Nuclear Power Plant

2,500 jobs (college educated), 80 managers, 6,000 to build; needs Nuclear Power.
Makes **150** a week. What it is fuelled with is what it is set to:

| Set to | Takes a week | Electricity per unit | Needs |
| --- | --- | --- | --- |
| Uranium-fuelled | 1 uranium | 150 | Nuclear Power |
| Thorium-fuelled | 0.7 thorium | 210 | Civil Nuclear Programmes (1970) |

A reactor needs about a unit of uranium a week where a coal plant needs twelve of
coal, and makes five times the power, so a country can run a grid on a mine that
could not feed a single coal plant. Thorium is a new good, mined only once there are
reactors to burn it.

Both are **real places**: each deposit is a latitude and a longitude
(`point_deposits.csv`), and `place-deposits` drops it into the one province that point
is in. From then on the province table, `province_deposits.csv`, is the truth, which
the map editor edits and the generator leaves alone. Olympic Dam, McArthur
River, Cigar Lake, Shinkolobwe, Rossing, Ranger, Arlit, the Chu-Sarysu basin,
Jachymov and the Wismut shafts are among 54 uranium deposits; the monazite sands of
Kerala, Guarapari and Eneabba, Bayan Obo, Beylikova and the Fen complex are among 29
of thorium. Nothing is scattered at random, so a country with neither cannot fuel a
reactor, and one that holds Olympic Dam holds the largest uranium deposit there is.

**Each deposit says how the ore lies.** Rossing, Ranger, Arlit and the leached
Kazakh fields are `surface`; McArthur River, Olympic Dam, Shinkolobwe and Jachymov
are `underground`; the monazite sands are all surface and the Fen complex is a
shaft. A surface deposit can only be worked by a surface mine and an underground one
only by a mineshaft; a province's room for each kind of mine counts only the
deposits that kind can reach, and the sidebar says "surface only" or "underground
only". (A blank `access` is either, which is what every other deposit still is.)

**Mining either waits on a technology.** Uranium needs Nuclear Fission (1938) and
thorium Civil Nuclear Programmes (1970), and a mine cannot be set to them before
then, so there is nothing to dig until there is something to do with it.

## What uses it

- **Smelters.** Aluminium takes 12 electricity for each unit, against 4.5 of
  bauxite, so the power bill is the larger one and decides where a smelter goes.
  Coal is no longer in the recipe.
- **Homes.** The `lighting` need (`needs.csv`) can be met by electricity instead of
  lamp goods (tallow, wax, whale oil and the vegetable oils, plus lamp oil).
  Households want it alongside buildings (nobody is served first), and the share of
  a province's electricity demand that was met is the share of its people who were
  lit. The share of *all* people who are lit stops the country buying lamp goods:
  a province whose plant is running buys no lamp oil, and a province without one
  keeps its lamps however much the rest of the country has learned. Homesteaders are
  off the grid and keep their lamps. (The old `incandescent_lighting` technology no
  longer switches the lamps off by itself.)
- **Heating** is a separate need now: coal, peat, wood, natural gas, bottled gas and kerosene.

## How it is priced

One price per province, found the way every other price is: demand against supply,
eased a quarter of the way each week. A building that uses power judges whether it
pays its way at its own province's price. A province with a plant and no customers
has nearly free electricity; a province with customers and no plant has the
ceiling.

## Substations and grids

A **Substation** (250 to build, 150 jobs, 3 managers, needs Alternating Current)
makes nothing and sells nothing. What it does is let electricity cross a border.

- **Building one asks which way the wire runs.** Pressing *Build…* on the card
  puts the game in placing mode with the province you have selected marked; click
  a province next to it and the substation is ordered there with a line between
  the two (Escape cancels). Both provinces must be yours and next to each other.
  *+ level* adds capacity on the lines a province already has without choosing a
  direction again.
- **Lines can be removed or redirected.** The substation card lists each line out
  of the province with *Redirect* and *Remove*. Removing takes the line out of the
  grid (no refund; the substations stay). Redirecting moves the far end: click it,
  then click the neighbouring province the line should run to instead (Escape
  cancels). It costs nothing, and the new province must be next door, in the same
  country, and not already wired to this one. A line left across a border by a
  conquest can still be removed.
- **Each level lets 100 units a week through its province, in and out together**
  (`power_grid.csv`). A province that sends 100 away can take nothing in. A
  province in the middle of a chain pays twice for what it passes on, since it
  takes the power in and sends it out, so 100 of capacity moves 50 through. A
  substation short of staff passes a short-staffed share.
- **A link needs a substation at both ends.** A province with none lets nothing
  through, so a line to it is no line. Power from a hydro plant in New York reaches
  Ohio only if New York, Pennsylvania and Ohio all have the levels for it, and the
  narrowest of them is the limit: lots at the dam and one level at the smelter is
  still one level's worth.
- **What flows is whatever would even the provinces out.** A grid that makes sixty
  units for every hundred it wants brings each of its provinces as near as the wires
  allow to having sixty for every hundred it wants, whichever of them has the plants.
  Where the wires cannot carry that much, the far end goes short and its price
  says so. Provinces on a grid end up paying much the same; provinces cut off by
  a bottleneck do not.
- **Grids do not cross borders.** Links between provinces of different countries
  are kept but carry nothing; a conquered province brings its wires with it.

The routing is a pure function in `grid.rs`, and the links are saved with the game
(`power_links`).

## Simplifications

- Homes pay for electricity outside the income and tier budgets. It is demand, not
  a purchase a poor household chooses between.
- A plant's output does not vary with the weather or the season.
- Nothing yet says where a river runs or the wind blows.
- Nothing is lost on the way: a unit sent is a unit received. A little loss per
  province passed would be an easy addition.
