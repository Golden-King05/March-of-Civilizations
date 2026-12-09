# Population growth

Pops are born, age, and die. This page is what the game does, where each number comes from, what is shown,
and, most important, every stand-in: a placeholder that does the work of a mechanism the game does not have
yet, and what it is waiting for.

## The model

Each province's people are held in **five-year age bands**, 0-4 up to 80 and over (`vitals::BANDS`). Every
week (`Market::grow_by_age`):

1. **Children are born** to the women of fifteen to forty-nine, in the proportions of one standard pattern of
   childbearing, at the province's *total fertility rate*: children a woman has over her life.
2. **People die**, band by band, at the death rate of that age for the country's *life expectancy*.
3. **Everyone moves up** the bands by a week of age; the children come in at the bottom.
4. People move between provinces (`migrate`) and between countries (`migrate_abroad`, below).

Because of the bands a young country and an old one behave differently from the first day, and a change in
fertility takes two generations to work through: Nigeria (4.5% of its people under five) keeps growing
fast, Japan (4.4% under five, 28% over sixty-five) shrinks, and a baby boom echoes thirty years on.

### Where the numbers come from

- **The starting point** is 2016, country by country (`assets/economy/demography_countries.csv`): children
  per woman, life expectancy at birth, and the share of the people in each age band. From the World Bank's
  indicators (SP.DYN.TFRT.IN, SP.DYN.LE00.IN, SP.POP.*) for 2016, which come from the UN's World Population
  Prospects (CC BY). Territories follow the country they belong to or resemble (the `note` column says
  which); a country the table does not list is the world.
- **Deaths** follow the Siler model of mortality (`vitals::Siler`): the sum of an infant hazard that falls
  fast, a constant, and an old-age hazard that rises steeply. A life expectancy picks out one curve from a
  ladder (`assets/economy/mortality.csv`) fitted to the real relationship among countries in 2016 between
  life expectancy, the chance a child dies before five, and the chance a fifteen-year-old dies before
  sixty. Between rows it is interpolated and a life expectancy is found by search, so every country's own
  figure comes out exactly. At 52 years (Nigeria) 12% of children die before five; at 84 (Japan) 0.3% do.
- **Births** use the country's real fertility, moved by the circumstances of the province (below).

### What moves fertility: circumstances, not a fixed rate

A province's fertility is the country's real rate *scaled by how its people's schooling compares with what
it was on the first day*: `children = country rate × k × e^(-0.10 × (years of schooling − the starting
average))`, held between 0.6 and 1.6 times the starting figure. `k` is set on the first day so that the
country as a whole is at its real rate. So the better schooled provinces of a country have fewer children
than the less schooled ones from the start, and as a country's schooling rises its fertility falls. That
is the main reason poorer places have more children and richer places fewer, and why Nigeria is booming
while the West is dying back.

### What moves life expectancy: medicine

A country starts at its real life expectancy. Each medical technology it *researches* after that adds years
(`assets/economy/medicine.csv`: public sanitation +5, antibiotics +5, vaccination +2.5 ... gene therapy
+1, longevity policy +2), and the death rates move up to match. A country that researches nothing stays
where it began.

## What is recorded and shown

The births, deaths, emigrants and moves of each week are kept as running yearly figures for every province
(`GameState::population_flow`, `demography.rs`). A province's overview shows a growth card; its Stats tab
shows the birth and death rates side by side, the natural increase, each kind of migration, and, from the
model, children per woman, life expectancy and median age. The Population button on the bottom bar shows the
same for the player's country.

Four **map modes** show it across the world, province by province, from the same running figures (they
redraw about once a month of game time): **Migration** (people gained or lost by moving, a year per thousand:
red leaving, green arriving, grey about even, and a grey-green or grey-red mix between, full colour at four a
thousand either way), **Birth rate** (grey to green, full at forty a thousand), **Death rate** (grey to red,
full at sixteen), and **Growth** from every cause at once, births and migration less deaths (red shrinking,
green growing, full colour at fifteen a thousand either way). Each has a key in the corner.

## International migration

People leave countries and arrive in others (`immigration.rs`, `GameState::migrate_abroad`, settings in
`assets/economy/immigration.csv`). Three questions are answered one after another, each from what the game
has.

**How many.** Migration is economic: people who are paid where they are do not move. Every country starts at
its real 2016 net migration (the `net` column of `demography_countries.csv`: the UN's figure for 2013-17
through the World Bank, SM.POP.NETM, CC BY): Germany and the United States take in a little over one in a
thousand of their people a year, Saudi Arabia and Syria lose six and three. That figure stands for every
reason the game does not have yet (see `migration-reasons`), with a little two-way traffic on top
(`gross_rate`), and the two are made to balance for the world, since everyone who leaves one country arrives
in another. From there the country's own economy decides, against how it began: departures are multiplied by
its jobless share and divided by what its earners are paid, each to a power of two (`jobs_response`,
`wage_response`). Jobs filling up and pay rising keep people at home, down to almost none, and bring people in;
a jobless share that grows or pay that falls sends more away. Inside a country it is the jobless who go:
at most a fifth of a per cent of a province's jobless a week (`jobless_leave`), and a fiftieth of that of those
with work (`employed_leave`).

**Which country.** A table from every country to every other is fitted to those totals by iterative
proportional fitting. A destination counts for the people in it, for twenty-five more for every person of
kin to the leavers there, for four for every other speaker of their language, and for five times as much
again if it borders where they left.

