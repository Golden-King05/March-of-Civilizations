# Trade and ports

Each country has a market of its own. What is here is the shipping a country needs before it can trade, the number that
says how much it can (trade capacity), and, at the end, the trades themselves: imports and exports, with the world
market or with another country.

## Ships

Two goods, both made by a **dry dock** (`recipes.csv`):

| Good | Made from | Needs |
|---|---|---|
| Wooden ship | a unit of wood | nothing; as old as boats |
| Metal ship | a quarter of a unit of iron, and as much coal to forge it | `steam_shipping_lines` |

A dry dock is set to one of them, like a press is set to an oil. A wooden-ship yard employs ordinary workers; a metal-ship yard needs high-school graduates (`jobs.csv`). A ship costs
more than anything else a country makes, so the price runs high until there are yards enough.

### Who uses ships

- **Fisheries need boats every week.** The way a fishery is worked has a new axis, `vessel`: the plain way is *wooden
  boats* (`wooden_ship:0.03` a week), and *steel trawlers* (`metal_ship:0.04`, `steam_shipping_lines`) catch 1.7 times as
  much with 0.7 times the hands. Ships are an ordinary input, so a fishery with no yard in its country does not stop; it
  pays the going price for ships, which is the price ceiling, and stops only when that makes it lose money.
- **Ports** burn ships too (below): *wooden merchantmen* (`wooden_ship:0.2`) or *steamers* (`metal_ship:0.25`, four
  times the capacity).

### Past coal

Steam ships burn coal every week (*steel trawlers* 0.06, *steamers* 0.4). Technology takes them past it: with
`diesel_engine` a fishery can fish from *diesel trawlers* (twice the catch of boats, 0.55 the hands, `oil:0.04`) and a port
can run *motor ships* (six times the capacity, `oil:0.25`). Oil is worth more than coal, so a diesel ship burns a good deal
less fuel for more work. These are ways of working on the same `vessel` axis, so a building is switched between them like
any other way.

The dry dock moves off coal too. Hull-forging burns a fuel (`fuels` in the recipe), and a dry dock set to metal ships has
the same fuel ways as a smelter: charcoal, gas, oil or electricity, each as much as gives the coal's heat (`fuels.csv`).
### Nuclear and electric

- **Nuclear merchant ships** (`civil_nuclear_shipping`, 1962, an expensive technology) are possible but out of reach for
  nearly everyone, as in the world, where almost every reactor afloat is a warship's. A port can run *nuclear merchant
  ships*: eight times a sailing ship's capacity, for a hull twice the price of a steamer's and a weekly
  ration of uranium (`uranium:0.02`), which is among the dearest goods in the economy. A country without a uranium mine
  of its own, a yard that can make metal ships, and a great deal of money does not run one. There is no nuclear trawler: a
  reactor is not what a fishing fleet needs.
- **Electric ships** (`electric_ships`, 2034) are a technology of the future, gated behind grid-scale storage and the
  hydrogen economy. They run on electricity alone: *electric trawlers* (twice the catch and the least crew of any
  way of fishing) and *electric ships* for a port (6.5, a little over a motor ship), whose electricity has to be made in the
  port's own province, like the cobalt smelter's.
- **The very rich** buy ships for pleasure. Needs now have two new columns in `needs.csv`: `tier`, the lowest income
  tier (1 to 9) whose people want it at all, and `requires`, a technology. *Pleasure craft* (tier 8, either ship) and
  *yachts* (tier 9, mostly metal ships) are bought by the richest few, as luxuries, after everything else.

The Homestead (people living off their own land) never makes or sells ships.

## Ports and trade capacity

A **port** needs water: its province must have a harbour (about half its coast, `Pools::harbour`). Its input is ships
(either) and its output is **trade capacity**.

Trade capacity is not a good. It is never bought or sold. It is a number the port's province makes each week, and the
market keeps it by province (`Market::trade_capacity_in`). A state's trade capacity is its provinces' added together
(`GameSession::trade_capacity_by_state`; the console command `trade [tag]` lists it). **A province without a port has
none, and a state trades through whichever of its ports it has.**

