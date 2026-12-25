# Income and tiers

Income is the number the rest of the consumer economy hangs off. It is paid
weekly, for work, and it places a person in one of nine tiers twice.

## Provinces

Pops and jobs belong to provinces. A building stands in a province, its jobs are
that province's, and it is staffed from the people who live there. The same
building making the same thing in two provinces is two workplaces, each hiring,
firing and paying on its own. Hiring draws on the province's own jobless, and
workers move between jobs within a province only. Nobody commutes or migrates
between provinces yet, so a province with buildings and no people cannot staff
them, and a crowded province with no buildings sits on subsistence. Goods and
prices are still national.

Which provinces a country holds is the game's own record, `province_owners` in the
game state: one table, indexed by province, saved with the game. A new game seeds
it from the map's borders once and every new game starts the same; from then on it
is the only thing that says who owns what, and annexing or conquering a province is
just a change to it. There is no overlay on the map's borders. A state with an empty
table (a unit test, a save from before the table existed) has one undivided
head-count per country, which behaves as one big province.

## Productivity and staffing

A building does not employ people because it stands. It hires them while it is
productive and lets them go when it is not.

- **Productive** means that, fully staffed and at today's prices, what the
  workplace adds in a week (sales, less the goods it consumes, less upkeep)
  exceeds what its jobs cost: the workers' pay, which is a share of what they add
  and never below subsistence. A workplace that cannot pay even subsistence for
  all its jobs is not productive.
- A productive workplace **hires** a fixed fraction of its jobs a week
  (`hiring_rate`) from the people with no job. Where workplaces want more people
  than there are, each gets the same share of what it asked for.
- An unproductive one **fires** a fixed fraction of its jobs a week
  (`firing_rate`) until it is productive again or has no one left, then waits with
  its buildings standing. Because it stops making things, the price of its
  product rises, and when that would pay for staff again it hires again.
- A workplace that **buys what it works on** (a factory) does both at a pace set by how much it stands to make or
  lose: the full rate when the gain or loss is 30% or more of what it sells, down to a tenth of it near breaking even.
  Without this every plant of a kind hires together, floods the market, fires together, and the price swings for ever.
  Farms and mines hire and fire at the full rate.
- A workplace short of workers loses output in proportion: it makes that share of
  what it would make, and burns that share of its input goods. Upkeep is not
  scaled.
- A workplace whose product has never sold anywhere hires on spec, so the first
  week of a campaign is not a deadlock.
- **Workers move for better pay.** A productive workplace with openings draws
  from every workplace that pays less. The share of a workplace's workers who
  leave each week is `mobility` times how much better the other job pays (so
  at 0.5, 1% better pay is a trickle of half a per cent of them and double pay
  is half of them), up to `max_quit`. Someone whose work has collapsed to
  subsistence pay is therefore among the first out of the door, and the better
  job takes them in as fast as it has openings. A workplace that pays a little
  less but is still productive does not go short: its openings are filled from the
  people with no job. Moves are within a province.
- Pay is a share of what the workers add, so it is bounded by what they produce
  and cannot spiral upward as hiring continues.
- Buildings of one kind making one thing are one workplace and hire and fire as
  one. A country with no people cannot staff anything.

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

1. A share of income is saved (`savings` for the home tier).
2. The rest is the budget. It buys **food first**, then the other **needs**
   (fuel, clothing), then **luxuries**. Where the money runs out, what would have
   been bought is not bought, which is how a poor class goes hungry in a land
   with food in it.
3. Whatever the budget could not use is also counted as saved.

Savings do not leave the economy. They are lent on with what owners and the state
kept out of profits (never more than the week's work added), and spent the next
week: each class's budget grows in proportion to what it earns. A workplace, in
turn, is paid only for the share of its good that found a buyer the week before.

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

- Income classes (the nine tiers) are still worked out for the whole country, from
  every province's workplaces and jobless together.
- No migration between provinces.
- Wealth comes from wages only: no profit, rent or tax income.
- Savings are a void; they do not become investment.
- Starvation is measured, not applied: population does not shrink.