**Which province.** Inside the country chosen a province counts for as many people as live there, plus
twenty-five for each person of the leavers' own people, plus four for each who speaks their language, plus
a third of the same for the provinces beside it. People go where their own people are: a district of New
York with a thousand Russian Americans draws Russians, and so do the districts beside it, and some go
anywhere else in the country. "Their own people" is a culture and its diaspora (`assets/culture/diaspora.csv`):
the Russians of Russia are `russian` and those of New York are `russian_american`, one people at home and
abroad. Language counts too: Mexicans are drawn to every Spanish-speaking district, kin or not.

**Who goes, and what they carry.** The people most likely to leave are the young adults (twenty to
thirty-four are about three times as likely as the average person). They are taken only from those without a
homestead, and nobody takes the last person out of a province: the people with a homestead stay, whatever
happens around them, so a province never empties. They keep their ages and their schooling, which move with
them, and they arrive with no homestead. They also keep their **culture and language**: the people who leave a
province are its peoples in the shares it holds them, and the province they settle in is the more of those
peoples for it (`MigrationMap::add_people`). A district of Mexicans that Mexicans keep coming to becomes more
Mexican, and a plain district that takes in Russians and Mexicans shows both on its culture and language
lists and map modes, and draws the next of each. People who move between provinces of one country do the same.
The provinces whose peoples have changed are saved with the game (`province_peoples`); the rest are as the
map has them. The culture and language map modes redraw about once a month in game time.

What it does to a country, in 2016 (a run of the real world, `people_move_between_countries_at_about_their_real_2016_rates`): the
United States gains 1.1 a thousand a year and grows by 0.5%; Germany gains 1.1 and is level (-0.04%); Japan
gains half a person a thousand and still shrinks (-0.4%, births 7.7 a thousand against deaths 11.9); Italy
gains a third and shrinks (-0.3%); Korea gains 0.4 and is barely growing (+0.2%); Mexico loses 0.4 and Syria 3,
Saudi Arabia 6. For countries with an old population the immigrants are what is left between a falling and a
steady population, and keeping a country from shrinking is the player's task.

## Stand-ins

Each is tagged `STAND-IN(name)` where it sits in the code, and `moc-core`'s tests fail if a tag in the
code is not listed here, or one listed here is not in the code. Replace each one when the thing it stands
in for becomes a real thing in the game, and delete its tag and its entry.

| Stand-in | What it is standing in for | Replace it when |
|---|---|---|
| `fertility-drivers` | Schooling is the only thing that moves fertility, and stands for all of the rest: income (richer people have fewer children), towns (cities have fewer), women's work and schooling separately, contraception, the chance a child survives, and the cost of raising children. | Each of these exists in the game: add each as its own effect on fertility, and lower the schooling elasticity (`demography.csv`) as they take over. Contraception and urbanisation are the first two to want. |
| `background-schooling` | A province's schooling only rises if the player builds schools, so a province's children count as uneducated and its schooling slowly falls, which slowly raises its fertility. | Schools run themselves for the people a country already has, or a country's children are schooled as their parents were. |
| `age-structure-uniform` | Every province of a country starts with the country's ages, so a retirement town and a student town are as young as each other. | Provinces have ages of their own: from data, or from who moves in and out. |
| `growth-ceiling` | A province's growth slows to nothing as it nears three times what it held. Stands for the land, food and housing it can carry. | A province has a food balance and a housing stock that limit it. |
| `hunger-deaths` | **Not wired.** Hunger does not kill. | The starting world feeds itself, so that a hunger measured is a real one (today four in five people are hungry in the first week, because no food economy has been built). Then hunger raises deaths, children and the old most. |
| `mortality-drivers` | Medical technology is the only thing that changes how long people live. | Income, food, clean water as it is supplied, war, pollution and infection each move it. The technology table is then the part of the effect that is knowledge, not the whole. |
| `emigration` | Only where the game has no map of who lives where (a campaign without the 2016 map, and most tests): the jobless leave the country at a flat rate. Otherwise [International migration](#international-migration) does it. | Every campaign has the map. |
| `migrant-speech` | Migrants speak what their people speak at home, and nobody takes up another's culture, so a province's peoples change only by who settles, moves away or is born to them (all alike). | Culture is passed on, mixed and lost between generations, and languages are learned: births and marriages move the mix, and a language is learned or lost on its own. |
| `migrant-profile` | Who goes is chosen by age only, the same in every country; their schooling is that of the people they leave. | Migrants are chosen by schooling, by what they would earn abroad, and by what they have for the journey. |
| `migration-reasons` | How many leave, and where they go, follow the real net migration of 2016, which stands for every reason the game does not have, and from there each country's jobless share and the pay of its earners against the start. The gap between one country's pay and another's, war, famine, visas and closing borders are not in it. | A country's pay is compared with other countries' and with its own past, and conflict, hunger and border policy exist; each moves the flows on its own and the 2016 figure shrinks to what they do not explain. |
| `net-migration-data` | The net figure is the United Nations' five-year mean for 2013-17, zero for countries too small to have one, and kept for the country named at the start if ownership changes. | The figure is rebuilt from the game's own record of arrivals and departures once a few years have been played. |
| `sex-split` | Half of every age band are women, in every country. | Men and women are counted apart, with their own deaths: women outlive men by four years or so. |
| `fertility-pattern` | One pattern of childbearing by age for everyone (a mean age of about 28). | A country's pattern follows its fertility and its women's schooling: later where women are schooled, earlier where they are not. |

## Not yet counted

Things the model does not do at all: deaths from war, famine and epidemic; a different fertility for
different peoples in the same province (the peoples of a province are a fixed mix, and its births are not
split between them); what a falling population does to the economy; and the ageing of the schooled and the
working population (the job and school systems still see a province as one block of people, not by age).