A port makes 20 trade capacity a week the plain way (`TRADE_CAPACITY_PER_PORT`), and its ways of working multiply that
(steamers 4, motor ships 6, nuclear 8). A port carries what its ships let it carry. After a week's yards have turned out their ships, a port gets the share of
what it asked for that was there: half the ships it wanted, half the capacity.

### Ports are public

A port earns little by itself, and most of what it does for a country is the trade it will let through. So, like a school
or a substation, **a port is never let go for want of profit**: it keeps its staff while the country works out how to
value it. How a port is rewarded for the trade it enables is the next piece of work.

## Trading

A **trade** is a standing order, a number of units of one good a week, to **import** it or to **export** it, from or to
the **world market** or (for an import) a named country. Put it in from the **Trade** screen under Market, or by console
(`trade import beef 20 [world|TAG]`, `trade export copper 50`, `trade list`, `trade set <id> <amount>`,
`trade cancel <id>`, `trade world [good]`, `trade capacity [tag]`). The code is `crates/moc-core/src/trade.rs`.

### Capacity is one pool

Imports and exports share the country's trade capacity, and every unit that crosses uses some of it, either way: more the
farther it sails (`docs/shipping.md`). A country
that imports to its limit has nothing left to export. Orders are served oldest first, so an old import can starve a new
export, and the screen says how much of the pool is spoken for. Capacity counts country-wide, with one cost taken out first: what it takes to carry goods between a country's separated
lands (below). Whatever is left is what imports and exports share.

### Bans

A country can ban a good from **coming in** or from **going out**, with every country or with one. A banned good does not
move at all, whatever its price: an order for it delivers nothing and holds no ships, the world market matches around
it, and nobody can buy it from the country by name. It is set under **Tariffs & bans** on the Trade screen, or by console
(`trade bans`, `trade ban import|export <good> [country|all]`, `trade unban <id>`). A ban that names a country costs
that country's opinion, at once and a little every week. Countries run by the game do not ban anything yet. Bans on
passing through a canal are part of its tolls (`docs/shipping.md`).

### Separated lands

A country is not always in one piece: Alaska, Hawaii, Puerto Rico and Guam are the United States and none of them touch
the rest of it. A **land** is a set of one country's provinces that touch one another; the one with the most people is
the **home** land and the rest ship to and from it (`crates/moc-core/src/lands.rs`).

Each week, for each land that is not the home land, for each good: what its buildings make, less what they use, less its
share of what the country's households want (by its share of the people), is surplus to carry out (if above zero) or
a want to carry in (below). All of it that has to cross is what the land **needs** carried. It is carried as far as the
trade capacity allows: its own ports', and the home land's, which every separated land shares. What cannot be carried is
lost (the surplus: the land made it and nobody has it) or goes without (the want: what the households there would have
bought is not bought). What is carried uses up capacity at both ends, so the country has that much less to trade with other
countries.

### Provinces of several islands

A province is one colour on the map, and a colour can be several islands: the Michigan Islands, Maui with Molokai and Lanai,
the Aaland archipelago. The map marks them (`assets/map/province_islands.csv`, found by `generate-islands` from
`provinces.png`: the pieces of a province that touch one another, ignoring specks of a pixel; lakes and seas are not
counted). For each, how many islands it is in and how much of its land is on the biggest.

Such a province needs shipping **within itself**, between its main island and the rest, so that a country with a single
province of many islands is no better off than one with many provinces of one island each. What the outlying islands (the
share that is not on the main one) make, use and want is traded half and half with the main island: that is what the
province's own ports have to carry, both ends of every crossing using capacity. What they cannot carry is lost or goes
without in the same way, and what they carry is capacity the province's ports do not have for the lands around it. The Trade
screen's capacity line says how much is being spent on all this, and `trade lands` shows the lands.

So a land with no port of its own gets nothing carried: Hawaii with no port cannot be fed from the mainland nor sell its
sugar there. Put one up there, and ships to run it, and the share served climbs. The Trade screen lists the lands, how
much each needs and how much is served, and `trade lands [tag]` does the same.

