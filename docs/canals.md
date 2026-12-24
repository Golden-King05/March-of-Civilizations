# Canals

A campaign starts with the world's canals that were open by its year. They are part of the map, and each province
a canal crosses has canal buildings that employ people.

Ship canals that join two waters shorten sea voyages, and whoever holds one sets what it charges to pass
(`docs/shipping.md`). A country can dig new ship canals through its own land (below). The canals a campaign starts with
cannot be changed.

## Which canals a campaign starts with

| Canal | Opened | Building subtype |
|---|---|---|
| Grand Canal of China | 610 | Barge Canal |
| Canal du Midi | 1681 | Barge Canal |
| Caledonian | 1822 | Barge Canal |
| Erie | 1825 | Barge Canal |
| Welland | 1829 | Ship Canal |
| Göta | 1832 | Barge Canal |
| Suez | 1869 | Ship Canal |
| North Sea | 1876 | Ship Canal |
| Corinth | 1893 | Ship Canal |
| Manchester Ship | 1894 | Ship Canal |
| Kiel | 1895 | Ship Canal |
| Chicago Sanitary and Ship | 1900 | Barge Canal |
| Panama | 1914 | Ship Canal |
| White Sea-Baltic | 1933 | Ship Canal |
| Moscow | 1937 | Ship Canal |
| Volga-Don | 1952 | Ship Canal |
| St Lawrence Seaway | 1959 | Ship Canal |
| Rhine-Main-Danube | 1992 | Barge Canal |

An 1836 start has the first six.

## Digging a canal

In a province of yours on the sea or a large lake (the Great Lakes and the Caspian count), the Buildings tab lists
**Canal** with **Dig a canal from here**. Then pick the way on the map: click a province to take the canal on to it (by
the shortest way over your own land if it does not touch), or drag from the end of the way across the map. Clicking
back on the way cuts it there. The card at the top of the map shows the price, the time, how much shorter voyages get,
and why it cannot be dug yet; **Dig it** pays and starts. Escape cancels.

- **Only your own land**, each province touching the one before, both ends on water. Ground is not reckoned with yet:
  every province costs the same, mountain or plain (terrain waits for sub-provinces).
- **Price:** 20,000 a province, paid when digging starts.
- **Materials**, bought from your market as it goes, per province: stone 100, cement 60 and steel 30 (stone 100 and
  lumber 60 in an 1836 start). Digging is only as fast as the scarcest of them, so where a country is short (steel
  and stone in the United States in 2016) a canal takes years longer, and its card says which is holding it up.
- **Time:** a province takes a year with everything to hand. It is dug from both ends at once, so twenty provinces
  take ten years. If you stop holding any province of the way, the work waits until you hold it again.
- **While it is dug** it shows on the map (water where dug, a broken line where not) and in the Trade screen's Canals
  tab. You can give it up there or in a province on its way; what was paid and dug is lost.
- **Once open** each province of it has 5 canal buildings (500 people), it is drawn like any canal, named after the two
  provinces it joins, and ships use it where it saves them time. It opens free of toll: set a price on the Canals tab.
  An open canal cannot be given up.

The sea does not gain new water: a new canal joins the two stretches of sea off its end provinces, at its own length.

Countries the game runs look once a year for a short canal (up to three provinces) that would save voyages at least
3,000 km, and dig it only if they hold three times its price and ten years of what it would bring covers it. This is
deliberately cautious and due another look.

In code: `moc-core/src/dug.rs` (the rules, saved with the campaign as `dug_canals`), `moc-app/src/dig.rs` (picking the
way, the map, the AI) and `moc-app/src/ui/canal_dig.rs` (the cards).

## On the map

Each canal is water along its real route, the colour of the lakes, at every zoom, with its name beside it once you zoom in. There are no
banks, locks or ships: it reads as part of the geography. Where it runs through a lake (Gatun Lake at Panama, the
Bitter Lakes at Suez, the lochs of the Caledonian) nothing is drawn over the water: the lake is the way. The water
data's own river lines for these canals are left off the map (`water.rs`). From far out, where rivers have faded,
each canal draws its whole route so that it stays in one piece.

## In a province

The Buildings tab lists **Canal** where one runs, with each canal there, the year it opened and how many people work
on it. It is a public work: it makes no profit, is always fully staffed where there are people to do it, and the AI
leaves it alone.

## The data

`assets/map/canals.csv`, one row a canal: the ground it is cut through, the year, the workers, the route and the chief
locks (the ground and the locks are not drawn). The file's header says how a route is written. Routes are to about a kilometre; where the map's water layer
already had a canal's line (Suez, Panama, Welland, Erie, Caledonian), the route follows it. Lock places, and the
stretches of the smaller lakes, are approximate. Workers are rounded stand-ins.

A canal's people are shared among the provinces its route crosses, by the length in each, one building to 100 people.
Nothing about these canals is saved but those buildings.
