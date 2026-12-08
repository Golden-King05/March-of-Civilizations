# Starting education, province by province

A 2016 campaign does not begin with everyone uneducated. Every province is given its own
split of **uneducated / high school / college / university**, worked out from who lives
there, how big it is and what is known of its state. (The 1836 campaign has no such data
and still starts everyone uneducated.)

The split is made once, when a new game starts (`WorldMap::seed_education`), and then
lives in the owning country's market like any other schooling. A loaded save keeps what
it was saved with.

## How a province's split is made

1. **The country's figures.** `attainment_countries.csv` gives, for a country, the share
   of its adults who finished secondary school, who hold a degree, and who hold an
   advanced degree, and what share of its people are adults. A country without a row is
   derived from its development in 2016 (`tech/tech_levels.csv`), so a poorer country is
   less schooled all through.
2. **Who lives there.** `attainment_cultures.csv` gives a *tilt* for a people: a shift
   applied to all three steps (finishing school, a degree, an advanced degree) at once,
   so a people with a positive tilt does better at every rung and one with a negative
   tilt worse. A tilt of 0 is the country's average and is what any people without a row
   gets. A row can name a country, and then it holds only there. A province's tilt is
   the average of its peoples' by their share of it.
   - Amish −3.5 (school ends at eighth grade by their church's teaching), Romani −2.0,
     Navajo −1.2, Appalachian −0.8, Mexican American −0.9, African American −0.35.
   - Indian American +2.0, Jewish American +1.5, Chinese and Korean American +1.1,
     Asian American +1.0.
3. **Where it is.** `attainment_places.csv` gives the share of adults with a degree for a
   state (by its key) or for one province (by its name). A province named there beats its
   state, and a state beats its country. The people of the place taken together come out
   at that figure, whoever they are, so a place's number is kept while who lives where in
   it decides how it is shared out. Every US state, Canada, India, China, Brazil, Mexico,
   the London boroughs, Paris, Berlin, Tokyo, Moscow and the biggest US metros have one.
4. **How big it is.** `attainment_settings.csv` says how much a city runs ahead of the
   countryside: each doubling of a province's population over its country's middle
   province adds `urban_slope` to its tilt, to at most `urban_limit` either way.
5. **Children.** The adult shares above are shares of *adults*; children are counted as
   uneducated until they grow up and are taught, so a young country shows more
   uneducated people than its adults alone would suggest.

The method calibrates each place with a search so its total hits the stated figure, which
is why it needs no hand-tuned per-province numbers.

## Reading the result

A few provinces, share of *all* the people there (children included):

| Province | Uneducated | High school | College | University |
|---|---|---|---|---|
| Manhattan (New York) | 25% | 42% | 18% | 15% |
| Boston | 23% | 38% | 21% | 18% |
| San Francisco (California) | 23% | 35% | 21% | 21% |
| Seattle | 23% | 39% | 21% | 17% |
| Charleston (West Virginia) | 33% | 50% | 11% | 6% |
| Harrisburg (Pennsylvania's Amish belt) | 45% | 38% | 11% | 6% |
| Mississippi 7 | 48% | 45% | 5% | 2% |

To see every province, run the report test, which writes a table:

```
MOC_EDUCATION_REPORT=report.csv cargo test -p moc-app a_real_2016_campaign_report
```

## Seeing it: the schooling maps

The map-mode list has a map for each level: **Uneducated**, **High School**, **College**
and **University**. Each shades every province by the share of its people at that level,
from near white to the level's own colour (red, orange, teal, blue), and a legend in the
bottom corner gives the shares at the palest and the deepest shade. The scale is the
world's own range for that level (the second to the ninety-eighth percentile of
provinces), so each map shows where that level is most and least common.

Country figures carry the biggest part of a province's schooling, so borders show: Haiti
is about 85% uneducated beside the Dominican Republic's 68%, and the line between them is
plain on the map. Inside a country, the states, cities and peoples show on top of that.
The map follows the schools: it is redrawn every thirty days of game time.

## What it does not do

- Only the places with a row in `attainment_places.csv` vary on their own state figure;
  elsewhere the variation is the culture mix and the size of the province.
- Most of the ~2,400 peoples have no tilt. Add a row in `attainment_cultures.csv` to give
  one.
- Cohorts live in the market of the country that holds a province, so a province annexed
  during play brings none (this was already so for all schooling).
- Numbers are 2016-ish approximations from public statistics, not a census.

## Adding or changing a place

Add a line to `attainment_places.csv` (`place,tertiary,note`) and run the tests; the data
is checked on load (a share that is not between 0 and 1 is refused).
