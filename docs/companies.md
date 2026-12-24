# Companies

A building stands where it stands whoever owns it. `CompanyBook` (`crates/moc-core/src/company.rs`) records how
many buildings of a building subtype in a province each company holds; the state has the rest. Production-method
groups of one subtype share that record.

## Who owns what at the start

The state keeps schools, public works, power stations, substations, pipelines, canals, ports and freight depots.
Everything else goes to companies, by line of business (`Sector`): grain, produce, plantation, ranching, fishing,
hunting, timber, mining, materials, energy, metals, machinery, food, dairy, textiles, candles, vehicles,
shipbuilding and housing.

Each country has its own companies, and none reaches into another country yet.

- **Companies with names** are parodies listed in `assets/economy/companies.csv`, each with its country, the years it
  appears and its lines. A company with more than one line is one company.
- **The rest** are named after the state they mostly work in ("Ohio Grain Company"). There is one for every 200
  buildings of a line or so, up to five companies a line, counting the named ones.
- `assets/economy/companies_later.csv` keeps the parodies for goods the game does not have yet (chips, phones,
  software, aircraft and so on). Nothing loads it.

A company starts with a fifth of the price of its buildings in the bank. A saved game from before companies gets
them when it is loaded.

## Each week

A company is credited with its share of what each of its buildings made or lost, then pays the **company tax** on
the total if it is above nothing. The rest goes to its bank. A state-owned building pays the state its share of
that building's profit instead (`docs/taxes.md`).

## What the government can do

- Set the two tax rates (Market panel, Budget).
- Choose production methods on any building, whoever owns it, and subsidise it.
- Switch or close only the buildings the state owns. What the player builds is the state's.

## Not yet

Companies do not build, buy, sell or go under, there are no stock exchanges, and nobody owns across a border.
