# Electricity

Electricity is a good like any other, with one exception that changes everything
about it: **it is province-specific**. It is made where a plant stands and used
where it is wanted, and it has a price of its own in every province. A dam in one
province does nothing for a smelter in the next. (Substations, which connect
provinces into a grid, are the way round this; see the end.)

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
| Oil-fired | oil | 7.5 | 4 | Oil Refining |
| Gas-fired | natural gas | 6 | 5 | Natural Gas Pipelines |
| Wood-fired | wood | 60 | 0.5 | Electric Power Grid |

Wood is deliberately hopeless: it takes more in fuel than it makes in power
wherever coal can be had, so nobody builds a wood plant who could build another.
It is there because it technically works, and it is grown in a woodlot (a field
set to `wood`, in any climate that carries forest) and also warms homes.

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
could not feed a single coal plant. Thorium is a new good, found in the same kind of
ground as uranium and mined only once there are reactors to burn it.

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
- **Heating** is a separate need now: coal, peat, wood, oil and natural gas.

## How it is priced

One price per province, found the way every other price is: demand against supply,
eased a quarter of the way each week. A building that uses power judges whether it
pays its way at its own province's price. A province with a plant and no customers
has nearly free electricity; a province with customers and no plant has the
ceiling.

## Simplifications

- Homes pay for electricity outside the income and tier budgets. It is demand, not
  a purchase a poor household chooses between.
- A plant's output does not vary with the weather or the season.
- Nothing yet says where a river runs or the wind blows.
