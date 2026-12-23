# Food Works

One building that turns crops into food. Its building subtype says what it takes in; the first are the **sugar mills**,
and all of them make the same good: **sugar**.

| Building subtype | Crop | Sugar per unit | Needs |
| --- | --- | --- | --- |
| Cane sugar mill | sugarcane | 0.3 | |
| Beet sugar mill | sugar beets | 0.4, burning coal | |
| Corn syrup works | corn | 0.9 | Organic chemistry |
| Coconut sugar works | coconuts | 0.6 | |
| Agave syrup works | agave | 0.3 | |

## Production methods

* **Power:** by hand and animal (plain), water and wind, steam, electric drives, and a personal one for cane (roller
  tandems) and beet (diffusion batteries).
* **Boiling:** open pans (plain), vacuum pans, multiple-effect evaporators, centrifugals, and enzyme conversion for corn.

## Sugar

Sugar is food, nearly all energy. Like flour and bread it is **wanted only once made**. It feeds a little more than the
crop it came from. Cane and beets are still eaten as they are grown too.

## Cannery

| Building subtype | From | Makes per unit |
| --- | --- | --- |
| Canned meat | meat | 0.9 |
| Canned fish | fish | 0.9 |
| Canned beans | beans | 2 |
| Condensed milk | milk | 0.45 |

All burn a little wood. Production methods: the cans (glass jars, plain; hand-soldered tin cans; machine-made cans;
aluminium cans), the cooking (open kettles, plain; steam retorts; continuous cookers) and the seasoning (salted and
brined).

## Creamery

One building, set up like the bakery: its building subtypes are **farmhouse** and **factory**, and what it makes is
butter or a cheese, changed quickly. A factory makes five times what a farmhouse does, out of five times the milk, and
needs the Compound Steam Engine.

| Kind | Cheeses | Milk per unit (farmhouse) |
| --- | --- | --- |
| Fresh | mozzarella, cream cheese, paneer; *buffalo mozzarella, burrata* | 3.3 |
| Soft | brie, feta, white cheese; *camembert, chevre, epoisses* | 4.2 |
| Firm | cheddar, gouda, blue; *roquefort, gorgonzola, taleggio* | 5 |
| Hard and long aged | Swiss; *Parmigiano Reggiano, comte, pecorino romano* | 6.3 |

The ones in *italics*, and Parmigiano Reggiano, are the **fine cheeses**: they take more milk, and households from the sixth income
tier up also buy them for pleasure. With expanded goods each cheese takes its traditional milk (sheep's for feta,
roquefort and pecorino, goat's for chevre, buffalo's for buffalo mozzarella, cow's for most; paneer any).

Production methods: by hand (plain), water-powered, cream separators and continuous lines in a farmhouse; open vats
(plain), steam-heated vats, mechanised lines and automated dairies in a factory; and salting.

## Cheeses of one place

Some cheeses can only be made where they come from, from the milk there (`protected.csv`). A herd of the right animal
in the area gives a **marked milk** besides its ordinary milk; the creamery takes both, can only be built in the area,
and the marked milk is never traded abroad. The area may keep that animal even where the climate rules would not
(Campania's water buffalo).

| Cheese | Area | Animal |
| --- | --- | --- |
| Parmigiano Reggiano | Emilia-Romagna | cattle |
| Roquefort | Occitanie | sheep |
| Comté | Doubs and Jura | cattle |
| Époisses | Côte-d'Or, Yonne, Haute-Marne | cattle |
| Gorgonzola | Piedmont and Lombardy | cattle |
| Taleggio | Lombardy | cattle |
| Pecorino Romano | Lazio, Sardinia, Tuscany | sheep |
| Buffalo mozzarella | Campania and Lazio | water buffalo |
| Feta | Greece | sheep |

The rest (cheddar, camembert, brie, white cheese and so on) are made anywhere, as they are in life. **White cheese** is
the plain brined kind of Turkey, Egypt and Iran, from cow's milk.

**American cheese** and **artificial parmesan** come only out of factory creameries. They stretch the milk further and
wait on Bacteriology and Synthetic Polymers.

## Salt

Every household wants **salt**, and nothing else answers for it. It is a need of its own, apart from the salt that
preserves butter and cans.

## At the start of 2016

The 2016 start has each country's real herds (FAO live animals, one pasture to about 150,000 cattle or their equal;
`tools/build-start-herds.py`). Dairy countries are given their creameries among them, in the regions the cheese is from:
Wisconsin and Somerset cheddar, white cheese in Turkey, Egypt and Iran, Camembert in Calvados, Roquefort in Aveyron, Parmigiano Reggiano in Emilia-Romagna and
so on, with more animals where a region's own are too few (`STAND-IN(dairies-by-cheese)` in `moc-app/src/world.rs`). A
canned-meat cannery stands for every 100 cattle pastures and a fish cannery for every 20 fisheries. Salt works stand on
each country's real salt deposits, as many as its people want (`STAND-IN(salt-by-people)`).

## Expanded goods

With expanded goods, meat, milk and wool are sold only as their kinds (beef, goat milk, merino). A works that takes one
of them takes whichever kinds there are.
