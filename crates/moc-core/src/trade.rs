//! Trade between markets.
//!
//! Each country has a market of its own. A **trade** is a standing order to move some number of units of one good a
//! week across the border: to take them in (an **import**) or to send them out (an **export**), from or to the
//! **world market** or, for an import, a named country.
//!
//! What moves is limited by **trade capacity** (`docs/trade-and-ports.md`), which ports make. A country has one pool of
//! it, and it is shared: every unit imported and every unit exported uses one, so a country that imports to its limit
//! can export nothing. Orders are served oldest first.
//!
//! # The world market
//!
//! The world market is not a place. Nobody lives in it and nobody consumes anything there; it is a price for each good
//! and a meeting point. Countries put goods in (their world exports) and take goods out (their world imports), and
//! the price is what moves the two together: when more is offered than is wanted the price falls, when more is wanted
//! than is offered it rises, a tenth a week, without limit but for a band of ten times either way around where it
//! began. Nobody buying at all and the price decays week on week; nobody selling and it climbs the same way.
//!
//! Only what is bought is paid for. If five thousand units are offered and three thousand wanted, three thousand
//! change hands, the sellers' share of it each, and the rest never leaves the country that made it.
//!
//! # Between two countries
//!
//! An import can name a country. The units come out of that country's market (its own domestic supply, and its own
//! trade capacity) at its own price, and it is paid for them. Nothing here asks the other country's leave, yet: that
//! is for diplomacy to add.
//!
//! # The week
//!
//! Orders are settled once a week, before the markets resolve, from what each market saw last week: the supply it had,
//! the price it set and the capacity its ports made. What was delivered then enters the market as extra supply (an
//! import) or extra demand (an export), so the price at home answers to it, and the money moves at the price of the
//! week it was bought.

use std::collections::BTreeMap;

use crate::tr;
use serde::{Deserialize, Serialize};

use crate::country::CountryTag;
use crate::economy::GoodId;

/// How far the world price moves in a week when everything on one side goes unmatched: ten percent.
pub const WORLD_STEP: f32 = 0.10;
/// How far the world price can wander from where it began, either way.
pub const WORLD_BAND: f32 = 10.0;
/// The price of a good nobody has priced anywhere yet.
pub const FIRST_PRICE: f32 = 10.0;

/// Which way the goods go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    Import,
    Export,
}

impl Direction {
    pub fn name(self) -> String {
        match self {
            Direction::Import => tr!("trade.direction.import"),
            Direction::Export => tr!("trade.direction.export"),
        }
    }
}

/// The other end of a trade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Partner {
    /// The world market, at the world price.
    World,
    /// One country, at its own price. Imports only.
    Country(CountryTag),
}

/// What a trade did in the week just settled.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Settled {
    /// Units that moved.
    pub delivered: f32,
    /// What each unit cost or fetched.
    pub price: f32,
    /// What the same unit was worth in the market at home.
    pub domestic: f32,
}

/// One standing order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Trade {
    pub id: u32,
    pub country: CountryTag,
    pub direction: Direction,
    pub good: GoodId,
    /// Units a week it asks for.
    pub amount: f32,
    pub partner: Partner,
    #[serde(default)]
    pub last: Settled,
}

impl Trade {
    /// What the week's trade made or lost the country against selling or buying at home: an import is worth what
    /// it saved over the price at home, an export what it fetched over it.
    pub fn profit(&self) -> f32 {
        let per_unit = match self.direction {
            Direction::Import => self.last.domestic - self.last.price,
            Direction::Export => self.last.price - self.last.domestic,
        };
        per_unit * self.last.delivered
    }

    /// The money that went through the treasury: negative for an import, positive for an export.
    pub fn cash(&self) -> f32 {
        let money = self.last.price * self.last.delivered;
        match self.direction {
            Direction::Import => -money,
            Direction::Export => money,
        }
    }
}

/// Every standing order in the world.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TradeLedger {
    next: u32,
    trades: Vec<Trade>,
}

