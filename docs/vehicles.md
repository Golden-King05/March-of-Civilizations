# Vehicles, their parts, and horses

## The chain

**Parts Works** make one part each; a **Vehicle Plant** puts vehicles together from them. Each is one building with
building subtypes, so switching what one makes is a conversion job (a Vehicle Plant retools at a quarter of the price
of a new one, `subtypes.csv`).

| Parts Works building subtype | Made from | Needs |
|---|---|---|
| Motorcycle engines | iron, steel | Internal combustion |
| Car engines (cars, SUVs, pickups) | iron, steel | Internal combustion |
| Semi-truck engines | steel, iron | Diesel engine |
| Tyres | rubber, steel | The automobile |
| Car batteries | lead | Internal combustion |
| EV batteries | lithium, nickel, cobalt, copper | Lithium-ion batteries |

| Vehicle Plant building subtype | Made from | Needs |
|---|---|---|
| Motorcycles | motorcycle engine, tyres, car battery, steel | Internal combustion |
| Cars | car engine, tyres, car battery, steel, glass | The automobile |
| SUVs, Pickup trucks | the same, in other amounts | The assembly line |
| Semi-trucks | semi-truck engine, tyres, car battery, steel | Diesel engine |
| Electric motorcycles, cars, SUVs, pickups, semi-trucks | EV battery, tyres, steel, copper (glass for the three with windows) | Electric vehicles |

A thing made of several materials has a row for each in `recipes.csv`; the first names the technology.

**Production methods** (`modes.csv`): both buildings choose how they assemble (by hand, moving line, lean production,
robot line). Car engines can be petrol, diesel, turbocharged or hybrid; semi-truck engines diesel or natural gas;
tyres cross-ply or radial; EV batteries nickel and cobalt or iron phosphate.

**Nothing burns fuel yet.** Petrol, diesel and charging wait for the oil and gas rework, with the refinery.

## Who buys them

`needs.csv`: *riding* (horses and motorcycles, everyone), *motorcars* (cars, SUVs, pickups and their electric forms,
and horses, from the fourth income tier). Households do not buy semi-trucks: freight depots buy what they haul with and
wear out (`logistics.md`).
Vehicles are made to order: nobody wants one until somebody makes it. The split goes by price. The Old Order Amish
will not have a motor vehicle, and so go on by horse.

## Horses

A pasture set to horses now makes **horses**. Its other production method, **Horses for meat**, makes horse meat and
hides and no horses (a method's `drops` column in `modes.csv`). Several English-speaking and Jewish peoples will not
eat horse (`tastes.csv`).

## The 2016 start

`vehicle_plants_2016.csv` says what each country made that year and in which states. The totals of motor vehicles are
OICA's; the split between cars, SUVs, pickups, semi-trucks and electric cars, and the motorcycle figures, are
estimates. One plant stands for 2 million cars (10 million motorcycles, 1 million semi-trucks, 400,000 electric cars),
and the Parts Works to feed them stand in the same country. Shares of the horse herds are
kept for meat in the countries that eat it (also estimates, `seed_horse_meat`).

**Known gaps**: the 2016 start has no aluminium smelters, so engines are iron and steel. After a game year most
vehicle plants are half to fully staffed; parts works are lower, mostly for want of rubber and steel.
