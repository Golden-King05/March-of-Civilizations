# Bakeries and bread

Flour (`docs/mills.md`) becomes bread in a **bakery**, and what makes the dough rise is made in a **yeast plant** or a
**culture house**. A bakery is one building that comes in *types*: a neighbourhood bakery or an industrial bakery.

```text
barley ──► yeast plant ──► yeast ───────────────┐
wheat flour ──► culture house ──► sourdough starter ─┤ (a little for every loaf)
flour ──────────────────────────────────────────────► bakery (neighbourhood or industrial) ──► bread
```

## The breads

Nine breads, each baked from one flour, and each with a **sourdough** counterpart raised with a starter instead of
yeast: 18 goods in all. Loaf bread (the American sandwich loaf), baguette, croissant and flatbread (pita, naan, chapati)
from wheat flour; rye bread; cornbread from cornmeal; barley bread; oat bread from oatmeal; and millet flatbread. A
building is set to one bread, the way a field is set to a crop.

A bread is **more nourishing a unit than the flour, and the flour more than the grain** (`nutrition.csv`: wheat 10,
wheat flour 11, a loaf 13; a croissant, with its butter, 17). A sourdough counterpart carries the same energy with a
little more protein and fibre and a little less starch, because a long rise breaks the grain down. A unit of bread
needs rather less than a unit of flour: dough takes up water, so a bakery gets 1.1 to 1.25 of bread from a unit of flour.

## The leaven

What a furnace burns, in `recipes.csv`'s energy columns, is here what raises the dough. Every bread uses a little yeast
for each loaf, and every sourdough bread a little starter, so a bakery with no yeast or starter cannot bake. Yeast is
grown by a **yeast plant** from barley; a sourdough starter is kept by a **culture house** from wheat flour. Neither needs
a technology: the brewer's barm and the crock by the hearth were both there in 1836.

## Types of bakery

A bakery is a single building, and what **type** of bakery it is is one of its ways of working, the way an oil press is
one building set to different oils. The **neighbourhood bakery** is the plain way: a baker, a few journeymen and an
oven, bread for the street and the ones beside it. The **industrial bakery** wants the assembly line and is the same
building worked as a bread factory: four times the bread with twice the people, and it eats four times the flour and
the leaven (and some electricity and iron to keep the plant going). Two more steps follow, the continuous-line
and the computer-controlled plant, at about five and a half and seven times the bread.

*The game's market is national*: a good has one price in a country wherever it was made. So the difference in reach, a
bakery for a neighbourhood and a factory for the whole country, is shown by scale and by what each wants, and not by
where its bread may be sold. A local market for goods that do not travel (as electricity does not) would make it
real, and is not built. One cost is also shared: a factory costs what a neighbourhood bakery does to build, because
a building has one price.

## Ways of working

Every bakery has three choices, each with a plain way of its own:

* **What heats and works the dough**, the same for every bread: a wood-fired brick oven, coal ovens with mechanical
  kneaders, gas ovens, electric mixers and ovens, automated lines, a robotic bakery.
* **The type of bakery**, the same for every bread: neighbourhood, industrial, continuous-line, computer-controlled.
* **How the bread is made**, each its own: slicing and wrapping and continuous mixing for a loaf; mechanical dividers
  and steam-injected deck ovens for a baguette; lamination sheeters and deep-frozen dough for a croissant; conveyor
  ovens and roll sheeters for a flatbread; and so on. Every bread, sourdough or not, has two of its own.

A **yeast plant** has a ladder of its own (open vats, aerated fermenters, centrifuge and press, continuous fermentation)
and ways of feeding the yeast (molasses of cane or beet, instant dry yeast). A **culture house** has warmed rooms,
thermostats and controlled fermenters, and a rye culture and freeze-dried cultures for the starter.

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
