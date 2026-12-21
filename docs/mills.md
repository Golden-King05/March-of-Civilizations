# Mills: flour, yarn and cloth

Three buildings turn one good into another, as the oil press does. Each is **set to** one of the goods it makes the
way a field is set to a crop, so a flour mill set to rye is a rye mill; and each of those has its own **ways of
working** (`docs/production-modes.md`).

```text
grain, root ──► flour mill ──► flour                 (eaten)
wool, cotton, flax, silk, hemp, agave ──► spinning mill ──► yarn, thread, twine
yarn ──► textile mill ──► cloth                      (worn: the clothing need)
```

The data is `recipes.csv` (what each good is made from, and how much of it a unit of the input makes), `goods.csv`
(categories `flour`, `yarn` and `textile`), `buildings.csv`, `jobs.csv` and `modes.csv`.

## Flour mill

Ten flours, each from its own grain or root: wheat flour, rye flour, barley flour, oatmeal, cornmeal, rice flour,
millet flour, cassava flour, soy flour and potato flour. A unit of flour has a little more energy than a unit of the
grain, and less fibre (`nutrition.csv`), so people eat flour as they eat grain; the cheaper of the two takes the larger
share of the demand. A grain gives from two thirds to four fifths of its weight in flour; a root, being mostly water,
gives under a third.

## Spinning mill

Six yarns: wool yarn, cotton yarn, linen thread, silk thread, hemp yarn and sisal twine. Nothing in the game wears
yarn: it is woven into cloth, and the hemp yarn and the twine are what rope and string are made of when the game wants
them.

## Textile mill

Five cloths, each woven from its own yarn: wool cloth, cotton cloth, linen, silk cloth and hemp canvas. The clothing
need takes any of them besides the raw fibre it comes from (`needs.csv`), so a country that has no mills still clothes
itself in raw wool and cotton, and one that has them wears cloth where it is the cheaper way to meet the need.

## Ways of working

Every mill has two choices, each with a plain way of its own:

* **What turns the machinery**, the same for every good the mill makes: a quern, a spinning wheel or a hand loom; a
  water wheel; a steam engine; an electric motor; an automatic machine; a robotic mill. Each step makes more and
  needs fewer people, and costs fuel or electricity.
* **How the good itself is treated**, different for every good: nixtamalised corn, tempered wheat, parboiled rice, a
  pressed and flash-dried cassava; ginned cotton, scoured wool, retted flax, thrown silk; a dobby or Jacquard head, a
  bleached cotton, a fulled wool, a proofed canvas. Every good has at least two of its own, and they are offered for it
  alone.

Some ways make something else besides: a saw gin sells the cotton seed for its oil, and a solvent plant turns soybeans
into flour and cooking oil.

## Wanted only once it is made

Flours and cloths are wanted by households only once somebody makes or sells them in the country, so the ones nobody
makes do not draw demand away from the grain and the raw fibre (`docs/bakeries.md`, "Wanted only once it is made").

## Not done yet

* The 2016 start has none of these mills (nor oil presses): countries build them. The AI builds them.
* Nothing wears yarn or eats it; sisal twine, hemp yarn and the goods that need rope or string have no buyer yet.
* Bread, noodles and the like (the next step from flour) and synthetic fibres (from oil) do not exist yet.
