# Goods review: what the game has, what 1836 and 2016 needed, what is missing

*Since this was written, four goods from the "raw goods the catalogue lacks" list have been added: **bananas** (a food
crop), **guano** (scraped from dry coasts and islands), **sand** (quarried almost everywhere) and **lithium** (dug as ore
and smelted on electricity like cobalt). Guano, sand and lithium have no buyer until the processing chain below exists. The first part of that chain now exists too:
three mills make flours, yarns and cloths (`docs/mills.md`). Lumber and steel now exist too (`docs/materials.md`).*

A read of `assets/economy/` (goods, needs, nutrition, recipes, buildings) against the two start dates. Figures about the
real world are rounded from general knowledge, not looked up; treat them as the order of magnitude, not as data to copy.

## What the game has

* **190 goods in 25 categories.** 36 hunted species, 20 livestock, 7 grains, 13 produce, 16 metals plus 9 ores, 7 stones,
  9 minerals, 5 fuels, and a handful of energy, education, ship and trade goods that are really services or capacities.
* **What people consume** (`needs.csv`, `diet.csv`): *food* (the diet model: energy, carbs, protein, fats, fibre, from 37
  nutrition rows), *clothing* (raw wool, cotton, flax, hemp, leather, silk, furs, feathers), *heating* (coal, peat, wood,
  oil, gas), *lighting* (tallow, wax, whale oil, cooking oil, linseed oil, oil, electricity), *luxuries* (tea, coffee,
  cacao, tobacco, tulips, musk, ivory, gems, diamonds, silver, gold, marble), *metalware* (raw iron, copper, zinc,
  aluminium), and two top-tier wants (pleasure craft, yachts).
* **What is made from other goods** (`recipes.csv`, `buildings.csv`): six oils pressed from crops; metals smelted from
  ores; aluminium from bauxite; wooden and metal ships; electricity from fuels. Nothing else. There is **no factory,
  mill, bakery, brewery, refinery, textile works or workshop**; of the 20 building types only the oil press, smelter, dry
  dock and the power plants turn goods into other goods.

## The shape of the gap

**105 of the 190 goods have no consumer at all**: they are not in a need, a nutrition row or a recipe. Some are fine
(animals are sources of meat, milk and wool; extinct species; services). The ones that are real dead ends, already
extracted by quarries, mines and fields and then sold to nobody:

| Dead end | Examples |
|---|---|
| Stone and earth | limestone, stone, clay, gravel, slate, granite (the 2016 start industry alone has about 3,500 quarry lines for stone and limestone) |
| Chemical minerals | salt, sulphur, saltpetre, phosphates, potash, graphite, asbestos |
| Metals | tin, lead, nickel, mercury, tungsten, chromium, manganese, cobalt |
| Crops | rubber, indigo, agave, opium poppies |
| Oils | olive, palm, coconut, sunflower and soybean oil (they only count once they become *cooking oil*) |

That is the whole finding: the game models getting things out of the ground and off the land, and eating, wearing and
burning them nearly raw. The middle of the economy, which is where 1836 and 2016 both live, is empty. The tech tree
knows it (it has 103 industry techs) but most have nothing to act on: `mechanised_textiles` (1836), `gas_lighting`,
`superphosphates`, `portland_cement`, `vulcanised_rubber`, `bessemer_process`, `kerosene_refining`, `industrial_canning`,
`synthetic_dyes`, `automobile`, `haber_process`, `bakelite_plastics`, `synthetic_rubber`, `integrated_circuit`,
`lithium_ion_batteries`, `smartphones`, `electric_vehicles` all research into nothing yet.

## What mattered in 1836

Most people were farmers and ate bread, potatoes, rice or millet; spent most of what they earned on food, then on
cloth and on keeping warm, and very little else. The things that moved the world's trade and its states:

1. **Cotton cloth and the whole textile chain** (spinning, weaving, finishing; wool, linen and silk beside it). The
   mills of Lancashire were the Industrial Revolution, and cloth was roughly two-fifths to a half of British exports.
2. **Flour, bread and the grain trade; sugar; salt and preserved food.** Milling and baking were the biggest employers
   in food, refined sugar was the Atlantic world's economy, and salt preserved fish and meat for everyone.
3. **Alcohol**: beer, wine, spirits, rum. A large share of food-grain and sugar went to drink, and excise on it paid for
   states.
4. **Building materials**: bricks, lime, sawn timber, glass, nails. Housing was the largest thing most people paid for.
5. **Iron and its goods**: pig and bar iron, rails and locomotives beginning, tools, hardware, cannon and muskets (the
   saltpetre, sulphur and charcoal behind gunpowder are in the game and unused).