The household demand a land has is an estimate (its share of the country's, by people), and its households going
without is not yet shown in what they eat: the country's nutrition is still worked out as one.

### The world market

The world market is not a place. Nobody lives in it and nobody consumes anything there; it is a price for each good and
a meeting point. Countries put goods into it (a world export) and take them out (a world import). Each week, for each
good, what is offered is set against what is asked for:

- **Only what is bought is paid for.** Five thousand offered and three thousand wanted: three thousand change hands, the
  sellers sharing the sale out, and the rest never leaves the country that made it. If more is wanted than offered, the
  buyers share what there is.
- **The price moves a tenth a week, towards the side that was short.** More offered than wanted and it falls; more
  wanted than offered and it rises; nobody buying at all and it decays week on week, and nobody selling and it climbs
  the same way. It stays within ten times either side of where it began (the mean of what the good fetched around the
  world, the week it was first traded).
- **Paid at the price the week opened at.** An import pays that price every week for what was delivered; it can change
  from one week to the next, which is the point of trade.

### Between two countries

An import can name a country. The units come out of that country's own market (its supply, and its own trade
capacity) at its own price, and it is paid for them. This is for now unilateral: the seller is not asked.

### What a trade does at home

What comes in is extra supply in the importer's market; what goes out is extra demand in the exporter's, so prices at
home answer: importing more than is wanted pushes the price down (a way to subsidise a good, at the treasury's
expense), exporting pushes it up. The money goes through the treasury each week.

Every order shows what it earned or lost *against buying and selling at home*: an import is worth the home price less what
was paid, an export what it fetched less the home price. Imported beef at 20 that sells at 25 at home is 5 a unit.

### The country AI

A country the player does not hold trades by itself, with a **personality**: one of three, fixed by its tag (about a third
of the countries each), shown by the console's `ai <tag>`. They all reason from the same picture of each good (what its
market made and wanted last week, what it fetched, what the world market asks), and all are held to the capacity its ports
make left over from shipping, and a share of its treasury. Their orders are ordinary orders and show in the Trade screen.
The reasoning is `crates/moc-app/src/ai_trade.rs`.

- **Conservative** sells as little as it has to. It buys what it is short of, whatever the treasury says, and sells only
  as much of its spare as pays for that, the best-fetching first; when its treasury can carry the bill (two percent of it a
  week), it sells nothing at all.
- **Frugal** wastes nothing. It sells four fifths of everything it has beyond what its people and buildings want, and buys
  four fifths of what it is short of when the world sells it for less than it costs at home.
- **Protective** wants prices at home low. It buys what is dear at home (over a tenth above the ordinary price) up to what
  it is short of and a fifth of what it makes besides, even when the world asks up to half as much again as home does: that
  is a subsidy, and its treasury (up to eight percent of it a week) pays. It sells abroad only what is cheap and plentiful at
  home, since selling raises the price of what is left.

None of them buys and sells the same good. A country builds ports only for a cut-off land or a province of several islands whose ports cannot carry what it needs, one at a time, and for no other reason.

### Transit access

A country with no coast has no ports and no trade capacity, and cannot trade. It can ask a country that has ports to carry
its goods: **request transit access** names a **share of the other country's trade capacity** and a **price in GSC a week**.
The share is the requester's to use, in the same pool its own imports and exports share (the Trade screen counts it), for as
long as the agreement stands; it is that much less for the owner of the ports. The code is `crates/moc-core/src/diplomacy.rs`.

It is the first thing one country can ask of another, and it is **negotiated**, a turn at a time. Whoever asks makes the
first offer; the other country then has three answers and nothing else:

- **Accept**: the agreement is in force.
- **Reject**: the talks are over. Nothing is held against either country; a new request may be made.
- **Counter**: new terms (a different share, a different price) that the first country answers in the same three ways.

Nobody answers their own offer, so a country can only wait while the other thinks, or take the offer back. Talks that go
round six times end. Each week, before trade is settled, the payment goes from the requester's treasury to the grantor's; if the
requester cannot pay, the agreement lapses and both are told. Either country can end an agreement at any time. A country never
lends more than nine tenths of its ports in all.

