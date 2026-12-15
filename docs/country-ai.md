# Country AI

Every country nobody plays runs its own economy. Once a week each looks at part of what it holds and does, through
exactly the doors a player has, the four things there are to do with an economy so far:

- **Build.** It lays out new buildings and pays for them, in provinces with the room, the ground, the people to work
  them and the labour to put them up.
- **Set.** A finished building is a shed until it is set to something; the AI sets each to the thing that adds the
  most where it stands.
- **Work.** It chooses the way each group of buildings is worked (their *production modes*, and a smelter's fuel).
- **Pull down.** What stands idle for half a year and would lose money if it ran is demolished.

It can be turned off for a game in the game settings (**Country AI**). The player's own country is never touched.

## What it wants

The most money. A country's income is a flat share of every wage and every profit (`docs/taxes.md`), so what is
worth having is whatever *adds* the most to the economy: what a building sells, less what it uses, less what keeping
it costs, less what its workers could have earned doing nothing at all (subsistence). That is the sum the market
already does to decide whether a building pays (`Market::value_added`), done at the prices the country sees today.

One correction keeps it from walking off a cliff. A building adds to the supply of what it makes, which pushes the
price down, so a thing is worth the middle of today's price and the one the building would leave behind (the price is
scarcity: `docs/goods-and-currency.pdf`). A country that builds a hundred fields of the crop everyone wants stops when
it is no longer the crop everyone wants. And a building that has to be fed (a smelter, an oil press, a mine whose way
of working burns coal) is only built where what it eats is plainly there to be had.

## How it chooses

- **What to build.** For each kind of building, the things it could be set to, with what one would add, best first
  (`Ranked`): worked out once a week for the whole country from its prices, as many as its technology allows. A
  province then only has to say which of those its ground allows, and what is left of its deposit. Of all the
  provinces it looks at in a week, it orders those that would pay themselves back soonest (within about five years),
  a few at a time, and spends at most a fifth of the treasury doing it. A building is never ordered where nobody
  could work it: where there is no unemployed to staff it and the province is not large enough that people would come.
- **What to set.** The best of what the ground allows and the country can feed, as above.
- **How to work.** For each choice a group of buildings has (a mine's tool, a smelter's fuel), the way that adds the
  most, if it is more than five per cent better than the way it is worked now, and not again for eight weeks (a price
  that swings must not swing the country). A way that waits on a technology the
  country does not have is not considered, nor is one whose inputs are not to be had (a port "worked" as nuclear freighters
  with no freighters or uranium to be had carries nothing, however well it would pay on paper), and a group worked a way
  that is not fed is moved to one that can run and pays, at once. Fewer workers is worth what those workers could earn; a way that burns a
  scarce fuel is dear because the fuel is.
- **What to pull down.** What the market could not staff, or nobody set to anything, for a year running, and that would
  lose money at today's prices. It is set to idle first and then demolished. (Stone has almost no buyers yet, so a
  quarry loses money almost everywhere and a country's quarries will not last a second year: nothing in the game wants
  what they dig.)
- **Game and trees.** It builds hunting posts and lumber camps only up to what the land bears and works them only by
  methods that put back at least three fifths of what they take (`docs/renewable-stocks.md`): a country that fells its
  forest flat has none to fell.
- **Seats.** A state with no capital cannot build anything: its construction labour comes from its capital and its
  public works. The AI gives every state it holds the seat the player would have to choose, in its most populous
  province (it is free), the first time it looks.

## When it thinks

Once a week, on a day of its own (set by its tag), so that two hundred countries are not all thinking in one frame. It looks at sixty
provinces at a time, round and round, so that a country with a thousand provinces gets to all of them every four
months or so. Nothing it does is any quicker than the player's: construction takes the labour it takes.

## What it does to a country

Over a year of the whole 2016 world, with the AIs on and off (`ai::tests`, run by hand), the countries that ran
themselves were raising about eleven per cent more in taxes a week at the end of it (172,800 a week against 156,100), even
having spent the year building: about 48,000 buildings in all, mostly fields, hunting posts, pastures and lumber
camps. A group's way of working changed at most eight times in the year, and mostly once or twice.

## Diplomacy

Countries nobody plays also trade *with an eye on one another*, in the ways laid out in `docs/trade-and-ports.md`: they
keep opinions of each other (warmed by steady trade, soured by goods that undercut their main industries, hit by
embargoes), they lay embargoes to protect an industry, to press a country that leans on what they sell, or out of spite, and
they let them go when the cause has passed; they answer and ask for transit by what the other thinks of them; and they work on
the opinion of a country they need with a campaign, then ask. What a country thinks of another also decides how much it will
sell it and buy from it. A personality says how far each goes: the protective take the least pain before they embargo, the
frugal the most.

A country that finds another's goods undercutting its main industries answers, in order, with a **tariff**, a **subsidy**
to its own makers, and last an **embargo**; it hits back at a tariff aimed at it, and counts the tariff in what a seller costs
when it chooses whom to buy from. See the tariffs and subsidies sections of `docs/trade-and-ports.md`.

## Seeing it

`ai` in the console lists the ten countries that have done the most; `ai USA` says what one has built, set, reworked
and pulled down.

## Not done yet

- It builds only what earns by making or digging something. Schools, public works, power plants and substations are
  not built (power is bought where a plant happens to stand), and it does not research.
- It does not split groups: it works every building in a group the same way.
- It does not look ahead: a building is judged at today's prices and the price the building itself would leave.
  It has no idea what its neighbours will do, because there is no trade to depend on yet.
- It has no memory but a count of idle weeks: a loaded game starts it fresh.

## Trade

A country the player does not hold also trades, by a personality (conservative, frugal or protective) fixed by its tag: see
`docs/trade-and-ports.md`.
