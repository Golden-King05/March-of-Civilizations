# Splitting buildings

The buildings of one kind in a province are not one block. They are divided into **groups**,
one for each thing some of them are set to, and the ones not set to anything yet are the
**idle** group. A five-level oil press making olive oil is a group of five; split two off to
make something else and it is a group of three beside a group of two. The economy always
worked this way (a building kind's count per product is what the market reads), and the
Building panel now lets you shape it.

## The Groups view

Every building card that has something standing shows its groups in one line:

```
3 × Olive Oil · 2 × Sunflower Oil · 1 idle
```

and a **Groups** button that opens a list, one row per group:

| Control | What it does |
| --- | --- |
| **−** | Takes one building out of the group, to idle. |
| **+** | Puts one idle building into the group. |
| **Split…** | Opens *Move [n] to [thing]*: moves *n* buildings of this group to another thing, or to idle. The rest stay as they were. |
| **Merge into…** | Moves every building of this group into another group. |

The idle row has **Split…** too, which is how some of the idle ones are set to something
(the **Set** button on the card still sets one at a time).

Moving a whole group to a new thing is just a split of all of it.

## Rules

- A move is **free**: nothing is bought or lost. The total number of buildings is the same
  before and after.
- The group they go to must be something the ground and the country's knowledge allow, by
  the same rules as setting an idle building (what the climate grows, what the deposit
  holds, the technology a method needs, the people a school needs). If it is not allowed,
  **nothing changes** and the reason is shown.
- If the place they go can take only some of them (a seam of size two when four were sent),
  the ones that could not go stay where they were, and the message says how many moved.
- **Ways of working belong to the group.** The buildings left in a group keep how they were
  worked (the steam press stays a steam press). A group that is split off starts worked the
  plain way. When one group is merged into another, the one joined keeps its way of working
  and the one that went in takes on it.
- The groups are summed by what they make, so nothing else in the economy has to know
  about splitting: the market already treats every building of a kind set to a thing in a
  province as one workplace.

## Underneath

`IndustryLedger::move_buildings` moves buildings between groups (idle is a group) and
`snapshot` and `restore` let a caller undo a move that turned out not to be allowed.
`GameSession::move_buildings` does the rules above on top of `specialise`, and the
`MoveBuildings` action carries it from the panel.
