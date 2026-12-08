# Income and tiers

Income is the number the rest of the consumer economy hangs off. It is paid
weekly, for work, and it places a person in one of nine tiers twice.

## Pay

- Each building employs people (`jobs` in `buildings.csv`).
- A running building pays its workers `wage_share` (60%) of its value added: what
  it sells, less what it consumes and what it costs to keep up, at the country's
  own prices. A building adding nothing employs nobody.
- Jobs are filled from the population. If there are more jobs than people, the
  same pay is shared among fewer workers, so a labour shortage raises wages.
- Nobody earns less than `subsistence`, and anyone without a job lives on it.
  Subsistence is set to just cover what people need at ordinary prices, so a
  country with no industry is one price rise from hunger rather than starving
  from the start.
- The owner's share of value added is not modelled yet and goes nowhere.

## Tiers (`income_tiers.csv`)

A person's income divided by a median gives a ratio, and the tier is the last
row whose `min_ratio` it reaches. Tier 5 is the middle: about the median.

- **Home tier** — against the median income of the person's own country. Decides
  how much they save.
- **World tier** — against the median income of every country together. Purely a
  label: it is shown and changes nothing. A rich person in a poor country can be
  tier 9 at home and tier 4 in the world.

Tiers are worked out for groups that are paid alike, then merged: a country has
at most nine classes.

## Spending

For each class, per week:

1. A share of income is saved (`savings` for the home tier). Savings leave the
   economy for now.
2. The rest is the budget. It buys **food first**, then the other **needs**
   (fuel, clothing), then **luxuries**. Where the money runs out, what would have
   been bought is not bought, which is how a poor class goes hungry in a land
   with food in it.
3. Whatever the budget could not use is also counted as saved.

What a class can buy is decided by its money and the market's prices, never by
its tier. Its food is the widest diet its budget reaches once the other needs are
set aside: luxury foods if it can pay for them, otherwise comfort foods, otherwise
staples alone (a food's rank is its price per calorie against the cheapest staple
in that country, so it moves with the market). Luxury goods are bought from
whatever is left after needs.

Goods nobody is selling take no money, but the wish for them stays in demand,
which is what raises their price.

## Who goes hungry first

When a good is short, it is shared out richest class first, and a class short of
energy tops up from anything real still on the table before a poorer one does. A
shortage is felt at the bottom of the ladder first.

## What is not here yet

- Pops are classes of a whole country, not people in provinces.
- Wealth comes from wages only: no profit, rent or tax income.
- Savings are a void; they do not become investment.
- Starvation is measured, not applied: population does not shrink.
