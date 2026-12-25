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
use moc_core::tr;
use moc_core::{
    CountryTag, EmbargoReason, GoodId, Release, ReleaseReply, TradeDirection, TradePartner,
    Transit, TransitReply,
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

    pub fn name(self) -> String {
        match self {
            Personality::Conservative => tr!("personality.conservative"),
            Personality::Frugal => tr!("personality.frugal"),
            Personality::Protective => tr!("personality.protective"),
        }
    }

    pub fn describe(self) -> String {
        match self {
            Personality::Conservative => tr!("personality.describe.conservative"),
            Personality::Frugal => tr!("personality.describe.frugal"),
            Personality::Protective => tr!("personality.describe.protective"),
        }
    }
}

/// What a country sees of one good.
#[derive(Debug, Clone, Copy)]
pub struct Position {
    pub good: GoodId,
    /// What a unit fetches at home now.
    pub home: f32,
    /// What a unit is worth when as much is offered as wanted ([`Catalogue::base_value`]).
    pub value: f32,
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
        let dear = position.home / position.value;
        if let Some(world) = position.world
            && dear > 1.05
            && world <= position.home * 1.5
            && (position.shortage() > LEAST || dear > 1.22)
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
                    amount * (position.home - position.value).max(0.0),
                ));
            }
            continue;
        }
        // Only what is cheap, and only so much that it stays cheap.
        if dear < 0.84 && position.surplus() > LEAST {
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

/// How much of what it thinks of a seller a country lets show in what it will pay: the frugal put money first, the
/// protective (who want low prices above all) a little less, and the conservative, who like to know who they deal with,
/// most.
fn grudge(personality: Personality) -> f32 {
    match personality {
        Personality::Conservative => 1.0,
        Personality::Protective => 0.7,
        Personality::Frugal => 0.5,
    }
}

/// What a price is worth to a buyer who thinks this of the seller: the price times this. A friend is worth a discount
/// (up to a quarter at +100), a country it dislikes costs a premium (a half again at -33, two and a half times at -100),
/// so that a seller it hates has to be a good deal cheaper to be bought from at all, and a friend has to be a good deal
/// dearer to be passed over.
pub fn regard(personality: Personality, opinion: f32) -> f32 {
    let x = (opinion / 100.0).clamp(-1.0, 1.0);
    let weight = grudge(personality);
    if x >= 0.0 {
        1.0 - 0.25 * x * weight
    } else {
        1.0 + 1.5 * -x * weight
    }
}

/// A country that has some of a good to sell, as a buyer sees it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seller {
    pub country: CountryTag,
    /// What a unit costs at the seller's.
    pub price: f32,
    /// What the buyer thinks of it.
    pub opinion: f32,
    /// Units it could spare.
    pub spare: f32,
    /// The tariff the buyer charges on its goods, as a share of the price.
    pub tariff: f32,
}

/// How much cheaper than the next best way a seller has to be before a buyer changes to it.
const SWITCH_MARGIN: f32 = 0.05;

/// Which country to buy a good from, if any beats the world market: the one whose price, once what the buyer thinks of
/// it is counted (see [`regard`]), is lowest, and under what the world market asks by more than a margin (a buyer
/// keeps the seller it has unless another is that much better). With the amount it can have there.
///
/// So a buyer leans to its friends and away from those it dislikes, and still buys from the ones it dislikes when no one
/// else sells so cheap: a friend that asks too much is passed over, and a country it cannot stand that sells for half
/// as much is not.
pub fn pick_seller(
    personality: Personality,
    world: f32,
    wanted: f32,
    sellers: &[Seller],
    current: Option<CountryTag>,
) -> Option<(CountryTag, f32)> {
    let worth = |seller: &Seller| {
        let bonus = if Some(seller.country) == current {
            1.0 - SWITCH_MARGIN
        } else {
            1.0
        };
        seller.price * (1.0 + seller.tariff) * regard(personality, seller.opinion) * bonus
    };
    let best = sellers
        .iter()
        .filter(|seller| seller.price > 0.0 && seller.spare >= LEAST)
        .min_by(|a, b| worth(a).total_cmp(&worth(b)))?;
    // It has to beat the anonymous world market, which costs the going rate and asks nobody's leave.
    if worth(best) >= world * (1.0 - SWITCH_MARGIN) {
        return None;
    }
    Some((best.country, wanted.min(best.spare)))
}

/// What a country with these ports and this personality answers to a request for transit access. `total` is its trade
/// capacity, `used` how much of it its own trade is using, `lent` the share it has lent already.
#[cfg(test)]
pub fn grantor_reply(
    personality: Personality,
    transit: &Transit,
    total: f32,
    used: f32,
    lent: f32,
    embargoes: usize,
) -> TransitReply {
    grantor_reply_to(personality, transit, total, used, lent, embargoes, 0.0)
}

/// The opinion at which a country will not lend its ports to another at any price.
pub const WILL_NOT_LEND: f32 = -40.0;

/// As [`grantor_reply`], by what the grantor thinks of the one asking: it will not lend to one it despises, charges one it
/// dislikes more, and a friend less.
pub fn grantor_reply_to(
    personality: Personality,
    transit: &Transit,
    total: f32,
    used: f32,
    lent: f32,
    embargoes: usize,
    opinion: f32,
) -> TransitReply {
    if opinion <= WILL_NOT_LEND {
        return TransitReply::Reject;
    }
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
    // Friends get a better price (down to four fifths at +50 and over), the disliked a worse (up to two fifths more
    // at -40).
    let regard = if opinion >= 0.0 {
        1.0 - opinion.min(50.0) / 250.0
    } else {
        1.0 - opinion / 100.0
    };
    let mut ask = fair_payment(total, share) as f32 * markup * (1.0 + squeezed) * regard;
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

/// What an opinion of another country this low makes a country think of an embargo for spite.
pub const EMBARGO_AT: f32 = -60.0;
/// The opinion at which a country that has embargoed another for spite or leverage lets it go.
pub const LIFTS_AT: f32 = -20.0;
/// What a country lays an embargo to press a country that leans on it needs at the least of that country's opinion.
pub const PRESSES_AT: f32 = -30.0;
/// How well a host must think of a country before it asks it for ports: below it, it works on its opinion first.
pub const ASKS_AT: f32 = -10.0;
/// How far over its holder's threshold of listening a country wants an opinion before it offers to buy an embargo off.
pub const LISTENS_MARGIN: f32 = 5.0;
/// The most embargoes a country keeps at once.
pub const MOST_EMBARGOES: usize = 3;
/// The most tariffs a country charges at once on its own account.
pub const MOST_TARIFFS: usize = 6;
/// The most groups of buildings a country subsidises for one good.
pub const MOST_SUBSIDISED_GROUPS: usize = 8;

/// What a country knows of another when it thinks of an embargo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grievance {
    /// What it thinks of the other.
    pub opinion: f32,
    /// The worst harm the other's goods do to one of its main industries: the good, the pain (see
    /// `moc_core::competition`), and how much of what it wants of the good its own makers cover.
    pub harm: Option<(GoodId, f32, f32)>,
    /// The share of what the other imports that comes from it.
    pub reliance: f32,
    /// It has lent the other its ports.
    pub leverage: bool,
    /// The share of its own trade capacity its trade uses: little means it has little to lose.
    pub dependence: f32,
    /// What it already charges on that good from the other (a tariff comes before an embargo).
    pub tariff: f32,
}

