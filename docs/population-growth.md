# Population growth

Pops are born, die and move. This page is what the game does and what it shows; the rates behind it are
placeholders to be argued over (see "What is not settled").

## What happens each week

For every province of every country, in this order:

1. **Births and deaths** (`Market::grow_detailed`). Children are born to people who have jobs or are
   self-sufficient at the catalogue's `birth_rate` (1.2% a year); a reliant person with no job has half
   as many. Everybody dies at `death_rate` (1.0% a year). Births slow to nothing as a province nears its
   `growth_ceiling`. Reliant people with no work leave the country at `reliant_exit` (1.5% a year of
   them).
   The rates are in `assets/economy/self_sufficiency.csv`.
2. **Migration** (`GameState::migrate`). The jobless move to provinces of the same country with jobs for
   their schooling, and those who want a school move to one with places. Nothing crosses a border.

## What is recorded

`GameState::population_flow` holds a `Flow` for every province: births, deaths, emigrants, people who
came in from other provinces and people who went to others, all **in people a year**. Each week is folded
in by `Week::fold_into`: for the first year the figure is the plain mean of the weeks so far, so it is right
from the first week; after that it is a moving average that gives each week a fifty-second of its weight.
A week's births and deaths are small and lumpy, and a year is the unit anyone thinks of a birth rate in.

`GameState::province_change` and `country_change` return a `PopulationChange`: the people, the `Flow`,
and whether a week has been measured. A country is its provinces added up, so the moves between its
provinces cancel and what is left of its migration is those who went abroad.

The figures are saved with the game (`population_flow`, `flow_weeks`; older saves load with none and
start measuring at once).

## What is shown

- **Province, Overview:** the Growth card, the rate and the people a year, with births, deaths and
  migration a line each.
- **Province, Stats:** "Population change": birth rate and death rate per thousand as two bars on one
  scale, the natural increase, then migration a year in three lines (came from other provinces, went to
  other provinces, left the country), the net, and the total growth.
- **Country:** the Population button on the bottom bar, for the player's country: the people, the rate,
  the same two bars, and where the growth comes from. The rate is also in the tooltip of the country's
  name in the top bar.

## What is not settled

These are measurements of a model whose rates are the same everywhere, and it shows:

- A new game has almost no buildings, so almost nobody has a job, so the reliant leave: the United States
  starts at about 6.9 births and 10.0 deaths per thousand and loses about 4 million a year abroad, which
  is −1.6% a year, where the real country grew by about 0.7%.
- Birth and death rates are one figure for every people in every place and year. Real ones differ by a
  factor of five or more between peoples and countries, and move with income, schooling and age.
- Nobody is old or young: deaths fall on everyone alike, so a young population and an old one die at
  the same rate, and nobody comes of age.
- Nothing comes in from abroad.
