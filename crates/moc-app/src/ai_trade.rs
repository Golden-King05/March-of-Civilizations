//! How the countries nobody plays trade.
//!
//! Each country has a **personality**, one of three, fixed for the game by its tag, that says what it wants from
//! trade:
//!
//! - **Conservative** sells as little as it has to. It buys what it is short of, and sells only enough of what it
//!   has to spare to pay for that; when its treasury can carry the bill, it sells nothing at all.
//! - **Frugal** wastes nothing. It sells everything it has beyond what its people and buildings want, and buys what
//!   it is short of when the world sells it for less than it costs at home.
//! - **Protective** wants prices at home low. It buys to push prices down, dear goods first, even at a loss to the
//!   treasury, and sells abroad only what is cheap and plentiful at home, because selling raises the price of
//!   what is left.
//!
//! All three reason from the same picture of each good (what the market made and wanted last week, what it
//! fetched, what the world market asks) and all three are held to the same limits: the trade capacity their ports
//! make, and a share of their treasury. Their orders are ordinary orders and show in the trade screen. The
//! reasoning is [`plan`], which looks at no game state and is tested alone.
//!
//! See `docs/country-ai.md`.

use moc_core::market::EQUILIBRIUM_PRICE;
use moc_core::{CountryTag, GoodId, TradeDirection, TradePartner};

use crate::session::GameSession;

/// What a country wants from trade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Personality {
    Conservative,
    Frugal,
    Protective,
}

impl Personality {
    /// The country's personality: fixed by its tag, so it is the same every game and after every load, and about
    /// a third of the countries have each.
    pub fn of(tag: CountryTag) -> Personality {
        // FNV-1a over the tag, so that no run-to-run state is in it.
        let mut hash: u32 = 0x811c_9dc5;
        for byte in tag.as_str().bytes() {
            hash ^= u32::from(byte);
            hash = hash.wrapping_mul(0x0100_0193);
        }
        match (hash >> 8) % 3 {
            0 => Personality::Conservative,
            1 => Personality::Frugal,
            _ => Personality::Protective,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Personality::Conservative => "conservative",
            Personality::Frugal => "frugal",
            Personality::Protective => "protective",
        }
    }

    pub fn describe(self) -> &'static str {
        match self {
            Personality::Conservative => {
                "sells as little as it needs to, to pay for what it must buy"
            }
            Personality::Frugal => "sells everything it has beyond its own wants",
            Personality::Protective => "buys and sells to keep prices at home low",
        }
    }
}

/// What a country sees of one good.
#[derive(Debug, Clone, Copy)]
pub struct Position {
    pub good: GoodId,
    /// What a unit fetches at home now.
    pub home: f32,
    /// Units made last week (that somebody could take), and units wanted.
    pub supply: f32,
    pub demand: f32,
    /// Units that were made and nobody took.
    pub unsold: f32,
    /// What the world market asks, if it has a price.
    pub world: Option<f32>,
}

impl Position {
    /// Units there are to spare: what went unsold, or what is made beyond what is wanted.
    pub fn surplus(&self) -> f32 {
        self.unsold.max(self.supply - self.demand * 1.15).max(0.0)
    }

    /// Units short: what is wanted beyond what is made.
    pub fn shortage(&self) -> f32 {
        (self.demand - self.supply * 1.15).max(0.0)
    }
}

/// The limits a country trades within.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Trade capacity it has to spend.
    pub capacity: f32,
    /// What is in the treasury.
    pub treasury: f64,
}

/// One order a country wants standing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Order {
    pub direction: TradeDirection,
    pub good: GoodId,
    pub amount: f32,
}

/// The most orders a country keeps.
const MOST_ORDERS: usize = 24;
/// The smallest order worth the trouble.
const LEAST: f32 = 0.5;

/// Works out the orders a country with this personality wants standing.
pub fn plan(personality: Personality, positions: &[Position], limits: Limits) -> Vec<Order> {
    if limits.capacity < 1.0 {
        return Vec::new();
    }
    match personality {
        Personality::Frugal => frugal(positions, limits),
        Personality::Conservative => conservative(positions, limits),
        Personality::Protective => protective(positions, limits),
    }
}

/// Fills a list of wants best first within the capacity and the money, returning what fits.
fn fit(
    mut wants: Vec<(Order, f32)>,
    capacity: f32,
    purse: f32,
    price_of: impl Fn(GoodId) -> f32,
) -> Vec<Order> {
    wants.sort_by(|a, b| b.1.total_cmp(&a.1));
    let (mut room, mut purse) = (capacity, purse);
    let mut kept = Vec::new();
    for (mut order, _) in wants {
        if kept.len() >= MOST_ORDERS || room < 1.0 {
            break;
        }
        order.amount = order.amount.min(room);
        if order.direction == TradeDirection::Import {
            let price = price_of(order.good).max(0.01);
            order.amount = order.amount.min(purse / price);
            purse -= order.amount * price;
        }
        if order.amount < LEAST {
            continue;
        }
        room -= order.amount;
        kept.push(order);
    }
    kept
}

