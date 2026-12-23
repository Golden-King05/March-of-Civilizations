# Pipelines

A pipeline takes a liquid or a gas from one of a country's provinces to another without it being hauled. Inside a
province nothing needs hauling anyway (`logistics.md`); a line is for getting a great deal of something a long way.

## The lines

Pipeline is one building, and its building subtype says which line it is (`pipelines.csv` says what each carries):

| Building subtype | Carries | Needs | Per section |
|---|---|---|---|
| Crude Oil Pipeline | crude oil | Petroleum Drilling | 300 GSC |
| Natural Gas Pipeline | natural gas | Natural Gas Pipelines | 350 GSC |
| Fuel Pipeline | gasoline, diesel, jet fuel, kerosene, bottled gas, heavy fuel oil | Oil Refining | 350 GSC |

There is no water or milk line yet: water is not a good in the game. A new line is a row in `goods.csv` (at the end of
the file), one in `extraction.csv` and one in `pipelines.csv`.

## Laying one

In a province's Buildings tab, open Pipeline, pick which line, press **Lay to another province…** and click that
province on the map. Escape or Cancel gives up.

- Both ends have to be your own, and there has to be a way between them over your own land. The line takes the
  shortest such way. It cannot cross water or another country yet.
- It is put up in **sections of about 200 km**, each an ordinary construction job in the province it starts from, with
  3 steel a section. All of it is paid for when it is laid.
- It carries nothing until every section stands. Each section employs a few people and earns nothing.

## What it does

Once it stands, what it carries goes both ways between the two provinces at no cost: no delivery charge on the price
at the far end, and no work for the freight depots. Places near the far end are hauled to from there. There is no limit
to how much a line carries.

A line stops if any province on its way passes to another country, and starts again if it comes back. **Remove** takes
a line up: nothing is refunded.

## On the map

A crude line is drawn solid, a gas line dashed and a fuel line dotted. A line that carries nothing is faint and thin.

## Not yet

Other countries do not lay pipelines, and no start date opens with any.

## In the code

`moc-core/src/pipeline.rs` (which lines stand and carry), `delivery.rs` (`set_pipes`, `FreightMap::path`),
`GameState::pipelines` (saved with the game), `session.rs` (`begin_pipeline`, `place_pipeline`, `remove_pipeline`),
`pipeline_lines.rs` (the map).
