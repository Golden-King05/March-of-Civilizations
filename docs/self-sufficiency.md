# Self-sufficiency, homesteads, and population growth

Every province's people are of two kinds.

- **Reliant** people are ordinary: they need a job to earn, and buy what they eat.
  With no job they live on subsistence, buy their food, and can go hungry.
- **Self-sufficient** people know how to grow food at home. When they have no job
  they work a **homestead**: it feeds them, so they buy no food and cannot starve;
  it brings in a little cash (`cash`, as a multiple of subsistence); and they sell
  a small surplus at market prices. When there are jobs they take them and are paid
  like anyone else.

A homestead is not a building. You cannot build or demolish one: it exists wherever
self-sufficient people have no job. It is shown in the province sidebar as
"Homesteads", and as its own class in the market panel.

About 15% of a province is self-sufficient when a campaign starts
(`start_share` in `assets/economy/self_sufficiency.csv`).

## What a homestead sells

Only what grows or lives where it stands, and only what is harvested: never a luxury,
never anything advanced. The list is `assets/economy/homestead_goods.csv`:

- **Foods the land allows:** grain and vegetables the province's climate permits (wheat,
  rice, potatoes, cassava, beans and so on), the milk, eggs, meat and honey of the animals
  kept in the district, wild game in range (deer, elk, wild boar and so on), and fish where
  the province has water.
- **Basic goods straight off the same land:** wool, hides, flax and hemp.

## How much

Far less than a building makes. One person on a homestead makes `homestead_productivity`
(5%, in `assets/economy/self_sufficiency.csv`) of what one person working the building that
makes the good would: that building's weekly output divided by everyone who works and
manages it. They have no mill, no plough team and no road, and most of what they grow they eat.
That small amount is spread across the goods local to the province in proportion to each good's
`weight` in `homestead_goods.csv`, so a province with only one local good puts its whole (small)
surplus into it. The same amounts feed the homestead's income, valued at the market price.

A homestead in one province sells different things from one in another, and a province
whose land allows none of them sells nothing: a homestead where wheat will not grow does not
sell wheat. What a homestead earns depends on what it can sell where it is.

The loader refuses anything else on that list: no metals, minerals, stone, oils, fuels,
stimulants (tea, coffee, tobacco), flowers, rubber, nor any good that is a luxury, and
nothing in the file is processed or traded across oceans. It also refuses a rule it does not
know.

Which goods are local to a province is worked out from the map when a game starts or is
loaded, and held in the game state. It is not saved, because the map does not change.
Until it has been worked out (in a unit test, say) a homestead may sell any good on its list.

## Leaving

A jobless self-sufficient person leaves for work much less readily than a reliant
one (`leave_factor`, a quarter as readily), though some still go each year, because
even they want to be employed. Those who go stay self-sufficient where they arrive.

## Births and deaths

Population now changes, weekly, province by province.

- Everybody dies at `death_rate` a year.
- Children are born at `birth_rate` to people who have jobs and to the
  self-sufficient. A reliant person with no job has fewer (`reliant_idle_birth`).
  The self-sufficient birth rate never falls with the jobs.
- **Whose children are self-sufficient:** the children of people with jobs are
  self-sufficient at `child_share` (15%, the same share as at the start, so a
  province that is doing well holds at about 15% self-sufficient), and the rest reliant. The children
  of people with no jobs are always self-sufficient.
- Births slow as a province nears `growth_ceiling` times the population it first
  had, so it does not grow without end.
- Reliant people with no job slowly leave for work abroad (`reliant_exit`).
  Moving between countries is not modelled yet, so for now they simply go.
- Births go in as uneducated; deaths and exits fall on every level of schooling
  alike. Country head-counts are the sum of their provinces', refreshed weekly.

## What follows

- A province with no work for a long time loses its reliant people, slowly, and
  keeps its self-sufficient ones. After a hundred years with nothing built, about
  four in five (and rising) are self-sufficient, and the province has settled at
  roughly half its old size rather than collapsing.
- Give it jobs and it fills with reliant people again, since the children of working
  parents mostly are. Then take the jobs away and those people leave over the
  following decades, and are not replaced.
- Province populations only change by births, deaths, exits and internal migration
  now, and the weekly figures are whole people with the remainder carried over.

## Tribal peoples

Some of a province's people are out of contact with the outside. Contact is **not a
property of a whole culture**: a people can have part of itself in the forest, part at
the edge of it who trade, and part in the towns beside everyone else. So
`assets/culture/contact.csv` says what share of each culture's people is in each group,
and what is left over is the culture's ordinary people, who work, buy, move and are
schooled like anyone.

In both groups every person is **permanently self-sufficient**: nothing that happens
around them makes them reliant, and their children are the same. Their number holds
steady, an isolated people sitting at what its land supports. They do not move and hold
no job. They are part of the province's population and of its country's head-count, and
they differ in whether they touch the economy.

**Uncontacted**: nobody outside has made contact. They feed themselves and have
children, and that is all. They make nothing for the market, buy nothing, and are not
schooled. The economy never sees them: a province wholly uncontacted stays exactly as it
is, however long the game runs, and has no class in the market and no supply.

**Semi-contacted**: some contact. They work their land and **sell what it yields**: the
market sees them as homesteaders, with the cash a homestead brings in and a small surplus
of what is local to where they live, sold at the going prices, and they buy a little back
(fuel, clothing). They are fed. They hold no job, even where there are jobs, and they do
not move.

When a game starts, each province's people of each culture are split by that culture's
shares, into `province_uncontacted` and `province_semicontacted` in the game state, like
ownership: saved with the game, and the record from then on. A 2016 campaign comes out at
about eight thousand uncontacted and fifteen thousand semi-contacted people in the world.

What is in the file so far:

| Culture | Uncontacted | Semi-contacted |
|---|---|---|
| Mashco-Piro | all | none |
| Sentinelese (split off the Andamanese; about a hundred, a sliver of the Port Blair province, since North Sentinel Island is too small to be a province) | all | none |
| Andamanese (Great Andamanese, Jarawa, Onge) | none | all |
| Guajá | 15% | 55% |
| Korubo | 35% | 65% |
| Uru-Eu-Wau-Wau | 20% | 50% |

The partial figures are estimates from what is publicly known, and only roughly: nobody
knows how many uncontacted people there are, which is the point of the word. They are
there to be corrected. The numbers of people depend on how many of each culture the
placement puts in each province, so the Mashco-Piro come out larger than the few hundred
that are known.

## Not yet

- Moving between countries, which is where the reliant who leave go.
- Starvation still does not kill anyone; hunger is measured only.
