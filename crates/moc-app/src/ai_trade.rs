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

use moc_core::diplomacy::{LEAST_SHARE, MOST_LENT, fair_payment};
use moc_core::market::EQUILIBRIUM_PRICE;
use moc_core::{
    CountryTag, GoodId, Release, ReleaseReply, TradeDirection, TradePartner, Transit, TransitReply,
};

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

/// What a country with these ports and this personality answers to a request for transit access. `total` is its trade
/// capacity, `used` how much of it its own trade is using, `lent` the share it has lent already.
pub fn grantor_reply(
    personality: Personality,
    transit: &Transit,
    total: f32,
    used: f32,
    lent: f32,
    embargoes: usize,
) -> TransitReply {
    // The most of its ports a country lends to one other, and what it asks over what a share is worth.
    let (most, markup, unrestricted) = match personality {
        Personality::Conservative => (0.25, 1.3, 2.5),
        Personality::Frugal => (0.4, 1.0, 2.0),
        Personality::Protective => (0.15, 1.6, 3.0),
    };
    let most = (MOST_LENT - lent).min(most);
    if total < 1.0 || most < LEAST_SHARE {
        return TransitReply::Reject;
    }
    let share = transit.share.min(most);
    let lend = share * total;
    // What is lent it cannot use: what its own trade loses by that is part of the price.
    let squeezed = (used + lend - total).max(0.0) / lend.max(1.0);
    let mut ask = fair_payment(total, share) as f32 * markup * (1.0 + squeezed);
    // A country with embargoes to keep wants a good deal more to let another's goods through its ports unchecked.
    if !transit.restricted && embargoes > 0 {
        ask *= unrestricted;
    }
    let ask = ask.round() as i64;
    if transit.share <= most + 1e-4 && transit.payment >= ask {
        TransitReply::Accept
    } else if transit.payment * 4 < ask || (transit.rounds >= 4 && transit.payment * 2 < ask) {
        TransitReply::Reject
    } else {
        TransitReply::Counter {
            share,
            payment: ask,
            restricted: transit.restricted,
        }
    }
}

/// What a country asking for ports, with this personality and this much in the treasury, answers to the terms the
/// owner of the ports has named. `fair` is what the share is worth.
pub fn requester_reply(
    personality: Personality,
    transit: &Transit,
    treasury: i64,
    fair: i64,
    host_has_embargoes: bool,
) -> TransitReply {
    // What it will pay over what a share is worth: the protective want the access most.
    let ceiling = match personality {
        Personality::Conservative => 1.3,
        Personality::Frugal => 1.6,
        Personality::Protective => 2.0,
    };
    // Trade restrictions are a cost to a country that wants its goods to reach everybody: it will pay a good deal less
    // for ports it cannot use freely, when the host has embargoes that would bind it.
    let restriction = if transit.restricted && host_has_embargoes {
        0.6
    } else {
        1.0
    };
    let most = (fair as f32 * ceiling * restriction).round() as i64;
    let affordable = treasury >= transit.payment * 20;
    if transit.payment <= most && affordable {
        TransitReply::Accept
    } else if !affordable || transit.rounds >= 5 {
        TransitReply::Reject
    } else {
        TransitReply::Counter {
            share: transit.share,
            payment: most,
            restricted: transit.restricted,
        }
    }
}

/// What an opinion of another country this low makes a country think of an embargo.
pub const EMBARGO_AT: f32 = -60.0;
/// The opinion at which a country that has embargoed another lets it go, if nothing else has done so.
pub const LIFTS_AT: f32 = -20.0;

/// Whether a country that thinks this badly of another lays an embargo on it, and which: `(they_sell_nothing_to_them,
/// they_buy_nothing_from_them)` read from the embargoing country's side as (to_them, from_them).
///
/// It does so only when there is something in it for it: the other leans on its ports (`leverage`), so that cutting
/// it off hurts the other worse, or it has so little trade (`dependence`, the share of its capacity its trade uses)
/// that the loss is slight.
pub fn embargo_plan(opinion: f32, leverage: bool, dependence: f32) -> Option<(bool, bool)> {
    if opinion > EMBARGO_AT {
        return None;
    }
    if !(leverage || dependence < 0.25) {
        return None;
    }
    if opinion <= -80.0 {
        Some((true, true))
    } else if leverage {
        // Stopping what it sells them is what hurts them, when they lean on it.
        Some((true, false))
    } else {
        Some((false, true))
    }
}