**In the game.** Click a province of another country: the left panel is that country's, with **Info**, **Diplomacy** and a
third tab that is empty for now. Diplomacy has the request form (the share, the price, and what a fair price would be) and,
once there are talks, the terms on the table with the answers open to you. The **Diplomacy** button on the left edge lists every
agreement and offer you are party to, with a count of the ones waiting on you, so that an offer someone makes you can be
found and answered wherever you are looking. By console: `diplomacy request <tag> <share%> <payment>`, `diplomacy list`,
`diplomacy accept|reject|end <id>`, `diplomacy counter <id> <share%> <payment>`, `diplomacy notices`.

**The country AI** answers requests, by its personality (`crates/moc-app/src/ai_trade.rs`). A country values a unit of its
capacity at 2 GSC a week and asks that for the share it lends, over it by how much it is willing to bargain (the protective
ask 1.6 times, the conservative 1.3, the frugal exactly), and more if lending it would take capacity its own trade is using.
It lends no more of its ports to one other than its personality allows (the protective 15%, the conservative 25%, the
frugal 40%). An offer that meets its price is accepted; one that offers at least a quarter of it is countered at its price
(with a smaller share if the share was too large); anything lower, or from a country that has no ports to lend, is rejected. A country that has no ports and
no talks asks, every eight weeks or so, the neighbour with the most ports for a fifth of them at a fair price, if it can
afford twenty weeks of it. When the terms are put to it, it accepts what it can afford up to what it is willing to pay
(the protective will pay the most), and counters or rejects otherwise.

**Who it buys from: friends, and the cheapest.** A country that needs to import a good does not just use the world market.
It looks at every country with some to spare and ports to send it by, and weighs each seller's price by what it thinks of
the seller (`regard`): a friend's price is worth up to a quarter less (at +100), and a country it dislikes costs more, half
again at -33, two and a half times at -100. It takes the one that looks best, if that beats the world market by a margin
(and keeps its seller unless another is five per cent better). So a buyer leans to the countries it likes, passes over a
friend that asks too much, and gives in and buys from one it cannot stand when nobody else sells so cheap. How much the
grudge counts depends on the personality: the conservative feel it most, the protective less, the frugal least (money
first). A country that has embargoed it, or that thinks too ill of it to deal, is not considered. (There are no alliances
yet; a good opinion stands in for one.)

**What it thinks of you counts.** A country will not lend its ports to one it thinks of at -40 or worse; it asks a stranger
the price above, a friend up to a fifth less (at +50), one it dislikes up to two fifths more (at -40). A country that needs
a host asks the neighbour that has the most ports to lend *as it is willing to lend to it* (capacity weighted by how much
that neighbour will deal with it), and when that neighbour thinks less than -10 of it, it first runs an *Improve* campaign
on its opinion and asks when it has come up. The same goes for an embargo on it: it does not offer money to be let off
while the holder will not talk; it works on the holder's opinion until it will, and then offers (a twentieth of its
treasury, or at most fifteen weeks of its income, with a two-year promise).

### Opinion

Every country has an **opinion of every other** (-100 to +100), nothing until something moves it; the player has no
opinion of anyone. The player sees what each country thinks of them, as a meter with a word beside it, on the country's
Diplomacy tab. An opinion drifts back toward neutral by 0.05 a week, and these move it:

- **A campaign**, chosen on the tab: *Improve* adds 0.15 a week while it runs, *Worsen* takes 0.25. It runs until stopped.
  The AI runs them too, to win round a country it needs (below).
- **An embargo** against them costs 10 at the start for one direction, 25 for both, and then 0.05 or 0.15 a week while it
  stands (what the *embargoed* country thinks of the one that laid it).
- **A transit agreement** in force adds 0.08 a week each way.
- **Trade that goes on**: two countries that trade with each other, by the world market or by named orders, each think the
  better of the other, 0.06 a week for the least trade and 0.14 for forty units a week or more. Incidental trade is forgotten
  (it is under the 0.05 drift where it is little); steady trade makes friends over years.
- **Goods that undercut a main industry** sour the importer's opinion of the exporter, up to 0.3 a week
  (`crates/moc-core/src/competition.rs`, below).

What a country thinks of another also **changes what it will deal**, short of any embargo: it sells to those it likes
first and buys by preference from them, so that at -40 only half the trade between two countries happens, and at -68 or
worse about a seventh. Liking adds nothing above the ordinary; the cost is in disliking.