impl TradeLedger {
    /// Puts an order in. Refuses what makes no sense: no goods, a country trading with itself, an export to one
    /// country (a country that sells sells to the world).
    pub fn add(
        &mut self,
        country: CountryTag,
        direction: Direction,
        good: GoodId,
        amount: f32,
        partner: Partner,
    ) -> Result<u32, String> {
        if !amount.is_finite() || amount <= 0.0 {
            return Err("a trade is for some amount above zero".to_owned());
        }
        match (direction, partner) {
            (Direction::Export, Partner::Country(_)) => {
                return Err(
                    "a country sells to the world market; it cannot export to one country"
                        .to_owned(),
                );
            }
            (_, Partner::Country(other)) if other == country => {
                return Err("a country cannot trade with itself".to_owned());
            }
            _ => {}
        }
        self.next += 1;
        self.trades.push(Trade {
            id: self.next,
            country,
            direction,
            good,
            amount,
            partner,
            last: Settled::default(),
        });
        Ok(self.next)
    }

    /// Takes an order out, if there is one.
    pub fn remove(&mut self, id: u32) -> bool {
        let before = self.trades.len();
        self.trades.retain(|trade| trade.id != id);
        self.trades.len() != before
    }

    /// Changes how much an order asks for; zero or less takes it out.
    pub fn set_amount(&mut self, id: u32, amount: f32) -> Result<(), String> {
        if !amount.is_finite() {
            return Err("that is not an amount".to_owned());
        }
        if amount <= 0.0 {
            return if self.remove(id) {
                Ok(())
            } else {
                Err(format!("there is no trade {id}"))
            };
        }
        match self.trades.iter_mut().find(|trade| trade.id == id) {
            Some(trade) => {
                trade.amount = amount;
                Ok(())
            }
            None => Err(format!("there is no trade {id}")),
        }
    }

    pub fn get(&self, id: u32) -> Option<&Trade> {
        self.trades.iter().find(|trade| trade.id == id)
    }

    pub fn all(&self) -> &[Trade] {
        &self.trades
    }

    /// One country's orders, oldest first.
    pub fn of(&self, country: CountryTag) -> impl Iterator<Item = &Trade> {
        self.trades
            .iter()
            .filter(move |trade| trade.country == country)
    }

    /// Drops the orders of countries that are gone.
    pub fn retain_countries(&mut self, keep: impl Fn(CountryTag) -> bool) {
        self.trades.retain(|trade| {
            keep(trade.country)
                && match trade.partner {
                    Partner::Country(other) => keep(other),
                    Partner::World => true,
                }
        });
    }
}

/// What the world market has for one good.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct WorldQuote {
    /// The price now: what a unit costs to take out and fetches to put in.
    pub price: f32,
    /// Where it began, which is what its band is measured from.
    pub anchor: f32,
    /// Units put in last week.
    pub offered: f32,
    /// Units asked for last week.
    pub wanted: f32,
    /// Units that changed hands.
    pub sold: f32,
}

/// The world market's prices.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WorldMarket {
    quotes: BTreeMap<GoodId, WorldQuote>,
}

impl WorldMarket {
    /// What the world market has for a good: all zeroes (no price) if nothing has ever been traded in it.
    pub fn quote(&self, good: GoodId) -> WorldQuote {
        self.quotes.get(&good).copied().unwrap_or_default()
    }

    /// Every good that has a world price.
    pub fn quotes(&self) -> impl Iterator<Item = (GoodId, WorldQuote)> + '_ {
        self.quotes.iter().map(|(good, quote)| (*good, *quote))
    }

    /// The price, or `None` before the good has been traded.
    pub fn price(&self, good: GoodId) -> Option<f32> {
        self.quotes
            .get(&good)
            .map(|quote| quote.price)
            .filter(|price| *price > 0.0)
    }
}

/// What one country's trades did to its market and its treasury in a week.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Flows {
    /// Units that came in, by good: extra supply at home.
    pub imports: BTreeMap<GoodId, f32>,
    /// Units that went out, by good: extra demand at home.
    pub exports: BTreeMap<GoodId, f32>,
    /// What was paid for what came in.
    pub spent: f64,
    /// What was paid for what went out.
    pub earned: f64,
    /// Trade capacity used.
    pub used: f32,
    /// What the country's tariffs raised on what came in.
    pub duties: f64,
    /// Units that came in, by where they came from and what they were.
    pub imports_from: BTreeMap<(CountryTag, GoodId), f32>,
    /// Units that went out, by where they went and what they were.
    pub exports_to: BTreeMap<(CountryTag, GoodId), f32>,
}

