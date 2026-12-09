# The buildings a 2016 campaign starts with

A modern-day campaign does not begin on an empty map. The world's dams, wind farms, solar parks, geothermal
fields and logging camps are standing on the first day, where they really are, belonging to whoever holds
the province. They are ordinary buildings from then on: they hire, they work their product, and they can be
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
Canada). The world's average is one camp for every ten slots of forest. They go to the provinces with forest
to cut, weighted towards the ones with people near them, and limited to what a province's forest carries
without being worn below two fifths of itself (docs/renewable-stocks.md) and to what its people could staff.

How the camps work follows the country's income: from ten thousand dollars a head, chainsaws and
regenerative forestry (a third of the wood and a forest that never runs out); below that, axes and saws and
semi-harvesting. About 1,500 camps in all.

## What it does not do

- **No grid.** Electricity is made and used in one province unless substations join provinces (docs/electricity.md),
  and the table puts up no substations, so a dam's power serves its own province and a neighbour's lights
  stay off until somebody builds the wires. Building the real grids is the next step.
- **Only the industries that need nothing but land and labour.** Coal, gas and oil plants, reactors,
  smelters and presses need coal, gas, uranium and ore brought to them, and the mines and wells to dig
  them; none of that is in the table yet, so none of those plants is either. Fields, fisheries, mines and
  quarries are not seeded either.
- **A building is a big unit.** A power plant here employs seven hundred people and a camp up to twelve
  hundred, so a province with few people cannot take as many as the real world has there, and the
  country's total falls a little short where that happens.
- **The forest is an estimate** (docs/renewable-stocks.md), so where the camps go is too.
