# Building, building subtype, production methods

Every workplace is described three ways down:

1. the **building** (Mine, Field, Bakery),
2. its **building subtype** (iron mine, rice field, industrial bakery),
3. its **production methods** (hand digging or steam shovels), some **shared** by every subtype of the building and some
   **personal** to one (gas drainage is only for coal).

## Each subtype costs and takes its own

A building subtype has its own price and its own construction labour. `assets/economy/subtypes.csv` lists the ones that
differ from their building; the rest cost what the building costs (`buildings.csv`). A uranium mine costs much more than
an iron mine, and a rice field a little more than a wheat field. Labour follows the price unless the file says
otherwise, so a dearer subtype also takes longer. New buildings are ordered as a subtype and stand set to it when done.

## Switching takes time, always

Changing the subtype of a standing building is a construction job, whether it was making something else or standing idle.

* It costs **half** the new subtype's price and takes half its labour (`CONVERSION_SHARE`).
* The building **makes nothing** while it is switched. It waits its turn with everything else the state is building.
* A subtype that depends on a resource can only be chosen where the resource is, with room left on the deposit. Work
  under way already holds its place there.
* **Shared** methods carry over if the new subtype has them; **personal** ones are left behind.

Letting buildings go to idle, and changing their production methods, are done at once.

## The Mine

The Mine is one building. Its subtypes are the ores (iron, coal, gold, uranium and so on), and whether one is an **open
pit** or **underground** follows from how the deposit can be reached. Where it can be reached either way, the form you have
built most of is offered (the open pit, being cheaper, if neither leads or the habit is turned off), and **Dug as** on
the Mine page picks the other. New buildings also come with your usual production methods
(`docs/production-modes.md`). Switching a pit's thorium to deep uranium turns it into an underground mine.

Inside the game the two are still two kinds of building (`surface_mine`, `mineshaft`), with their own production methods
and limits; `Family::Mine` presents them as one.

## The Bakery

The Bakery is one building with two subtypes, **neighbourhood** and **industrial**, each with its own price. The bread is
what it bakes. Changing bread is quick (a tenth of the price, the `switch` column of `subtypes.csv`); changing subtype
is a full switch.

## In the game

* The building list has one row for the Mine and one for the Bakery.
* A building's page offers its subtypes with the price and weeks of each, shows the building work under way, and lists
  what stands. A switch says what it will cost and how long it will take before it is made.
* The console: `build <building> <n> [good]` orders a subtype; `place <building> <n> [good]` puts it up finished and free.
* The AI builds and switches subtypes the same way, at the same prices.