fn price_in(positions: &[Position]) -> impl Fn(GoodId) -> f32 + '_ {
    move |good| {
        positions
            .iter()
            .find(|position| position.good == good)
            .map_or(EQUILIBRIUM_PRICE, |position| {
                position.world.unwrap_or(position.home)
            })
    }
}

/// Sells what it has to spare; buys what it is short of when the world has it for less than home.
fn frugal(positions: &[Position], limits: Limits) -> Vec<Order> {
    const SHARE: f32 = 0.8;
    let purse = (limits.treasury.max(0.0) * 0.02) as f32;
    let mut wants = Vec::new();
    for position in positions {
        if position.home <= 0.0 {
            continue;
        }
        let surplus = position.surplus();
        let shortage = position.shortage();
        if surplus > LEAST
            && position
                .world
                .is_none_or(|world| world >= position.home * 0.5)
        {
            let price = position.world.unwrap_or(position.home);
            wants.push((
                Order {
                    direction: TradeDirection::Export,
                    good: position.good,
                    amount: surplus * SHARE,
                },
                surplus * SHARE * price,
            ));
        } else if shortage > LEAST
            && let Some(world) = position.world
            && world < position.home
        {
            wants.push((
                Order {
                    direction: TradeDirection::Import,
                    good: position.good,
                    amount: shortage * SHARE,
                },
                shortage * SHARE * (position.home - world),
            ));
        }
    }
    fit(wants, limits.capacity, purse, price_in(positions))
}

/// Buys what it is short of, and sells only as much of its spare as pays for that.
fn conservative(positions: &[Position], limits: Limits) -> Vec<Order> {
    const BUY: f32 = 0.8;
    const SELL: f32 = 0.5;
    // Buys what it is short of and the world will sell, though it pays a little over home price for a real need. A need is
    // bought whatever the treasury says: it is the selling that is sized to the money.
    let purse = f32::MAX;
    let mut buys = Vec::new();
    for position in positions {
        let shortage = position.shortage();
        if let Some(world) = position.world
            && shortage > LEAST
            && position.home > 0.0
            && world <= position.home * 1.25
        {
            buys.push((
                Order {
                    direction: TradeDirection::Import,
                    good: position.good,
                    amount: shortage * BUY,
                },
                shortage * position.home,
            ));
        }
    }
    let imports = fit(buys, limits.capacity, purse, price_in(positions));
    let bill: f32 = imports
        .iter()
        .map(|order| {
            order.amount
                * positions
                    .iter()
                    .find(|position| position.good == order.good)
                    .and_then(|position| position.world)
                    .unwrap_or(EQUILIBRIUM_PRICE)
        })
        .sum();
    // What the treasury can carry of the bill without selling anything: a fiftieth of it a week, which is what a
    // country with money in the bank spends without a thought.
    let covered = (limits.treasury.max(0.0) * 0.02) as f32;
    let mut to_raise = (bill * 1.1 - covered).max(0.0);
    let mut orders = imports;
    if to_raise <= 0.0 {
        return orders;
    }
    // Sells the spare that fetches the most per unit first, only until the bill is paid.
    let mut spare: Vec<&Position> = positions
        .iter()
        .filter(|position| position.surplus() > LEAST && position.home > 0.0)
        .filter(|position| {
            position
                .world
                .is_some_and(|world| world >= position.home * 0.5)
        })
        .collect();
    spare.sort_by(|a, b| b.world.unwrap_or(0.0).total_cmp(&a.world.unwrap_or(0.0)));
    let mut room = limits.capacity - orders.iter().map(|order| order.amount).sum::<f32>();
    for position in spare {
        if to_raise <= 0.0 || room < 1.0 || orders.len() >= MOST_ORDERS {
            break;
        }
        let world = position.world.unwrap_or(position.home);
        let amount = (position.surplus() * SELL)
            .min(room)
            .min(to_raise / world.max(0.01));
        // Never sells what it also buys.
        if amount < LEAST || orders.iter().any(|order| order.good == position.good) {
            continue;
        }
        to_raise -= amount * world;
        room -= amount;
        orders.push(Order {
            direction: TradeDirection::Export,
            good: position.good,
            amount,
        });
    }
    orders
}

