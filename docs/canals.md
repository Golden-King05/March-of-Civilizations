# Canals

A campaign starts with the world's canals that were open by its year. They are part of the map, and each province
a canal crosses has canal buildings that employ people.

Canals cannot be built or changed yet. The ship canals that join two waters shorten sea voyages, and whoever holds one
sets what it charges to pass (`docs/shipping.md`).

## Which canals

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
Nothing about a canal is saved but those buildings.