/// What the country holding an embargo answers to an offer to lift it. `opinion` is what it thinks of the one asking
/// and `income` what it raises in taxes a week, which is how it judges a sum.
pub fn holder_reply(
    personality: Personality,
    release: &Release,
    opinion: f32,
    income: f32,
) -> ReleaseReply {
    // How badly a country can think of another and still talk, and how dear it makes the lifting.
    let (talks_to, dearness) = match personality {
        Personality::Conservative => (-30.0, 1.5),
        Personality::Frugal => (-50.0, 1.0),
        Personality::Protective => (-40.0, 2.0),
    };
    if opinion < talks_to {
        return ReleaseReply::Reject;
    }
    // A fortnight and a half of its income for every four points short of liking them, less for a long promise.
    let weeks = ((30.0 - opinion) * 0.25).max(1.0);
    let promise = 1.0 - (release.guarantee_days as f32 / 365.0).min(10.0) * 0.04;
    let ask = (weeks * income.max(100.0) * dearness * promise).round() as i64;
    let at_least = 365;
    if release.payment >= ask && release.guarantee_days >= at_least {
        ReleaseReply::Accept
    } else if (release.payment as f32) < ask as f32 * 0.4 {
        ReleaseReply::Reject
    } else {
        ReleaseReply::Counter {
            payment: ask,
            guarantee_days: release.guarantee_days.max(at_least),
        }
    }
}

/// What a country that asked to have an embargo lifted answers to the terms the holder names: it pays what it can
/// afford, within reason.
pub fn payer_release_reply(release: &Release, treasury: i64, income: f32) -> ReleaseReply {
    let reasonable = release.payment as f32 <= 40.0 * income.max(100.0);
    if treasury >= release.payment * 2 && reasonable {
        ReleaseReply::Accept
    } else {
        ReleaseReply::Reject
    }
}

/// What a country that has been embargoed offers to have it lifted, if it can offer anything.
pub fn release_offer(treasury: i64, income: f32) -> Option<(i64, u32)> {
    let payment = (treasury / 20).min((income * 15.0) as i64);
    (payment >= 50).then_some((payment, 730))
}