### Main industries and the pain imports cause

A country's **main industries** are the goods that make up a fair part of what it produces (a twentieth by value and up).
When another country's goods come into its market they are extra supply on the shelves, the price falls and its makers
earn less. For each exporter and good the game works out the share of the market they took and how much of a living the
good is, and calls the product the **pain** (a tenth of the market of a good that is a twentieth of the output is 0.1; a
third of a market that is a sixth of the output is 1.0). Every week the game keeps who sent what to whom,
world market and named orders alike (`GameState::pair_flows`).

### Embargoes

An embargo has two directions, chosen when it is laid: **they cannot trade to you**, **you cannot trade to them**, or both.
It cuts the world market between the two countries in that direction (a named-country order is cut as well), ends any
transit agreement between them, and neither may ask the other for transit while it stands.

A country nobody plays lays one for one of three reasons, and says which in the notice the other country gets and on the
Diplomacy tab. A country keeps at most three at a time.

1. **To protect an industry.** The other's goods are undercutting one of its main industries and it could do without them
   (its own makers cover four fifths of what it wants). It stops buying from them once the pain passes what its personality
   takes: 0.3 for the conservative, who guard their own makers most, 0.5 for the frugal, 0.8 for the protective, who want
   prices low at home and would sooner have the cheap goods. Opinion moves that bar: a friend (+50) is given twice as much
   latitude, an enemy (-50) less than half. It stands for two years (conservative), one (frugal) or three (protective), and
   then goes when the world price of the good is no longer under four fifths of the price at home, or the other has become a
   friend (+40). Tariffs, when they come, are the gentler way to do this. (Goods only come in because a country orders them,
   so for now this is mostly a country finding that what it bought has hurt its own makers.)
2. **To press them.** It thinks ill of them (-30 or worse; the frugal -50) and they lean on what it sells (it sends them
   three tenths or more of what they import). It sells them nothing. It goes when it has come round, to -20, after a year.
3. **For spite.** It thinks of them at -60 or worse and either has them leaning on its ports or has so little trade that it
   loses little; at -80 it cuts both ways. It lets go at -20, after a year.

If it is only yours, **lift** it and it is gone. If they laid one on you, lifting yours does not lift theirs: you ask them to
**release** it, in talks like the transit ones (Accept, Reject, Counter). The terms are **money paid to them** and a **guarantee**
of a number of days (up to twenty years) in which you promise not to embargo them. A country will not talk while it thinks
too badly of you (-30 for the conservative, -40 for the protective, -50 for the frugal): raise its opinion first. The price
it asks falls as its opinion rises and as the promise lengthens, and it wants a promise of at least a year. If it accepts,
the money moves (you must be able to pay it), the embargo is lifted and the guarantee is recorded, so that you cannot embargo
them until it runs out.

### Trade restrictions on transit

A transit request can ask for **trade restrictions applied**. With them, the requester's trade through the host is bound by
the host's own embargoes in proportion to the share of ports it borrows: if Kenya embargoes Saudi Arabia and Uganda trades
through Kenya under restrictions, Uganda cannot trade with Saudi Arabia (without them it can). A port country uses this to
keep a landlocked neighbour from dealing with its enemies, so the price balances: a host that has embargoes asks two to three
times as much to leave the restrictions off (the protective most), and a country asked to pay for access under restrictions
offers about 40% less. The usual outcome is access without restrictions at a much higher yearly price.

By console: `diplomacy embargo <tag> to|from|both`, `diplomacy lift <tag>`, `diplomacy improve|worsen|stop <tag>`,
`diplomacy opinion <tag>`, `diplomacy release <tag> <payment> <days>`, `diplomacy counter-release <id> <payment> <days>`,
and `restricted` after a `request` or `counter` for trade restrictions.

### Tariffs

A **tariff** puts a price increase on what comes into a country: a share of the seller's price (up to 300%) on **one good or
every good**, from **one country or from everywhere**. So "a tariff on ship imports", "a tariff on everything from one
country that is flooding the market" and "a tariff on everything" are all the same thing with different targets; where more
than one covers a trade, the highest counts. The player sets them on the Trade screen (Tariffs) or with
`trade tariff <good|all> <country|all> <percent>`, `trade tariffs [tag]` and `trade untariff <id>`.