/// An embargo a country has decided on, and why.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Verdict {
    pub to_them: bool,
    pub from_them: bool,
    pub reason: EmbargoReason,
}

/// How much pain to a main industry a country with this personality takes before it keeps the goods out. A friend is
/// given more benefit of the doubt, and an enemy less.
pub fn pain_it_takes(personality: Personality, opinion: f32) -> f32 {
    // The conservative guard their own makers most; the protective, who want prices low at home, least of all.
    let base = match personality {
        Personality::Conservative => 0.3,
        Personality::Frugal => 0.5,
        Personality::Protective => 0.8,
    };
    base * (1.0 + opinion / 50.0).clamp(0.4, 2.0)
}

/// Whether a country lays an embargo on another, which, and why. Three motives, in order:
///
/// 1. **To protect an industry** (once a tariff of at least [`TARIFF_FIRST`] has not been enough): the other's goods are undercutting one of its main industries, it could do without
///    them (its own makers cover four fifths of what it wants), and the pain is more than its personality takes. It
///    stops buying from them (the conservative soonest, the protective, who want prices low at home, hardly ever, and a
///    friend gets longer).
/// 2. **To press them**: it thinks ill of them (-30 or worse; the frugal -50) and they lean on what it sells, so
///    that it hurts them more than it does it. It stops selling to them.
/// 3. **For spite**: it thinks very badly of them (-60 or worse) and either has them leaning on its ports or has so
///    little trade that it loses little by it; at -80 it cuts both ways.
pub fn embargo_plan(personality: Personality, grievance: &Grievance) -> Option<Verdict> {
    if let Some((good, pain, cover)) = grievance.harm
        && cover >= 0.8
        && grievance.tariff >= TARIFF_FIRST
        && pain >= pain_it_takes(personality, grievance.opinion)
    {
        return Some(Verdict {
            to_them: false,
            from_them: true,
            reason: EmbargoReason::Protect(good),
        });
    }
    let presses_at = if personality == Personality::Frugal {
        -50.0
    } else {
        PRESSES_AT
    };
    if grievance.opinion <= presses_at && grievance.reliance >= 0.3 {
        return Some(Verdict {
            to_them: true,
            from_them: false,
            reason: EmbargoReason::Leverage,
        });
    }
    if grievance.opinion > EMBARGO_AT {
        return None;
    }
    if !(grievance.leverage || grievance.dependence < 0.25) {
        return None;
    }
    let (to_them, from_them) = if grievance.opinion <= -80.0 {
        (true, true)
    } else if grievance.leverage {
        (true, false)
    } else {
        (false, true)
    };
    Some(Verdict {
        to_them,
        from_them,
        reason: EmbargoReason::Spite,
    })
}

/// A tariff comes before an embargo: a country does not cut a country off over an industry until it has charged at
/// least this much on its goods and they still hurt.
pub const TARIFF_FIRST: f32 = 0.4;

/// The most a country that is guarding its makers charges on its own initiative.
const MOST_TARIFF: f32 = 0.6;
/// The least tariff worth the name.
const LEAST_TARIFF: f32 = 0.1;

/// How much pain to a main industry a country takes before it charges a tariff against the goods that cause it. A
/// tariff is a gentler thing than an embargo, so it is charged much sooner: the conservative, who guard their makers,
/// and the frugal, to whom a duty is revenue, soonest; the protective, who want cheap goods at home, last. Opinion
/// moves it as it does the embargo bar: a friend is let off more.
pub fn pain_before_tariff(personality: Personality, opinion: f32) -> f32 {
    let base = match personality {
        Personality::Conservative => 0.1,
        Personality::Frugal => 0.15,
        Personality::Protective => 0.4,
    };
    base * (1.0 + opinion / 50.0).clamp(0.4, 2.0)
}

/// The tariff a country wants on a good that is hurting one of its main industries, if any: it grows with the pain
/// (a rate about a third as much again as the pain, so that the tariff keeps out about what it hurts by), between a tenth and
/// three fifths. Not on what it could not do without (its own makers cover less than half of what it wants).
pub fn tariff_wanted(personality: Personality, opinion: f32, pain: f32, cover: f32) -> Option<f32> {
    if cover < 0.5 || pain < pain_before_tariff(personality, opinion) {
        return None;
    }
    Some((pain * 1.3).clamp(LEAST_TARIFF, MOST_TARIFF))
}

/// Whether a country takes a tariff off, `held` days after setting it: after a year, once the goods are not hurting
/// (the pain is under half what it takes) and the world's price of the good is no longer well under the price at home.
pub fn lifts_tariff(
    personality: Personality,
    held: u64,
    opinion: f32,
    pain: f32,
    home: f32,
    world: Option<f32>,
) -> bool {
    held >= 365
        && pain < pain_before_tariff(personality, opinion) * 0.5
        && world.is_none_or(|price| price >= home * 0.85)
}

/// Whether, and how hard, a country hits back at one that has put a tariff on it specifically: the frugal live by trade
/// and do not; the rest, if they have come to think ill of the other for it (-5 or worse), answer with a tariff on all
/// of its goods, as high as its own and no higher than 30%.
pub fn retaliation(personality: Personality, opinion: f32, their_rate: f32) -> Option<f32> {
    if personality == Personality::Frugal || opinion > -5.0 {
        return None;
    }
    Some(their_rate.clamp(LEAST_TARIFF, 0.3))
}

