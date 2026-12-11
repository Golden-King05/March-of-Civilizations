# Ores and smelting

A mine does not dig a metal: it digs **ore**. The metal is made from the ore by a **smelter** set to that metal, which
burns fuel to do it.

```text
iron mine   ──► iron ore   ──► smelter set to iron   ──► iron
(a deposit)    (raw, sold)     (coal burned against it)   (what everything else uses)
```

## What was changed

- A mine is still set to the deposit, `iron`, `copper`, `gold`... The ore it digs is a good of its own: `iron_ore`,
  `copper_ore`, `tin_ore`, `lead_ore`, `zinc_ore`, `nickel_ore`, `gold_ore`, `silver_ore` and `cobalt_ore`
  (`outputs.csv`: a mine set to a metal makes its ore).
- A smelter is set to the metal, as an oil press is set to an oil (`recipes.csv`). What it makes is the metal, and it
  eats the ore and burns a fuel to do it. Nobody can use the ore for anything else: the metal is what the metalware
  people buy and what the mines' carts and shovels are made of.
- **Cobalt** is new: a good, mined from the nickel and copper belts (Katanga holds most of it), with deposits placed
  at sixteen real places, and a smelter that runs on electricity.
- Bauxite was already a raw ore for aluminium; it is the same idea and is unchanged. Diamonds and gemstones are
  dug and kept as they are. Gems will get their own cutting and polishing later.
- The metals that are not smelted yet (manganese, chromium, tungsten, mercury, uranium and thorium) are dug and used
  as they are.

## How hard a metal is to win

Every metal has the same two numbers, written in `recipes.csv` and nothing else:

| Metal | Metal from a unit of ore | Burns, for each unit of metal | Waits for |
| --- | --- | --- | --- |
| Iron | 0.6 | 0.9 coal | |
| Copper | 0.35 | 1.2 coal | |
| Tin | 0.4 | 0.7 coal | |
| Lead | 0.55 | 0.5 coal | |
| Zinc | 0.5 | 1.0 coal | |
| Nickel | 0.3 | 1.5 coal | The Periodic Table |
| Gold | 0.2 | 0.4 coal | |
| Silver | 0.25 | 0.4 coal | |
| Cobalt | 0.25 | 6 electricity (nearly 2.5 of coal) | Electric Power Grid |
| Aluminium | 0.22 (of bauxite) | 12 electricity (nearly 5 of coal) | Hall-Héroult Process |

The ore is what reaches the furnace, already crushed and concentrated at the mine. A rich ore is mostly metal (iron) and
a poor one is mostly rock (gold takes five parts of ore to make one of metal), so a poor ore means a great deal of
digging for a little metal. The fuel is what the furnace has to burn
for every unit of metal, so a hungry metal (nickel, cobalt, aluminium) needs a coalfield or a power plant beside it.
Nothing is chosen beyond those numbers: how much a smelter makes, eats and burns follows from them and from the
way it is worked, so the cost of each metal is not a number anyone writes down. Prices find it.

A smelter makes one unit a week, so it eats `1 / per_unit` of ore and burns `energy` of fuel: an iron smelter eats a
little over one and a half of ore and burns just under one of coal. Coal is a good the whole country has; electricity
is made and used in one province (`docs/electricity.md`), so a cobalt smelter wants a power plant in its own
province, or a grid to it.

## In a game

Build a smelter, and set it to a metal (it can only be set to the ones whose technology the country has). It stops
when there is no ore, no fuel or no profit in it, and starts again when there is, as any building does. Ore has no
use but this, so where there are no smelters the ore is worth very little and there is none of the metal; a country
with iron mines and no iron smelter has no iron.

## Not done yet

- There is no trade between countries yet, so a country must smelt its own ore.
- One fuel to a metal. Iron burning charcoal before coke, and a metal that could be smelted on coal or on
  electricity, are ways of working a smelter that are still to be written (`modes.csv`).
- Gems (diamonds, gemstones) are not cut or polished.
