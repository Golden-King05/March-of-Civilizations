# The buildings a 2016 campaign starts with

A modern-day campaign does not begin on an empty map. The world's dams, wind farms, solar parks, geothermal
fields, logging camps, fisheries, farms, mines, oil and gas wells, quarries and power stations are standing on
the first day, where they really are, belonging to whoever holds the province. They are ordinary buildings from then on: they hire, they work their product, and they can be
reset, split into groups, worked another way or demolished. The 1836 campaign still starts bare.

The table is `assets/economy/start_industry_2016.csv`, one row to a province, building and product (hex of
the province, building, good, count, ways of working, note). It is loaded with the economy tables
(`Catalogue::start_industry`, checked against the goods and ways of working, so a bad row stops the game
loading) and put up by `WorldMap::seed_industry` when a 2016 campaign begins. A save carries the buildings
in the usual way, so nothing is re-seeded on load.

## How it was made

`tools/build-start-industry.py` builds it from real data, and can be run again. It needs `locate-provinces`
(`cargo build --release -p moc-tools --bin locate-provinces`), which says which province a latitude and
longitude is in. The table is the game's afterwards: edit it by hand and the script is not needed.

### Power from the real plants

Every hydro, wind, solar and geothermal plant in the World Resources Institute's Global Power Plant
Database (v1.3, CC BY 4.0) goes to the province it stands in. A plant's share is what it generated in 2016,
as the database gives it, or its capacity at a typical capacity factor where it does not. A country's plants
are then scaled to its real 2016 generation (Our World in Data's energy dataset, CC BY 4.0), because the
database is short of some countries' plants and long on others.

One unit of the game's electricity is about **eight megawatts of average output** (it is what makes a
reactor's 150 a week come to a gigawatt, and what a million people use at home, about twelve units, come to
a hundred megawatts). So a hydropower plant, which makes 40 units, stands for 320 average megawatts: a big
dam, 700 or so installed. A wind farm stands for 192, a solar park for 128 and a geothermal plant for 240.
A country's buildings add up to its generation, and the biggest provinces get the most: the world comes to
about 1,430 hydropower plants, 570 wind farms, 290 solar parks and 30 geothermal ones. Itaipú, the Three
Gorges, Grand Coulee and Churchill Falls are all in it, which a test checks.

Two limits keep a plant from landing where it could not work: a province holds no more plants than half its
people could staff (700 jobs each), and geothermal is held to the size of the field under it.

### Logging from the real harvest

The FAO's roundwood production for 2016 (FAOSTAT Forestry, CC BY-NC-SA 3.0 IGO: timber and firewood) is set
against each country's forest (World Bank, CC BY 4.0), so a country that fells hard for the forest it has
(India, Brazil, the United States) gets more camps for each slot of forest than one that does not (Russia,
Canada). The world's average is about one camp for every twelve slots of forest (slots and camps are a quarter of what they were: see below). They go to the provinces with forest
to cut, weighted towards the ones with people near them, and limited to what a province's forest carries
without being worn below two fifths of itself (docs/renewable-stocks.md) and to what its people could staff.

How the camps work follows the country's income: from ten thousand dollars a head, chainsaws and
regenerative forestry (a third of the wood and a forest that never runs out); below that, axes and saws and
semi-harvesting. About 6,000 camps in all.

### Fishing and farming

**Fisheries** are the FAO's capture fishery production in 2016 (tonnes, by country, from Our World in Data),
one fishery to about 12,000 tonnes a year: the world's 80 million tonnes come to 6,700, on the coast of the
provinces that have any (the map's 10,900 slots of coast), as many as their people could staff.

**Fields** are the FAO's area harvested in 2016 (FAOSTAT crops, CC BY-NC-SA 3.0 IGO), crop by crop, for the 32
crops the game has (sorghum is millet and sweet potatoes are potatoes), one field to 10,000 hectares. The
world's 1.25 billion hectares come to about 125,000 fields on the 188,000 slots of farmland the map has. Each
country's fields are the real mix of its crops, placed in the provinces whose climate grows them, most where
there is most farmland, and no more than a province's farmland or its people can hold. A country whose real
farming is bigger than its land is filled to what its land can take, in the real proportions. Tea is not
grown in Saudi Arabia and wheat is in Kansas.

### Mines, wells and quarries

How much of the world's deposits are worked is set so that the people they employ come to about the real
world's, and each country's share of that is its real one:

| What | In proportion to | Of the world's deposits |
| --- | --- | --- |
| Coal | coal produced (Our World in Data / Energy Institute) | a quarter |
| Oil and gas wells | oil and gas produced | a half |
| Metals and minerals | mineral rents, % of GDP x GDP (World Bank) | seven per cent (of the deposits before the headroom below was added) |
| Quarries | national income (World Bank) | three per cent |
| Uranium | uranium mined in 2016 (World Nuclear Association) | a half |

They stand on deposits in `province_deposits.csv`, as many as the deposit's size, and by the way it can be
got at (surface or shaft; iron, copper and bauxite are open pits where it is left open). A mine does not wait
for a town: a deposit in a province with anybody at all can have one, and the game moves people to the work.
Every mine is worked the plain way.

### Smelters

A mine digs ore, and a smelter makes the metal from it (`docs/ores-and-smelting.md`). Each country smelts what its
own mines dig, one smelter to what a building makes of the ore in a week: about 1,000 in all, six in ten of them for
iron. They stand beside the mines, except cobalt and lithium, which draw electricity and stand beside a power plant.

### Dry docks

Every fishery needs boats each week, so each country with fisheries has dry docks beside them (`docs/trade-and-ports.md`),
a fifth more than the week's boats need. Countries with a middle income or better that mine iron and a fuel fish from
trawlers (diesel where they mine oil, steam on coal otherwise), with docks that build metal ships; everyone else from
wooden boats.

### The plants that burn what they dig

The real coal, gas and oil plants and reactors of the Global Power Plant Database, scaled to each country's
real generation, as far as the country's own mines can feed them: a coal plant takes 12 units of coal a week, a
gas plant 6, an oil plant 7.5, a reactor 1 of uranium, and half the fuel a country's mines make (nine tenths of
uranium) goes to its plants. **There is no trade between countries yet**, so a plant with no fuel of its own
would stand idle, and the table puts up none: Japan, Korea, France and Germany have the reactors and
the gas plants of the real world and no mines, so they start with none. That is the biggest difference from the
real 2016. A plant is fed by the mines of whoever holds the province it stands in.