/// The rate at which a country with this personality props up its own makers of a good that is being undercut, if it
/// does: the protective, who want cheap goods at home and would sooner pay their makers than keep the goods out, at a
/// pain of a twelfth; the conservative, only when a tariff of a third has not been enough (pain a quarter or more); the
/// frugal, who mind the treasury, never. The rate follows the pain: about three quarters of it, between a tenth and a half.
pub fn subsidy_wanted(personality: Personality, pain: f32, tariff: f32, cover: f32) -> Option<f32> {
    // Unlike a tariff, a subsidy can help makers that cover little of what is wanted grow; it is not for ones with
    // next to nothing to prop up.
    if cover < 0.2 {
        return None;
    }
    let bar = match personality {
        Personality::Protective => 0.08,
        Personality::Conservative if tariff >= 0.3 => 0.25,
        _ => return None,
    };
    (pain >= bar).then(|| (pain * 0.75).clamp(0.1, 0.5))
}

/// The most of a country's income the subsidies it pays may come to before it adds any: a tenth.
pub const SUBSIDY_BUDGET: f32 = 0.10;

/// Whether a country lets go of an embargo it laid, `held` days after.
///
/// One laid to protect an industry stands for years (three for the protective, two for the conservative, one for the
/// frugal) and then goes if the world sells the good for as much as it fetches at home, or the other has become a
/// friend; the rest go once it has come round to the other (see [`LIFTS_AT`]), after a year.
pub fn lifts_embargo(
    personality: Personality,
    reason: EmbargoReason,
    held: u64,
    opinion: f32,
    home: f32,
    world: Option<f32>,
) -> bool {
    match reason {
        EmbargoReason::Protect(_) => {
            let years = match personality {
                Personality::Protective => 3,
                Personality::Conservative => 2,
                Personality::Frugal => 1,
            };
            held >= years * 365
                && (opinion >= 40.0 || world.is_none_or(|price| price >= home * 0.85))
        }
        _ => held >= 365 && opinion >= LIFTS_AT,
    }
}