What it does, in the weekly settlement of trade:

- **Less comes in.** Goods have to be worth their *landed cost*, `price x (1 + tariff)`, against what they fetch at home
  (or the price paid, if that is higher). A tariff low enough that the goods still undercut the home price costs nothing in
  volume; past that, only the share the home price leaves room for gets through. A heavy tariff keeps the goods out, and so
  protects the country's own makers.
- **The treasury has the duty**, the tariff on the price of what does come in. It shows as income on the treasury readout.
  The people pay it in dearer and scarcer goods.
- **A tariff aimed at one country** costs that country's opinion of you: up to 6 at once for a tariff of 100% or more, and
  0.15 a week while it stands. It is told. A tariff on a good from everywhere costs nothing in opinion.

#### What countries charge by law (2016)

A 2016 game starts with every country charging what it really did, from three files in `assets/economy/`:

- **`tariffs_2016.csv`: a general rate for each country**, one on **primary goods** (food, raw materials, fuels, ores and
  metals: every good but the next few) and one on **manufactured goods** (ships, building work and iron). They are the World
  Bank's figures for the simple mean of the country's applied most-favoured-nation tariff in 2016 (the latest year up to 2016
  where 2016 is missing), which come from WTO and UNCTAD data; `tools/build-tariffs.py` builds the file. The United States
  charges about 2.4% on primary and 2.8% on manufactured goods, Singapore next to nothing, India 16.6% on primary, Egypt
  29.6%. A territory takes its sovereign's schedule (Puerto Rico the
  United States', New Caledonia France's). A few places the Bank has no recent figure for are filled from other published
  numbers, each marked in the file's `basis` column: Taiwan from the WTO's 2015 profile (agricultural and non-agricultural
  means, scaled to the Bank's two classes by the median ratio between them for the countries both publish), Kosovo from its
  flat 10% duty (an average of about 5.3%), Eritrea and Turkmenistan from the Bank's last figures (2006 and 2002), Libya from
  the WTO's later mean of 4.5%, Iraq at the flat 5% it charged until its 2016 reform (published sources differ), and
  Equatorial Guinea from Cameroon, which shares its customs union's tariff. Seven small or closed places have nothing to go
  on (Micronesia, Kiribati, the Marshall Islands, North Korea, South Sudan, Somaliland and Somalia) and take the median of the
  rest, marked `estimate`: those are guesses.
- **`tariff_specials.csv`: sector rules** where a country charges far more on one good than its average, as the ad valorem
  equivalent of the real rule: Japan's and South Korea's rice (held at the game's most, 300%; the real figures are 780% and
  513%), Canada's dairy (240%), China's over-quota wheat, rice and corn (65%) and cotton (40%). Only well-known, lasting rules
  are in; add more by adding rows.
- **`trade_blocs.csv`: blocs whose members charge each other nothing**: the EU (28 members in 2016), NAFTA, ASEAN, Mercosur,
  the Eurasian Economic Union, the Gulf Cooperation Council, CARICOM, the Southern African Customs Union, the East African
  Community, ECOWAS, CEMAC, the Andean Community and the Central American common market. A country's general rate and its sector
  rules do not fall on a fellow member; a tariff aimed at that member in particular still does. Other deals (bilateral
  free-trade agreements, EFTA's with the EU, preferences for poor countries) are not in.

A country's general rate is not a tariff rule you can lift: it is its law, shown on the Trade screen as "By law". Its sector
rules are statutory tariffs, marked `(law)`: the country AI never lifts them, and the player can change their own.
The country AI counts the general rate when it decides whether more is needed, and in what a seller costs.

### Subsidies

A **subsidy** is the other side of the coin: where a tariff fills the treasury at the people's cost, a subsidy empties it for
their benefit, to prop up the country's own makers without keeping anyone's goods out. It names a **group of buildings** (the
groups the Building panel lists: buildings of one kind in one province, set to one product and worked one way) and says
**how many** of them it covers and at **what rate**. Five fields of wheat can have all five subsidised, or four; a field worked
two ways has two groups, either of which can be covered, or some of each.

Every week the treasury pays each covered building the rate times the value of what it makes, at today's prices. It is added to
what the building adds to the economy, so it pays the workers more, shows as profit (and is taxed), and can make a building
worth staffing that was not. When the treasury is empty the subsidies stop, and they follow the buildings: pull some down
and the cover shrinks. On the Building panel each group has `+$` and `-$` for one more or fewer covered, and a rate; by
console `subsidy <building> <good> <count> <percent> [ways]` in the selected province, and `subsidy list`. The treasury
readout counts them as expenses. (Subsidies on imports, the opposite of tariffs, are not in.)

### How the country AI uses them

Tariffs come first, subsidies after, an embargo last (`crates/moc-app/src/ai_trade.rs`).

- **Tariffs** against goods that undercut a main industry: from a pain (see above) of 0.1 for the conservative, 0.15 for the
  frugal (a duty is revenue), 0.4 for the protective (who want cheap goods and would sooner pay their makers), moved by
  opinion like the embargo bar. The rate is about the pain and a third again, between 10% and 60%; on the country that sends
  six tenths of the good if one does, otherwise on the good from everywhere. Not on what the country could not do without.
  It lifts them after a year once the goods are not hurting and the world's price is no longer well under home.
- **Hitting back:** a country that has been put under a tariff, and has come to think ill of the other for it, answers with a
  tariff on all of its goods, as high as the other's and no higher than 30% (the frugal, who live by trade, do not). It keeps it
  while the other's stands.
- **Subsidies** for the groups that make a good being undercut: the protective at a pain of 0.08, the conservative only
  when a tariff of 30% has not been enough (a quarter), the frugal never. The rate is about three quarters of the pain, between
  10% and 50%; only while what it pays is under a tenth of what it raises, and not for goods it makes next to none of. It stops
  when the good is no longer hurting.
- **Embargo** to protect an industry only once a tariff of at least 40% on the good from that country has not been enough.
- A buyer counts the tariff in what a seller costs, and the world market's price with any tariff on it, when it chooses whom
  to buy from.

### Not yet

Landlocked countries get to the sea by transit access, and by nothing else; land routes are not modelled. A country cannot refuse a trade a named buyer sets up with it. There are no shipping lanes, and the AI builds a port for a cut-off land or an island province that cannot carry what it needs, and no other.

### Personal boats

A port can be worked another way, *personal boats*: the fishing boats, lighters and outriggers that belong to the people
who sail them. They need no ships to buy and none to wear out, so no yard, and they carry a third of what a plain port
does. Their limit is **five ports to a province**: the sixth has to have real ships. They are for a small place to start with
and cannot carry a big one. The limit is a column in `modes.csv` (`limit`), checked whenever a port is set to the way or
moved into the group (the Building panel, the console and the country AI alike).

## Starting position (2016)

Every part of a country that is cut off from the rest and has people or industry, however small, and every province of
several islands that has them, starts with a port. A small place (one that five ports of personal boats can serve) gets them
and nothing else, with no yard; a bigger one gets wooden merchantmen and a yard beside them. The Pacific is not left out:
every islet that is its own province or its own piece of a country has one. The home part of a country with none is given
ports sized to what it has to carry for the rest.



Each country with a coast has ports sized to carry about fifteen percent of what it makes (units of weekly output,
against 20 capacity for a port worked the plain way and 120 for one with motor ships), with yards beside them for the
ships they wear out. Steel and diesel ports in countries that make iron and a fuel; wooden merchantmen elsewhere.

`tools/build-start-industry.py` gives each country with a fishing industry dry docks beside its fisheries, sized to the
boats they use (a fifth over). Countries with a middle income or better (over ten thousand dollars a head) that mine
iron and a fuel fish from trawlers (diesel where they mine oil, steam on coal otherwise) and build metal ships, forging
the hulls with oil where there is no coal; everyone else fishes from wooden boats. 

## The country AI

Countries nobody plays build dry docks like any other building that earns: when ships are dear, a yard pays. They do not
build ports (it is a public building, like schools and substations).

## Tests

`crates/moc-core/tests/trade.rs`.
