# Self-sufficiency, homesteads, and population growth

Every province's people are of two kinds.

- **Reliant** people are ordinary: they need a job to earn, and buy what they eat.
  With no job they live on subsistence, buy their food, and can go hungry.
- **Self-sufficient** people know how to grow food at home. When they have no job
  they work a **homestead**: it feeds them, so they buy no food and cannot starve;
  it brings in a little cash (`cash`, as a multiple of subsistence); and they sell
  a small surplus (`homestead_goods.csv`) at market prices. When there are jobs
  they take them and are paid like anyone else.

A homestead is not a building. You cannot build or demolish one: it exists wherever
self-sufficient people have no job. It is shown in the province sidebar as
"Homesteads", and as its own class in the market panel.

About 15% of a province is self-sufficient when a campaign starts
(`start_share` in `assets/economy/self_sufficiency.csv`).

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
  self-sufficient at `child_share` (a quarter), and the rest reliant. The children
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

## Uncontacted peoples

A culture can carry the `uncontacted` tag (the `tags` column of
`assets/culture/cultures.csv`): a people nobody outside has made contact with. Every
person of such a culture is **permanently self-sufficient** and outside the economy
altogether:

- They feed themselves and are never hungry; they hold no job, buy and sell nothing,
  and are not schooled.
- They never move, and nothing that happens to the reliant around them changes what
  they are. Their children are uncontacted too, so their number holds steady: an
  isolated people sits at what its land supports.
- They are part of the province's population and of its country's head-count, but the
  economy never sees them. A province wholly uncontacted stays exactly as it is
  however long the game runs.

Which people are in a province comes from the culture placement and is read once, when
a game starts, into `province_uncontacted` in the game state, like ownership: it is
saved with the game and is the record from then on.

Only a culture whole of which is uncontacted is tagged. Mashco-Piro is the one so far.
Guajá, Korubo, Uru-Eu-Wau-Wau and the Andamanese each have some members who have been
contacted and some who have not, so they are not tagged; to give the uncontacted ones
the tag they need their own culture, separate from the contacted ones.

## Not yet

- Moving between countries, which is where the reliant who leave go.
- Starvation still does not kill anyone; hunger is measured only.
