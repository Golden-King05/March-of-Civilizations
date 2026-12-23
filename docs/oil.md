# Oil and refining

Crude oil and natural gas come out of the ground at oil wells. Crude is of no use until a refinery has separated it;
natural gas is used as it comes and is not a refinery product.

## Refineries

A Refinery is one building whose building subtype says what it turns out: 10 units a week from 10 of crude
(`recipes.csv`, `outputs.csv`). It employs 400 and needs steel, brick and lumber to build.

| Product | From | Who buys it |
|---|---|---|
| Gasoline | Kerosene Refining | car, pickup and SUV depots; drivers (the motoring need); chainsaws, travelling hives |
| Diesel | Kerosene Refining | semi-truck depots, diesel shovels and trawlers |
| Kerosene | Kerosene Refining | lamps and heating |
| Heavy fuel oil | Kerosene Refining | oil-fired power plants and furnaces, motor ships, timber treatment |
| Lubricants | Kerosene Refining | every motor depot |
| Paraffin wax | Kerosene Refining | paraffin candles, canvas proofing |
| Petroleum jelly | Kerosene Refining | households (the salve need) |
| Bottled gas (LPG) | Oil Refining | cooking and heating |
| Jet fuel | Jet Engine | households who fly (the air travel need) |

Asphalt is left for roads.

Production methods, shared by every building subtype: batch stills (plain), fractionating columns (Oil Refining),
catalytic cracking (its technology of the same name) and computer-controlled units (Computer-Aided Design). Each step
makes more from each refinery with fewer people, and costs construction to put in.

## The 2016 start

A campaign opens with refineries by each country's real capacity that year, one for every 500,000 barrels a day, set
to a common mix (`seed_refineries` in `world.rs`; the figures are rounded and a stand-in). Countries without one buy
their fuel abroad. A 1836 start has none.

## Moving it

Inside a province nothing needs hauling. Out of it, crude, gas and fuels are freight like any other good
(`logistics.md`), unless a pipeline joins the two provinces (`pipelines.md`).
