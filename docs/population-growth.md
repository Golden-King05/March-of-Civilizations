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
4. People leave the country (see `emigration` below) and move between provinces (`migrate`, unchanged).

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
| `emigration` | The jobless leave the country at a flat rate, which stands for moving between countries. | Migration between countries is modelled. |
| `sex-split` | Half of every age band are women, in every country. | Men and women are counted apart, with their own deaths: women outlive men by four years or so. |
| `fertility-pattern` | One pattern of childbearing by age for everyone (a mean age of about 28). | A country's pattern follows its fertility and its women's schooling: later where women are schooled, earlier where they are not. |

## Not yet counted

Things the model does not do at all: deaths from war, famine and epidemic; a different fertility for
different peoples in the same province (the peoples of a province are a fixed mix, and its births are not
split between them); what a falling population does to the economy; and the ageing of the schooled and the
working population (the job and school systems still see a province as one block of people, not by age).
