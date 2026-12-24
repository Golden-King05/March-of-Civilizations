# Taxes

A country takes a share of **every wage**, a share of the **profit of each building the state owns**, and a
**company tax** on what each company makes.

The wage share is one number for every country: `STANDARD_RATE` in `crates/moc-core/src/tax.rs`, a fifth (20%).
The other two start at the same fifth and are each government's to set, in the Budget tab of the Market panel
(`Country::tax_policy`). Other countries keep the standard rates.

## What is taxed

- **Wages.** Everything an employed person is paid, managers and teachers included, is taxed
  before they spend it, so they take home `pay × (1 − wage rate)`. That is the income they are
  placed in a tier by and budget from. The jobless on subsistence and the self-sufficient on their
  homesteads are not paid a wage and pay nothing.
- **State buildings' profit.** What a state-owned building keeps once its staff and managers are paid, out of
  what it adds (what it sells less what it consumes and what it costs to keep up). A building that loses money
  pays nothing and is not refunded. Schools and substations keep no profit.
- **Company tax.** Taken from a company, not from its buildings: a company's profits and losses across all its
  buildings are added up for the week, and the tax is on the total if it is above nothing (`docs/companies.md`).

## Where it goes

Each week the market works out what was raised (`Market::raised`), and the game adds it to the country's
treasury. The province's buildings panel shows last week's figure beside the treasury.

## The treasury readout

The first thing on the top bar is the player's treasury: the balance, and under it the week's
surplus (green, `+`) or deficit (red, `-`), which is what came in less what went out. Holding the
mouse over it lists last week's figures: the balance, the surplus or deficit, what came in (tax on
wages, state buildings' profit, company tax), which kinds of building and which provinces paid the most, and what went
out. Nothing goes out yet, so for now every week is a surplus. It is not drawn in an observer game.

## What it does not do yet

- Hiring, firing and where people move are still decided on **gross** pay, which is fair while
  every country's wage rate is the same.
- What the state does not take of its own buildings' profit still goes nowhere.
- Nothing is spent from the treasury on upkeep or services, so it only grows.
- Saves from before taxes load with the standard rate.
