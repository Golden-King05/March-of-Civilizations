# Splitting buildings

The buildings of one kind in a province are not one block. They are divided into **groups**,
and a group is the buildings set to **one thing and worked one way**. So:

- five oil presses on olive oil, two of them split off to another oil, are a group of three
  and a group of two;
- four logging camps, three on coal-fired steam donkeys and one on oil chainsaws, are two
  groups of *wood*: the same product, worked two ways. Short of oil, put fewer camps on it;
- the ones not set to anything yet are the **idle** group.

The market treats a product's groups in a province as one workplace and adds them up: what
they make, what they burn, and how many people they need. Three camps on coal and one on oil
use coal for three and oil for one.

## The Groups view

Every building card that has something standing shows its groups in one line:

```
3 × Wood (Steam donkey engines) · 1 × Wood (Chainsaws) · 1 idle
```

and a **Groups** button that opens a list, one row per group:

| Control | What it does |
| --- | --- |
| **−** | Takes one building out of the group, to idle. |
| **+** | Puts one idle building into the group. |
| **Split…** | Opens *Move [n] to [thing] [way of working] [Move]*. |
| **Merge into…** | Moves every building of this group into another group, to be worked as that group is. |

In the split editor:

- **to** picks what they become. It starts as the same thing, so a split with no other change
  does nothing.
- One box for each choice the building has (a lumber camp has *Tools* and *Harvest method*)
  picks how they are worked there. It starts as the way this group is worked. Changing only
  the tool, and keeping the thing, is how a product is worked two ways at once. Ways the
  country has not researched are greyed with what they need.
- Picking a different thing starts it worked the plain way.
- *Idle* as the target releases them.

The **Modes** button works on the whole product: pick a way and every group set to it is
worked that way (they become one group). Where the groups differ, the Modes list says so.

## Rules

- Moving to **another thing** (from idle too) is a switch of building subtype: a construction job at half the new
  subtype's price, during which they make nothing (`docs/building-subtypes.md`). Releasing to idle and changing only the
  way of working are free and done at once: nothing is bought or lost. The total number of buildings is the same
  before and after.
- The group they go to has to be something the ground and the country's knowledge allow, by
  the same rules as setting an idle building (what the climate grows, what the deposit
  holds, the technology a method needs, the people a school needs), and every way of working
  in it has to be researched. If not, **nothing changes** and the reason is shown.
- If the place they go can take only some of them (a seam of size two when four were sent),
  the ones that could not go stay where they were, and the message says how many moved.
- Groups that come to be set to the same thing and worked the same way are one group, however
  they got there (`steam, regenerative` and `regenerative, steam` are the same).
- Seams, pools and room are counted by thing, so splitting a product two ways does not use
  more of the seam, the forest or the land.
- Forests and herds: each group takes from the stock by how it is worked, so a mix of tools
  wears a forest down by the mix (see `renewable-stocks.md`).

## Underneath

An `Industry` (one kind of building on one plot) keeps `assigned` (how many are set to each
product, in all) and `modes` (how the **first** group of each product is worked), exactly as
before, so older saves load unchanged. Any other groups of a product are `variants`, each with
its ways of working and a count; the first group is the rest. `IndustryLedger::move_between`
moves buildings between *slots* (a product and its ways, or idle), `snapshot` and `restore`
undo a move that was not allowed, and `working_groups` is what the market and the stocks walk.
`GameSession::move_buildings` does the rules above on top of `specialise`.