6. **Naval stores and rope**: sailcloth, cordage (hemp is in the game and unused), tar and pitch. No sailing fleet
   moves without them, and the game has wooden ships.
7. **Paper and print** (newspapers, books, official forms) and **soap and candles**.
8. **Drugs and dyes**: opium (poppies: a war was fought over it), quinine (the thing that let Europeans live in the
   tropics), indigo (unused), cochineal, madder, logwood.
9. **Spices**: pepper, cloves, nutmeg, cinnamon. The Dutch East Indies and a good part of the old trade world ran on them.

## What mattered in 2016

Most people are urban, eat processed food, and spend on housing, transport, health and communication more than on
cloth or heat. What moves the world's trade and its states:

1. **Refined fuels**: petrol, diesel, jet fuel, LPG. Transport is about three-fifths of oil use; the game burns crude oil
   for heat. And the **transport need itself**: roughly 90 million cars a year, plus trucks, aircraft and ships.
2. **Steel and cement**: about 1.6 billion tonnes of steel and 4 billion of cement a year, with sand and gravel behind
   them. Manganese goes into steel, nickel and chromium into stainless, zinc into galvanising: all unused now.
3. **Fertiliser**: Haber–Bosch nitrogen, phosphate, potash. Roughly half the world's people are fed on it, and the
   inputs (phosphates, potash, gas) are in the game doing nothing.
4. **Plastics, petrochemicals and synthetic fibre**: polyester is more than half of all fibre made; the clothing need
   is cotton and wool only.
5. **Processed food and drink**: flour and bread, refined sugar, packaged food, soft drinks and bottled water, beer,
   wine, spirits, cigarettes. The vegetable oils exist but dairy, meat and grain are eaten as raw produce.
6. **Medicine**: about a tenth of world output is health. Today `medicine.csv` is only a research-year table.
7. **Machinery, electronics and appliances**: engines, tools, computers, phones, fridges and washing machines. The
   semiconductor chain needs silicon.
8. **Batteries and critical minerals**: lithium, graphite (in the game), cobalt (in), nickel (in), manganese (in), rare
   earths, copper; lead (most of it goes into car batteries; in, unused).
9. **Paper, packaging and timber products**, **glass**, **tyres** (rubber, in the game, unused).
10. **Services as goods**: health, transport, telecoms and the internet. Education is already one.

## What is missing, ranked

Ranked by how much of a start date's consumption and trade it carries, then by how many already-extracted goods it gives
a use to. The first group fixes both dates.

### Both dates (do these first)

| # | Missing | Why now | Uses what the game already digs or grows |
|---|---|---|---|
| 1 | **Textiles**: yarn, cotton cloth, wool cloth, linen, silk fabric, then **clothing** (and boots from leather) | The one manufactured good of 1836 and still 2016's largest consumer category after food and housing. Gives `mechanised_textiles`, `water_frame` something to do | cotton, wool, flax, hemp, silk, leather, indigo |
| 2 | **Flour, bread, refined sugar, butter and cheese, preserved meat and fish (salted, cured, canned)** | Food is most of what people buy at 1836 and a large part of 2016; processing is where the jobs and the trade in sugar and flour are | grains, sugarcane, sugar beets, milk, meat, fish, salt |
| 3 | **Building materials**: bricks, lime and cement, sawn timber, glass, and a **housing/shelter need** | The largest household cost at both dates; `portland_cement` and `reinforced_concrete` have nothing to make | stone, limestone, clay, gravel, slate, granite, wood |
| 4 | **Iron and steel products**: bar iron, steel (from 1856), rails, tools, hardware, **machinery** | Every other industry is built from these; `metalware` is raw metal today | iron, copper, zinc, tin, lead, coal |
| 5 | **Alcohol and tobacco products**: beer, wine, spirits, cigars and cigarettes | A big share of grain, grape and sugar use and of state revenue at both dates | barley, grapes, sugar, tobacco, hops (missing) |
| 6 | **Fertiliser**: guano and nitrate (1840s on), superphosphate (1842), ammonia (1909) | Decides yields, so decides food and population; `superphosphates` and `haber_process` are in the tree | phosphates, potash, saltpetre, natural gas |
| 7 | **Paper, print and packaging** | Literacy, government, commerce; at 2016 a major timber and packaging use | wood, rags (flax, hemp, cotton) |
| 8 | **Medicine** as a good: quinine and opium products, later pharmaceuticals | A death-rate lever at both dates; opium is the best-known trade good with no use here | poppies, bark (cinchona missing), chemicals |

### 1836 only

