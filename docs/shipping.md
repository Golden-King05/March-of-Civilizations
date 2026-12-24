# Shipping distance and canal tolls

How far goods have to sail decides how much of a country's trade capacity they take, and so what trading them costs.

## Voyages

Trade capacity is ships, fuel and crews at work for a week. A unit of goods takes some of it from the seller and the
same from the buyer:

`load = (4 days in port + sea kilometres / 600 a day) / 18`

A voyage of 8,400 km takes 1.0, the old flat amount. Rotterdam to New York takes less, Rotterdam to Shanghai about two.
The ships burn their fuel and pay their crews for the whole voyage, because a longer voyage needs more of the ports that
run them.

What a unit of capacity costs for a week is **one rate the world over**: everything every port spent on ships, fuel and
crews last week over what they could carry. Ships are hired on a world market, so a voyage costs the same whoever's cargo
it is, and whether a canal is worth its toll does not depend on who is asking.

- Countries that share a land border take 0.25, and no canal is involved.
- A country trading through another's ports (a transit agreement) sails from those ports.
- Where there is no way by water, the load is 1.0.
- The world market shares what a buyer wants by what each seller offers, nearer sellers counting for more.

The sea routes are measured once over the game's own map, from each province with a coast to every other, with and
without each canal (`assets/map/sea_routes.csv`, made by `generate-sea-routes`; the passages the measuring needs help
with, straits, rivers and lakes, are in `sea_passages.csv`). The code is `crates/moc-core/src/shipping.rs`.

## Canals

A canal that shortens a voyage is on offer to every cargo. It is taken while the days it saves are worth more than its
toll; otherwise the ships go the long way. The canals that count are Suez, Panama, Kiel, Corinth, Welland, the St
Lawrence Seaway, Volga-Don and White Sea-Baltic (`docs/canals.md`).

A canal is **held** by the country that owns most of the canal buildings along it. Its own ships pass free.

### Tolls

The holder sets a toll as either

- **a price a unit**, half from the seller and half from the buyer, or
- **a share of the gain**: that part of what each side makes on the unit by trading it,

or **shuts it** (ships are not let through at any price), for everybody, and then exceptions for a country, a good, or one country's good. The narrowest rule that fits a cargo
is the one it pays, so an exception can be a discount or a squeeze. A bar on a good or on a country holds against any
rate that does not name both: barring cars stops Japan's cars even where Japan has a discount on everything. All of a canal's rules are kept in one `TollBook`,
which is where laws and treaties between countries will reach in later.

### Barring ships

A barred cargo goes the long way, or overland where there is no other water. The holder's own trade, anything it buys
or sells itself, always passes: its import and export bans are what govern that. Shutting one country out costs that
country's good opinion. The holder's card on the Canals tab lists the countries shut out, with a button to let each back
in and a choice of another to shut out.

### What canals charged at the start

`assets/map/canal_tolls.csv` holds what a tonne of cargo paid at each canal in 1836 and 2016, over what carrying a
tonne 8,400 km by sea cost that year. The game's sea freight is much cheaper beside its goods than real freight is, so a
toll is measured against sailing, not against the price of anything: each canal opens asking that share of what a voyage
of one unit of capacity costs in the game. So Suez and Panama are worth taking for the same cargoes they were worth
taking in the world. The tolls are set as soon as ships have sailed, and **follow the cost of sailing** week by week,
keeping that share, until the holder sets a price for everybody; from then on it is the holder's own figure.

The file says which figures are measured from revenue, taken from a published tariff, or estimated. The freight costs are
estimates, and so is the only 1836 toll, the Welland's.

A canal with no figure is given the price that would have brought its holder the most from the cargoes that would use
it.

### Countries run by the game

Every four weeks each one moves its price for everybody by at most a twentieth towards the price that would have brought
the most last week, so the opening tolls drift rather than jump. A toll still following the cost of sailing moves the
share it asks and goes on following. A free canal stays free. Their exceptions are left alone.

### Where it shows

- **Trade screen, Canals tab**: each canal's holder, toll, traffic and the cargoes that went another way (most of
  which the canal would barely have shortened); for the player's own canals, last week's takings, the best price, the
  countries shut out and the form to set tolls.
- **Orders**: what capacity each unit took and the tolls paid.
- **Treasury**: tolls taken are income, tolls paid an expense.
- **Console**: `canal list`, `canal toll <canal> flat|share <amount> [tag|all] [good|all]`,
  `canal toll <canal> bar [tag|all] [good|all]`, `canal toll <canal> clear <tag|all> <good|all>`.

## Not yet

- Shipping between a country's separated lands does not yet count distance.
- Trade across a land border is a short hop; road logistics are not used for it.
- An embargo does not close a canal to anybody.
- Barge canals, and the North Sea and Manchester canals, shorten no voyage.
- A canal a country digs (`docs/canals.md`) joins the anchorages off its two ends; no new water is measured.