/// How willing a country with this personality is to talk to one it thinks this badly of about an embargo it holds.
pub fn talks_to(personality: Personality) -> f32 {
    match personality {
        Personality::Conservative => -30.0,
        Personality::Frugal => -50.0,
        Personality::Protective => -40.0,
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
    let dearness = match personality {
        Personality::Conservative => 1.5,
        Personality::Frugal => 1.0,
        Personality::Protective => 2.0,
    };
    if opinion < talks_to(personality) {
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
                let opinion = self.state.diplomacy.opinion(tag, transit.requester);
                grantor_reply_to(personality, &transit, total, used, lent, embargoes, opinion)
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
        // What it needs a friend for: a host for its trade if it has no ports, and the countries that have embargoed
        // it and will not yet listen. It works at what they think of it, and asks when they are willing.
        let host = self.transit_host(tag);
        let mut courting: std::collections::BTreeSet<CountryTag> =
            self.release_holders_to_court(tag, personality);
        if let Some((grantor, _, opinion)) = host
            && opinion < ASKS_AT
        {
            courting.insert(grantor);
        }
        self.set_courtships(tag, &courting);
        // Asks, now and again, if it has no ports and nobody to ask yet.
        let weeks = self.state.days_elapsed / 7;
        if weeks % 8 != crate::ai::country_day(tag) % 8 {
            return;
        }
        let Some((grantor, total, opinion)) = host else {
            return;
        };
        if opinion < ASKS_AT {
            return;
        }
        let treasury = self
            .state
            .country(tag)
            .map_or(0, |country| country.treasury.0);
        let share = 0.2;
        let payment = fair_payment(total, share);
        if treasury >= payment * 20 {
            let _ = self
                .state
                .request_transit(tag, grantor, share, payment, false);
        }
    }

    /// The neighbour a country with no ports would ask for a share of its ports, if it needs one and has none asked yet:
    /// the one that has the most to lend, as it is willing to lend to a country it thinks so of. With the neighbour's
    /// capacity and what the neighbour thinks of the asker.
    fn transit_host(&self, tag: CountryTag) -> Option<(CountryTag, f32, f32)> {
        let country = self.state.country(tag)?;
        if country.market.trade_capacity_total() > 0.0
            || self.state.diplomacy.of(tag).next().is_some()
        {
            return None;
        }
        let map = self.state.migration_map.as_ref()?;
        map.borders_of(tag)
            .into_iter()
            .filter_map(|other| {
                let total = self.state.country(other)?.market.trade_capacity_total();
                if total < 20.0 || self.state.diplomacy.embargo_between(tag, other) {
                    return None;
                }
                let opinion = self.state.diplomacy.opinion(other, tag);
                (opinion > WILL_NOT_LEND).then_some((other, total, opinion))
            })
            .max_by(|a, b| {
                (a.1 * moc_core::diplomacy::dealings(a.2))
                    .total_cmp(&(b.1 * moc_core::diplomacy::dealings(b.2)))
            })
    }

    /// The countries that hold an embargo on this one and think too badly of it to talk yet.
    fn release_holders_to_court(
        &self,
        tag: CountryTag,
        personality: Personality,
    ) -> std::collections::BTreeSet<CountryTag> {
        self.state
            .diplomacy
            .embargoes()
            .iter()
            .filter(|embargo| embargo.against == tag)
            .filter(|embargo| {
                self.state.diplomacy.opinion(embargo.by, tag)
                    < talks_to(personality) + LISTENS_MARGIN
            })
            .map(|embargo| embargo.by)
            .collect()
    }

    /// Has a country run campaigns to better what exactly these countries think of it, and none other.
    fn set_courtships(&mut self, tag: CountryTag, wanted: &std::collections::BTreeSet<CountryTag>) {
        let running: Vec<(CountryTag, moc_core::Campaign)> =
            self.state.diplomacy.campaigns_of(tag).collect();
        for (target, _) in &running {
            if !wanted.contains(target) {
                let _ = self.state.set_campaign(tag, *target, None);
            }
        }
        for target in wanted {
            if !running
                .iter()
                .any(|(other, kind)| other == target && *kind == moc_core::Campaign::Improve)
            {
                let _ = self
                    .state
                    .set_campaign(tag, *target, Some(moc_core::Campaign::Improve));
            }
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
        let today = self.state.days_elapsed;
        // A tariff is the gentler thing, and comes first; a subsidy props up what the goods are hurting.
        self.run_country_tariffs(tag, personality);
        self.run_country_support(tag, personality);
        // Lets go of the ones it has come round on.
        let mine: Vec<moc_core::Embargo> = self
            .state
            .diplomacy
            .embargoes()
            .iter()
            .filter(|embargo| embargo.by == tag)
            .copied()
            .collect();
        for embargo in &mine {
            let (home, world) = match embargo.reason {
                EmbargoReason::Protect(good) => (
                    self.state
                        .country(tag)
                        .map_or(0.0, |country| country.market.quote(good).price),
                    self.state.world_market.price(good),
                ),
                _ => (0.0, None),
            };
            if lifts_embargo(
                personality,
                embargo.reason,
                today.saturating_sub(embargo.since),
                self.state.diplomacy.opinion(tag, embargo.against),
                home,
                world,
            ) {
                let _ = self.state.lift_embargo(tag, embargo.against);
            }
        }
        // Lays new ones where it has cause: goods that undercut what it lives by, a country that leans on what it
        // sells and that it thinks ill of, or plain bad blood.
        if mine.len() >= MOST_EMBARGOES {
            return;
        }
        let used: f32 = self
            .state
            .trades
            .of(tag)
            .map(|trade| trade.last.delivered)
            .sum();
        let dependence = if capacity > 0.0 { used / capacity } else { 0.0 };
        let harms = self.state.country(tag).map_or_else(Vec::new, |country| {
            moc_core::competition::harms(country, &self.catalogue, &self.state.pair_flows)
        });
        let mut targets: std::collections::BTreeSet<CountryTag> = harms
            .iter()
            .map(|harm| harm.exporter)
            .chain(
                self.state
                    .diplomacy
                    .opinions_of(tag)
                    .filter(|opinion| opinion.value <= PRESSES_AT)
                    .map(|opinion| opinion.of),
            )
            .collect();
        targets.retain(|target| self.state.diplomacy.embargo(tag, *target).is_none());
        let mut laid = mine.len();
        for target in targets {
            if laid >= MOST_EMBARGOES {
                break;
            }
            let grievance = Grievance {
                opinion: self.state.diplomacy.opinion(tag, target),
                harm: harms
                    .iter()
                    .find(|harm| harm.exporter == target)
                    .map(|harm| (harm.good, harm.pain(), harm.cover)),
                reliance: self.reliance_of(target, tag),
                leverage: self.state.diplomacy.transits().iter().any(|transit| {
                    transit.is_active() && transit.grantor == tag && transit.requester == target
                }),
                dependence,
                tariff: harms
                    .iter()
                    .find(|harm| harm.exporter == target)
                    .map_or(0.0, |harm| self.state.tariffs.rate(tag, target, harm.good)),
            };
            let Some(verdict) = embargo_plan(personality, &grievance) else {
                continue;
            };
            let note = match verdict.reason {
                EmbargoReason::Protect(good) => format!(
                    "to protect its {} industry",
                    self.catalogue
                        .get(good)
                        .map_or("own", |good| good.name.as_str())
                        .to_lowercase()
                ),
                EmbargoReason::Leverage => "it means to press you".to_owned(),
                EmbargoReason::Spite => "it thinks too ill of you to trade".to_owned(),
                EmbargoReason::Unstated => String::new(),
            };
            if self
                .state
                .impose_embargo_because(
                    tag,
                    target,
                    verdict.to_them,
                    verdict.from_them,
                    verdict.reason,
                    &note,
                )
                .is_ok()
            {
                laid += 1;
            }
        }
        // And, under an embargo itself, offers money and a promise to have it lifted, now and again, to those who will
        // listen.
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
                .filter(|holder| {
                    self.state.diplomacy.opinion(*holder, tag)
                        >= talks_to(personality) + LISTENS_MARGIN
                })
                .collect();
            for holder in embargoing {
                let _ = self.state.propose_release(tag, holder, payment, days);
            }
        }
    }

    /// A country nobody plays charges, changes and lifts tariffs: against goods that undercut its main industries, on the
    /// country that sends most of them if one does and on the good from everywhere if not (`pain_before_tariff`,
    /// `tariff_wanted`), and against a country that has put a tariff on it (`retaliation`).
    fn run_country_tariffs(&mut self, tag: CountryTag, personality: Personality) {
        let today = self.state.days_elapsed;
        let harms = self.state.country(tag).map_or_else(Vec::new, |country| {
            moc_core::competition::harms(country, &self.catalogue, &self.state.pair_flows)
        });
        let pain_of = |good: GoodId, on: Option<CountryTag>| {
            harms
                .iter()
                .filter(|harm| harm.good == good && on.is_none_or(|on| on == harm.exporter))
                .map(|harm| harm.pain())
                .fold(0.0f32, f32::max)
        };
        // Lets go of what has done its work.
        let mine: Vec<moc_core::Tariff> = self.state.tariffs.of(tag).copied().collect();
        for tariff in &mine {
            // The country's law, from the start of the game, is not the AI's to lift.
            if tariff.statutory {
                continue;
            }
            let held = today.saturating_sub(tariff.since);
            let lift = match (tariff.good, tariff.on) {
                (Some(good), on) => {
                    let home = self
                        .state
                        .country(tag)
                        .map_or(0.0, |country| country.market.quote(good).price);
                    let opinion = on.map_or(0.0, |on| self.state.diplomacy.opinion(tag, on));
                    lifts_tariff(
                        personality,
                        held,
                        opinion,
                        pain_of(good, on),
                        home,
                        self.state.world_market.price(good),
                    )
                }
                // Hitting back: it stays while the other's tariff on it does.
                (None, Some(on)) => {
                    held >= 182 && !self.state.tariffs.of(on).any(|rule| rule.on == Some(tag))
                }
                (None, None) => false,
            };
            if lift {
                let _ = self.state.lift_tariff(tag, tariff.id);
            }
        }
        // Charges new ones, the worst first, a few at a time.
        let mut set = 0;
        for harm in &harms {
            if set >= 3 || self.state.tariffs.of(tag).count() >= MOST_TARIFFS {
                break;
            }
            let opinion = self.state.diplomacy.opinion(tag, harm.exporter);
            let Some(rate) = tariff_wanted(personality, opinion, harm.pain(), harm.cover) else {
                continue;
            };
            if self.state.tariffs.rate(tag, harm.exporter, harm.good) >= rate * 0.9 {
                continue;
            }
            // On the country that sends most of it, or on the good from everywhere when it comes from many.
            let imported = self
                .state
                .country(tag)
                .map_or(0.0, |country| country.market.imported(harm.good));
            let on = (imported > 0.0 && harm.units / imported >= 0.6).then_some(harm.exporter);
            if self
                .state
                .set_tariff(tag, Some(harm.good), on, rate)
                .is_ok()
            {
                set += 1;
            }
        }
        // Answers a tariff aimed at it, once, if it has come to think ill of the country for it.
        let aimed: Vec<moc_core::Tariff> = self.state.tariffs.against(tag).copied().collect();
        for tariff in aimed {
            if self
                .state
                .tariffs
                .of(tag)
                .any(|rule| rule.on == Some(tariff.by))
            {
                continue;
            }
            let opinion = self.state.diplomacy.opinion(tag, tariff.by);
            if let Some(rate) = retaliation(personality, opinion, tariff.rate) {
                let _ = self.state.set_tariff(tag, None, Some(tariff.by), rate);
            }
        }
    }

    /// A country nobody plays pays toward its own makers of a good that is being undercut, if its personality does it
    /// (`subsidy_wanted`) and the subsidies it pays are under a tenth of what it raises; and stops once the goods are
    /// not hurting.
    fn run_country_support(&mut self, tag: CountryTag, personality: Personality) {
        let Some(country) = self.state.country(tag) else {
            return;
        };
        let income = country.market.raised().total() as f32;
        let paying = country.market.raised().subsidies as f32;
        let harms = moc_core::competition::harms(country, &self.catalogue, &self.state.pair_flows);
        let worst = |good: GoodId| {
            harms
                .iter()
                .filter(|harm| harm.good == good)
                .map(|harm| (harm.pain(), harm.cover))
                .fold(
                    (0.0f32, 1.0f32),
                    |best, now| if now.0 > best.0 { now } else { best },
                )
        };
        // Stops paying toward what is no longer hurting.
        let mine: Vec<moc_core::Subsidy> = self.state.subsidies.of(tag).cloned().collect();
        for subsidy in &mine {
            if worst(subsidy.good).0 < 0.04 {
                let _ = self.state.set_subsidy(
                    tag,
                    subsidy.plot,
                    subsidy.building,
                    subsidy.good,
                    &subsidy.modes,
                    0,
                    subsidy.rate,
                );
            }
        }
        if paying > 0.0 && paying >= income * SUBSIDY_BUDGET {
            return;
        }
        // Pays toward the groups that make the goods being undercut.
        let mut done = 0;
        for harm in harms.iter().take(2) {
            let tariff = self
                .state
                .tariffs
                .rate(tag, harm.exporter, harm.good)
                .max(self.state.tariffs.rate_from_anywhere(tag, harm.good));
            let Some(rate) = subsidy_wanted(personality, harm.pain(), tariff, harm.cover) else {
                continue;
            };
            // The groups that make the good: set to it, or to something that yields it (pastures set to cattle make meat).
            let catalogue = &self.catalogue;
            let groups: Vec<_> = self
                .state
                .industry
                .working_groups()
                .filter(|(plot, building, product, _, _)| {
                    plot.owner == tag
                        && (*product == harm.good
                            || catalogue
                                .outputs_of(*product, *building)
                                .iter()
                                .any(|output| output.good == harm.good))
                })
                .take(MOST_SUBSIDISED_GROUPS)
                .collect();
            for (plot, building, good, modes, count) in groups {
                if self
                    .state
                    .subsidies
                    .on(plot, building, good, &modes)
                    .is_some_and(|have| have.count >= count && have.rate >= rate * 0.9)
                {
                    continue;
                }
                if self
                    .state
                    .set_subsidy(tag, plot, building, good, &modes, count, rate)
                    .is_ok()
                {
                    done += 1;
                }
            }
            if done > 0 {
                break;
            }
        }
    }

    /// The share of what `buyer` imports that comes from `seller`, from last week's trade.
    fn reliance_of(&self, buyer: CountryTag, seller: CountryTag) -> f32 {
        let (mut all, mut mine) = (0.0f32, 0.0f32);
        for pair in self
            .state
            .pair_flows
            .iter()
            .filter(|pair| pair.importer == buyer)
        {
            all += pair.units;
            if pair.exporter == seller {
                mine += pair.units;
            }
        }
        if all > 0.0 { mine / all } else { 0.0 }
    }

    /// Sets the standing trade orders of a country nobody plays, by its personality, and keeps them up to date:
    /// the ones it still wants are changed, the ones it does not are taken out, the rest are put in.
    /// Every four weeks a country looks at the cargoes of the canals it holds and moves its rate for all a little
    /// (a twentieth at most) towards the one that would have brought the most, so a campaign's opening rates change
    /// gradually. A free canal stays free. Rates it keeps for a country or a good are left alone.
    pub(crate) fn run_country_tolls(&mut self, tag: CountryTag) {
        use moc_core::shipping::{Passage, Toll, TollRule, best_flat_rate};
        let weeks = self.state.days_elapsed / 7;
        if weeks % 4 != crate::ai::country_day(tag) % 4 {
            return;
        }
        let Some(sea) = self.state.sea.clone() else {
            return;
        };
        let holders = self.state.canal_holders().into_owned();
        for (canal, owner) in sea.canals().iter().zip(holders) {
            if owner != Some(tag) {
                continue;
            }
            let others = |passage: &&Passage| {
                passage.canal == canal.key && (passage.exporter != tag || passage.importer != tag)
            };
            let Some(best) = best_flat_rate(self.state.canal_passages.iter().filter(others)) else {
                continue;
            };
            // A canal whose price follows the cost of sailing moves the share of a voyage it asks, and goes on
            // following it.
            let freight = self.state.freight_rate();
            if let Some(following) = self
                .state
                .canal_history
                .iter_mut()
                .find(|following| following.canal == canal.key)
            {
                if let Some(freight) = freight {
                    let best_share = (f64::from(best) / (2.0 * freight)) as f32;
                    let old = following.share_of_voyage;
                    following.share_of_voyage = best_share.clamp(old * 0.95, old * 1.05);
                }
                continue;
            }
            let rate = match self.state.canal_tolls.standard(&canal.key) {
                Some(Toll::Flat(old)) => best.clamp(old * 0.95, old * 1.05),
                _ => best,
            };
            let _ = self.state.canal_tolls.set(TollRule {
                canal: canal.key.clone(),
                country: None,
                good: None,
                toll: Toll::Flat(rate),
            });
        }
    }

    pub(crate) fn run_country_trade(&mut self, tag: CountryTag) {
        let Some(country) = self.state.country(tag) else {
            return;
        };
        let market = &country.market;
        let mut positions = Vec::new();
        for good in self.catalogue.goods() {
            if !good.is_traded()
                || self.catalogue.is_hidden(good.id)
                || self.catalogue.is_local(good.id)
            {
                continue;
            }
            let quote = market.quote(good.id);
            if quote.price <= 0.0 {
                continue;
            }
            positions.push(Position {
                good: good.id,
                home: quote.price,
                value: self.catalogue.base_value(good.id),
                supply: quote.supply,
                demand: quote.demand,
                unsold: quote.unsold,
                // What it costs to land the world's goods here, tariff and all.
                world: self.state.world_market.price(good.id).map(|price| {
                    price * (1.0 + self.state.tariffs.rate_from_anywhere(tag, good.id))
                }),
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
        // Where to buy what it buys: the world market, or a country it likes the price of, by what it thinks of it.
        let personality = Personality::of(tag);
        let wanted: Vec<(Order, TradePartner)> = wanted
            .into_iter()
            .map(|order| {
                if order.direction == TradeDirection::Import
                    && let Some((seller, amount)) = self.import_partner(tag, personality, &order)
                {
                    return (Order { amount, ..order }, TradePartner::Country(seller));
                }
                (order, TradePartner::World)
            })
            .collect();
        let mine: Vec<(u32, TradeDirection, GoodId, TradePartner)> = self
            .state
            .trades
            .of(tag)
            .map(|trade| (trade.id, trade.direction, trade.good, trade.partner))
            .collect();
        for (id, direction, good, partner) in &mine {
            match wanted.iter().find(|(order, wanted_partner)| {
                order.direction == *direction && order.good == *good && wanted_partner == partner
            }) {
                Some((order, _)) => {
                    let _ = self.state.trades.set_amount(*id, order.amount);
                }
                None => {
                    self.state.trades.remove(*id);
                }
            }
        }
        for (order, partner) in wanted {
            if !mine.iter().any(|(_, direction, good, mine_partner)| {
                *direction == order.direction && *good == order.good && *mine_partner == partner
            }) {
                let _ =
                    self.state
                        .trades
                        .add(tag, order.direction, order.good, order.amount, partner);
            }
        }
    }

    /// The country a buyer would take a good from rather than the world market, if there is one: among those that have
    /// some to spare and ports to send it by, the one that is cheapest once what the buyer thinks of it is counted
    /// ([`pick_seller`]). Not one that has embargoed it or that it has embargoed, and not one that thinks too ill of it to
    /// deal.
    fn import_partner(
        &self,
        tag: CountryTag,
        personality: Personality,
        order: &Order,
    ) -> Option<(CountryTag, f32)> {
        let world = self.state.world_market.price(order.good)?
            * (1.0 + self.state.tariffs.rate_from_anywhere(tag, order.good));
        let own = self.state.country(tag)?.market.quote(order.good).price;
        let diplomacy = &self.state.diplomacy;
        let current = self
            .state
            .trades
            .of(tag)
            .find(|trade| trade.direction == TradeDirection::Import && trade.good == order.good)
            .and_then(|trade| match trade.partner {
                TradePartner::Country(seller) => Some(seller),
                TradePartner::World => None,
            });
        let sellers: Vec<Seller> = self
            .state
            .countries
            .iter()
            .filter(|(other, _)| **other != tag)
            .filter_map(|(other, country)| {
                if diplomacy.embargo_between(tag, *other)
                    || self.state.tariffs.bans.stops(*other, tag, order.good)
                    || moc_core::diplomacy::dealings(diplomacy.opinion(*other, tag)) < 0.5
                {
                    return None;
                }
                let quote = country.market.quote(order.good);
                // What it has beyond its own wants, of which a buyer asks for half, since others may too.
                let spare = (quote.available() - quote.demand * 1.1).max(0.0) * 0.5;
                if quote.price <= 0.0
                    || spare < LEAST
                    || country.market.trade_capacity_free() < order.amount.min(spare)
                    // A buyer does not pay a seller more than a subsidy would be worth at home.
                    || (own > 0.0 && quote.price > own * 1.5)
                {
                    return None;
                }
                Some(Seller {
                    country: *other,
                    price: quote.price,
                    opinion: diplomacy.opinion(tag, *other),
                    spare,
                    tariff: self.state.tariffs.rate(tag, *other, order.good),
                })
            })
            .collect();
        pick_seller(personality, world, order.amount, &sellers, current)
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
            value: EQUILIBRIUM_PRICE,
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
    fn grievance() -> Grievance {
        Grievance {
            opinion: 0.0,
            harm: None,
            reliance: 0.0,
            leverage: false,
            dependence: 0.5,
            // A tariff has been tried already.
            tariff: 0.5,
        }
    }

    #[test]
    fn a_country_embargoes_for_spite_only_what_it_thinks_very_badly_of_and_only_to_its_gain() {
        let spite = |opinion, leverage, dependence| {
            embargo_plan(
                Personality::Conservative,
                &Grievance {
                    opinion,
                    leverage,
                    dependence,
                    ..grievance()
                },
            )
            .map(|verdict| (verdict.to_them, verdict.from_them, verdict.reason))
        };
        // Not badly enough.
        assert_eq!(spite(-40.0, true, 0.0), None);
        // Badly enough, but it would lose as much as it costs the other.
        assert_eq!(spite(-70.0, false, 0.6), None);
        // The other leans on its ports: it stops selling to them.
        assert_eq!(
            spite(-70.0, true, 0.9),
            Some((true, false, EmbargoReason::Spite))
        );
        // It has little trade to lose: it will not buy from them.
        assert_eq!(
            spite(-70.0, false, 0.1),
            Some((false, true, EmbargoReason::Spite))
        );
        // And the worse it thinks of them, the more it cuts.
        assert_eq!(
            spite(-90.0, false, 0.1),
            Some((true, true, EmbargoReason::Spite))
        );
    }

    #[test]
    fn goods_that_undercut_a_main_industry_are_kept_out_by_how_much_the_country_will_take() {
        let wheat = GoodId(4);
        let hurt = |personality, opinion, pain, cover| {
            embargo_plan(
                personality,
                &Grievance {
                    opinion,
                    harm: Some((wheat, pain, cover)),
                    ..grievance()
                },
            )
        };
        // The conservative will not take a pain of 0.35, the frugal will take it, the protective take far more.
        let verdict = hurt(Personality::Conservative, 0.0, 0.35, 1.0).unwrap();
        assert!(!verdict.to_them && verdict.from_them);
        assert_eq!(verdict.reason, EmbargoReason::Protect(wheat));
        assert_eq!(hurt(Personality::Conservative, 0.0, 0.25, 1.0), None);
        assert_eq!(hurt(Personality::Frugal, 0.0, 0.45, 1.0), None);
        assert!(hurt(Personality::Frugal, 0.0, 0.6, 1.0).is_some());
        assert_eq!(hurt(Personality::Protective, 0.0, 0.7, 1.0), None);
        assert!(hurt(Personality::Protective, 0.0, 0.9, 1.0).is_some());
        // Opinion matters: a friend is forgiven what an enemy is not.
        assert_eq!(hurt(Personality::Conservative, 50.0, 0.35, 1.0), None);
        assert!(hurt(Personality::Conservative, -50.0, 0.13, 1.0).is_some());
        // A country that needs the goods does not shut them out.
        assert_eq!(hurt(Personality::Conservative, 0.0, 0.9, 0.5), None);
    }

    #[test]
    fn a_country_presses_one_it_dislikes_that_leans_on_what_it_sells() {
        let press = |personality, opinion, reliance| {
            embargo_plan(
                personality,
                &Grievance {
                    opinion,
                    reliance,
                    ..grievance()
                },
            )
        };
        let verdict = press(Personality::Protective, -35.0, 0.5).unwrap();
        assert!(verdict.to_them && !verdict.from_them);
        assert_eq!(verdict.reason, EmbargoReason::Leverage);
        // They do not lean on it, or it does not mind them enough.
        assert_eq!(press(Personality::Protective, -35.0, 0.1), None);
        assert_eq!(press(Personality::Protective, -10.0, 0.9), None);
        // The frugal live by selling, and press only the ones they cannot abide.
        assert_eq!(press(Personality::Frugal, -35.0, 0.5), None);
        assert!(press(Personality::Frugal, -55.0, 0.5).is_some());
    }

    #[test]
    fn embargoes_are_let_go_when_the_cause_is_gone() {
        let year = 365;
        let wheat = EmbargoReason::Protect(GoodId(4));
        // A protective embargo stands three years for the protective, then goes when the world's price is no longer a threat.
        assert!(!lifts_embargo(
            Personality::Protective,
            wheat,
            2 * year,
            0.0,
            10.0,
            Some(20.0)
        ));
        assert!(!lifts_embargo(
            Personality::Protective,
            wheat,
            4 * year,
            0.0,
            10.0,
            Some(5.0)
        ));
        assert!(lifts_embargo(
            Personality::Protective,
            wheat,
            4 * year,
            0.0,
            10.0,
            Some(9.0)
        ));
        // The frugal let go after a year; a friend is let off at any time past the term.
        assert!(lifts_embargo(
            Personality::Frugal,
            wheat,
            year,
            0.0,
            10.0,
            None
        ));
        assert!(lifts_embargo(
            Personality::Conservative,
            wheat,
            3 * year,
            45.0,
            10.0,
            Some(1.0)
        ));
        // Spite and pressure go when the other has been won over, after a year.
        for reason in [EmbargoReason::Spite, EmbargoReason::Leverage] {
            assert!(!lifts_embargo(
                Personality::Frugal,
                reason,
                100,
                0.0,
                0.0,
                None
            ));
            assert!(!lifts_embargo(
                Personality::Frugal,
                reason,
                year,
                -30.0,
                0.0,
                None
            ));
            assert!(lifts_embargo(
                Personality::Frugal,
                reason,
                year,
                -10.0,
                0.0,
                None
            ));
        }
    }

    #[test]
    fn a_grantor_thinks_of_the_one_asking() {
        let total = 100.0;
        let fair = moc_core::diplomacy::fair_payment(total, 0.2);
        let ask = |opinion: f32| match grantor_reply_to(
            Personality::Frugal,
            &offer(0.2, fair / 2, 1),
            total,
            0.0,
            0.0,
            0,
            opinion,
        ) {
            TransitReply::Counter { payment, .. } => Some(payment),
            _ => None,
        };
        // What a stranger is asked, and a friend is asked less and an enemy more.
        assert_eq!(ask(0.0), Some(fair));
        assert!(ask(50.0).unwrap() < fair);
        assert!(ask(-30.0).unwrap() > fair);
        // One it despises it will not lend to at any price.
        assert_eq!(
            grantor_reply_to(
                Personality::Frugal,
                &offer(0.2, fair * 10, 1),
                total,
                0.0,
                0.0,
                0,
                -45.0
            ),
            TransitReply::Reject
        );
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
    fn seller(code: &str, price: f32, opinion: f32) -> Seller {
        Seller {
            country: CountryTag::new(code).unwrap(),
            price,
            opinion,
            spare: 50.0,
            tariff: 0.0,
        }
    }

    #[test]
    fn a_buyer_discounts_its_friends_and_marks_up_those_it_dislikes() {
        for personality in [
            Personality::Conservative,
            Personality::Frugal,
            Personality::Protective,
        ] {
            assert_eq!(regard(personality, 0.0), 1.0);
            assert!(regard(personality, 60.0) < 1.0);
            assert!(regard(personality, -60.0) > 1.0);
            assert!(regard(personality, -90.0) > regard(personality, -30.0));
        }
        // The conservative feel it most; the frugal put money first.
        assert!(regard(Personality::Conservative, -50.0) > regard(Personality::Protective, -50.0));
        assert!(regard(Personality::Protective, -50.0) > regard(Personality::Frugal, -50.0));
        assert!(regard(Personality::Conservative, 80.0) < regard(Personality::Frugal, 80.0));
    }

    #[test]
    fn a_buyer_leans_to_a_friend_unless_the_friend_asks_too_much_and_a_hated_seller_is_cheap_enough()
     {
        let world = 10.0;
        let pick = |personality, sellers: &[Seller]| {
            pick_seller(personality, world, 20.0, sellers, None).map(|(who, _)| who.to_string())
        };
        let friend = |price| seller("FRN", price, 60.0);
        let foe = |price| seller("FOE", price, -60.0);
        // Friend and foe ask the same: the friend.
        assert_eq!(
            pick(Personality::Conservative, &[foe(8.0), friend(8.0)]),
            Some("FRN".to_owned())
        );
        // The friend asks a little more: still the friend.
        assert_eq!(
            pick(Personality::Conservative, &[foe(6.0), friend(8.5)]),
            Some("FRN".to_owned())
        );
        // The friend asks far more, and the foe sells for less than half: it gives in and buys from the foe.
        assert_eq!(
            pick(Personality::Conservative, &[foe(4.0), friend(9.9)]),
            Some("FOE".to_owned())
        );
        // A foe who is only a little cheaper is not enough.
        assert_eq!(pick(Personality::Conservative, &[foe(8.5)]), None);
        // The frugal give in sooner than the conservative to the same offer.
        let offer = [foe(5.5), friend(9.5)];
        assert_eq!(
            pick(Personality::Conservative, &offer),
            Some("FRN".to_owned())
        );
        assert_eq!(pick(Personality::Frugal, &offer), Some("FOE".to_owned()));
        // Nobody beats the world market, or has any to spare: it buys at the world price.
        assert_eq!(
            pick(Personality::Frugal, &[seller("NEU", 10.0, 0.0), foe(10.0)]),
            None
        );
        // (A friend who asks no more than the world does is still preferred to it.)
        assert_eq!(
            pick(Personality::Frugal, &[friend(10.0)]),
            Some("FRN".to_owned())
        );
        assert_eq!(pick(Personality::Frugal, &[]), None);
        let mut empty = friend(2.0);
        empty.spare = 0.0;
        assert_eq!(pick(Personality::Frugal, &[empty]), None);
    }

    #[test]
    fn a_buyer_keeps_the_seller_it_has_unless_another_is_clearly_better() {
        let world = 10.0;
        let (a, b) = (seller("AAA", 7.0, 0.0), seller("BBB", 6.8, 0.0));
        let who = |current: Option<&str>| {
            pick_seller(
                Personality::Frugal,
                world,
                10.0,
                &[a, b],
                current.map(|code| CountryTag::new(code).unwrap()),
            )
            .map(|(country, _)| country.to_string())
        };
        // Close: whichever it has already.
        assert_eq!(who(Some("AAA")), Some("AAA".to_owned()));
        assert_eq!(who(Some("BBB")), Some("BBB".to_owned()));
        // And it takes only what the seller can spare.
        let (_, amount) = pick_seller(
            Personality::Frugal,
            world,
            100.0,
            &[Seller { spare: 12.0, ..a }],
            None,
        )
        .unwrap();
        assert_eq!(amount, 12.0);
    }
    #[test]
    fn a_country_charges_a_tariff_much_sooner_than_it_embargoes_and_by_personality() {
        // The conservative guard their makers soonest, the frugal next (a duty is revenue), the protective last.
        let bar = |personality| pain_before_tariff(personality, 0.0);
        assert!(bar(Personality::Conservative) < bar(Personality::Frugal));
        assert!(bar(Personality::Frugal) < bar(Personality::Protective));
        // And a tariff comes much sooner than an embargo does.
        for personality in [
            Personality::Conservative,
            Personality::Frugal,
            Personality::Protective,
        ] {
            assert!(bar(personality) < pain_it_takes(personality, 0.0));
        }
        // It grows with the pain, between a tenth and three fifths.
        let want = |pain| tariff_wanted(Personality::Conservative, 0.0, pain, 1.0);
        assert_eq!(want(0.05), None);
        assert_eq!(want(0.1), Some(0.13));
        assert!(want(0.3).unwrap() > want(0.15).unwrap());
        assert_eq!(want(2.0), Some(0.6));
        // A friend is let off more; an enemy less.
        assert_eq!(
            tariff_wanted(Personality::Conservative, 50.0, 0.15, 1.0),
            None
        );
        assert!(tariff_wanted(Personality::Conservative, -50.0, 0.05, 1.0).is_some());
        // Not on what it could not do without.
        assert_eq!(
            tariff_wanted(Personality::Conservative, 0.0, 0.9, 0.3),
            None
        );
    }

    #[test]
    fn a_tariff_is_lifted_after_a_year_once_it_has_done_its_work() {
        let lifts = |held, pain, home, world| {
            lifts_tariff(Personality::Conservative, held, 0.0, pain, home, world)
        };
        assert!(!lifts(100, 0.0, 10.0, Some(10.0)), "not before a year");
        assert!(lifts(400, 0.0, 10.0, Some(10.0)));
        assert!(lifts(400, 0.0, 10.0, None));
        assert!(!lifts(400, 0.1, 10.0, Some(10.0)), "still hurting");
        assert!(
            !lifts(400, 0.0, 10.0, Some(5.0)),
            "the world still undercuts"
        );
    }

    #[test]
    fn a_tariff_aimed_at_a_country_is_answered_unless_it_lives_by_trade() {
        assert_eq!(retaliation(Personality::Frugal, -30.0, 0.2), None);
        // It has not come to think ill of them for it yet.
        assert_eq!(retaliation(Personality::Conservative, -2.0, 0.2), None);
        assert_eq!(retaliation(Personality::Conservative, -8.0, 0.2), Some(0.2));
        // Never above 30%, never below a tenth.
        assert_eq!(retaliation(Personality::Protective, -8.0, 0.9), Some(0.3));
        assert_eq!(retaliation(Personality::Protective, -8.0, 0.02), Some(0.1));
    }

    #[test]
    fn the_protective_subsidise_early_the_conservative_only_after_a_tariff_and_the_frugal_never() {
        let want = |personality, pain, tariff| subsidy_wanted(personality, pain, tariff, 1.0);
        assert_eq!(want(Personality::Frugal, 0.9, 0.5), None);
        assert!(want(Personality::Protective, 0.1, 0.0).is_some());
        assert_eq!(want(Personality::Protective, 0.05, 0.0), None);
        // The conservative want a tariff of a third in place, and a quarter of pain.
        assert_eq!(want(Personality::Conservative, 0.5, 0.1), None);
        assert_eq!(want(Personality::Conservative, 0.2, 0.4), None);
        assert!(want(Personality::Conservative, 0.3, 0.4).is_some());
        // The rate follows the pain, between a tenth and a half.
        assert_eq!(want(Personality::Protective, 0.1, 0.0), Some(0.1));
        assert!(want(Personality::Protective, 0.4, 0.0).unwrap() > 0.25);
        assert_eq!(want(Personality::Protective, 5.0, 0.0), Some(0.5));
        // Not for what it hardly makes at all.
        assert_eq!(subsidy_wanted(Personality::Protective, 0.5, 0.0, 0.1), None);
    }

    #[test]
    fn an_embargo_to_protect_an_industry_waits_for_a_tariff_to_fail() {
        let wheat = GoodId(4);
        let with_tariff = |tariff| {
            embargo_plan(
                Personality::Conservative,
                &Grievance {
                    harm: Some((wheat, 0.9, 1.0)),
                    tariff,
                    ..grievance()
                },
            )
        };
        assert_eq!(with_tariff(0.0), None);
        assert_eq!(with_tariff(0.3), None);
        assert!(with_tariff(TARIFF_FIRST).is_some());
    }

    #[test]
    fn a_buyer_counts_the_tariff_in_what_a_seller_costs() {
        let world = 10.0;
        let sellers = [
            Seller {
                tariff: 0.5,
                ..seller("DEA", 6.5, 0.0)
            },
            seller("DRE", 8.0, 0.0),
        ];
        // The cheaper seller is dearer once the tariff on it is counted.
        let (who, _) = pick_seller(Personality::Frugal, world, 10.0, &sellers, None).unwrap();
        assert_eq!(who.to_string(), "DRE");
        // And one a tariff makes no cheaper than the world's price is passed by.
        let only = [Seller {
            tariff: 0.6,
            ..seller("DEA", 6.5, 0.0)
        }];
        assert_eq!(
            pick_seller(Personality::Frugal, world, 10.0, &only, None),
            None
        );
    }
}