| Missing | Why |
|---|---|
| **Naval stores**: sailcloth, cordage, tar and pitch | Wooden ships need them; hemp and agave are wasted otherwise |
| **Gunpowder, muskets, cannon** | Armies of the day; the game already digs saltpetre and sulphur and has `flintlock_musket`, `percussion_cap`, `shell_guns` |
| **Candles, soap, coal gas** | Light and cleanliness; the lighting need is raw tallow and oil now. `gas_lighting` 1840 |
| **Dyes**: cochineal, madder, logwood | The colour trade until `synthetic_dyes` (1870) |
| **Draught and carriage**: horses and fodder as a transport service | The era's engine; oats are described as fuel but nothing runs on them |

### 2016 only

| Missing | Why |
|---|---|
| **Refined fuels and a transport need** (petrol, diesel, jet fuel, LPG; cars, trucks, aircraft) | The largest end use of oil, and a great deal of 2016 trade |
| **Plastics, petrochemicals, synthetic fibre and rubber** | `bakelite_plastics`, `synthetic_polymers`, `petrochemicals`, `synthetic_rubber` have no output |
| **Electronics and appliances**: chips, phones, computers, fridges and machines | `transistor` to `smartphones` have no output |
| **Batteries and critical minerals**: lithium, rare earths, silicon, titanium, manganese use | `lithium_ion_batteries`, `electric_vehicles`, `solar`, `renewable_power` |
| **Processed and packaged food, soft drinks, bottled water** | Most of what 2016 households actually buy |
| **Health, transport and telecoms services** | Health is a tenth of output; the tech tree already has `world_wide_web`, `mobile_telephony`, `universal_broadband` |

### Raw goods the catalogue lacks

Primary goods with real weight at one or both dates that do not exist as goods at all:

* **Staple food crops**: sorghum, bananas and plantains, sweet potatoes, yams, taro, peanuts, chickpeas and peas,
  cabbages, onions and tomatoes (vegetables as a group), citrus, apples and other orchard fruit, dates and figs, hops.
  Sorghum, bananas, sweet potatoes and peanuts feed hundreds of millions in Africa, Asia and Oceania, so the diet model
  is missing a lot of what a person there actually eats. Rapeseed (canola) is a major 2016 oil crop.
* **Spices**: pepper, cloves, nutmeg, cinnamon, ginger, vanilla. A whole trade world of 1836.
* **Industrial crops**: jute (Bengal's sacking), cinchona (quinine), cochineal and madder, copra is in but peanuts and
  rapeseed are not, shellac, camphor, gum.
* **Timber kinds and forest goods**: hardwoods (teak, mahogany), pine tar and pitch, cork.
* **Minerals**: guano and nitrate (Peru and Chile, from the 1840s), sand, lithium, silicon, titanium, rare earths,
  platinum, vanadium, gypsum.
* **Luxuries**: pearls, amber, coral, spices, wine (as a product of grapes), spirits.

## A way to build it, smallest steps first

The ordering that gives the most for the least new machinery:

1. **Reuse the oil press pattern**: one *workshop* building type with modes (as the smelter has), so each processed good is
   a recipe row plus a good, not a new screen. Flour (mill), cloth (textile mill), bricks and cement (kiln), beer and
   spirits (brewery), paper (paper mill), all as recipes of a few building kinds.
2. **Give the dead ends a use first** (stone, clay, limestone, salt, tin, lead, nickel, manganese, phosphates, potash,
   saltpetre, sulphur, rubber, indigo, hemp, poppies): about 25 goods that are already extracted by thousands of
   existing quarries and mines and would start to matter the moment a recipe asks for them.
3. **Change `clothing`, `metalware`, `lighting`, `heating` to ask for the processed good**, with the raw good still
   satisfying it as the cheap, poor substitute; the existing substitution rule (split inversely by price) already does
   that, so history comes out right (a poor household wears homespun, a middle class one cloth).
4. **Add two needs the model lacks**: *shelter* (bricks, timber, cement, glass) and, from the 1880s on, *transport*
   (fuel, vehicles). Use the tier columns so they bind only where they should.
5. **Add the missing staples** (sorghum, bananas, sweet potatoes, peanuts, vegetables, fruit) with nutrition rows. This
   changes real populations' diets and the climate-crop table more than any manufacturing does, so it deserves its own
   pass with the `climate_crops.csv` and `nutrition.csv` owners in mind.
6. **Keep each step dated** with `from_year` / `until_year` and the tech `requires` column: 1836 gets the textile mill,
   flour mill, brickworks, brewery and iron works; 2016 gets the refinery, steelworks, cement works, chemical works,
   assembly plant and electronics plant; both are one tree.

This review changes no data. Each step above is a separate pass.
