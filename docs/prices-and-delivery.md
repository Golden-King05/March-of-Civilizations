# Prices and delivery

A good does not cost the same everywhere in a country.

- **Where it is made** it costs the market price, the one supply and demand set.
- **Everywhere else** it costs that and a delivery charge: 2% for leaving the province, and 6% for each 1,000 km over
  the country's own land to the nearest maker, at most 50%. Land no road joins to a maker (another island) pays 25%.
  Those are the charges with enough haulage at an ordinary price. Short of it, or with dear haulage, they rise, to
  four times as much where everything is carried by hand, and never above 100% (`logistics.md`).
- **The country's price**, the one the Market screen shows, is the average of its provinces' prices weighted by their
  people. A good made in one corner of a large country is dearer to it than one made all over.

A workplace buys what it works on, and sells what it makes, at the price in its own province, so a factory beside its
suppliers does better than one far from them. Households are planned for the country as a whole and pay the average.
Hovering a good on the Market screen shows its price where it is made, its dearest price, and the price in the
province picked on the map.

A good made nowhere in the country (an import) has no charge yet. Electricity and housing are priced province by
province in their own ways.

The charges are worked out in `moc-core/src/delivery.rs` from the map (`GameState::freight_map`, seeded when a game
begins or loads). Only a good whose makers have moved is routed again. On the 2016 start this costs little enough to
be hard to tell from the run-to-run noise in the weekly step.
