# Nutrition and diet

People do not want "food", they want energy and the four things it comes in:
carbohydrate, protein, fat and fibre.

## Data

- `assets/economy/nutrition.csv` — for each edible good, `calories` (a plain
  number, wheat = 10) and the percentage of it that is protein, carbs, fats and
  fibre. A good not listed is not eaten.
- `assets/economy/diet.csv` — energy per person per week, and for each nutrient
  the share of the diet people aim for (`target`) and the share below which they
  are deficient (`minimum`).
- `assets/economy/needs.csv` — non-food needs. The `obsolete` column drops a
  good from a need once a country has a technology: tallow, wax and the oils
  light a house until `incandescent_lighting`, and are still eaten or used for
  other things afterwards.

## How a country eats

1. Each nutrient is bought in turn (carbs, protein, fats, fibre) from the goods
   that are mostly made of it. What a purchase brings along counts towards the
   nutrients still to come, so grain also supplies some protein.
2. Within a nutrient, demand splits by what a point of it costs here.
3. Each food has a **tier** set by its price per calorie against the cheapest
   carbohydrate staple in that country: staple (up to 1.6×), comfort (up to
   4×) or luxury (beyond). Only part of the population buys a dearer food
   (appetite 1.0 / 0.6 / 0.15). Nothing says which goods are staples: rice is
   bread where it is plentiful and a luxury where it is not.
4. After supply is known, the energy actually eaten and each nutrient's share of
   it are measured. A country short of energy first makes it up from any real
   food left over (cheapest calories first); oil and other additives never
   count, so oil alone cannot feed anyone but it fills the fat need completely.

## What is measured

`Market::nutrition()` gives `energy` (fraction of need met, 1 = fed) and
`cover` per nutrient (fraction of its minimum met). The command bar's Market
panel shows the hunger percentage and which nutrients are short.

Starvation is **measured only** for now: population is static and countries
start without food production, so applying deaths would empty the map. Wealth
(who goes hungry first) is deferred until population strata exist.
