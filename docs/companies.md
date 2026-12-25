# Companies

A building stands where it stands whoever owns it. `CompanyBook` (`crates/moc-core/src/company.rs`) records how
many buildings of a building subtype in a province each company holds; the state has the rest. Production-method
groups of one subtype share that record.

## Who owns what at the start

The state keeps schools, public works, power stations, substations, pipelines, canals, ports and freight depots.
Everything else goes to companies, by line of business (`Sector`): grain, produce, plantation, ranching, fishing,
hunting, timber, mining, materials, energy, metals, machinery, food, dairy, textiles, candles, vehicles,
shipbuilding and housing. A last line, investment, owns no buildings: it buys and sells shares.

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

## Construction

Companies build with a share of each state's construction labour and pay with their own money, at the price the state
would pay; their sites draw materials from the market like anyone's. The government says how much
(`Allocation`, `crates/moc-core/src/construction.rs`): a share of every state's labour, or a fixed amount a week for
the whole country, shared among the states by what each can build with. A state can have a setting of its own, which
wins over the country's. Every country starts at half. Companies only hold labour back while they have a site there;
the state's sites have the rest. At nothing, companies stop building.

## What companies decide

Once a week, on its country's day (`crates/moc-app/src/ai/companies.rs`):

- They look at 60 provinces spread across the country, different ones each week, and reckon what one more building would add, as a country's AI does
  (`docs/country-ai.md`), counting what is already being built as supply. A building must pay for itself in under five
  years, and its materials must be there to buy.
- A company orders only what it can pay for. If the country is short of a good, a company that **uses** it gets first
  claim to make it, and takes up that line of business: a food company may start a dairy herd of its own.
- If nobody in a line can pay for something badly wanted that would pay for itself within two years, a new company is
  founded, with its owners' money, and builds it. That happens at most once in eight weeks in a country, and not in a
  line that already has five companies there.
- A country's companies place at most six orders a week, each for a different good and in a different state, of up to
  four buildings. A state has no more company sites under way than one for every four labour a week they may use
  there (at most eight), so a state with little to build with finishes one before starting the next.
- Buildings of theirs standing idle are set to the best thing they could make.

## Trading

(`crates/moc-core/src/company_market.rs`)

- A company that has had less than nothing in the bank for 26 weeks is broken up. Its buildings are sold at half what
  they cost to companies in the same line; what nobody can pay for goes to the state.
- Every four weeks, one company that is losing money and nearly out of it is bought whole by a richer one in its line,
  at a fifth over what its buildings are worth, and others losing money sell some of their worst buildings.
- A building is worth 60% of what it costs to put up, plus a year of what it earns. An owner doing well asks a fifth
  more than that; one losing money takes a fifth less.

## What the government can do

- Set the two tax rates and what companies may build (Market panel, Budget; the construction readout on the top bar
  goes there). A state's own limit is on the Buildings tab of any of its provinces.
- Choose production methods on any building, whoever owns it, and subsidise it.
- Switch or close only the buildings the state owns. What the player builds is the state's.
- In its own provinces, offer a company a price for its buildings (refused under what it asks), and put state
  buildings up for sale: a company in that line buys each week it can pay what they are worth.

Founding, building, buying, take-overs, exchanges opened, listings and closures are listed under **Lately** on the
Companies tab.

## Stock exchanges

(`crates/moc-core/src/exchange.rs`)

An exchange stands in a province and carries companies of its own country. It is not a building anyone can order:
a campaign starts with parodies of the real ones (`assets/economy/exchanges.csv`, each in the most lived-in
province of its state), and a government opens more from the Market panel's **Stock exchanges** tab for 100,000
GSC, picking the province on the map. It opens at once and employs nobody. All exchanges are alike, and none has a
limit on the companies it carries. A country the game runs opens one only if it has none, has at least five
companies and can spare the price twice over.

**Going public.** The companies with names start listed, with households holding 30% of each. After that, every
four weeks a country's most valuable private company that means to go public does, on the exchange in its own state
or else the one carrying fewest. About a third of companies never do.

**Price.** A company is worth its bank, 60% of what its buildings cost, the shares it holds and ten years of what it
has been making (smoothed over some months), less one year of it if it has been losing. Its shares move a tenth of
the way to that each week. There is no chance in it: a price falls because the company earns less. No share is
priced before a campaign is three months old, since the first weeks' earnings say little.

**History.** Each week's price, and what all the shares on each exchange are worth, are written down and kept for
five years (`HISTORY_WEEKS`), saved with the campaign, and drawn on the exchanges tab. A save from before has none
and starts filling in the week it is loaded.

**Dividends.** Each week a listed company pays, by the share, half of what it has been making and of what its own
shares paid it. The part due to its founders stays in the company. The government's part goes to the treasury,
households' is spent the week after, and other companies' goes to their banks.

**Who holds shares.** Whatever nobody else holds is with the founders, who are outside the game's money.

- **Households** put 2% of what they save each week into shares, and sell out of companies losing money. The founders
  keep at least 40% at the market price.
- **The government** buys and sells 5% at a time, and can never hold more than 49% of a company.
- **Investment companies** (parodies, seeded with a little money where there are exchanges; a new exchange founds
  one if the country has none) buy whatever pays best for its price, up to 30% of a company. Now and then one that
  holds a quarter of a company buys it up to just over half at a fifth over the price: the company carries on under
  its own name. The government's shares are never taken.
- A company that takes another over whole (above) pays its shareholders for theirs.

**Tax.** Every trade in shares is taxed, 1% to begin with and at most 10%, set under Market, Budget. The
government's own trades are not.

Most of the trading is between one holder and another: each week part of every listed company's shares (all but the
government's) changes hands. That leaves households, investment companies and founders with as much as before, so
only the tax moves: households pay their part out of savings, investment companies out of their banks, founders from
outside the game's money. A higher tax slows trading: 3% a week changes hands untaxed (about one and a half times
over in a year, as in the United States), 0.6% at a tax of 1%, and under 0.1% at 10%. So the tax raises 0.006% of
the market a week at 1% and only a little more at 10%.

A saved game from before exchanges gets the starting ones when it is loaded.

## Not yet

A government cannot take a company over, one exchange is as good as another, companies do not switch a working
building to another subtype, and nobody owns or lists across a border.