/// Buys to push prices down, dear goods first; sells only what is cheap and plentiful.
fn protective(positions: &[Position], limits: Limits) -> Vec<Order> {
    // A larger share of the treasury goes on keeping prices down, than any other would spend.
    let purse = (limits.treasury.max(0.0) * 0.08) as f32;
    let mut wants = Vec::new();
    for position in positions {
        if position.home <= 0.0 {
            continue;
        }
        let dear = position.home / EQUILIBRIUM_PRICE;
        if let Some(world) = position.world
            && dear > 1.1
            && world <= position.home * 1.5
            && (position.shortage() > LEAST || dear > 1.5)
        {
            // Enough to meet the want, and more of what is very dear: the price follows the supply.
            let amount = position.shortage() + position.supply * 0.2 * (dear - 1.0).min(1.0);
            if amount > LEAST {
                wants.push((
                    Order {
                        direction: TradeDirection::Import,
                        good: position.good,
                        amount,
                    },
                    // How much the unit costs people over what it should.
                    amount * (position.home - EQUILIBRIUM_PRICE).max(0.0),
                ));
            }
            continue;
        }
        // Only what is cheap, and only so much that it stays cheap.
        if dear < 0.7 && position.surplus() > LEAST {
            let price = position.world.unwrap_or(position.home);
            if position.world.is_none_or(|world| world >= position.home) {
                wants.push((
                    Order {
                        direction: TradeDirection::Export,
                        good: position.good,
                        amount: position.surplus() * 0.5,
                    },
                    position.surplus() * 0.5 * price,
                ));
            }
        }
    }
    fit(wants, limits.capacity, purse, price_in(positions))
}

