# Bakeries and bread

Flour (`docs/mills.md`) becomes bread in a **bakery**, one building with two building subtypes, **neighbourhood** and
**industrial** (`docs/building-subtypes.md`), and what makes the dough rise is
made in the **Leaven Works**, one building with two building subtypes: **yeast** and **sourdough starter**.

```text
barley ──► leaven works (yeast) ──► yeast ─────────────────────┐
wheat flour ──► leaven works (starter) ──► sourdough starter ──┤ (a little for every loaf)
flour ──────────────────────────────────────────────► bakery or industrial bakery ──► bread
```

## The breads

Nine breads, each baked from one flour, and each with a **sourdough** counterpart raised with a starter instead of
yeast: 18 goods in all. Loaf bread (the American sandwich loaf), baguette, croissant and flatbread (pita, naan, chapati)
from wheat flour; rye bread; cornbread from cornmeal; barley bread; oat bread from oatmeal; and millet flatbread. A
bakery bakes one bread, and changing bread is quick.

A bread is **more nourishing a unit than the flour, and the flour more than the grain** (`nutrition.csv`: wheat 10,
wheat flour 11, a loaf 13; a croissant, with its butter, 17). A sourdough counterpart carries the same energy with a
little more protein and fibre and a little less starch, because a long rise breaks the grain down. A unit of bread
needs rather less than a unit of flour: dough takes up water, so a bakery gets 1.1 to 1.25 of bread from a unit of flour.

## The leaven

What a furnace burns, in `recipes.csv`'s energy columns, is here what raises the dough. Every bread uses a little yeast
for each loaf, and every sourdough bread a little starter, so a bakery with no yeast or starter cannot bake. Yeast is
grown from barley and a sourdough starter is kept on wheat flour, each as a building subtype of the Leaven Works. Neither needs
a technology: the brewer's barm and the crock by the hearth were both there in 1836.

## Neighbourhood and industrial

A **neighbourhood** bakery is cheap and employs a few hundred people, and bakes for its province and the ones beside it.
An **industrial** bakery is the bread factory: it wants the assembly line, costs eight times as much, and makes five times
the bread with the people (`outputs.csv`), so it is far more productive per worker and eats five times the flour and the
leaven.

*The game's market is national*: a good has one price in a country wherever it was made. So the difference in reach, a
bakery for a neighbourhood and a factory for the whole country, is shown by scale and cost and by what each wants, and
not by where its bread may be sold. A local market for goods that do not travel (as electricity does not) would make
it real, and is not built.

## Ways of working

Every bakery has two choices, each with a plain way of its own:

* **What heats and works the dough**, the same for every bread: a wood-fired brick oven, coal ovens with mechanical
  kneaders, gas ovens, electric mixers and ovens, automated lines, a robotic bakery. The industrial bakery's ladder
  is the factory's: batch ovens, tunnel ovens, continuous mixing and proving, computer-controlled lines, robotic lines.
* **How the bread is made**, each its own: slicing and wrapping and continuous mixing for a loaf; mechanical dividers
  and steam-injected deck ovens for a baguette; lamination sheeters and deep-frozen dough for a croissant; conveyor
  ovens and roll sheeters for a flatbread; and so on. Every bread, sourdough or not, has two of its own in each kind
  of bakery.

The **Leaven Works** is one building: a yeast one costs more to build than a starter one, and switching between them
takes construction like any change of building subtype. They share only the plain ways; yeast has aerated
fermenters, the centrifuge and press and continuous fermentation, with molasses feeds and instant dry yeast, and a
starter has warmed rooms, thermostats and controlled fermenters, with a rye culture and freeze-dried cultures.

## Wanted only once it is made

Flours, breads and cloths (`goods.csv` categories `flour`, `bread` and `textile`) are *made to order*: a household counts
one among its choices only once it has been made or sold in the country (`Catalogue::is_made_to_order`,
`Market::not_yet_made`). Before that, the 28 flours and breads nobody makes would take most of what a household
spends on food and leave the wheat unsold. A flour or bread that has once had a price stays wanted, so a mill that
stops does not make the demand vanish with it. Other goods nobody makes keep the behaviour they had.

## Not done yet

* The 2016 start has none of these buildings (nor oil presses and mills): countries build them. The AI builds them.
* Bread is a food and so is wanted like any other once it is made; it competes with the flour and the grain for the same
  demand. Nothing makes bread of rice or cassava or potato yet.
* Noodles, pasta, cakes and biscuits, and the butter a croissant should use, do not exist yet.
