# Housing

Everybody needs a home, and after food it is what they pay for first.

## The building and its building subtypes

Nobody works in a home, so what stands houses people in full from its first week.

**Housing** is one building, and its building subtype says what kind of homes stand there. Each has its own price
(`subtypes.csv`), and switching one to another takes construction like any other switch (`docs/building-subtypes.md`).

| Building subtype | Homes made a week | Price | Needs |
| --- | --- | --- | --- |
| Mobile homes | 0.1 | 50 | |
| Single-family houses | 0.15 | 105 | |
| Row houses | 0.3 | 180 | |
| Multiplexes (duplexes and fourplexes) | 0.4 | 220 | |
| Apartments | 0.8 | 400 | |
| Mid-rises | 1.2 | 540 | |
| High-rises | 2.0 | 840 | Steel-frame construction |
| Skyscrapers | 3.0 | 1200 | Reinforced concrete |

## The good

**Housing is province-local**, like electricity: it has its own supply, demand and price in every province, and it is
never carried, traded or tariffed. A house in one province does nothing for the next.

* Each person wants `housing_per_capita` (`income.csv`) a week, whether or not any stands there.
* Households budget for it **right after food**, before any other want.
* Homesteaders build their own and buy none.
* A shortage raises the price in that province, which is what makes building more pay. There is no other penalty yet
  for going without.

## Production methods

Every building subtype shares two choices:

* **Services:** wells and stoves (plain), piped water and drains, electric wiring.
* **Heating:** open hearths (plain), central heating (coal), gas heating (natural gas).

And each has a **layout** of its own: double-wide homes, planned suburbs, converted attics and basements, courtyard
plans, deep-lot flats, passenger lifts, express lifts, sky lobbies.

## At the start of a game

No list of the real world's homes is in the game yet, so provinces are given them **by size** (a stand-in,
`STAND-IN(housing-by-size)` in `moc-app/src/world.rs`). In 2016: mobile homes under 30,000 people, then single-family
houses, row houses (80,000+), apartments (200,000+), mid-rises (1 million+) and high-rises (3 million+). In 1836:
single-family houses, and row houses from 100,000. Each province gets as many as its people want. A save from before
housing is given homes the same way when loaded.

## Not done yet

* Homes take no land, so the denser building subtypes save nothing but the number of buildings.
* Going without repairs does a home no harm yet (`docs/materials.md`).
