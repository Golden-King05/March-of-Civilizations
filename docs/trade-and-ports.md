# Trade and ports: the first steps

This is the framework trade will be built on. Nothing crosses a border yet: each country still has its own market. What is
here is the shipping a country needs before it can trade, and the number that says how much it can.

## Ships

Two goods, both made by a **dry dock** (`recipes.csv`):

| Good | Made from | Needs |
|---|---|---|
| Wooden ship | wood | nothing; as old as boats |
| Metal ship | iron and coal | `steam_shipping_lines` |

A dry dock is set to one of them, like a press is set to an oil. Its jobs are high-school work (`jobs.csv`). A ship costs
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

A port carries what its ships let it carry. After a week's yards have turned out their ships, a port gets the share of
what it asked for that was there: half the ships it wanted, half the capacity.

### Ports are public

A port earns little by itself, and most of what it does for a country is the trade it will let through. So, like a school
or a substation, **a port is never let go for want of profit**: it keeps its staff while the country works out how to
value it. How a port is rewarded for the trade it enables is the next piece of work.

## Starting position (2016)

`tools/build-start-industry.py` gives each country with a fishing industry dry docks beside its fisheries, sized to the
boats they use (a fifth over). Countries with a middle income or better (over ten thousand dollars a head) that mine
iron and a fuel fish from trawlers (diesel where they mine oil, steam on coal otherwise) and build metal ships, forging
the hulls with oil where there is no coal; everyone else fishes from wooden boats. No ports stand
at the start.

## The country AI

Countries nobody plays build dry docks like any other building that earns: when ships are dear, a yard pays. They do not
build ports (it is a public building, like schools and substations).

## Tests

`crates/moc-core/tests/trade.rs`.