impl Flows {
    /// What the treasury gains in the week, negative when imports cost more than exports fetched.
    pub fn net(&self) -> f64 {
        self.earned - self.spent + self.duties
    }
}

/// One country's goods that went into another's market in the week just settled.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PairFlow {
    pub exporter: CountryTag,
    pub importer: CountryTag,
    pub good: GoodId,
    pub units: f32,
}

/// What a market saw last week of one good: what it had to sell, and what it set the price at.
#[derive(Debug, Clone, Copy, Default)]
pub struct Seen {
    pub supply: f32,
    pub price: f32,
}

/// Settles a week's trades.
///
/// - `capacity` is what each country's ports made.
/// - `seen` is what a country's market saw of a good.
/// - `reference` is what a good is worth around the world before the world market has priced it.
/// - `access` is how much of what one country makes may be sold into another's market, from 0 (embargoed) to 1: it
///   is what an embargo does, to the world market's meeting of offers and wants as to a trade between two countries.
/// - `tariff` is what the importing country (first) charges on a good from the exporting one (second), as a share of
///   the price: it keeps out part of what would come in ([`crate::tariff::wedge`]) and raises a duty on what does.
///
/// Updates the orders' last-week record and the world prices, and returns what each country's market and treasury
/// have to take in.
pub fn settle(
    ledger: &mut TradeLedger,
    world: &mut WorldMarket,
    capacity: &dyn Fn(CountryTag) -> f32,
    seen: &dyn Fn(CountryTag, GoodId) -> Seen,
    reference: &dyn Fn(GoodId) -> f32,
    access: &dyn Fn(CountryTag, CountryTag) -> f32,
    tariff: &dyn Fn(CountryTag, CountryTag, GoodId) -> f32,
) -> BTreeMap<CountryTag, Flows> {
    let mut flows: BTreeMap<CountryTag, Flows> = BTreeMap::new();
    let mut room: BTreeMap<CountryTag, f32> = BTreeMap::new();
    let mut stock: BTreeMap<(CountryTag, GoodId), f32> = BTreeMap::new();
    let room_of = |room: &mut BTreeMap<CountryTag, f32>, tag: CountryTag| -> f32 {
        *room.entry(tag).or_insert_with(|| capacity(tag).max(0.0))
    };

    // 1. Each country's own capacity, oldest order first. An export cannot send more than the country had to sell.
    let mut asked = vec![0.0f32; ledger.trades.len()];
    for (index, trade) in ledger.trades.iter().enumerate() {
        let left = room_of(&mut room, trade.country);
        let mut give = trade.amount.min(left);
        if trade.direction == Direction::Export {
            let had = stock
                .entry((trade.country, trade.good))
                .or_insert_with(|| seen(trade.country, trade.good).supply.max(0.0));
            give = give.min(*had);
            *had -= give;
        }
        asked[index] = give;
        *room.entry(trade.country).or_default() -= give;
    }

    // 2. The world market: what is offered against what is wanted, good by good.
    let mut offered: BTreeMap<GoodId, f32> = BTreeMap::new();
    let mut wanted: BTreeMap<GoodId, f32> = BTreeMap::new();
    for (index, trade) in ledger.trades.iter().enumerate() {
        if trade.partner != Partner::World {
            continue;
        }
        let side = match trade.direction {
            Direction::Export => &mut offered,
            Direction::Import => &mut wanted,
        };
        *side.entry(trade.good).or_default() += asked[index];
    }
    let mut world_delivered = vec![0.0f32; ledger.trades.len()];
    // Who sent what to whom on the world market: (exporter, importer, good, units).
    let mut world_pairs: Vec<(CountryTag, CountryTag, GoodId, f32)> = Vec::new();
    // What tariffs raised, by the country that charged them.
    let mut duties: BTreeMap<CountryTag, f64> = BTreeMap::new();
    let mut world_price: BTreeMap<GoodId, f32> = BTreeMap::new();
    let goods: Vec<GoodId> = offered
        .keys()
        .chain(wanted.keys())
        .copied()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    for good in goods {
        let (put, asked_for) = (
            offered.get(&good).copied().unwrap_or(0.0),
            wanted.get(&good).copied().unwrap_or(0.0),
        );
        let quote = world.quotes.entry(good).or_default();
        if quote.price <= 0.0 {
            let first = reference(good);
            quote.price = if first > 0.0 { first } else { FIRST_PRICE };
            quote.anchor = quote.price;
        }
        let price = quote.price;
        let matched = put.min(asked_for);
        quote.offered = put;
        quote.wanted = asked_for;
        quote.sold = matched;
        // The week is settled at the price it opened at; the price then moves for the next.
        let top = put.max(asked_for);
        if top > 0.0 {
            let imbalance = (asked_for - put) / top;
            quote.price = (price * (1.0 + WORLD_STEP * imbalance))
                .clamp(quote.anchor / WORLD_BAND, quote.anchor * WORLD_BAND);
        }
        world_price.insert(good, price);
        // Who gets what from whom: each importer asks the exporters it may buy from in proportion to what they offer,
        // and an exporter asked for more than it has gives every asker the same share of it. With no embargo anywhere
        // that is the same as everybody sharing alike in what was matched.
        let exporters: Vec<(usize, CountryTag)> = ledger
            .trades
            .iter()
            .enumerate()
            .filter(|(index, trade)| {
                trade.partner == Partner::World
                    && trade.direction == Direction::Export
                    && trade.good == good
                    && asked[*index] > 0.0
            })
            .map(|(index, trade)| (index, trade.country))
            .collect();
        let importers: Vec<(usize, CountryTag)> = ledger
            .trades
            .iter()
            .enumerate()
            .filter(|(index, trade)| {
                trade.partner == Partner::World
                    && trade.direction == Direction::Import
                    && trade.good == good
                    && asked[*index] > 0.0
            })
            .map(|(index, trade)| (index, trade.country))
            .collect();
        let mut requested: Vec<Vec<f32>> = Vec::with_capacity(importers.len());
        let mut asked_of = vec![0.0f32; exporters.len()];
        for (want_index, buyer) in &importers {
            let visible: Vec<f32> = exporters
                .iter()
                .map(|(offer_index, seller)| {
                    asked[*offer_index]
                        * if seller == buyer {
                            0.0
                        } else {
                            access(*seller, *buyer).clamp(0.0, 1.0)
                        }
                })
                .collect();
            let total: f32 = visible.iter().sum();
            let want = asked[*want_index].min(total);
            let row: Vec<f32> = visible
                .iter()
                .map(|seen| {
                    if total > 0.0 {
                        want * seen / total
                    } else {
                        0.0
                    }
                })
                .collect();
            for (slot, part) in asked_of.iter_mut().zip(&row) {
                *slot += part;
            }
            requested.push(row);
        }
        for (row, (want_index, buyer)) in requested.iter().zip(&importers) {
            for (i, part) in row.iter().enumerate() {
                let offer_index = exporters[i].0;
                let scale = if asked_of[i] > asked[offer_index] {
                    asked[offer_index] / asked_of[i]
                } else {
                    1.0
                };
                // What the importer's tariff keeps out of it, and the duty on what is let in.
                let rate = tariff(*buyer, exporters[i].1, good);
                let kept =
                    part * scale * crate::tariff::wedge(rate, price, seen(*buyer, good).price);
                world_delivered[*want_index] += kept;
                world_delivered[offer_index] += kept;
                if kept > 0.0 {
                    world_pairs.push((exporters[i].1, *buyer, good, kept));
                    if rate > 0.0 {
                        *duties.entry(*buyer).or_default() +=
                            f64::from(kept) * f64::from(price) * f64::from(rate);
                    }
                }
            }
        }
    }
    // A good nobody traded this week shows no activity.
    for (good, quote) in world.quotes.iter_mut() {
        if !world_price.contains_key(good) {
            quote.offered = 0.0;
            quote.wanted = 0.0;
            quote.sold = 0.0;
        }
    }

    // 3. Delivery, and the records.
    let mut delivered = vec![0.0f32; ledger.trades.len()];
    let mut prices = vec![0.0f32; ledger.trades.len()];
    for (index, trade) in ledger.trades.iter().enumerate() {
        if let Partner::World = trade.partner
            && let Some(price) = world_price.get(&trade.good)
        {
            delivered[index] = world_delivered[index];
            prices[index] = *price;
        }
    }
    // A country that is asked for goods sells out of its own market, from what is left of its capacity and supply
    // after its own orders.
    for (index, trade) in ledger.trades.iter().enumerate() {
        let Partner::Country(seller) = trade.partner else {
            continue;
        };
        let price = seen(seller, trade.good).price;
        let left = room_of(&mut room, seller);
        let had = stock
            .entry((seller, trade.good))
            .or_insert_with(|| seen(seller, trade.good).supply.max(0.0));
        let rate = tariff(trade.country, seller, trade.good);
        let give = (asked[index]
            * access(seller, trade.country).clamp(0.0, 1.0)
            * crate::tariff::wedge(rate, price, seen(trade.country, trade.good).price))
        .min(left)
        .min(*had)
        .max(0.0);
        if price <= 0.0 || give <= 0.0 {
            continue;
        }
        *had -= give;
        *room.entry(seller).or_default() -= give;
        if rate > 0.0 {
            *duties.entry(trade.country).or_default() +=
                f64::from(give) * f64::from(price) * f64::from(rate);
        }
        delivered[index] = give;
        prices[index] = price;
        let sold = flows.entry(seller).or_default();
        *sold.exports.entry(trade.good).or_default() += give;
        sold.earned += f64::from(give) * f64::from(price);
        sold.used += give;
        *sold
            .exports_to
            .entry((trade.country, trade.good))
            .or_default() += give;
        flows
            .entry(trade.country)
            .or_default()
            .imports_from
            .entry((seller, trade.good))
            .and_modify(|units| *units += give)
            .or_insert(give);
    }
    for (seller, buyer, good, units) in world_pairs {
        *flows
            .entry(seller)
            .or_default()
            .exports_to
            .entry((buyer, good))
            .or_default() += units;
        *flows
            .entry(buyer)
            .or_default()
            .imports_from
            .entry((seller, good))
            .or_default() += units;
    }
    for (index, trade) in ledger.trades.iter_mut().enumerate() {
        let units = delivered[index];
        trade.last = Settled {
            delivered: units,
            price: prices[index],
            domestic: seen(trade.country, trade.good).price,
        };
        if units <= 0.0 {
            continue;
        }
        let own = flows.entry(trade.country).or_default();
        own.used += units;
        let money = f64::from(units) * f64::from(prices[index]);
        match trade.direction {
            Direction::Import => {
                *own.imports.entry(trade.good).or_default() += units;
                own.spent += money;
            }
            Direction::Export => {
                *own.exports.entry(trade.good).or_default() += units;
                own.earned += money;
            }
        }
    }
    for (importer, duty) in duties {
        flows.entry(importer).or_default().duties += duty;
    }
    flows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(code: &str) -> CountryTag {
        CountryTag::new(code).unwrap()
    }

    const WOOD: GoodId = GoodId(1);
    const BEEF: GoodId = GoodId(2);

    fn run(
        ledger: &mut TradeLedger,
        world: &mut WorldMarket,
        capacity: f32,
    ) -> BTreeMap<CountryTag, Flows> {
        settle(
            ledger,
            world,
            &|_| capacity,
            &|_, _| Seen {
                supply: 100.0,
                price: 12.0,
            },
            &|_| 10.0,
            &|_, _| 1.0,
            &|_, _, _| 0.0,
        )
    }

    #[test]
    fn a_trade_is_for_something_between_two_different_parties() {
        let mut ledger = TradeLedger::default();
        let usa = tag("USA");
        assert!(
            ledger
                .add(usa, Direction::Import, BEEF, 0.0, Partner::World)
                .is_err()
        );
        assert!(
            ledger
                .add(usa, Direction::Import, BEEF, 5.0, Partner::Country(usa))
                .is_err()
        );
        assert!(
            ledger
                .add(
                    usa,
                    Direction::Export,
                    BEEF,
                    5.0,
                    Partner::Country(tag("CAN"))
                )
                .is_err()
        );
        assert!(
            ledger
                .add(usa, Direction::Import, BEEF, 5.0, Partner::World)
                .is_ok()
        );
    }

    #[test]
    fn imports_and_exports_share_one_pool_of_capacity() {
        let (usa, can) = (tag("USA"), tag("CAN"));
        let mut ledger = TradeLedger::default();
        let mut world = WorldMarket::default();
        // The import comes first and uses all the capacity: nothing is left to export.
        ledger
            .add(usa, Direction::Import, BEEF, 30.0, Partner::World)
            .unwrap();
        ledger
            .add(usa, Direction::Export, WOOD, 30.0, Partner::World)
            .unwrap();
        // Canada sends what the American asks for.
        ledger
            .add(can, Direction::Export, BEEF, 30.0, Partner::World)
            .unwrap();
        let flows = run(&mut ledger, &mut world, 30.0);
        assert_eq!(flows[&usa].imports[&BEEF], 30.0);
        assert!(!flows[&usa].exports.contains_key(&WOOD));
        assert!((flows[&usa].used - 30.0).abs() < 1e-3);
    }

    #[test]
    fn what_is_not_bought_is_not_paid_for() {
        let (usa, can) = (tag("USA"), tag("CAN"));
        let mut ledger = TradeLedger::default();
        let mut world = WorldMarket::default();
        ledger
            .add(usa, Direction::Export, WOOD, 40.0, Partner::World)
            .unwrap();
        ledger
            .add(can, Direction::Import, WOOD, 10.0, Partner::World)
            .unwrap();
        let flows = run(&mut ledger, &mut world, 100.0);
        // Forty offered and ten wanted: ten change hands, at the opening price of ten.
        assert!((flows[&can].imports[&WOOD] - 10.0).abs() < 1e-3);
        assert!((flows[&usa].exports[&WOOD] - 10.0).abs() < 1e-3);
        assert!(
            (flows[&usa].earned - 100.0).abs() < 1e-3,
            "{:?}",
            flows[&usa]
        );
        assert!((flows[&can].spent - 100.0).abs() < 1e-3);
    }

    #[test]
    fn a_glut_pulls_the_world_price_down_and_a_famine_pushes_it_up() {
        let (usa, can) = (tag("USA"), tag("CAN"));
        let mut ledger = TradeLedger::default();
        let mut world = WorldMarket::default();
        let export = ledger
            .add(usa, Direction::Export, WOOD, 40.0, Partner::World)
            .unwrap();
        ledger
            .add(can, Direction::Import, WOOD, 10.0, Partner::World)
            .unwrap();
        run(&mut ledger, &mut world, 100.0);
        let after_one = world.quote(WOOD).price;
        assert!(after_one < 10.0, "{after_one}");
        for _ in 0..20 {
            run(&mut ledger, &mut world, 100.0);
        }
        assert!(world.quote(WOOD).price < after_one);
        // Nobody buying at all: it keeps falling, but not past the band.
        ledger.remove(2);
        for _ in 0..200 {
            run(&mut ledger, &mut world, 100.0);
        }
        let floor = world.quote(WOOD).anchor / WORLD_BAND;
        assert!((world.quote(WOOD).price - floor).abs() < 1e-3);
        // Nobody selling: it climbs the other way, exponentially.
        ledger.remove(export);
        ledger
            .add(can, Direction::Import, WOOD, 10.0, Partner::World)
            .unwrap();
        let before = world.quote(WOOD).price;
        run(&mut ledger, &mut world, 100.0);
        let once = world.quote(WOOD).price;
        run(&mut ledger, &mut world, 100.0);
        let twice = world.quote(WOOD).price;
        assert!((once / before - 1.1).abs() < 1e-3);
        assert!((twice / once - 1.1).abs() < 1e-3);
    }

    #[test]
    fn a_country_with_nothing_to_sell_exports_nothing() {
        let usa = tag("USA");
        let mut ledger = TradeLedger::default();
        let mut world = WorldMarket::default();
        ledger
            .add(usa, Direction::Export, WOOD, 40.0, Partner::World)
            .unwrap();
        let flows = settle(
            &mut ledger,
            &mut world,
            &|_| 100.0,
            &|_, _| Seen {
                supply: 5.0,
                price: 12.0,
            },
            &|_| 10.0,
            &|_, _| 1.0,
            &|_, _, _| 0.0,
        );
        // Only five were there to send, and with nobody buying none leave.
        assert!(!flows.contains_key(&usa) || flows[&usa].exports.is_empty());
        assert_eq!(world.quote(WOOD).offered, 5.0);
    }

    #[test]
    fn importing_from_a_country_pays_its_price_and_uses_its_capacity() {
        let (usa, can) = (tag("USA"), tag("CAN"));
        let mut ledger = TradeLedger::default();
        let mut world = WorldMarket::default();
        ledger
            .add(usa, Direction::Import, BEEF, 20.0, Partner::Country(can))
            .unwrap();
        let flows = settle(
            &mut ledger,
            &mut world,
            &|tag| if tag == can { 8.0 } else { 100.0 },
            &|tag, _| Seen {
                supply: 100.0,
                price: if tag == can { 7.0 } else { 12.0 },
            },
            &|_| 10.0,
            &|_, _| 1.0,
            &|_, _, _| 0.0,
        );
        // Canada can only carry eight.
        assert!((flows[&usa].imports[&BEEF] - 8.0).abs() < 1e-3);
        assert!((flows[&usa].spent - 56.0).abs() < 1e-3);
        assert!((flows[&can].earned - 56.0).abs() < 1e-3);
        assert!((flows[&can].exports[&BEEF] - 8.0).abs() < 1e-3);
        // Bought at seven what sells at twelve at home: five a unit.
        let trade = &ledger.all()[0];
        assert!((trade.profit() - 40.0).abs() < 1e-3, "{}", trade.profit());
        assert!((trade.cash() + 56.0).abs() < 1e-3);
    }
    fn embargoed(
        ledger: &mut TradeLedger,
        world: &mut WorldMarket,
        blocked: (CountryTag, CountryTag),
    ) -> BTreeMap<CountryTag, Flows> {
        settle(
            ledger,
            world,
            &|_| 1000.0,
            &|_, _| Seen {
                supply: 1000.0,
                price: 12.0,
            },
            &|_| 10.0,
            &|from, to| if (from, to) == blocked { 0.0 } else { 1.0 },
            &|_, _, _| 0.0,
        )
    }

    #[test]
    fn an_embargo_keeps_one_countrys_goods_out_of_anothers_hands_but_not_everybody_elses() {
        let (usa, can, mex) = (tag("USA"), tag("CAN"), tag("MEX"));
        let mut ledger = TradeLedger::default();
        let mut world = WorldMarket::default();
        // Canada and Mexico both sell wood to the world; the United States wants thirty, and cannot buy Canada's.
        ledger
            .add(can, Direction::Export, WOOD, 40.0, Partner::World)
            .unwrap();
        ledger
            .add(mex, Direction::Export, WOOD, 40.0, Partner::World)
            .unwrap();
        ledger
            .add(usa, Direction::Import, WOOD, 30.0, Partner::World)
            .unwrap();
        let flows = embargoed(&mut ledger, &mut world, (can, usa));
        assert!(
            (flows[&usa].imports[&WOOD] - 30.0).abs() < 1e-3,
            "{:?}",
            flows[&usa]
        );
        assert!(
            (flows[&mex].exports[&WOOD] - 30.0).abs() < 1e-3,
            "all of it came from Mexico"
        );
        assert!(!flows.contains_key(&can) || flows[&can].exports.is_empty());
    }

    #[test]
    fn an_embargo_leaves_nothing_to_buy_when_the_only_seller_is_embargoed() {
        let (usa, can) = (tag("USA"), tag("CAN"));
        let mut ledger = TradeLedger::default();
        let mut world = WorldMarket::default();
        ledger
            .add(can, Direction::Export, WOOD, 40.0, Partner::World)
            .unwrap();
        ledger
            .add(usa, Direction::Import, WOOD, 30.0, Partner::World)
            .unwrap();
        let flows = embargoed(&mut ledger, &mut world, (can, usa));
        assert!(!flows.contains_key(&usa) || flows[&usa].imports.is_empty());
        assert_eq!(ledger.all()[1].last.delivered, 0.0);
    }

    #[test]
    fn an_embargo_stops_a_trade_with_a_named_country_too() {
        let (usa, can) = (tag("USA"), tag("CAN"));
        let mut ledger = TradeLedger::default();
        let mut world = WorldMarket::default();
        ledger
            .add(usa, Direction::Import, BEEF, 20.0, Partner::Country(can))
            .unwrap();
        let flows = embargoed(&mut ledger, &mut world, (can, usa));
        assert!(!flows.contains_key(&usa) || flows[&usa].imports.is_empty());
        // The other way round, nothing in the way.
        let flows = embargoed(&mut ledger, &mut world, (usa, can));
        assert!((flows[&usa].imports[&BEEF] - 20.0).abs() < 1e-3);
    }
    #[test]
    fn flows_say_where_goods_came_from_and_went() {
        let mut ledger = TradeLedger::default();
        let mut world = WorldMarket::default();
        let (usa, can, mex) = (tag("USA"), tag("CAN"), tag("MEX"));
        ledger
            .add(usa, Direction::Export, WOOD, 10.0, Partner::World)
            .unwrap();
        ledger
            .add(can, Direction::Export, WOOD, 10.0, Partner::World)
            .unwrap();
        ledger
            .add(mex, Direction::Import, WOOD, 10.0, Partner::World)
            .unwrap();
        let flows = run(&mut ledger, &mut world, 100.0);
        let from_usa = flows[&mex].imports_from[&(usa, WOOD)];
        let from_can = flows[&mex].imports_from[&(can, WOOD)];
        assert!((from_usa - 5.0).abs() < 1e-4 && (from_can - 5.0).abs() < 1e-4);
        assert!((flows[&usa].exports_to[&(mex, WOOD)] - 5.0).abs() < 1e-4);
        // A named import is from the one named.
        ledger
            .add(usa, Direction::Import, BEEF, 4.0, Partner::Country(can))
            .unwrap();
        let flows = run(&mut ledger, &mut world, 100.0);
        assert!((flows[&usa].imports_from[&(can, BEEF)] - 4.0).abs() < 1e-4);
        assert!((flows[&can].exports_to[&(usa, BEEF)] - 4.0).abs() < 1e-4);
    }
    #[test]
    fn a_tariff_keeps_out_part_of_what_comes_in_and_pays_a_duty_on_the_rest() {
        let (usa, can, mex) = (tag("USA"), tag("CAN"), tag("MEX"));
        let build = || {
            let mut ledger = TradeLedger::default();
            ledger
                .add(usa, Direction::Export, WOOD, 10.0, Partner::World)
                .unwrap();
            ledger
                .add(can, Direction::Export, WOOD, 10.0, Partner::World)
                .unwrap();
            ledger
                .add(mex, Direction::Import, WOOD, 20.0, Partner::World)
                .unwrap();
            ledger
        };
        // Price 10 at the world market, 12 at home (`run` says so).
        let go = |rate_on_usa: f32| {
            let mut ledger = build();
            let mut world = WorldMarket::default();
            settle(
                &mut ledger,
                &mut world,
                &|_| 100.0,
                &|_, _| Seen {
                    supply: 100.0,
                    price: 12.0,
                },
                &|_| 10.0,
                &|_, _| 1.0,
                &|importer, exporter, _| {
                    if importer == mex && exporter == usa {
                        rate_on_usa
                    } else {
                        0.0
                    }
                },
            )
        };
        let free = go(0.0);
        let taxed = go(0.5);
        // Without it: 10 from each, no duty.
        assert!((free[&mex].imports_from[&(usa, WOOD)] - 10.0).abs() < 1e-3);
        assert_eq!(free[&mex].duties, 0.0);
        // With 50% on the USA's wood: landed at 15 against 12 at home, so four fifths of it gets in; Canada's is untouched.
        assert!((taxed[&mex].imports_from[&(usa, WOOD)] - 8.0).abs() < 1e-3);
        assert!((taxed[&mex].imports_from[&(can, WOOD)] - 10.0).abs() < 1e-3);
        // The duty is half the price of what got in, and the treasury has it: the bill is less by that.
        assert!((taxed[&mex].duties - 8.0 * 10.0 * 0.5).abs() < 1e-3);
        assert!(
            (taxed[&mex].net() - (-(18.0 * 10.0) + 40.0)).abs() < 1e-2,
            "{}",
            taxed[&mex].net()
        );
        // The seller sells only what got in.
        assert!((taxed[&usa].exports[&WOOD] - 8.0).abs() < 1e-3);
    }
}
