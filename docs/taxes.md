# Taxes

A country takes a share of **every wage** and of **every building's profit**.

For now the share is one stagnant number, the same for every country: `STANDARD_RATE` in
`crates/moc-core/src/tax.rs`, a fifth (20%) of both. There are no tax laws yet. When there are, a
law sets a country's `Taxes { wage, profit }` (they live on its market, `market.taxes`) and nothing
else has to change.

## What is taxed

- **Wages.** Everything an employed person is paid, managers and teachers included, is taxed
  before they spend it, so they take home `pay × (1 − wage rate)`. That is the income they are
  placed in a tier by and budget from. The jobless on subsistence and the self-sufficient on their
  homesteads are not paid a wage and pay nothing.
- **Profit.** What a building keeps once its staff and managers are paid, out of what it adds
  (what it sells less what it consumes and what it costs to keep up). A building that loses money
  pays no tax and is not refunded. Schools and substations are public and keep no profit.

## Where it goes

Each week the market works out what the two taxes raised (`Market::raised`), and the game adds it
to the country's treasury. The province's buildings panel shows last week's figure beside the
treasury.

## The treasury readout

The first thing on the top bar is the player's treasury: the balance, and under it the week's
surplus (green, `+`) or deficit (red, `-`), which is what came in less what went out. Holding the
mouse over it lists last week's figures: the balance, the surplus or deficit, what came in (tax on
wages, tax on profit), which kinds of building and which provinces paid the most, and what went
out. Nothing goes out yet, so for now every week is a surplus. It is not drawn in an observer game.

## What it does not do yet

- Hiring, firing and where people move are still decided on **gross** pay, which is fair while
  every country's rate is the same.
- The owners' after-tax profit still goes nowhere: profit has no owner to receive it yet.
- Nothing is spent from the treasury on upkeep or services, so it only grows.
- Saves from before taxes load with the standard rate.