A labour budget keeps every province honest: four in ten of its people at most can be in work, shared in the
order power, nuclear and fossil plants, mines and wells, logging, fishing, farming.

## How much each country makes

The same building makes more in one country than in another. `assets/economy/productivity_2016.csv`, built by
`tools/build-productivity.py`, gives a campaign that starts in 2016 or later:

- **a general figure for each country**: what a worker there produces (World Bank, output per person employed)
  against the world's, held between a third and three and a half times. The United States is at 3.1, Germany
  2.8, Brazil 0.9, China 0.7 and India 0.45.
- **a figure for each crop a country grows** on at least 5,000 hectares: its 2016 harvest per hectare (FAOSTAT)
  against the world's, held between 0.4 and 2.5 times. Fields use this one.

The figure scales what a building makes and what it uses to make it. Power plants, substations, pipelines,
ports, canals, freight depots and schools are the same everywhere. A country or crop with no figure is at 1, and
so is every campaign before 2016.

## What it does not do

- **No grid.** Electricity is made and used in one province unless substations join provinces (docs/electricity.md),
  and the table puts up no substations, so a dam's power serves its own province and a neighbour's lights
  stay off until somebody builds the wires.
- **No oil presses or pastures.** Oil presses, which need what the fields make brought to them, and the pastures
  that need butchers, are not seeded (smelters are, above). Schools, public works and substations, which
  are a government's to build, are not either. Hunting posts are not.
- **A fraction of the real fossil and nuclear fleet.** The game's mines make a unit a week and a coal plant eats
  twelve, so what a country digs feeds about a tenth of its real plants at best. The plants it does start with are
  fed.
- **A building is a big unit.** A power plant here employs seven hundred people and a camp up to twelve
  hundred, so a province with few people cannot take as many as the real world has there, and the
  country's total falls a little short where that happens.
- **The forest is an estimate** (docs/renewable-stocks.md), so where the camps go is too.

## Slots are a quarter of a thousand square kilometres

A field stands on a slot of farmland of 250 km² (a thousand, until a province had only a handful to build). A
hunting post stands on 1,250 km² of wilderness and a lumber camp on 625 km² of forest. Each of those buildings
is a quarter of what it was in jobs, managers and cost (`buildings.csv`), and a province has four times as many
to build. A hunting post and a lumber camp make a quarter as much too (`Building::slot_share`), so a country's
hunting and logging are what they were. A field and a pasture make as much as a whole one did
(`Building::output_share`), so each worker on the land grows four times as much: at a quarter the world grew a
fifth of the food it needed. `generate-resources` writes the pools.

## Headroom to mine more

The world starts with a small share of its deposits worked, and a game is for working more of them. There is no
trade yet, so a country can only smelt what it digs, and a country whose deposits could never yield what its own
people want could never have enough, however many mines it built. `tools/ensure-metal-deposits.py` tops up iron,
copper, zinc and bauxite (the metals metalware is made of) until every country's deposits could give twice what its
people ask for today if all were worked: about 5,500 deposits added to the 95,000 there were, in provinces that have
people to staff a mine, and none of them worked at the start. Nothing already placed is touched.

## Herds

The pastures are the FAO's live animals for 2016 (cattle, buffalo, sheep, goats, pigs, chickens, ducks, geese,
turkeys, camels and horses), one pasture to about 150,000 cattle or their equal in smaller animals: about 18,900 in all.
They go on open farmland first and then among the fields, as mixed farms do in China and India, no further than the
people there could staff. Where a country really keeps an animal its climate rules out (cattle and buffalo on the Nile,
hens in Arabia, pigs in West Africa), `assets/economy/herds_kept.csv` allows it on that country's farmed land, for the
start and for building more. `tools/build-start-herds.py` rebuilds them; run it after `tools/build-start-industry.py`.