impl GameSession {
    /// Sets the standing trade orders of a country nobody plays, by its personality, and keeps them up to date:
    /// the ones it still wants are changed, the ones it does not are taken out, the rest are put in.
    pub(crate) fn run_country_trade(&mut self, tag: CountryTag) {
        let Some(country) = self.state.country(tag) else {
            return;
        };
        let market = &country.market;
        let mut positions = Vec::new();
        for good in self.catalogue.goods() {
            if !good.is_traded() || self.catalogue.is_hidden(good.id) {
                continue;
            }
            let quote = market.quote(good.id);
            if quote.price <= 0.0 {
                continue;
            }
            positions.push(Position {
                good: good.id,
                home: quote.price,
                supply: quote.supply,
                demand: quote.demand,
                unsold: quote.unsold,
                world: self.state.world_market.price(good.id),
            });
        }
        let wanted = plan(
            Personality::of(tag),
            &positions,
            Limits {
                capacity: market.trade_capacity_free(),
                treasury: country.treasury.0 as f64,
            },
        );
        let mine: Vec<(u32, TradeDirection, GoodId)> = self
            .state
            .trades
            .of(tag)
            .map(|trade| (trade.id, trade.direction, trade.good))
            .collect();
        for (id, direction, good) in &mine {
            match wanted
                .iter()
                .find(|order| order.direction == *direction && order.good == *good)
            {
                Some(order) => {
                    let _ = self.state.trades.set_amount(*id, order.amount);
                }
                None => {
                    self.state.trades.remove(*id);
                }
            }
        }
        for order in wanted {
            if !mine
                .iter()
                .any(|(_, direction, good)| *direction == order.direction && *good == order.good)
            {
                let _ = self.state.trades.add(
                    tag,
                    order.direction,
                    order.good,
                    order.amount,
                    TradePartner::World,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHEAT: GoodId = GoodId(1);
    const COPPER: GoodId = GoodId(2);
    const BEEF: GoodId = GoodId(3);

    fn position(good: GoodId, home: f32, supply: f32, demand: f32, world: Option<f32>) -> Position {
        Position {
            good,
            home,
            supply,
            demand,
            unsold: 0.0,
            world,
        }
    }

    fn rich() -> Limits {
        Limits {
            capacity: 1000.0,
            treasury: 50_000_000.0,
        }
    }

    fn poor() -> Limits {
        Limits {
            capacity: 1000.0,
            treasury: 1_000.0,
        }
    }

    /// Copper in glut at home, beef short, wheat dear.
    fn world() -> Vec<Position> {
        vec![
            position(COPPER, 4.0, 200.0, 50.0, Some(9.0)),
            position(BEEF, 14.0, 40.0, 90.0, Some(11.0)),
            position(WHEAT, 22.0, 60.0, 70.0, Some(15.0)),
        ]
    }

    fn sells(orders: &[Order], good: GoodId) -> bool {
        orders
            .iter()
            .any(|order| order.good == good && order.direction == TradeDirection::Export)
    }

    fn buys(orders: &[Order], good: GoodId) -> bool {
        orders
            .iter()
            .any(|order| order.good == good && order.direction == TradeDirection::Import)
    }

    #[test]
    fn a_personality_is_fixed_by_the_tag_and_all_three_turn_up() {
        let tags: Vec<CountryTag> = [
            "USA", "CHN", "FRA", "DEU", "JPN", "BRA", "IND", "RUS", "ZAF", "EGY", "KEN", "PER",
        ]
        .into_iter()
        .map(|code| CountryTag::new(code).unwrap())
        .collect();
        for tag in &tags {
            assert_eq!(Personality::of(*tag), Personality::of(*tag));
        }
        for wanted in [
            Personality::Conservative,
            Personality::Frugal,
            Personality::Protective,
        ] {
            assert!(
                tags.iter().any(|tag| Personality::of(*tag) == wanted),
                "{wanted:?} should turn up among twelve countries"
            );
        }
    }

    #[test]
    fn the_frugal_sell_everything_spare_and_buy_what_they_are_short_of_cheaper() {
        let orders = plan(Personality::Frugal, &world(), rich());
        assert!(sells(&orders, COPPER));
        assert!(buys(&orders, BEEF));
        // Wheat is short, but the world asks 15 against 22 at home: it is bought, too.
        assert!(buys(&orders, WHEAT));
    }

    #[test]
    fn the_conservative_sell_nothing_when_the_treasury_carries_the_bill() {
        let orders = plan(Personality::Conservative, &world(), rich());
        assert!(buys(&orders, BEEF));
        assert!(!sells(&orders, COPPER), "{orders:?}");
    }

    #[test]
    fn the_conservative_sell_just_enough_when_the_treasury_cannot() {
        let orders = plan(Personality::Conservative, &world(), poor());
        assert!(sells(&orders, COPPER), "{orders:?}");
        let sold: f32 = orders
            .iter()
            .filter(|order| order.direction == TradeDirection::Export)
            .map(|order| order.amount)
            .sum();
        let frugal: f32 = plan(Personality::Frugal, &world(), poor())
            .iter()
            .filter(|order| order.direction == TradeDirection::Export)
            .map(|order| order.amount)
            .sum();
        assert!(sold < frugal, "{sold} against {frugal}");
        // And what it sells pays for what it buys: no more.
        let spent: f32 = orders
            .iter()
            .filter(|order| order.direction == TradeDirection::Import)
            .map(|order| order.amount * 11.0)
            .sum();
        let earned: f32 = sold * 9.0;
        assert!(
            earned <= spent * 1.2 + 1.0,
            "earned {earned} for a bill of {spent}"
        );
    }

    #[test]
    fn the_protective_buy_what_is_dear_and_keep_what_is_cheap_unless_it_is_glutted() {
        // Copper at 4 is cheap and plentiful: sold. Beef and wheat are dear: bought.
        let orders = plan(Personality::Protective, &world(), rich());
        assert!(buys(&orders, BEEF));
        assert!(buys(&orders, WHEAT));
        assert!(sells(&orders, COPPER));
        // Nothing that is dear at home is sold, however much of it there is.
        let glut = vec![position(WHEAT, 22.0, 400.0, 70.0, Some(30.0))];
        let orders = plan(Personality::Protective, &glut, rich());
        assert!(!sells(&orders, WHEAT), "{orders:?}");
        // And it will buy more than it is short of, to push the price down, even for more than the home price
        // (up to a half more): that is a subsidy, and its treasury pays.
        let dear = vec![position(WHEAT, 22.0, 70.0, 70.0, Some(30.0))];
        let orders = plan(Personality::Protective, &dear, rich());
        assert!(buys(&orders, WHEAT), "{orders:?}");
    }

    #[test]
    fn the_protective_spend_more_of_the_treasury_than_the_frugal() {
        let beef = vec![position(BEEF, 20.0, 10.0, 400.0, Some(15.0))];
        let limits = Limits {
            capacity: 10_000.0,
            treasury: 10_000.0,
        };
        let amount = |personality| {
            plan(personality, &beef, limits)
                .iter()
                .map(|order| order.amount)
                .sum::<f32>()
        };
        assert!(amount(Personality::Protective) > amount(Personality::Frugal));
    }

    #[test]
    fn nothing_is_traded_without_capacity() {
        let none = Limits {
            capacity: 0.0,
            treasury: 1e9,
        };
        for personality in [
            Personality::Conservative,
            Personality::Frugal,
            Personality::Protective,
        ] {
            assert!(plan(personality, &world(), none).is_empty());
        }
    }

    #[test]
    fn no_personality_buys_and_sells_the_same_good() {
        for personality in [
            Personality::Conservative,
            Personality::Frugal,
            Personality::Protective,
        ] {
            for limits in [rich(), poor()] {
                let orders = plan(personality, &world(), limits);
                for order in &orders {
                    let both = orders
                        .iter()
                        .filter(|other| other.good == order.good)
                        .count();
                    assert_eq!(both, 1, "{personality:?}: {orders:?}");
                }
            }
        }
    }
}