impl GameSession {
    /// A country nobody plays answers the offers waiting on it, and, if it has no ports and no talks, asks a
    /// neighbour that has them for a share.
    pub(crate) fn run_country_diplomacy(&mut self, tag: CountryTag) {
        let personality = Personality::of(tag);
        let waiting: Vec<Transit> = self
            .state
            .diplomacy
            .of(tag)
            .filter(|transit| transit.awaits(tag))
            .cloned()
            .collect();
        for transit in waiting {
            let reply = if transit.grantor == tag {
                let (lent, _) = self.state.diplomacy.lent(tag);
                let Some(country) = self.state.country(tag) else {
                    continue;
                };
                let total = country.market.trade_capacity_total();
                let used: f32 = self
                    .state
                    .trades
                    .of(tag)
                    .map(|trade| trade.last.delivered)
                    .sum();
                let embargoes = self
                    .state
                    .diplomacy
                    .embargoes()
                    .iter()
                    .filter(|embargo| embargo.by == tag)
                    .count();
                grantor_reply(personality, &transit, total, used, lent, embargoes)
            } else {
                let treasury = self
                    .state
                    .country(tag)
                    .map_or(0, |country| country.treasury.0);
                let total = self
                    .state
                    .country(transit.grantor)
                    .map_or(0.0, |country| country.market.trade_capacity_total());
                let host_has_embargoes = self
                    .state
                    .diplomacy
                    .embargoes()
                    .iter()
                    .any(|embargo| embargo.by == transit.grantor);
                requester_reply(
                    personality,
                    &transit,
                    treasury,
                    fair_payment(total, transit.share),
                    host_has_embargoes,
                )
            };
            let _ = self.state.answer_transit(transit.id, tag, reply);
        }
        self.run_country_embargoes(tag, personality);
        // Asks, now and again, if it has no ports and nobody to ask yet.
        let weeks = self.state.days_elapsed / 7;
        if weeks % 8 != crate::ai::country_day(tag) % 8 {
            return;
        }
        let Some(country) = self.state.country(tag) else {
            return;
        };
        if country.market.trade_capacity_total() > 0.0
            || self.state.diplomacy.of(tag).next().is_some()
        {
            return;
        }
        let treasury = country.treasury.0;
        let Some(map) = self.state.migration_map.as_ref() else {
            return;
        };
        let best = map
            .borders_of(tag)
            .into_iter()
            .filter_map(|other| {
                let total = self.state.country(other)?.market.trade_capacity_total();
                (total >= 20.0).then_some((other, total))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        let Some((grantor, total)) = best else {
            return;
        };
        let share = 0.2;
        let payment = fair_payment(total, share);
        if treasury >= payment * 20 {
            let _ = self
                .state
                .request_transit(tag, grantor, share, payment, false);
        }
    }

    /// A country nobody plays deals with the embargoes it has and is under: it answers offers to lift them, lifts its
    /// own when it has come round, lays new ones on countries it thinks badly of when it is in its interest, and
    /// offers money to have those on it lifted.
    fn run_country_embargoes(&mut self, tag: CountryTag, personality: Personality) {
        let Some(country) = self.state.country(tag) else {
            return;
        };
        let income = country.market.raised().total() as f32;
        let treasury = country.treasury.0;
        let capacity = country.market.trade_capacity_total();
        // Offers waiting on it.
        let waiting: Vec<Release> = self
            .state
            .diplomacy
            .releases_of(tag)
            .filter(|release| release.awaits(tag))
            .cloned()
            .collect();
        for release in waiting {
            let reply = if release.holder == tag {
                holder_reply(
                    personality,
                    &release,
                    self.state.diplomacy.opinion(tag, release.payer),
                    income,
                )
            } else {
                payer_release_reply(&release, treasury, income)
            };
            let _ = self.state.answer_release(release.id, tag, reply);
        }
        // The rest is thought about once a month or so.
        let weeks = self.state.days_elapsed / 7;
        if weeks % 4 != crate::ai::country_day(tag) % 4 {
            return;
        }
        // Lifts what it has come round on.
        let mine: Vec<CountryTag> = self
            .state
            .diplomacy
            .embargoes()
            .iter()
            .filter(|embargo| embargo.by == tag)
            .map(|embargo| embargo.against)
            .collect();
        for against in mine {
            if self.state.diplomacy.opinion(tag, against) >= LIFTS_AT {
                let _ = self.state.lift_embargo(tag, against);
            }
        }
        // Lays new ones where it thinks badly enough of a country to, and it is in its interest.
        let used: f32 = self
            .state
            .trades
            .of(tag)
            .map(|trade| trade.last.delivered)
            .sum();
        let dependence = if capacity > 0.0 { used / capacity } else { 0.0 };
        let hated: Vec<CountryTag> = self
            .state
            .diplomacy
            .opinions_of(tag)
            .filter(|opinion| opinion.value <= EMBARGO_AT)
            .map(|opinion| opinion.of)
            .collect();
        for target in hated {
            if self.state.diplomacy.embargo(tag, target).is_some() {
                continue;
            }
            let leverage = self.state.diplomacy.transits().iter().any(|transit| {
                transit.is_active() && transit.grantor == tag && transit.requester == target
            });
            let opinion = self.state.diplomacy.opinion(tag, target);
            if let Some((to_them, from_them)) = embargo_plan(opinion, leverage, dependence) {
                let _ = self.state.impose_embargo(tag, target, to_them, from_them);
            }
        }
        // And, under an embargo itself, offers money and a promise to have it lifted, now and again.
        if weeks % 12 == crate::ai::country_day(tag) % 12
            && let Some((payment, days)) = release_offer(treasury, income)
        {
            let embargoing: Vec<CountryTag> = self
                .state
                .diplomacy
                .embargoes()
                .iter()
                .filter(|embargo| embargo.against == tag)
                .map(|embargo| embargo.by)
                .collect();
            for holder in embargoing {
                let _ = self.state.propose_release(tag, holder, payment, days);
            }
        }
    }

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
    fn offer(share: f32, payment: i64, rounds: u32) -> Transit {
        let (requester, grantor) = (
            CountryTag::new("CHE").unwrap(),
            CountryTag::new("ITA").unwrap(),
        );
        let mut talks = moc_core::Diplomacy::default();
        let id = talks
            .request(requester, grantor, share, payment, false, 0)
            .unwrap();
        let mut transit = talks.get(id).unwrap().clone();
        transit.rounds = rounds;
        transit
    }

    #[test]
    fn a_grantor_takes_a_fair_price_and_asks_for_more_when_it_is_short() {
        let total = 500.0;
        let fair = fair_payment(total, 0.2);
        // The frugal take a fair price.
        assert_eq!(
            grantor_reply(
                Personality::Frugal,
                &offer(0.2, fair, 1),
                total,
                0.0,
                0.0,
                0
            ),
            TransitReply::Accept
        );
        // And counter at a fair price when offered a little less.
        let reply = grantor_reply(
            Personality::Frugal,
            &offer(0.2, fair / 2, 1),
            total,
            0.0,
            0.0,
            0,
        );
        assert_eq!(
            reply,
            TransitReply::Counter {
                share: 0.2,
                payment: fair,
                restricted: false
            }
        );
        // The protective ask more than the frugal.
        let TransitReply::Counter { payment, .. } = grantor_reply(
            Personality::Protective,
            &offer(0.15, 100, 1),
            total,
            0.0,
            0.0,
            0,
        ) else {
            panic!(
                "a token offer is not an insult to a country that wants to bargain: it is countered"
            );
        };
        let TransitReply::Counter {
            payment: frugal, ..
        } = grantor_reply(
            Personality::Frugal,
            &offer(0.15, 100, 1),
            total,
            0.0,
            0.0,
            0,
        )
        else {
            panic!("countered");
        };
        assert!(payment > frugal, "{payment} against {frugal}");
    }

    #[test]
    fn a_grantor_that_would_have_to_give_up_what_it_uses_asks_for_it() {
        let total = 500.0;
        let idle = fair_payment(total, 0.2);
        let busy = grantor_reply(
            Personality::Frugal,
            &offer(0.2, idle, 1),
            total,
            480.0,
            0.0,
            0,
        );
        assert!(
            matches!(busy, TransitReply::Counter { payment, .. } if payment > idle),
            "{busy:?}"
        );
    }

    #[test]
    fn a_grantor_lends_no_more_than_it_is_willing_to_and_rejects_the_absurd() {
        let total = 500.0;
        // The protective will lend 15% of their ports at most: asked for half, the answer is a smaller share.
        let reply = grantor_reply(
            Personality::Protective,
            &offer(0.5, fair_payment(total, 0.5) * 3, 1),
            total,
            0.0,
            0.0,
            0,
        );
        assert!(
            matches!(reply, TransitReply::Counter { share, .. } if (share - 0.15).abs() < 1e-4),
            "{reply:?}"
        );
        // A pittance is refused outright, and so is a request to a country with no ports at all.
        assert_eq!(
            grantor_reply(Personality::Frugal, &offer(0.2, 1, 1), total, 0.0, 0.0, 0),
            TransitReply::Reject
        );
        assert_eq!(
            grantor_reply(Personality::Frugal, &offer(0.2, 100, 1), 0.0, 0.0, 0.0, 0),
            TransitReply::Reject
        );
        // And one that has lent nine tenths already has nothing more to lend.
        assert_eq!(
            grantor_reply(
                Personality::Frugal,
                &offer(0.2, 10_000, 1),
                total,
                0.0,
                0.9,
                0
            ),
            TransitReply::Reject
        );
    }

    #[test]
    fn a_country_asking_for_ports_pays_what_it_can_afford_and_a_fair_price_or_a_little_over() {
        let fair = 200;
        let name_price = |payment| offer(0.2, payment, 2);
        assert_eq!(
            requester_reply(
                Personality::Frugal,
                &name_price(220),
                1_000_000,
                fair,
                false
            ),
            TransitReply::Accept
        );
        // Too dear: it names its own price.
        let reply = requester_reply(
            Personality::Conservative,
            &name_price(900),
            1_000_000,
            fair,
            false,
        );
        assert!(
            matches!(reply, TransitReply::Counter { payment, .. } if payment == 260),
            "{reply:?}"
        );
        // The protective will pay more than the conservative.
        assert_eq!(
            requester_reply(
                Personality::Protective,
                &name_price(380),
                1_000_000,
                fair,
                false
            ),
            TransitReply::Accept
        );
        assert!(!matches!(
            requester_reply(
                Personality::Conservative,
                &name_price(380),
                1_000_000,
                fair,
                false
            ),
            TransitReply::Accept
        ));
        // And it cannot pay for what it cannot afford.
        assert_eq!(
            requester_reply(Personality::Frugal, &name_price(220), 1_000, fair, false),
            TransitReply::Reject
        );
    }
    #[test]
    fn a_country_embargoes_only_what_it_thinks_very_badly_of_and_only_to_its_gain() {
        // Not badly enough.
        assert_eq!(embargo_plan(-40.0, true, 0.0), None);
        // Badly enough, but it would lose as much as it costs the other.
        assert_eq!(embargo_plan(-70.0, false, 0.6), None);
        // The other leans on its ports: it stops selling to them.
        assert_eq!(embargo_plan(-70.0, true, 0.9), Some((true, false)));
        // It has little trade to lose: it will not buy from them.
        assert_eq!(embargo_plan(-70.0, false, 0.1), Some((false, true)));
        // And the worse it thinks of them, the more it cuts.
        assert_eq!(embargo_plan(-90.0, false, 0.1), Some((true, true)));
    }

    fn release_for(payment: i64, days: u32) -> Release {
        let (payer, holder) = (
            CountryTag::new("CAN").unwrap(),
            CountryTag::new("USA").unwrap(),
        );
        let mut talks = moc_core::Diplomacy::default();
        talks.impose_embargo(holder, payer, true, true, 0).unwrap();
        let id = talks
            .propose_release(payer, holder, payment, days, 0)
            .unwrap();
        talks.release(id).unwrap().clone()
    }

    #[test]
    fn a_country_will_not_talk_while_it_thinks_too_badly_of_the_other_and_charges_more_the_worse() {
        let income = 1_000.0;
        // Too hostile to talk, whatever is offered.
        assert_eq!(
            holder_reply(
                Personality::Frugal,
                &release_for(1_000_000, 3650),
                -70.0,
                income
            ),
            ReleaseReply::Reject
        );
        // Once round enough, it names a price, and the worse it thinks of them the dearer.
        let ask_at = |opinion: f32| match holder_reply(
            Personality::Frugal,
            &release_for(8_000, 730),
            opinion,
            income,
        ) {
            ReleaseReply::Counter { payment, .. } => payment,
            other => panic!("{other:?}"),
        };
        assert!(
            ask_at(-40.0) > ask_at(-10.0),
            "{} against {}",
            ask_at(-40.0),
            ask_at(-10.0)
        );
        // A token sum is not even countered.
        assert_eq!(
            holder_reply(Personality::Frugal, &release_for(1, 730), -10.0, income),
            ReleaseReply::Reject
        );
    }

    #[test]
    fn a_country_that_wants_a_long_promise_wants_less_for_it_and_always_wants_a_year() {
        let income = 1_000.0;
        let short = holder_reply(
            Personality::Frugal,
            &release_for(100_000, 365),
            -10.0,
            income,
        );
        let long = holder_reply(
            Personality::Frugal,
            &release_for(100_000, 3650),
            -10.0,
            income,
        );
        assert_eq!(short, ReleaseReply::Accept);
        assert_eq!(long, ReleaseReply::Accept);
        // Under a year is not enough, however much is offered: it asks for a year.
        let reply = holder_reply(
            Personality::Frugal,
            &release_for(100_000, 30),
            -10.0,
            income,
        );
        assert!(
            matches!(reply, ReleaseReply::Counter { guarantee_days, .. } if guarantee_days >= 365),
            "{reply:?}"
        );
    }

    #[test]
    fn the_protective_charge_more_to_lift_an_embargo_than_the_frugal() {
        let income = 1_000.0;
        let ask =
            |personality| match holder_reply(personality, &release_for(12_000, 730), -10.0, income)
            {
                ReleaseReply::Counter { payment, .. } => payment,
                ReleaseReply::Accept => 0,
                ReleaseReply::Reject => i64::MAX,
            };
        assert!(ask(Personality::Protective) > ask(Personality::Frugal));
    }

    #[test]
    fn a_country_embargoed_offers_what_it_can_spare_and_pays_what_it_can_afford() {
        assert_eq!(release_offer(10, 1_000.0), None);
        let (payment, days) = release_offer(100_000, 1_000.0).unwrap();
        assert_eq!(payment, 5_000);
        assert_eq!(days, 730);
        let terms = release_for(3_000, 365);
        assert_eq!(
            payer_release_reply(&terms, 100_000, 1_000.0),
            ReleaseReply::Accept
        );
        assert_eq!(
            payer_release_reply(&terms, 4_000, 1_000.0),
            ReleaseReply::Reject
        );
    }

    #[test]
    fn a_host_with_embargoes_asks_more_for_ports_its_embargoes_do_not_bind_and_a_requester_pays_less_for_bound_ones()
     {
        let total = 500.0;
        let free = offer(0.2, 1, 1); // not restricted
        let ask_of =
            |embargoes| match grantor_reply(Personality::Frugal, &free, total, 0.0, 0.0, embargoes)
            {
                TransitReply::Counter { payment, .. } => payment,
                TransitReply::Accept => 0,
                TransitReply::Reject => i64::MAX,
            };
        // A token offer is rejected, so offer a decent one and read the counter.
        let mut decent = offer(0.2, fair_payment(total, 0.2) / 2, 1);
        decent.restricted = false;
        let counter = |embargoes| match grantor_reply(
            Personality::Frugal,
            &decent,
            total,
            0.0,
            0.0,
            embargoes,
        ) {
            TransitReply::Counter { payment, .. } => payment,
            other => panic!("{other:?}"),
        };
        let _ = ask_of;
        assert!(
            counter(3) > counter(0),
            "{} against {}",
            counter(3),
            counter(0)
        );
        // With restrictions applied it is not dearer for having embargoes.
        let mut bound = decent.clone();
        bound.restricted = true;
        let TransitReply::Counter {
            payment: restricted,
            ..
        } = grantor_reply(Personality::Frugal, &bound, total, 0.0, 0.0, 3)
        else {
            panic!("countered")
        };
        assert_eq!(restricted, counter(0));
        // A requester will pay less for ports under the host's restrictions, when the host has embargoes.
        let fair = 200;
        let unbound = offer(0.2, 300, 2);
        assert_eq!(
            requester_reply(Personality::Frugal, &unbound, 1_000_000, fair, true),
            TransitReply::Accept
        );
        let mut bound = offer(0.2, 300, 2);
        bound.restricted = true;
        assert!(!matches!(
            requester_reply(Personality::Frugal, &bound, 1_000_000, fair, true),
            TransitReply::Accept
        ));
        assert_eq!(
            requester_reply(Personality::Frugal, &bound, 1_000_000, fair, false),
            TransitReply::Accept,
            "with no embargoes to bind it the restriction costs it nothing"
        );
    }
}
