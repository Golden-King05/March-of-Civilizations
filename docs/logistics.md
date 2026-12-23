# Logistics: hauling goods over land

Goods made in one province and wanted in another have to be taken there. Freight depots do that.

## What there is to haul

Each week a country's need for freight is every traded good that was both made and wanted, times the kilometres it
comes on average from its makers (`delivery.rs`). One unit of freight takes one unit of goods 10,000 km. Electricity
and housing stay where they are made. Sea trade is carried on trade capacity, as before (`trade-and-ports.md`).

## Freight depots

A freight depot is a building that nobody builds or demolishes. Its building subtype is what it hauls with:

| Building subtype | Hauls a week | Runs on | Needs |
|---|---|---|---|
| Semi-truck haulage | 5 | diesel | Diesel Engine |
| Electric semi haulage | 5 | electricity | Electric Vehicles |
| Pickup haulage (and electric) | 1.8 | gasoline (electricity) | Assembly Line (Electric Vehicles) |
| SUV haulage (and electric) | 1.2 | gasoline (electricity) | Assembly Line (Electric Vehicles) |
| Car haulage (and electric) | 1.0 | gasoline (electricity) | Automobile (Electric Vehicles) |
| Horse and cart haulage | 0.6 | oats, barley, maize | nothing |

Motorcycles carry no freight. Motor depots also use up lubricants. The fuels come from refineries (`oil.md`).

Depots open and close on their own (`freight.rs`):

- Where they haul less than there is, a quarter of the shortfall opens each week, spread over the country's states by
  their people, in each state's largest province. The kind opened is the one that hauls most for its cost, out of what
  the country knows how to run and can buy (or already runs).
- Where they could haul 1.4 times what there is, a tenth of the excess closes, the dearest to run first.
- Depots hire drivers like any workplace and keep them whether or not the week pays, and they buy vehicles to replace
  worn ones. Where the fuel or feed cannot be had they haul as little as half as much, and a fifth less again where
  no new vehicles can be had.

## The depots a campaign starts with

A campaign opens with its depots standing and fully staffed. How much there is to haul is only known once a week has
been traded, so setting a campaign up trades one week on a copy of the world (about a second), then places the depots
with a margin of 1.4, since the rest of industry is still taking people on. A country with nothing to haul gets none;
its first depots arrive as a whole staffed fleet when it first has something. That is the case for every country in
1836, which starts with no industry, so its depots are horse and cart ones that appear as industry does.

## From horse and cart to motor vehicles

Nobody orders the change. Each week 0.5% of a country's outdated depots change over (at least one every twenty
weeks), which is half of them in under three years:

- A depot is outdated when another way hauls at least 25% more for its cost and its vehicles are on sale.
- If the best way the country knows has nobody selling its vehicle, the depots order it anyway, as many as they would
  wear out, so that there is a reason to build it.
- Cars rarely win over horses, since they burn a lot of fuel for what they carry. Semi-trucks (Diesel Engine, 1897)
  and pickups (Assembly Line, 1913) are what horses give way to, if prices agree.

The same rule later moves depots from one motor vehicle to a better one.

## When haulage runs short

Goods still arrive. What depots do not haul is carried by hand, which costs four times the ordinary delivery charge.
Dear haulage raises the charge too, up to 2.5 times. So a logistics shortage makes things slow to move in the only way
the economy can show it: they cost much more away from where they are made.

The Economy panel's Goods tab shows the share of the country's hauling that depots did last week, and a depot's own
page says the same. Depots appear in a province's building list where they stand.

## Not yet

- Roads: distance is measured province to province as though there were roads everywhere.
- Delivery is a price, not a delay: goods reach their buyers the week they are made.
