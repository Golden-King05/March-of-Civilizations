//! One market per country, resolved once a week.
//!
//! Everything a country's buildings make goes into that country's market, and
//! everything its buildings and its people want comes out of it. Nothing is
//! stockpiled: a week's production meets a week's demand, and what does not
//! balance shows up as a price rather than as a warehouse.
//!
//! # The pulse
//!
//! The whole system is one function, [`Market::resolve`], run every seventh
//! day. In order:
//!
//! 1. **Decide what runs**, at *last* week's prices. A building covers its
//!    input bill and its upkeep or it does not run at all.
//! 2. **Sum supply and demand.** Running buildings add their outputs to supply
//!    and their inputs to demand; the population adds its needs to demand.
//! 3. **Move prices** toward whatever would have balanced the week.
//!
//! Using last week's prices in step 1 is what stops the whole thing chasing its
//! own tail. Profitability depends on prices, prices depend on what ran, and
//! what ran depends on profitability — so the loop has to be cut somewhere, and
//! cutting it at "the prices everyone could actually see on Monday" is both
//! stable and the honest answer. It also means a shortage takes a week to be
//! felt, which is right for a world of carts and ledgers.
//!
//! # Why weekly
//!
//! A day is too fine to be worth simulating and too expensive to run over two
//! hundred countries for a century. A week is coarse enough to be cheap and
//! fine enough that a player watching a price move sees it move. Prices are
//! also eased toward their target rather than snapped to it, so what the player
//! sees between pulses is a line rather than a staircase.
//!
//! # Nothing is worth anything until it is traded
//!
//! Every good has a value, worked out from what goes into it
//! ([`Catalogue::base_value`]): what is grown, dug or caught is worth
//! [`EQUILIBRIUM_PRICE`], and what is made is worth the work, the building and
//! the materials in it. Demand against supply moves the price around that value
//! ([`price_at`]). A good no market produces or wants is worth **zero**.
//!
//! Nobody has to check that a press's oil is worth more than its olives, or a
//! car more than its engine: the value is worked out from them. A workplace that
//! still cannot pay, because its inputs are short or nobody wants what it makes,
//! simply stops, and in stopping it stops bidding for its inputs.
//!
//! # Only what sells is paid for
//!
//! A workplace is paid for the share of its good that found a buyer the week
//! before. Money that is not spent, saved by households or kept by owners and the
//! state, is lent on and spent the week after, so it does not drain out of the
//! economy.
//!
//! # Prices are measured, money is counted
//!
//! [`crate::money::Money`] is a whole number of GSC, because a treasury is
//! counted. A *price* is not: a unit of wheat is worth about two GSC and a unit
//! of potatoes about one, and rounding those to integers would throw away the
//! entire signal the market runs on. So prices are `f32` here, and only totals
//! — what a country actually pays — become Money.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::economy::{Building, Catalogue, GoodId, Income, Nutrient};
use crate::vitals::{Ages, BAND_YEARS, BANDS};

/// Days between pulses.
pub const PULSE_DAYS: u64 = 7;

/// What a unit of something grown, dug, herded or caught is worth, and the least anything is: the unit of account
/// the other values are built up from ([`Catalogue::base_value`]).
pub const EQUILIBRIUM_PRICE: f32 = 10.0;

/// How far demand against supply is followed, either way. An unbounded ratio divides by zero the first time a harvest
/// fails.
pub const MAX_SCARCITY: f32 = 10.0;
pub const MIN_SCARCITY: f32 = 0.1;

/// The price a good worth `value` heads for when this much of it is wanted for each unit offered. It moves half as
/// fast as scarcity does, in proportion: four times as much wanted as offered doubles it. So a price goes no more
/// than about three times over its value, or a third of it, and one bad week does not ruin whoever buys the thing.
pub fn price_at(value: f32, scarcity: f32) -> f32 {
    value * scarcity.clamp(MIN_SCARCITY, MAX_SCARCITY).sqrt()
}

/// The profit or loss, as a share of what it sells, at which a workplace hires or lets go at the full rate.
const FULL_PACE_MARGIN: f64 = 0.3;
/// The slowest a workplace moves, as a share of the full rate.
const SLOWEST_PACE: f64 = 0.1;

/// The kilometres one unit of freight takes one unit of goods.
const HAUL_UNIT_KM: f32 = 10_000.0;
/// What carrying by hand costs against hauling.
const BY_HAND: f32 = 4.0;
/// The least and most that the price of hauling moves what delivery costs.
const CHEAPEST_HAULING: f32 = 0.7;
const DEAREST_HAULING: f32 = 2.5;
/// The least a depot hauls for want of vehicles or fuel: what can be patched together and begged.
const LEAST_HAULING: f32 = 0.5;
/// What a depot loses when none of its worn-out vehicles can be replaced.
const WORN: f32 = 0.2;

/// The lowest income tier a need can start at and still count as a luxury, the first thing given up.
const LUXURY_TIER: u8 = 6;

/// How much of the way to the target a price moves in one week.
///
/// Not all of it, deliberately. Snapping to the balance point makes every price
/// a square wave and every marginal building flicker on and off week by week.
/// A quarter of the gap is roughly a month to settle, which reads as a trend.
const ADJUSTMENT: f32 = 0.25;

/// What one week did to one good.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Quote {
    /// Units produced last week.
    pub supply: f32,
    /// Units wanted last week, by buildings and people together.
    pub demand: f32,
    /// GSC per unit, now. **Zero means never traded**, not free: a good that
    /// nobody has yet made or wanted has no price, because a price is something
    /// a market does rather than something a good has.
    pub price: f32,
    /// Units that were made and could not be taken by the buyers who went short: a good made partly of
    /// what some of its buyers will not touch (the pork in meat) can be left over beside people who wanted
    /// meat and got none. Not counted as supply when the price is set, because what is scarce is what
    /// those buyers can have.
    #[serde(default)]
    pub unsold: f32,
}

impl Quote {
    /// What was made that somebody could take.
    pub fn available(&self) -> f32 {
        (self.supply - self.unsold).max(0.0)
    }

    /// Moves the price towards what this week's scarcity says it should be, for a good worth `value` when as
    /// much is offered as wanted ([`price_at`]).
    fn reprice(&mut self, value: f32) {
        let (supply, demand) = (self.available(), self.demand);
        if supply <= 0.0 && demand <= 0.0 {
            // No trade at all. A good nobody has ever touched keeps its zero, and
            // one that has merely gone quiet keeps its last known price: an idle
            // week is not evidence about value.
            return;
        }
        let scarcity = if supply <= 0.0 {
            // Wanted, and unavailable at any quantity. The ceiling does the work
            // that a division by zero cannot.
            MAX_SCARCITY
        } else {
            demand / supply
        };
        let target = price_at(value, scarcity);
        self.price = if self.price <= 0.0 {
            // The first market for a good sets its price outright. Easing up from
            // nothing would spend a year pretending a scarce thing was cheap.
            target
        } else {
            self.price + (target - self.price) * ADJUSTMENT
        };
    }

    /// Whether this good has a price at all.
    ///
    /// False until the first week in which somebody either made it or wanted
    /// it. Until then it is not cheap — it is simply outside the economy.
    pub fn traded(&self) -> bool {
        self.price > 0.0
    }

    /// How far short the week fell, as a fraction of what was wanted.
    ///
    /// Zero when everything asked for was there. This is the number a player
    /// actually wants to see: "we are eighteen percent short of food" says
    /// something that two raw tonnages do not.
    pub fn shortfall(&self) -> f32 {
        if self.demand <= 0.0 {
            return 0.0;
        }
        ((self.demand - self.available()) / self.demand).clamp(0.0, 1.0)
    }
}

/// A building that could not pay for its inputs, and so did not run.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Idled {
    /// Where the idle buildings stand.
    #[serde(default = "national")]
    pub province: u32,
    pub building: Building,
    /// What it was set to produce.
    pub product: GoodId,
    pub count: u32,
}

/// How a country ate last week.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Nutrition {
    /// The fraction of the energy people needed that they actually got. One is
    /// fed; the remainder is how hungry the country is.
    pub energy: f32,
    /// For each nutrient in [`Nutrient::ALL`] order, how much of its minimum the
    /// diet met. Below one is a deficiency: a country full of bread and short of
    /// fat, say.
    pub cover: [f32; 4],
    /// Whether the diet has been measured at all. A catalogue without a diet, or
    /// a week with nobody in the country, measures nothing.
    pub measured: bool,
}

impl Nutrition {
    /// The fraction of the population that went short of energy this week.
    pub fn hungry(&self) -> f32 {
        if self.measured {
            (1.0 - self.energy).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// How many of `population` are short of energy.
    pub fn starving(&self, population: u64) -> u64 {
        (population as f64 * f64::from(self.hungry())).round() as u64
    }

    /// The nutrients the diet fell short of.
    pub fn deficient(&self) -> Vec<Nutrient> {
        if !self.measured {
            return Vec::new();
        }
        Nutrient::ALL
            .into_iter()
            .filter(|nutrient| self.cover[nutrient.index()] < 0.999)
            .collect()
    }
}

/// How a food stands in the country that sells it.
///
/// Nothing in the game says rice is a staple or silver is a luxury. A food is a
/// staple where it is among the cheapest ways to get energy, a comfort where it
/// costs a good deal more, and a luxury where it costs several times that, so the
/// same grain is bread in one country and a delicacy in another, and moves from
/// one to the other as the harvest does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    Staple,
    Comfort,
    Luxury,
}

/// A food costing up to this many times the cheapest staple per point of energy
/// is a staple itself.
pub const STAPLE_RATIO: f32 = 1.6;
/// Up to this many times, a comfort; beyond it, a luxury.
pub const COMFORT_RATIO: f32 = 4.0;

impl Tier {
    fn of(ratio: f32) -> Self {
        if ratio <= STAPLE_RATIO {
            Tier::Staple
        } else if ratio <= COMFORT_RATIO {
            Tier::Comfort
        } else {
            Tier::Luxury
        }
    }

    /// Staple, comfort, luxury as 0, 1, 2: how far up the price ladder a food is.
    fn rank(self) -> u8 {
        match self {
            Tier::Staple => 0,
            Tier::Comfort => 1,
            Tier::Luxury => 2,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tier::Staple => "staple",
            Tier::Comfort => "comfort",
            Tier::Luxury => "luxury",
        }
    }
}

/// Where each workplace's record is among the staff, so that it can be found without reading through them all.
/// Built when first asked for, and no part of what a market is.
#[derive(Debug, Clone, Default)]
struct StaffIndex(std::sync::OnceLock<HashMap<(u32, Building, GoodId), usize>>);

impl PartialEq for StaffIndex {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// One country's market.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Market {
    /// Indexed by [`GoodId`]. Grown to fit the catalogue on first use, so a
    /// save made before a good was added still loads.
    quotes: Vec<Quote>,
    /// Each good's value ([`Catalogue::base_value`]), for the sums that have no catalogue to hand.
    #[serde(default)]
    values: Vec<f32>,
    /// What each kind of building cannot do without: the materials of what it makes, and the fuel it is made
    /// with. What only wears out, such as a fleet's boats or a camp's axes, is not among them.
    #[serde(default)]
    essential: std::collections::BTreeSet<(Building, GoodId)>,
    /// The share of each good that found a buyer last week, by [`GoodId`]: only that much of what a workplace
    /// makes is paid for. Worked out from the quotes at the start of each week.
    #[serde(default)]
    sold: Vec<f32>,
    /// The same for electricity and homes, which are each province's own.
    #[serde(default)]
    power_sold: std::collections::BTreeMap<u32, f32>,
    #[serde(default)]
    homes_sold: std::collections::BTreeMap<u32, f32>,
    /// Money made last week that was not spent: savings, what owners and the state kept, and what households could
    /// find nothing to spend on. It is lent and spent this week, by people in proportion to what they earn.
    #[serde(default)]
    recycled: f32,
    /// What stood idle last week for want of affordable inputs. Kept so the
    /// player can be told *why* nothing came out, which is the difference
    /// between a market screen and a spreadsheet.
    idle: Vec<Idled>,
    /// Weeks resolved. Zero means the market has never run and every figure in
    /// it is a starting price rather than an observation.
    pulses: u64,
    /// How the country ate last week.
    #[serde(default)]
    nutrition: Nutrition,
    /// What households were paid for their shares, to spend this week.
    #[serde(skip)]
    dividends: f32,
    /// Who lives how: the country's people grouped by where their income puts
    /// them against their neighbours, poorest first. Empty in a catalogue with no
    /// income.
    #[serde(default)]
    classes: Vec<Class>,
    /// The middle weekly income of the country, GSC per head.
    #[serde(default)]
    median_income: f32,
    /// The middle weekly income of the world the country was placed against.
    #[serde(default)]
    world_median: f32,
    /// Who works where. A building does not employ people because it exists: it
    /// hires them while it is productive and lets them go when it is not.
    #[serde(default)]
    staff: Vec<Staffing>,
    /// Where each workplace's record is in `staff`.
    #[serde(skip)]
    staff_index: StaffIndex,
    /// The share of the population at each level of schooling, in
    /// [`crate::economy::Level::ALL`] order. All zeros until the first week, when
    /// it is set from the catalogue's starting shares.
    #[serde(default)]
    education_total: [f64; 4],
    /// The same, province by province, for the provinces that have been taught
    /// anything; one that has not follows the starting split.
    #[serde(default, deserialize_with = "sorted_cohorts")]
    education: Vec<Cohort>,
    /// The circumstances births and deaths are measured from, fixed the first time they are worked out.
    #[serde(default)]
    vital_anchor: Option<VitalAnchor>,
    /// The share of the country's reliant people who had no work when it was first measured: what its
    /// jobless share is compared with when working out whether people are leaving more or less than they
    /// did. Not set until there are people to measure.
    #[serde(default)]
    jobless_anchor: Option<f64>,
    /// What the country's earners were paid, on average, when first measured, and what they are paid now
    /// (smoothed over a few weeks): the same comparison for wages as `jobless_anchor` is for work.
    #[serde(default)]
    income_anchor: Option<f64>,
    #[serde(default)]
    income_now: f64,
    /// How each school fared last week.
    #[serde(default)]
    schools: Vec<SchoolReport>,
    /// Where the jobs, the jobless and the school places were at the end of last
    /// week, province by province. What people move on.
    #[serde(default)]
    labour: Vec<ProvinceLabour>,
    /// How many people moved up into each level last week.
    #[serde(default)]
    learning: [f64; 4],
    /// Which good is electricity, if the catalogue has one. Electricity is the one
    /// good with a price per province rather than per country, and a market has to
    /// know which it is to treat it so.
    #[serde(default)]
    electricity: Option<GoodId>,
    /// Electricity, province by province: what was made there, what was wanted
    /// there, and what it is worth there.
    #[serde(default)]
    power: std::collections::BTreeMap<u32, Quote>,
    /// Which good is housing, if the catalogue has one.
    #[serde(default)]
    housing: Option<GoodId>,
    /// Housing, province by province: it is made and lived in where it stands.
    #[serde(default)]
    homes: std::collections::BTreeMap<u32, Quote>,
    /// What a person who needs a home paid for it last week, on average.
    #[serde(default)]
    rent: f32,
    /// Trade capacity, province by province: what the ports there made last week. It is not a good and has no
    /// price: it is a number, and the state the province is in is the one it is kept for.
    #[serde(default)]
    trade: std::collections::BTreeMap<u32, f32>,
    /// What a unit of that capacity cost to run last week.
    #[serde(default)]
    running_cost: f64,
    /// What came in from abroad this week, by good: supply at home that no building here made. Set by the
    /// trade settlement before the week resolves and counted as the week's supply when it does.
    #[serde(default)]
    imported: std::collections::BTreeMap<GoodId, f32>,
    /// What tariffs raised on last week's imports.
    #[serde(default)]
    duties: f64,
    /// What last week's canal tolls brought the treasury, and what it paid on its own cargoes.
    #[serde(default)]
    tolls_earned: f64,
    #[serde(default)]
    tolls_paid: f64,
    /// What the government pays toward its buildings' output this week. Set before the week resolves.
    #[serde(skip)]
    supports: Vec<Support>,
    /// What went out, by good: demand at home that no household here has.
    #[serde(default)]
    exported: std::collections::BTreeMap<GoodId, f32>,
    /// What building work and repairs want this week, by good.
    #[serde(default)]
    building: std::collections::BTreeMap<GoodId, f32>,
    /// Goods sold only as their kinds (meat, as beef and pork and the rest), for the works that take any of them.
    #[serde(skip)]
    splits: std::collections::BTreeMap<GoodId, Vec<GoodId>>,
    /// What works wanted of each of those last week.
    #[serde(skip)]
    any_kind: std::collections::BTreeMap<GoodId, f32>,
    /// Every good there has ever been a supply of: what a flour, bread or cloth has to have been before a
    /// household asks for it.
    #[serde(default)]
    made: std::collections::BTreeSet<GoodId>,
    /// Trade capacity the country's own shipping between its separated lands is using this week.
    #[serde(default)]
    shipping: f32,
    /// Trade capacity lent to other countries this week under transit agreements, and borrowed from them
    /// (`docs/trade-and-ports.md`).
    #[serde(default)]
    leased_out: f32,
    #[serde(default)]
    leased_in: f32,
    /// What the households of separated lands could not have brought in this week: not wanted, as far as the
    /// market is concerned, because nobody there can buy it.
    #[serde(default)]
    unreached: std::collections::BTreeMap<GoodId, f32>,
    /// The share of the country's people whose homes were supplied with
    /// electricity last week. They bought none of the lamp goods.
    #[serde(default)]
    lit: f32,
    /// What each province sent along the grid last week and what it took in, for
    /// the provinces that did either.
    #[serde(default)]
    flows: std::collections::BTreeMap<u32, (f32, f32)>,
    /// Which provinces are joined by a link, in a pair either way round. Told to the
    /// market by whoever holds the links each week, so it is not kept here.
    #[serde(skip)]
    links: Vec<(u32, u32)>,
    /// What delivery adds to each good's price in each province. See [`crate::delivery`].
    #[serde(skip)]
    delivery: crate::delivery::Delivery,
    /// What this country takes from every wage and every building's profit. A market
    /// made on its own takes nothing; a country's is set when it is made, and a save from
    /// before taxes is given the standard rate.
    #[serde(default = "crate::tax::Taxes::standard")]
    pub taxes: crate::tax::Taxes,
    /// What last week's taxes raised.
    #[serde(default)]
    raised: crate::tax::Raised,
    /// What the country's peoples and faiths will not buy and cannot get enough of this week. Told to the
    /// market by whoever knows who the people are, so it is not kept here.
    #[serde(skip)]
    appetites: crate::taste::Appetites,
    /// Where last week's supply of each good that is made of something came from: for each, what each
    /// source made. Meat is beef and pork and mutton; only what comes out of a specialised building is
    /// counted. Worked out again every week, so not saved.
    #[serde(skip)]
    sources: std::collections::BTreeMap<GoodId, std::collections::BTreeMap<GoodId, f32>>,
}

/// The "province" of a population that is not divided into provinces at all.
///
/// A campaign has real province figures; a unit test, or a save from before there
/// were any, has one head-count for the whole country. Everything that is
/// provincial treats the second as a single province with this number, and the
/// buildings in it all work there.
pub const NATIONAL: u32 = u32::MAX;

/// A country's people, by province.
///
/// Jobs belong to buildings and buildings belong to provinces, so people are
/// counted where they live: a province's buildings hire that province's people.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct Population {
    provinces: Vec<(u32, u64)>,
    /// Semi-contacted people, by province: permanently self-sufficient homesteaders
    /// who sell what they grow. They are not among `provinces`, whose people can
    /// be hired, taught and moved; they are in the economy only as that.
    semicontacted: Vec<(u32, u64)>,
    /// The goods a homestead can sell in each province, because they grow or live
    /// there. `None` when nothing is known of the land, and then a homestead may sell
    /// any good it is allowed to sell anywhere.
    local_goods: Option<std::collections::BTreeMap<u32, Vec<GoodId>>>,
}

impl Population {
    /// People by province index. A province listed twice is counted once, with
    /// the sum of its entries.
    pub fn new(provinces: impl IntoIterator<Item = (u32, u64)>) -> Self {
        let mut merged: std::collections::BTreeMap<u32, u64> = std::collections::BTreeMap::new();
        for (province, people) in provinces {
            *merged.entry(province).or_insert(0) += people;
        }
        Self {
            provinces: merged.into_iter().collect(),
            semicontacted: Vec::new(),
            local_goods: None,
        }
    }

    /// A head-count with no provinces in it: everyone lives in one place.
    pub fn national(people: u64) -> Self {
        Self {
            provinces: vec![(NATIONAL, people)],
            semicontacted: Vec::new(),
            local_goods: None,
        }
    }

    /// Adds semi-contacted people to a province. These are permanent homesteaders
    /// outside the labour market: see [`Population::semicontacted_in`].
    pub fn with_semicontacted(mut self, province: u32, people: u64) -> Self {
        if people == 0 {
            return self;
        }
        match self
            .semicontacted
            .iter_mut()
            .find(|(id, _)| *id == province)
        {
            Some(entry) => entry.1 += people,
            None => self.semicontacted.push((province, people)),
        }
        self
    }

    /// Says which goods a homestead in a province can sell, because they grow or live
    /// there. Once any province has been given a list, a province without one sells
    /// nothing.
    pub fn with_local_goods(mut self, province: u32, goods: Vec<GoodId>) -> Self {
        self.local_goods
            .get_or_insert_with(Default::default)
            .insert(province, goods);
        self
    }

    /// Whether a homestead in this province can sell this good: it is local there.
    pub fn allows(&self, province: u32, good: GoodId) -> bool {
        match &self.local_goods {
            None => true,
            Some(table) => table
                .get(&province)
                .is_some_and(|goods| goods.contains(&good)),
        }
    }

    /// The people who can be hired, taught and moved: everyone but the
    /// semi-contacted.
    pub fn total(&self) -> u64 {
        self.provinces.iter().map(|(_, people)| people).sum()
    }

    /// Every semi-contacted person.
    pub fn semicontacted_total(&self) -> u64 {
        self.semicontacted.iter().map(|(_, people)| people).sum()
    }

    /// The semi-contacted people in one province.
    pub fn semicontacted_in(&self, province: u32) -> u64 {
        self.semicontacted
            .iter()
            .find(|(id, _)| *id == province)
            .map_or(0, |(_, people)| *people)
    }

    /// The people in one province.
    pub fn in_province(&self, province: u32) -> u64 {
        self.provinces
            .binary_search_by_key(&province, |(id, _)| *id)
            .map_or(0, |at| self.provinces[at].1)
    }

    /// Whether this is one undivided head-count.
    pub fn is_national(&self) -> bool {
        matches!(self.provinces.as_slice(), [(NATIONAL, _)])
    }

    pub fn iter(&self) -> impl Iterator<Item = (u32, u64)> + '_ {
        self.provinces.iter().copied()
    }
}

impl From<u64> for Population {
    fn from(people: u64) -> Self {
        Population::national(people)
    }
}

impl From<&Population> for Population {
    fn from(population: &Population) -> Self {
        population.clone()
    }
}

/// The level whose graduates a school of this level hires as teachers: the one
/// above, and university's own for university, since there is nothing above it.
fn teacher_source(level: crate::economy::Level) -> crate::economy::Level {
    use crate::economy::Level;
    match level {
        Level::Uneducated | Level::HighSchool => Level::College,
        Level::College | Level::University => Level::University,
    }
}

/// One province's people as one market keeps them, on their way to another's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CohortTransfer(Cohort);

/// People on their way from one country to another: their ages and their schooling, in heads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Emigrants {
    /// Heads in each five-year age band.
    pub ages: Ages,
    /// Heads at each level of schooling.
    pub schooling: [f64; 4],
}

impl Emigrants {
    /// Nobody.
    pub fn none() -> Self {
        Emigrants {
            ages: [0.0; BANDS],
            schooling: [0.0; 4],
        }
    }

    /// How many people.
    pub fn people(&self) -> f64 {
        self.ages.iter().sum()
    }

    /// Adds another group to this one.
    pub fn add(&mut self, other: &Emigrants) {
        for (band, extra) in self.ages.iter_mut().zip(other.ages) {
            *band += extra;
        }
        for (level, extra) in self.schooling.iter_mut().zip(other.schooling) {
            *level += extra;
        }
    }

    /// The same people, each group multiplied by a factor: a part of the whole.
    pub fn part(&self, factor: f64) -> Emigrants {
        Emigrants {
            ages: self.ages.map(|heads| heads * factor),
            schooling: self.schooling.map(|heads| heads * factor),
        }
    }
}

/// One province's week of births and deaths, and what it was made of, in people that week.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Growth {
    pub province: u32,
    /// The whole people the province gains or loses; a part of a person is carried to the next week.
    pub net: i64,
    pub births: f64,
    pub deaths: f64,
    /// Reliant people with no work who left the country.
    pub exits: f64,
}

/// What one province offers and lacks, by schooling, at the end of a week.
///
/// This is what people read when they decide whether to stay: who is without work
/// here, which jobs are standing open, and where there is room in a school.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ProvinceLabour {
    pub province: u32,
    /// Everyone who lives there.
    pub people: f64,
    /// The share of them who are self-sufficient.
    pub self_sufficient: f64,
    /// Semi-contacted people here, who are not among `people`.
    pub semicontacted: f64,
    /// People with no job who are not in school, by their schooling.
    pub free: [f64; 4],
    /// Jobs standing open in workplaces that are hiring, by the schooling they
    /// ask. Managers' and teachers' jobs count at the level they ask for.
    pub openings: [f64; 4],
    /// School places standing empty, by the level taught (the first is unused).
    pub vacant_seats: [f64; 4],
    /// Whether the province has a school for each level.
    pub has_school: [bool; 4],
}

/// One province's people, by level of schooling.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Cohort {
    province: u32,
    /// The share of the province's people at each level, in
    /// [`crate::economy::Level::ALL`] order.
    share: [f64; 4],
    /// People studying for each level (the first entry is never used), who are
    /// counted in the level below until they graduate.
    students: [f64; 4],
    /// The share of the province's people who are self-sufficient: who grow their
    /// own food and, with no job, work a homestead.
    #[serde(default)]
    self_sufficient: f64,
    /// The most the province's population may grow to, set when it is first looked
    /// at. Zero until then.
    #[serde(default)]
    ceiling: f64,
    /// The part of a person that births and deaths have not yet added up to.
    #[serde(default)]
    carry: f64,
    /// The share of the province's people in each five-year age band. All zero until the province's first
    /// week of births and deaths, when it takes its country's.
    ///
    /// STAND-IN(age-structure-uniform): every province of a country starts with the country's ages.
    #[serde(default)]
    ages: Ages,
}

/// Reads the cohorts and puts them in order of province, which is the order lookups search in. A save from before
/// they were kept so is not.
fn sorted_cohorts<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<Cohort>, D::Error> {
    let mut cohorts = Vec::<Cohort>::deserialize(deserializer)?;
    cohorts.sort_by_key(|cohort| cohort.province);
    Ok(cohorts)
}

/// What a market remembers of the day its births and deaths were first worked out: the circumstances every
/// later change is measured from, so that the starting figures are the real ones.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct VitalAnchor {
    /// The years of schooling an average person had.
    schooling: f64,
    /// What turns the schooling of each province into its fertility, so that the country's average is its
    /// real rate.
    scale: f64,
    /// The years of life expectancy the country's medicine had already added.
    medicine: f64,
}

/// How the schools of one level in one province fared in a week.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SchoolReport {
    pub province: u32,
    pub level: crate::economy::Level,
    /// Places for students.
    pub seats: f64,
    /// Students enrolled after the week's graduations and refilling.
    pub students: f64,
    /// Teachers working there.
    pub teachers: f64,
    /// Teachers it needs to teach every seat.
    pub required: f64,
    /// How many of the teachers are of the level above.
    pub qualified: f64,
    /// Teachers per student against what a full school needs, at most one.
    pub efficiency: f64,
    /// Students who graduated this week.
    pub graduated: f64,
}

/// The people working in one kind of building making one thing in one province.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Staffing {
    /// The province the building stands in, or [`NATIONAL`].
    #[serde(default = "national")]
    pub province: u32,
    pub building: Building,
    pub product: GoodId,
    pub workers: f64,
    /// For a school: how many of its teachers are of the level above the one it
    /// teaches, as the job asks. The rest are drawn from below.
    #[serde(default)]
    pub qualified: f64,
    /// For an ordinary workplace: its workers, by schooling.
    #[serde(default)]
    pub by_level: [f64; 4],
    /// Its managers, by schooling.
    #[serde(default)]
    pub managers: [f64; 4],
    /// The schooling its ordinary jobs asked of workers when it was last staffed.
    #[serde(default)]
    pub needs: crate::economy::Level,
}

fn national() -> u32 {
    NATIONAL
}

/// Jobs a workplace has when every building in it is fully staffed.
///
/// A school's jobs are its teachers, which depend on the level it is set to.
fn capacity(operation: &Operation, catalogue: &Catalogue) -> f64 {
    if let Some(schooling) = school_spec(operation, catalogue) {
        return f64::from(schooling.teachers) * f64::from(operation.count);
    }
    f64::from(catalogue.jobs(operation.building))
        * f64::from(operation.count)
        * f64::from(operation.jobs_scale)
}

/// Managers a workplace has when every building in it is fully managed.
fn managers_required(operation: &Operation, catalogue: &Catalogue) -> f64 {
    f64::from(catalogue.managers(operation.building))
        * f64::from(operation.count)
        * f64::from(operation.jobs_scale)
}

/// How much of its output a workplace keeps, given who manages it.
///
/// Managers a level above the workers count in full; managers of the workers' own
/// level count for a discount (`unqualified_managing`). `required` is how many a
/// workplace needs for the people it has now. Output rises from
/// `unmanaged_output` with none at all to the whole of it when management is
/// complete.
fn managed_factor(
    needs: crate::economy::Level,
    managers: &[f64; 4],
    required: f64,
    income: &Income,
) -> f64 {
    if required <= 0.0 {
        return 1.0;
    }
    let right = needs.managed_by().index();
    let qualified: f64 = managers[right..].iter().sum();
    let unqualified: f64 = managers[..right].iter().sum();
    let share =
        ((qualified + unqualified * f64::from(income.unqualified_managing)) / required).min(1.0);
    let floor = f64::from(income.unmanaged_output);
    floor + (1.0 - floor) * share
}

/// A request for people of a range of schooling.
struct Ask {
    /// The lowest level that will do, and the highest.
    lo: usize,
    hi: usize,
    /// How many are wanted.
    want: f64,
}

/// Draws people from the pools of those free at each level of schooling.
///
/// Requests asking for a higher minimum are served first, since fewer people
/// qualify for them. Requests with the same range share what there is in
/// proportion to what they asked, and take from the lowest level in that range
/// first, so that the educated are not spent on jobs the less educated can do.
/// Returns, for each request, how many it got at each level.
fn allocate(free: &mut [f64; 4], asks: &[Ask]) -> Vec<[f64; 4]> {
    let mut grants = vec![[0.0_f64; 4]; asks.len()];
    let mut ranges: Vec<(usize, usize)> = asks.iter().map(|ask| (ask.lo, ask.hi)).collect();
    ranges.sort_by(|a, b| b.cmp(a));
    ranges.dedup();
    for (lo, hi) in ranges {
        let members: Vec<usize> = (0..asks.len())
            .filter(|&i| asks[i].lo == lo && asks[i].hi == hi && asks[i].want > 0.0)
            .collect();
        let total: f64 = members.iter().map(|&i| asks[i].want).sum();
        if total <= 0.0 {
            continue;
        }
        let pool: f64 = (lo..=hi).map(|level| free[level]).sum();
        let scale = if total > pool { pool / total } else { 1.0 };
        let mut remaining = total * scale;
        let mut take = [0.0_f64; 4];
        for level in lo..=hi {
            let part = remaining.min(free[level]);
            take[level] = part;
            free[level] -= part;
            remaining -= part;
            if remaining <= 1e-12 {
                break;
            }
        }
        let given: f64 = take.iter().sum();
        if given <= 0.0 {
            continue;
        }
        for &i in &members {
            let fraction = asks[i].want * scale / given;
            for level in lo..=hi {
                grants[i][level] += take[level] * fraction;
            }
        }
    }
    grants
}

/// How a school is set up, if this is one and it is set to a level of teaching.
fn school_spec(operation: &Operation, catalogue: &Catalogue) -> Option<crate::economy::Schooling> {
    if operation.building != Building::School {
        return None;
    }
    let education = catalogue.education()?;
    let level = education.level_of(operation.product)?;
    education.levels[level.index()]
}

/// The level of schooling a school is set to teach.
fn school_level(operation: &Operation, catalogue: &Catalogue) -> Option<crate::economy::Level> {
    if operation.building != Building::School {
        return None;
    }
    catalogue.education()?.level_of(operation.product)
}

/// What one person working a homestead in a province sells in a week, good by good.
///
/// Not much. One person in a building makes `per_worker` of a good in a week; a
/// person on a homestead makes `productivity` of that, since most of what they grow
/// they eat and they have no mill, no plough team and no road. That is spread across
/// the goods local to where they live, in proportion to their weights.
fn homestead_amounts(
    province: u32,
    population: &Population,
    homestead: &crate::economy::Homestead,
) -> Vec<(GoodId, f32)> {
    let local: Vec<&crate::economy::HomesteadGood> = homestead
        .goods
        .iter()
        .filter(|entry| population.allows(province, entry.good))
        .collect();
    let weights: f32 = local.iter().map(|entry| entry.weight).sum();
    if weights <= 0.0 {
        return Vec::new();
    }
    local
        .into_iter()
        .map(|entry| {
            (
                entry.good,
                homestead.productivity * entry.per_worker * entry.weight / weights,
            )
        })
        .collect()
}

/// Joins operations that are the same building making the same thing in the same
/// province. With a national population every operation is in the one province.
fn merge<'a>(
    operations: impl IntoIterator<Item = &'a Operation>,
    national: bool,
) -> Vec<Operation> {
    let mut merged: Vec<Operation> = Vec::new();
    let mut at: std::collections::HashMap<(u32, Building, GoodId), usize> =
        std::collections::HashMap::new();
    let fold = |into: &mut Vec<(GoodId, f32)>, from: &[(GoodId, f32)]| {
        for (good, amount) in from {
            match into.iter_mut().find(|(have, _)| have == good) {
                Some(line) => line.1 += amount,
                None => into.push((*good, *amount)),
            }
        }
    };
    for operation in operations {
        if operation.count == 0 {
            continue;
        }
        let province = if national {
            NATIONAL
        } else {
            operation.province
        };
        match at.get(&(province, operation.building, operation.product)) {
            Some(&index) => {
                let into = &mut merged[index];
                into.count += operation.count;
                into.overhead += operation.overhead;
                fold(&mut into.outputs, &operation.outputs);
                fold(&mut into.inputs, &operation.inputs);
            }
            None => {
                at.insert(
                    (province, operation.building, operation.product),
                    merged.len(),
                );
                let mut first = operation.clone();
                first.province = province;
                merged.push(first);
            }
        }
    }
    merged
}

/// The nine-tier shelf this many people are on, and how they live.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Class {
    /// Where the class stands among its own countrymen, 1 to 9, 5 the middle.
    pub tier: u8,
    /// Where its income stands in the world, 1 to 9, 5 the middle.
    pub global_tier: u8,
    pub headcount: u64,
    /// Weekly income per head, GSC.
    pub income: f32,
    /// GSC a week the class kept back: what it saves plus anything it had no
    /// use for. Goes nowhere yet.
    pub saved: f32,
    /// GSC a week it spent.
    pub spent: f32,
    /// How well it ate.
    pub nutrition: Nutrition,
    /// Whether these are self-sufficient people working homesteads, who grow their
    /// own food and so do not buy it.
    #[serde(default)]
    pub self_sufficient: bool,
}

/// People who are paid alike.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Earnings {
    pub headcount: f64,
    /// GSC per head per week.
    pub income: f32,
    /// Whether they feed themselves, and so buy no food.
    pub self_fed: bool,
}

/// The income that half of the people are paid at or below.
pub fn median(earnings: &[Earnings]) -> f32 {
    let mut sorted: Vec<&Earnings> = earnings.iter().collect();
    sorted.sort_by(|a, b| a.income.total_cmp(&b.income));
    let total: f64 = sorted.iter().map(|group| group.headcount).sum();
    let mut seen = 0.0;
    for group in sorted {
        seen += group.headcount;
        if seen >= total / 2.0 {
            return group.income;
        }
    }
    0.0
}

/// The need that is given up first. Luxuries are told apart from the other
/// needs because a class spends on them only once everything else is paid for.
const LUXURY_NEED: &str = "luxuries";

/// What one class means to buy this week.
struct Plan {
    headcount: f64,
    income: f32,
    /// What it may spend per head: income less savings. Infinite where there is
    /// no income to limit it.
    budget: f32,
    savings: f32,
    tier: u8,
    global_tier: u8,
    /// Whether it grows its own food and so buys none.
    self_fed: bool,
    /// What it wants to eat, in units of each good, after what it can afford.
    food: Vec<f32>,
    set_aside: f32,
    spent: f32,
}

/// What the government pays toward one workplace's output, in units of each good a week at full staffing
/// (already multiplied by the rate and the share of the buildings it covers). See [`crate::subsidy`].
#[derive(Debug, Clone, PartialEq)]
pub struct Support {
    pub province: u32,
    pub building: Building,
    pub product: GoodId,
    pub outputs: Vec<(GoodId, f32)>,
}

/// What one specialised group of buildings would do in a week.
///
/// Assembled by the caller, which is the only part of the game that knows who
/// owns what. Keeping it out of [`Market`] means the market can be tested
/// against a handful of hand-written lines rather than against a world map.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Operation {
    /// The province the buildings stand in. Their jobs are that province's.
    pub province: u32,
    pub building: Building,
    /// The good the building is specialised to.
    pub product: GoodId,
    pub count: u32,
    /// Everything it makes in a week, already multiplied out.
    pub outputs: Vec<(GoodId, f32)>,
    /// Everything it consumes in a week, already multiplied out. Empty for
    /// anything that takes its material out of the ground.
    pub inputs: Vec<(GoodId, f32)>,
    /// What running it costs in GSC per week, whatever the goods cost.
    pub overhead: f32,
    /// How many people it takes compared with the building's usual jobs: one for
    /// the way it is normally worked, less for a mode that needs fewer hands.
    pub jobs_scale: f32,
}

impl Market {
    pub fn pulses(&self) -> u64 {
        self.pulses
    }

    pub fn has_run(&self) -> bool {
        self.pulses > 0
    }

    /// What a good is worth here, and how the week went for it.
    ///
    /// All zeroes for anything this market has never touched, which is an
    /// honest answer rather than a missing one: the good exists, and here it is
    /// worth nothing to anybody.
    pub fn quote(&self, good: GoodId) -> Quote {
        if self.electricity == Some(good) {
            return Self::local_total(&self.power);
        }
        if self.housing == Some(good) {
            return Self::local_total(&self.homes);
        }
        let mut quote = self.quotes.get(good.index()).copied().unwrap_or_default();
        // The country's price is the average of its provinces': what it costs where it is made, and the average
        // of what delivery adds to that.
        quote.price *= 1.0 + self.delivery.mean(good);
        quote
    }

    /// Electricity in one province: made there, wanted there, and priced there.
    /// All zeroes for a province that has neither a plant nor a customer.
    /// What the ports of a province made last week in trade capacity: how much it could ship, if there were
    /// anything to ship and anywhere to send it.
    pub fn trade_capacity_in(&self, province: u32) -> f32 {
        self.trade.get(&province).copied().unwrap_or(0.0)
    }

    /// All the trade capacity the country's ports made last week: the one pool its imports and exports share.
    pub fn trade_capacity_total(&self) -> f32 {
        self.trade.values().sum()
    }

    /// What a unit of the country's trade capacity cost to run last week: ships, fuel and crews. `None` with no
    /// capacity.
    pub fn running_cost(&self) -> Option<f64> {
        (self.running_cost > 0.0).then_some(self.running_cost)
    }

    /// What is left of the trade capacity after the country's own ships have carried what its separated lands
    /// need: what its trade with other countries can use.
    pub fn trade_capacity_free(&self) -> f32 {
        (self.trade_capacity_total() - self.shipping - self.leased_out + self.leased_in).max(0.0)
    }

    /// Sets what the country lends and borrows of trade capacity this week under its transit agreements.
    pub fn set_leased(&mut self, out: f32, borrowed: f32) {
        self.leased_out = out.max(0.0);
        self.leased_in = borrowed.max(0.0);
    }

    /// Trade capacity lent to other countries this week, and borrowed from them.
    pub fn leased(&self) -> (f32, f32) {
        (self.leased_out, self.leased_in)
    }

    /// Sets what the country's shipping between its separated lands uses of its capacity this week, and what
    /// could not be carried to the lands that wanted it.
    pub fn set_shipping(&mut self, used: f32, unreached: std::collections::BTreeMap<GoodId, f32>) {
        self.shipping = used.max(0.0);
        self.unreached = unreached;
    }

    /// Trade capacity the country's own shipping used in the week.
    pub fn shipping_used(&self) -> f32 {
        self.shipping
    }

    /// Sets what trade brings in and takes out in the week about to be resolved.
    pub fn set_trade(
        &mut self,
        imports: std::collections::BTreeMap<GoodId, f32>,
        exports: std::collections::BTreeMap<GoodId, f32>,
    ) {
        self.imported = imports;
        self.exported = exports;
    }

    /// Sets what building work and repairs want in the week about to be resolved.
    /// For tests: puts a good on sale without anyone having to make it.
    #[cfg(test)]
    pub(crate) fn put_on_sale(&mut self, good: GoodId, supply: f32) {
        if self.quotes.len() <= good.index() {
            self.quotes.resize(good.index() + 1, Quote::default());
        }
        self.quotes[good.index()].supply = supply;
    }

    /// For tests: gives a province's port some trade capacity.
    #[cfg(test)]
    pub(crate) fn put_port(&mut self, province: u32, capacity: f32) {
        self.trade.insert(province, capacity);
    }

    /// What households were paid for their shares, which they can spend in the week to come.
    pub fn set_dividends(&mut self, amount: f64) {
        self.dividends = amount.max(0.0) as f32;
    }

    pub fn set_building_demand(&mut self, wanted: std::collections::BTreeMap<GoodId, f32>) {
        self.building = wanted;
    }

    /// How much of what was wanted of a good last week there was, from none to all of it. A good nobody has
    /// asked for is all there if there is any of it.
    pub fn supplied(&self, good: GoodId) -> f32 {
        let quote = self.input_quote(good);
        if quote.demand > 0.0 {
            (quote.available() / quote.demand).clamp(0.0, 1.0)
        } else if quote.available() > 0.0 {
            1.0
        } else {
            0.0
        }
    }

    /// Sets what the country's tariffs raised on the week's imports (the treasury has it already; this is to be seen).
    pub fn set_duties(&mut self, duties: f64) {
        self.duties = duties.max(0.0);
    }

    /// Sets the week's canal tolls (the treasury has them already; this is to be seen).
    pub fn set_tolls(&mut self, earned: f64, paid: f64) {
        self.tolls_earned = earned.max(0.0);
        self.tolls_paid = paid.max(0.0);
    }

    /// What canal tolls brought the country last week.
    pub fn tolls_earned(&self) -> f64 {
        self.tolls_earned
    }

    /// What the country paid in canal tolls last week.
    pub fn tolls_paid(&self) -> f64 {
        self.tolls_paid
    }

    /// What the country's tariffs raised last week.
    pub fn duties(&self) -> f64 {
        self.duties
    }

    /// Sets what the government pays toward its buildings' output for the week about to resolve.
    pub fn set_supports(&mut self, supports: Vec<Support>) {
        self.supports = supports;
    }

    /// What the government pays this workplace in a week at full staffing, at today's prices.
    fn support_value(&self, operation: &Operation) -> f32 {
        self.supports
            .iter()
            .filter(|support| {
                support.building == operation.building
                    && support.product == operation.product
                    && (operation.province == NATIONAL || support.province == operation.province)
            })
            .flat_map(|support| support.outputs.iter())
            .map(|(good, amount)| amount * self.price_or_assumed_in(*good, operation.province))
            .sum()
    }

    /// Units of a good that trade brought in for the week just resolved.
    pub fn imported(&self, good: GoodId) -> f32 {
        self.imported.get(&good).copied().unwrap_or(0.0)
    }

    /// Units of a good that trade took out for the week just resolved.
    pub fn exported(&self, good: GoodId) -> f32 {
        self.exported.get(&good).copied().unwrap_or(0.0)
    }

    /// Every province's trade capacity last week.
    pub fn trade_capacity(&self) -> impl Iterator<Item = (u32, f32)> + '_ {
        self.trade
            .iter()
            .map(|(province, capacity)| (*province, *capacity))
    }

    pub fn power_quote(&self, province: u32) -> Quote {
        self.power.get(&province).copied().unwrap_or_default()
    }

    /// A good priced by province, across the whole country, for a screen that has
    /// room for one line. The price is the average of the provinces' prices,
    /// weighted by how much each wanted.
    fn local_total(quotes: &std::collections::BTreeMap<u32, Quote>) -> Quote {
        let mut total = Quote::default();
        let mut priced = 0.0_f32;
        let mut weight = 0.0_f32;
        for quote in quotes.values() {
            total.supply += quote.supply;
            total.demand += quote.demand;
            if quote.price > 0.0 {
                total.price += quote.price * quote.demand.max(0.001);
                weight += quote.demand.max(0.001);
                priced += 1.0;
            }
        }
        total.price = if priced > 0.0 {
            total.price / weight
        } else {
            0.0
        };
        total
    }

    /// Housing in one province: what its homes offer, what its people need, and the price.
    pub fn home_quote(&self, province: u32) -> Quote {
        self.homes.get(&province).copied().unwrap_or_default()
    }

    /// The share of the country's people whose homes were supplied with
    /// electricity last week.
    pub fn lit(&self) -> f32 {
        self.lit
    }

    /// Says which goods go between which provinces down a pipeline.
    pub fn set_pipes(&mut self, pipes: Vec<(GoodId, u32, u32)>) {
        self.delivery.set_pipes(pipes);
    }

    /// Tells the market which provinces are joined by a link. A link only carries
    /// power if there are working substations at both ends.
    pub fn set_power_links(&mut self, links: Vec<(u32, u32)>) {
        self.links = links;
    }

    /// Gives the market the map its delivery charges are measured on.
    pub fn set_freight(&mut self, map: Option<std::sync::Arc<crate::delivery::FreightMap>>) {
        self.delivery.set_map(map);
    }

    /// What a good costs in a province: the price where it is made and what it costs to bring it there.
    pub fn price_in_province(&self, good: GoodId, province: u32) -> f32 {
        self.price_in(good, province).unwrap_or(0.0)
    }

    /// What a good costs where it is made and where it costs most, when that is not the same everywhere.
    pub fn price_range(&self, good: GoodId) -> Option<(f32, f32)> {
        let price = self.quotes.get(good.index())?.price;
        let most = self.delivery.most(good);
        (price > 0.0 && most > 0.0).then(|| (price, price * (1.0 + most)))
    }

    /// What a province sent along the grid last week, and what it took in.
    pub fn power_flow(&self, province: u32) -> (f32, f32) {
        self.flows.get(&province).copied().unwrap_or((0.0, 0.0))
    }

    /// What stood idle last week, and why there is nothing to show for it.
    pub fn idle(&self) -> &[Idled] {
        &self.idle
    }

    /// How the country ate last week.
    pub fn nutrition(&self) -> Nutrition {
        self.nutrition
    }

    /// Who works where.
    pub fn staffing(&self) -> &[Staffing] {
        &self.staff
    }

    /// The country's people by tier, poorest first.
    pub fn classes(&self) -> &[Class] {
        &self.classes
    }

    /// The middle weekly income here, and in the world it was placed against.
    pub fn medians(&self) -> (f32, f32) {
        (self.median_income, self.world_median)
    }

    /// Where a food stands in this country this week, or `None` for a good that
    /// is not eaten or has never been priced here.
    pub fn tier(&self, good: GoodId, catalogue: &Catalogue) -> Option<Tier> {
        let food = catalogue.get(good)?.food?;
        let price = self.quote(good).price;
        if price <= 0.0 {
            return None;
        }
        let reference = self.cheapest_staple(catalogue)?;
        Some(Tier::of(price / food.calories / reference))
    }

    /// What a point of energy costs in the cheapest carbohydrate on sale here: the
    /// yardstick every other food is measured against.
    fn cheapest_staple(&self, catalogue: &Catalogue) -> Option<f32> {
        let cost = |only_carbs: bool| {
            catalogue
                .goods()
                .iter()
                .filter_map(|good| {
                    let food = good.food?;
                    if only_carbs && food.share[Nutrient::Carbs.index()] < 0.5 {
                        return None;
                    }
                    let price = self.quote(good.id).price;
                    (price > 0.0).then_some(price / food.calories)
                })
                .fold(None, |least: Option<f32>, cost| {
                    Some(least.map_or(cost, |least| least.min(cost)))
                })
        };
        cost(true).or_else(|| cost(false))
    }

    /// Runs one week.
    ///
    /// `population` is the country's people by province (a bare head-count is
    /// one undivided province), who want things whether or not anybody is
    /// producing them. `has_technology` says whether the country has
    /// learned a technology, which is how a need drops a good that has been
    /// superseded: the lamp goes out when the electric light comes in.
    pub fn resolve(
        &mut self,
        operations: &[Operation],
        population: impl Into<Population>,
        catalogue: &Catalogue,
        has_technology: &dyn Fn(&str) -> bool,
        world_median: Option<f32>,
    ) {
        let population: Population = population.into();
        let total = population.total();
        self.fit(catalogue);
        self.idle.clear();

        // --- 1. Who works where, and so what runs ---------------------------
        // Buildings of one kind making one thing are one workplace: they hire
        // and fire together.
        let operations = merge(operations, population.is_national());
        self.delivery.set_rate(self.carrying_rate(catalogue));
        self.update_delivery(&operations, &population);
        self.note_sales(catalogue);
        // Hiring and firing happen at the prices everyone could see on Monday,
        // for the same reason everything else does: the loop between profit,
        // staffing, output and price has to be cut somewhere.
        self.adjust_staffing(&operations, &population, catalogue, has_technology);
        let mut running: Vec<Operation> = Vec::with_capacity(operations.len());
        for operation in &operations {
            match self.staffed(operation, catalogue) {
                Some(staffed) => running.push(staffed),
                None => self.idle.push(Idled {
                    province: operation.province,
                    building: operation.building,
                    product: operation.product,
                    count: operation.count,
                }),
            }
        }

        // --- 2. Supply and demand -------------------------------------------
        for quote in &mut self.quotes {
            quote.supply = 0.0;
            quote.demand = 0.0;
        }
        // Whatever trade brought in is on the shelves like anything made here, and whatever it takes out is
        // wanted like anything a building would buy.
        for (good, amount) in &self.imported {
            if let Some(quote) = self.quotes.get_mut(good.index()) {
                quote.supply += amount;
            }
        }
        for (good, amount) in self.exported.iter().chain(&self.building) {
            if let Some(quote) = self.quotes.get_mut(good.index()) {
                quote.demand += amount;
            }
        }
        self.sources.clear();
        for quote in self.power.values_mut().chain(self.homes.values_mut()) {
            quote.supply = 0.0;
            quote.demand = 0.0;
        }
        // Electricity is made and used where it stands, so it is tallied by
        // province and never goes into the country's books.
        self.trade.clear();
        let trade_good = catalogue.trade_capacity();
        let mut ports: Vec<(u32, f32, Vec<(GoodId, f32)>)> = Vec::new();
        // What the ports' crews cost, for working out what a voyage costs.
        let mut crews = 0.0f64;
        let subsistence = catalogue
            .income()
            .map_or(0.0, |income| f64::from(income.subsistence));
        let mut power_supply = std::collections::BTreeMap::<u32, f32>::new();
        let mut power_demand = std::collections::BTreeMap::<u32, f32>::new();
        // What works want of a good that is sold only as its kinds.
        let mut any_kind = std::collections::BTreeMap::<GoodId, f32>::new();
        for operation in &running {
            for (good, amount) in &operation.outputs {
                if self.electricity == Some(*good) {
                    *power_supply.entry(operation.province).or_default() += amount;
                } else if self.housing == Some(*good) {
                    self.homes.entry(operation.province).or_default().supply += amount;
                } else if trade_good == Some(*good) {
                    // Counted once the week's ships are all in: a port carries what its ships let it.
                    crews += f64::from(operation.count * catalogue.jobs(operation.building))
                        * f64::from(operation.jobs_scale)
                        * subsistence;
                    ports.push((
                        operation.province,
                        *amount * crate::economy::TRADE_CAPACITY_PER_PORT,
                        operation.inputs.clone(),
                    ));
                } else if let Some(quote) = self.quotes.get_mut(good.index()) {
                    quote.supply += amount;
                    // Meat from a pasture of pigs is pork: the good is the same and sold at one price, but
                    // where it came from is kept.
                    if operation.product != *good {
                        *self
                            .sources
                            .entry(*good)
                            .or_default()
                            .entry(operation.product)
                            .or_default() += amount;
                    }
                }
            }
            for (good, amount) in &operation.inputs {
                if self.electricity == Some(*good) {
                    *power_demand.entry(operation.province).or_default() += amount;
                } else if self.splits.contains_key(good) {
                    *any_kind.entry(*good).or_default() += amount;
                } else if let Some(quote) = self.quotes.get_mut(good.index()) {
                    quote.demand += amount;
                }
            }
        }
        // A port can move only as much as the ships it was supplied with: when the yards turn out
        // half of what the ports and the fishermen want, each gets half.
        let mut outlay = crews;
        for (province, amount, inputs) in ports {
            outlay += inputs
                .iter()
                .filter_map(|(good, needed)| {
                    let quote = self.quotes.get(good.index())?;
                    Some(f64::from(*needed) * f64::from(quote.price))
                })
                .sum::<f64>();
            let fill = inputs
                .iter()
                .filter_map(|(good, _)| self.quotes.get(good.index()))
                .filter(|quote| quote.demand > 0.0)
                .map(|quote| (quote.supply / quote.demand).min(1.0))
                .fold(1.0f32, f32::min);
            *self.trade.entry(province).or_default() += amount * fill;
        }
        let carried = f64::from(self.trade.values().sum::<f32>());
        self.running_cost = if carried > 0.0 { outlay / carried } else { 0.0 };
        self.settle_power(
            power_supply,
            power_demand,
            &population,
            &operations,
            catalogue,
        );
        self.settle_homes(&population, catalogue);
        // Homesteads sell a little of what they grow.
        // Only what is local to where they stand: a homestead sells what grows or
        // lives there, and nothing else.
        if let Some(homestead) = catalogue.homestead() {
            let employed = self.employed_by_province(&operations, catalogue);
            for (province, _, homesteaders) in
                self.idle_by_province(&employed, &population, catalogue)
            {
                for (good, amount) in homestead_amounts(province, &population, homestead) {
                    if let Some(quote) = self.quotes.get_mut(good.index()) {
                        quote.supply += (homesteaders * f64::from(amount)) as f32;
                    }
                }
            }
        }
        self.share_among_kinds(&any_kind);
        let (earnings, raised, added) = self.earnings_taxed(&operations, &population, catalogue);
        self.raised = raised;
        let (mut plans, median_income) =
            self.plan_classes(&earnings, total, catalogue, world_median);
        let for_buildings: Vec<f32> = self.quotes.iter().map(|quote| quote.demand).collect();
        self.add_population_demand(&mut plans, catalogue, has_technology);
        // What households put by and what the workplaces' owners and the state kept is lent on, up to what the
        // week made.
        let put_by: f64 = plans.iter().map(|plan| f64::from(plan.set_aside)).sum();
        let kept: f64 = self
            .raised
            .sources
            .iter()
            .map(|source| source.gross.max(0.0))
            .sum();
        self.recycled = (put_by + kept).min(added.max(0.0)) as f32;
        self.ration_sources(&for_buildings);
        let nutrition = self.measure_nutrition(&plans, catalogue);
        self.advance_education(&population, catalogue, &operations);
        self.median_income = median_income;
        self.world_median = world_median.unwrap_or(median_income);
        self.classes = if catalogue.income().is_some() {
            plans
                .iter()
                .zip(nutrition)
                .rev()
                .map(|(plan, nutrition)| Class {
                    tier: plan.tier,
                    global_tier: plan.global_tier,
                    headcount: plan.headcount.round() as u64,
                    income: plan.income,
                    saved: plan.set_aside,
                    spent: plan.spent,
                    nutrition,
                    self_sufficient: plan.self_fed,
                })
                .collect()
        } else {
            Vec::new()
        };

        // What the separated lands could not be sent is not wanted, as far as the market goes: their households
        // cannot buy it.
        for (good, amount) in &self.unreached {
            if let Some(quote) = self.quotes.get_mut(good.index()) {
                quote.demand = (quote.demand - amount).max(0.0);
            }
        }

        // --- 3. Prices --------------------------------------------------------
        // Each good's value, moved by how much of it was wanted against how much
        // of it there was: a hundred olives nobody wants are cheap, and the same
        // hundred in a country that lives on them are dear.
        self.set_freight_demand(catalogue);
        for (index, quote) in self.quotes.iter_mut().enumerate() {
            quote.reprice(catalogue.base_value(GoodId(index as u16)));
            if quote.supply > 0.0 {
                self.made.insert(GoodId(index as u16));
            }
        }
        let value = |good: Option<GoodId>| {
            good.map_or(EQUILIBRIUM_PRICE, |good| catalogue.base_value(good))
        };
        let (power, home) = (value(catalogue.electricity()), value(catalogue.housing()));
        for quote in self.power.values_mut() {
            quote.reprice(power);
        }
        for quote in self.homes.values_mut() {
            quote.reprice(home);
        }
        self.any_kind = any_kind;
        self.pulses += 1;
    }

    /// A works takes whichever kinds of its input there are, more of the commoner ones.
    fn share_among_kinds(&mut self, wanted: &std::collections::BTreeMap<GoodId, f32>) {
        for (whole, &amount) in wanted {
            let Some(kinds) = self.splits.get(whole) else {
                continue;
            };
            let total: f32 = kinds
                .iter()
                .filter_map(|kind| self.quotes.get(kind.index()))
                .map(|quote| quote.supply)
                .sum();
            if total <= 0.0 {
                continue;
            }
            for kind in kinds {
                if let Some(quote) = self.quotes.get_mut(kind.index()) {
                    quote.demand += amount * quote.supply / total;
                }
            }
        }
    }

    /// What a works that takes `good` finds in the market. The same as [`Self::quote`], except for a good sold
    /// only as its kinds: then it is all the kinds together, at what they cost on average.
    pub fn input_quote(&self, good: GoodId) -> Quote {
        let Some(kinds) = self.splits.get(&good) else {
            return self.quote(good);
        };
        let mut sum = Quote::default();
        let mut value = 0.0;
        for &kind in kinds {
            let quote = self.quote(kind);
            sum.supply += quote.supply;
            sum.demand += quote.demand;
            sum.unsold += quote.unsold;
            value += quote.price * quote.supply;
        }
        if sum.supply > 0.0 {
            sum.price = value / sum.supply;
        } else {
            // None of any kind: if it was wanted, it is priced as anything wanted and not to be had.
            sum.demand = self.any_kind.get(&good).copied().unwrap_or(0.0);
            if sum.demand > 0.0 {
                sum.price = price_at(self.value_of(good), MAX_SCARCITY);
            }
        }
        sum
    }

    /// The share of the people at each level of schooling, across the country.
    ///
    /// Before the first week this is the catalogue's starting split; everyone is
    /// uneducated in a catalogue with no education at all.
    pub fn education(&self, catalogue: &Catalogue) -> [f64; 4] {
        if self.education_total.iter().sum::<f64>() > 0.0 {
            return self.education_total;
        }
        self.start_education(catalogue)
    }

    fn start_education(&self, catalogue: &Catalogue) -> [f64; 4] {
        match catalogue.education() {
            Some(education) => education.start_share.map(f64::from),
            None => [1.0, 0.0, 0.0, 0.0],
        }
    }

    /// The share of a province who are self-sufficient when nothing has been
    /// recorded for it. An undivided head-count has none: the self-sufficient only
    /// mean something where there is a province to hold a homestead.
    fn start_self_sufficient(province: u32, catalogue: &Catalogue) -> f64 {
        if province == NATIONAL {
            return 0.0;
        }
        catalogue
            .homestead()
            .map_or(0.0, |homestead| f64::from(homestead.start_share))
    }

    /// The share of one province's people in each five-year age band, for a country whose baseline the
    /// province takes if it has none yet.
    pub fn ages_in(
        &self,
        province: u32,
        catalogue: &Catalogue,
        country: &str,
    ) -> crate::vitals::Ages {
        let cohort = self.cohort_in(province, catalogue);
        if cohort.ages.iter().sum::<f64>() > 0.0 {
            cohort.ages
        } else {
            catalogue
                .vitals()
                .map_or([0.0; BANDS], |vitals| vitals.starting_ages(country))
        }
    }

    /// How one province's people stand now, by the model of births and deaths: children a woman has, how long a
    /// newborn lives, and the median age. `medicine` is the years of life expectancy the country's medicine has
    /// added in all. `None` for a catalogue with no demography.
    pub fn vital_signs_in(
        &self,
        province: u32,
        catalogue: &Catalogue,
        country: &str,
        medicine: f64,
    ) -> Option<crate::demography::VitalSigns> {
        let vitals = catalogue.vitals()?;
        let baseline = vitals.country(country);
        let (tfr, e0) = match self.vital_anchor {
            Some(anchor) => {
                let years = vitals.schooling_years(self.cohort_in(province, catalogue).share);
                (
                    vitals.bounded_tfr(
                        anchor.scale * vitals.fertility_factor(years, anchor.schooling),
                    ),
                    baseline.e0 + medicine - anchor.medicine,
                )
            }
            None => (baseline.tfr, baseline.e0),
        };
        Some(crate::demography::VitalSigns {
            children_per_woman: tfr,
            life_expectancy: e0,
            median_age: crate::vitals::median_age(&self.ages_in(province, catalogue, country)),
        })
    }

    /// The share of one province's people who are self-sufficient.
    pub fn self_sufficient_in(&self, province: u32, catalogue: &Catalogue) -> f64 {
        self.cohort_in(province, catalogue).self_sufficient
    }

    /// How many people are working homesteads in a province: the self-sufficient
    /// ones with no job. Last week's figure.
    pub fn homesteaders_in(&self, province: u32) -> f64 {
        self.labour
            .iter()
            .find(|entry| entry.province == province)
            .map_or(0.0, |entry| {
                entry.free.iter().sum::<f64>() * entry.self_sufficient + entry.semicontacted
            })
    }

    /// One province's people by level of schooling, and who is in school.
    fn cohort_in(&self, province: u32, catalogue: &Catalogue) -> Cohort {
        self.education
            .binary_search_by_key(&province, |cohort| cohort.province)
            .ok()
            .map(|at| self.education[at])
            .unwrap_or_else(|| Cohort {
                province,
                share: self.start_education(catalogue),
                students: [0.0; 4],
                self_sufficient: Self::start_self_sufficient(province, catalogue),
                ceiling: 0.0,
                carry: 0.0,
                ages: [0.0; BANDS],
            })
    }

    /// The schooling of every province this market has counted, as (province, shares by level).
    pub fn education_cohorts(&self) -> impl Iterator<Item = (u32, [f64; 4])> + '_ {
        self.education
            .iter()
            .map(|cohort| (cohort.province, cohort.share))
    }

    /// The share of one province's people at each level of schooling.
    pub fn education_in(&self, province: u32, catalogue: &Catalogue) -> [f64; 4] {
        self.cohort_in(province, catalogue).share
    }

    /// How many people are studying for each level in one province.
    pub fn students_in(&self, province: u32, catalogue: &Catalogue) -> [f64; 4] {
        self.cohort_in(province, catalogue).students
    }

    /// Sets the share of one province's people who are self-sufficient. For a
    /// scenario that begins with some other split, for migration, and for tests.
    pub fn set_self_sufficient(&mut self, province: u32, share: f64, catalogue: &Catalogue) {
        let mut cohort = self.cohort_in(province, catalogue);
        cohort.self_sufficient = share.clamp(0.0, 1.0);
        self.put_cohort(cohort);
    }

    /// Sets how far through school one province's people are, as a share at each
    /// level. For a scenario that begins with some of them educated, and for tests.
    /// The shares are normalised to add to one.
    pub fn set_education(&mut self, province: u32, share: [f64; 4], catalogue: &Catalogue) {
        let total: f64 = share.iter().sum();
        if total <= 0.0 {
            return;
        }
        let mut cohort = self.cohort_in(province, catalogue);
        cohort.share = share.map(|part| part / total);
        self.put_cohort(cohort);
    }

    /// The share of a country's reliant people with no work, against what it was when first measured:
    /// one is the same, above is worse. One until there are people to measure.
    ///
    /// The first measure is kept, so that every later one is a change from the day the country started.
    pub fn jobless_ratio(&mut self) -> f64 {
        let (mut people, mut idle) = (0.0, 0.0);
        for entry in self
            .labour
            .iter()
            .filter(|entry| entry.province != NATIONAL)
        {
            people += entry.people;
            idle +=
                entry.free.iter().sum::<f64>().min(entry.people) * (1.0 - entry.self_sufficient);
        }
        if people < 1.0 {
            return 1.0;
        }
        let share = idle / people;
        let anchor = *self.jobless_anchor.get_or_insert(share);
        if anchor < 1e-3 {
            return 1.0;
        }
        (share / anchor).clamp(0.25, 4.0)
    }

    /// Notes what the country's earners are paid this week, for [`Market::income_ratio`].
    pub fn record_income(&mut self, earnings: &[Earnings]) {
        let heads: f64 = earnings.iter().map(|group| group.headcount).sum();
        if heads < 1.0 {
            return;
        }
        let mean = earnings
            .iter()
            .map(|group| group.headcount * f64::from(group.income))
            .sum::<f64>()
            / heads;
        // A few weeks' average, so one week of hiring and firing does not move anybody abroad.
        self.income_now = if self.income_now > 0.0 {
            self.income_now + (mean - self.income_now) * 0.2
        } else {
            mean
        };
        if self.income_anchor.is_none() && self.income_now > 0.0 {
            self.income_anchor = Some(self.income_now);
        }
    }

    /// A market that has never run, in a country that takes `taxes`.
    pub fn taxing(taxes: crate::tax::Taxes) -> Self {
        Market {
            taxes,
            ..Market::default()
        }
    }

    /// Where last week's supply of a good came from, by source, largest first: the pork and the beef in
    /// the meat. Empty for a good that is not made of something, or when nothing of it was made.
    pub fn sources_of(&self, good: GoodId) -> Vec<(GoodId, f32)> {
        let mut sources: Vec<(GoodId, f32)> = self
            .sources
            .get(&good)
            .map(|from| {
                from.iter()
                    .map(|(source, amount)| (*source, *amount))
                    .collect()
            })
            .unwrap_or_default();
        sources.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        sources
    }

    /// Tells the market what the country's peoples and faiths will and will not buy this week (see
    /// [`crate::taste`]).
    pub fn set_appetites(&mut self, appetites: crate::taste::Appetites) {
        self.appetites = appetites;
    }

    /// What last week's taxes raised, in GSC.
    pub fn raised(&self) -> &crate::tax::Raised {
        &self.raised
    }

    /// The same, to settle the companies' share of it (see [`crate::company`]).
    pub(crate) fn raised_mut(&mut self) -> &mut crate::tax::Raised {
        &mut self.raised
    }

    /// What the country's earners are paid, against what they were when first measured: one is the same,
    /// above is better. One until there is something to compare.
    pub fn income_ratio(&self) -> f64 {
        match self.income_anchor {
            Some(anchor) if anchor > 0.0 && self.income_now > 0.0 => {
                (self.income_now / anchor).clamp(0.25, 4.0)
            }
            _ => 1.0,
        }
    }

    /// Lets people leave a province for another country: up to `want` of them, from among those with no
    /// homestead, never the last person and never so many from one age that it is emptied.
    ///
    /// `contacted` is how many of the province's people are outside the tribes, `ages_at` the
    /// starting ages to use for a province that has none yet, and `leaving` how much likelier each age is to
    /// go than another. Returns who went, or `None` if nobody could.
    pub fn release(
        &mut self,
        province: u32,
        want: u32,
        contacted: u32,
        ages_at: &Ages,
        leaving: &Ages,
        catalogue: &Catalogue,
    ) -> Option<Emigrants> {
        let mut cohort = self.cohort_in(province, catalogue);
        let selfs = cohort.self_sufficient.clamp(0.0, 1.0);
        let people = f64::from(contacted);
        // Those with a homestead stay, and so does the last person.
        let reliant = (people * (1.0 - selfs)).floor();
        let mut count = f64::from(want).min(reliant).min(people - 1.0).floor();
        if count < 1.0 {
            return None;
        }
        if cohort.ages.iter().sum::<f64>() <= 0.0 {
            cohort.ages = *ages_at;
        }
        let heads: Ages = cohort.ages.map(|share| share * people);
        let weights: Ages = std::array::from_fn(|band| heads[band] * leaving[band]);
        let total: f64 = weights.iter().sum();
        if total <= 0.0 {
            return None;
        }
        // No age gives up more than nine in ten of its people in a week: fewer go than wanted, if so.
        let worst = (0..BANDS)
            .filter(|&band| weights[band] > 0.0)
            .map(|band| 0.9 * heads[band] / (count * weights[band] / total))
            .fold(1.0, f64::min);
        if worst < 1.0 {
            count = (count * worst).floor();
            if count < 1.0 {
                return None;
            }
        }
        let gone: Ages = weights.map(|weight| count * weight / total);
        let after = people - count;
        cohort.ages = std::array::from_fn(|band| (heads[band] - gone[band]) / after);
        // Every level of schooling goes in the share it is held: the schooling of the province stays.
        let schooling = cohort.share.map(|share| share * count);
        cohort.self_sufficient = (selfs * people / after).clamp(0.0, 1.0);
        self.put_cohort(cohort);
        Some(Emigrants {
            ages: gone,
            schooling,
        })
    }

    /// Takes in people from another country: they are reliant, with the ages and schooling they came
    /// with, and join the people already there.
    ///
    /// `contacted` is how many of the province's people were outside the tribes before they came.
    pub fn admit(
        &mut self,
        province: u32,
        arrivals: &Emigrants,
        contacted: u32,
        ages_at: &Ages,
        catalogue: &Catalogue,
    ) {
        let coming = arrivals.people();
        if coming <= 0.0 {
            return;
        }
        let mut cohort = self.cohort_in(province, catalogue);
        let people = f64::from(contacted);
        if cohort.ages.iter().sum::<f64>() <= 0.0 {
            cohort.ages = *ages_at;
        }
        let total = people + coming;
        cohort.ages =
            std::array::from_fn(|band| (cohort.ages[band] * people + arrivals.ages[band]) / total);
        let schooling: [f64; 4] =
            std::array::from_fn(|level| cohort.share[level] * people + arrivals.schooling[level]);
        let sum: f64 = schooling.iter().sum();
        if sum > 0.0 {
            cohort.share = schooling.map(|heads| heads / sum);
        }
        cohort.self_sufficient =
            (cohort.self_sufficient.clamp(0.0, 1.0) * people / total).clamp(0.0, 1.0);
        self.put_cohort(cohort);
    }

    /// Gives a new province a share of an old one's people: the same schooling, ages and homestead share, a
    /// share of those in school and of the room to grow, and the old one's share of those left.
    ///
    /// `fraction` is the part the new province takes. Nothing changes if the old province has no record.
    pub fn split_province(&mut self, parent: u32, child: u32, fraction: f64) {
        let Ok(at) = self
            .education
            .binary_search_by_key(&parent, |cohort| cohort.province)
        else {
            return;
        };
        let mut taken = self.education[at];
        taken.province = child;
        taken.students = taken.students.map(|students| students * fraction);
        taken.ceiling *= fraction;
        taken.carry = 0.0;
        let left = &mut self.education[at];
        left.students = left.students.map(|students| students * (1.0 - fraction));
        left.ceiling *= 1.0 - fraction;
        self.put_cohort(taken);
    }

    /// Takes a province's record out of this market, to put in another's when the province changes hands.
    pub fn take_cohort(&mut self, province: u32) -> Option<CohortTransfer> {
        let at = self
            .education
            .binary_search_by_key(&province, |cohort| cohort.province)
            .ok()?;
        Some(CohortTransfer(self.education.remove(at)))
    }

    /// Takes in a province's record from another market.
    pub fn accept_cohort(&mut self, transfer: CohortTransfer) {
        self.put_cohort(transfer.0);
    }

    fn put_cohort(&mut self, cohort: Cohort) {
        // The cohorts are kept in order of province, so that finding one is a search and not a walk.
        match self
            .education
            .binary_search_by_key(&cohort.province, |existing| existing.province)
        {
            Ok(at) => self.education[at] = cohort,
            Err(at) => self.education.insert(at, cohort),
        }
    }

    /// How many people graduated into each level last week.
    pub fn learning(&self) -> [f64; 4] {
        self.learning
    }

    /// Runs a week of births and deaths, province by province, and returns each
    /// province's net change in people for the caller to apply.
    ///
    /// Everybody dies at the same rate. Children are born to people who have jobs
    /// or who are self-sufficient, at the birth rate; a reliant person with no job
    /// has fewer. What the children are depends on their parents' lot: the children
    /// of people with jobs are self-sufficient at `child_share`, and the children of
    /// people with none are self-sufficient always, having grown up on the land with
    /// nothing else to learn. So a province with no work for long enough ends up
    /// self-sufficient throughout, and one given work fills up with reliant people
    /// again. Births slow as a province nears its ceiling, so a province does not
    /// grow without end, and the self-sufficient never stop having children while
    /// there is room, whatever the jobs.
    ///
    /// Births go in as uneducated, deaths fall on every level alike, and a part of
    /// a person is carried to the next week rather than lost.
    ///
    /// Reads what last week's market found (`labour`), so it follows a `resolve`.
    pub fn grow(&mut self, catalogue: &Catalogue) -> Vec<(u32, i64)> {
        self.grow_detailed(catalogue, "WLD", 0.0, true)
            .into_iter()
            .filter(|step| step.net != 0)
            .map(|step| (step.province, step.net))
            .collect()
    }

    /// The same week of births and deaths, with what it was made of: for each province the net
    /// change, and the births, deaths and emigrants it came from, in people that week.
    ///
    /// `country` is the tag whose baseline of fertility, life expectancy and ages the people start from, and
    /// `medicine` the years of life expectancy its medical technologies have added in all. `flat_exits` is
    /// whether the jobless leave the country at a flat rate here: it is for a game that does not move
    /// people between countries itself (see [`crate::immigration`]), and off for one that does.
    pub fn grow_detailed(
        &mut self,
        catalogue: &Catalogue,
        country: &str,
        medicine: f64,
        flat_exits: bool,
    ) -> Vec<Growth> {
        if catalogue.vitals().is_some() {
            self.grow_by_age(catalogue, country, medicine, flat_exits)
        } else {
            self.grow_flat(catalogue, flat_exits)
        }
    }

    /// A week of births and deaths by age.
    ///
    /// People are in five-year bands that move up with the years. The children born are the women of fifteen
    /// to forty-nine's, at the total fertility rate of the province: the country's real one at the start, moved
    /// from there by how the province's schooling compares with what it was. The people who die in a band
    /// are its share at the death rate of that age for the country's life expectancy: its real one at the
    /// start, plus the years its medical technologies have added since.
    fn grow_by_age(
        &mut self,
        catalogue: &Catalogue,
        country: &str,
        medicine: f64,
        flat_exits: bool,
    ) -> Vec<Growth> {
        const WEEKS_PER_YEAR: f64 = 52.0;
        let (Some(homestead), Some(vitals)) = (catalogue.homestead(), catalogue.vitals()) else {
            return Vec::new();
        };
        let baseline = vitals.country(country);
        let anchor = match self.vital_anchor {
            Some(anchor) => anchor,
            None => {
                let anchor = self.anchor_vitals(catalogue, baseline.tfr, medicine);
                self.vital_anchor = Some(anchor);
                anchor
            }
        };
        let rates = vitals.death_rates(baseline.e0 + medicine - anchor.medicine);
        let death_weekly = rates.map(|rate| 1.0 - (-rate / WEEKS_PER_YEAR).exp());
        let ageing = 1.0 / (BAND_YEARS * WEEKS_PER_YEAR);
        let mut changes = Vec::new();
        for entry in self.labour.clone() {
            if entry.province == NATIONAL || entry.people < 1.0 {
                continue;
            }
            let mut cohort = self.cohort_in(entry.province, catalogue);
            if cohort.ages.iter().sum::<f64>() <= 0.0 {
                cohort.ages = baseline.ages;
            }
            let people = entry.people;
            if cohort.ceiling <= 0.0 {
                cohort.ceiling = people * f64::from(homestead.growth_ceiling);
            }
            let idle = entry.free.iter().sum::<f64>().min(people);
            let employed = people - idle;
            let selfs = cohort.self_sufficient.clamp(0.0, 1.0);

            // The children: the women's, at this province's fertility. They slow to nothing as the province
            // comes within a tenth of its ceiling.
            //
            // STAND-IN(growth-ceiling): the ceiling stands for the land, food and housing a province can
            // carry, none of which is counted yet.
            let tfr = vitals.bounded_tfr(
                anchor.scale
                    * vitals
                        .fertility_factor(vitals.schooling_years(cohort.share), anchor.schooling),
            );
            let heads: Ages = cohort.ages.map(|share| share * people);
            let room = ((cohort.ceiling - people) / (0.1 * cohort.ceiling)).clamp(0.0, 1.0);
            let births = vitals.births_per_year(&heads, tfr) / WEEKS_PER_YEAR * room;

            // The deaths, band by band, and the people who leave the country, from every age alike.
            // STAND-IN(hunger-deaths): not wired. Hunger does not kill yet, because the starting world has
            // no food economy (four in five people are hungry in the first week), so there is no honest
            // starting hunger to measure a change from.
            let died: Ages = std::array::from_fn(|band| heads[band] * death_weekly[band]);
            let deaths: f64 = died.iter().sum();
            // STAND-IN(emigration): where the game has no map of who lives where to move people between
            // countries by (see `immigration`), the jobless leave at a flat rate instead.
            let exits = if flat_exits {
                idle * (1.0 - selfs) * f64::from(homestead.reliant_exit) / WEEKS_PER_YEAR
            } else {
                0.0
            };
            let leaving = if people > 0.0 { exits / people } else { 0.0 };

            // Everyone moves up the bands by a week, and the children come in at the bottom.
            let mut next: Ages = [0.0; BANDS];
            for band in 0..BANDS {
                let older = if band + 1 < BANDS {
                    heads[band] * ageing
                } else {
                    0.0
                };
                let arriving = if band > 0 {
                    heads[band - 1] * ageing
                } else {
                    0.0
                };
                next[band] = (heads[band] - died[band] - older + arriving) * (1.0 - leaving);
            }
            next[0] += births;
            let total: f64 = next.iter().sum();
            if total > 0.0 {
                cohort.ages = next.map(|head| head / total);
            }

            // Whether the children are self-sufficient depends on what their parents' lot is: those with jobs
            // mostly have children who are not, and those with none, always.
            let new_self = births
                * (employed / people * f64::from(homestead.child_share)
                    + idle * selfs / people
                    + idle * (1.0 - selfs) / people);
            let exact = births - deaths - exits + cohort.carry;
            let net = exact.trunc();
            cohort.carry = exact - net;
            let after = (people + births - deaths - exits).max(1.0);
            cohort.self_sufficient =
                ((selfs * people + new_self - selfs * deaths) / after).clamp(0.0, 1.0);
            // The people by schooling: births in at the bottom, deaths and exits from all.
            //
            // STAND-IN(background-schooling): nobody is schooled unless a school the player builds does it,
            // so the children born here count as uneducated and a province's schooling slowly falls, which
            // raises its fertility. Schools in real countries run themselves.
            let mut by_school = cohort.share.map(|share| share * people);
            by_school[0] += births;
            for (head, share) in by_school.iter_mut().zip(cohort.share) {
                *head = (*head - (deaths + exits) * share).max(0.0);
            }
            let sum: f64 = by_school.iter().sum();
            if sum > 0.0 {
                cohort.share = by_school.map(|head| head / sum);
            }
            self.put_cohort(cohort);
            changes.push(Growth {
                province: entry.province,
                net: net as i64,
                births,
                deaths,
                exits,
            });
        }
        changes
    }

    /// The circumstances births and deaths will be measured from: what schooling the country's people have
    /// on average, and what turns each province's schooling into its fertility so that the country as a whole
    /// is at its real rate.
    fn anchor_vitals(&self, catalogue: &Catalogue, tfr: f64, medicine: f64) -> VitalAnchor {
        let Some(vitals) = catalogue.vitals() else {
            return VitalAnchor {
                schooling: 0.0,
                scale: tfr,
                medicine,
            };
        };
        let places: Vec<(f64, f64)> = self
            .labour
            .iter()
            .filter(|entry| entry.province != NATIONAL && entry.people >= 1.0)
            .map(|entry| {
                let share = self.cohort_in(entry.province, catalogue).share;
                (entry.people, vitals.schooling_years(share))
            })
            .collect();
        let people: f64 = places.iter().map(|(people, _)| people).sum();
        if people <= 0.0 {
            return VitalAnchor {
                schooling: 0.0,
                scale: tfr,
                medicine,
            };
        }
        let schooling = places
            .iter()
            .map(|(people, years)| people * years)
            .sum::<f64>()
            / people;
        let mean_factor = places
            .iter()
            .map(|(people, years)| people * vitals.fertility_factor(*years, schooling))
            .sum::<f64>()
            / people;
        VitalAnchor {
            schooling,
            scale: tfr / mean_factor,
            medicine,
        }
    }

    /// The flat rates a catalogue without demography falls back to: everybody is born and dies at one rate.
    fn grow_flat(&mut self, catalogue: &Catalogue, flat_exits: bool) -> Vec<Growth> {
        const WEEKS_PER_YEAR: f64 = 52.0;
        let Some(homestead) = catalogue.homestead() else {
            return Vec::new();
        };
        let birth = f64::from(homestead.birth_rate) / WEEKS_PER_YEAR;
        let death = f64::from(homestead.death_rate) / WEEKS_PER_YEAR;
        let mut changes = Vec::new();
        for entry in self.labour.clone() {
            if entry.province == NATIONAL || entry.people < 1.0 {
                continue;
            }
            let mut cohort = self.cohort_in(entry.province, catalogue);
            let people = entry.people;
            if cohort.ceiling <= 0.0 {
                cohort.ceiling = people * f64::from(homestead.growth_ceiling);
            }
            let idle = entry.free.iter().sum::<f64>().min(people);
            let employed = people - idle;
            let selfs = cohort.self_sufficient.clamp(0.0, 1.0);
            // Births slow to nothing as the province comes within a tenth of its
            // ceiling.
            let room = ((cohort.ceiling - people) / (0.1 * cohort.ceiling)).clamp(0.0, 1.0);
            let from_work = employed * birth * room;
            let from_self = idle * selfs * birth * room;
            let from_reliant =
                idle * (1.0 - selfs) * birth * f64::from(homestead.reliant_idle_birth) * room;
            let births = from_work + from_self + from_reliant;
            let new_self = from_work * f64::from(homestead.child_share) + from_self + from_reliant;
            let deaths = people * death;
            // Reliant people with nothing to do slowly leave for work abroad.
            let exits = if flat_exits {
                idle * (1.0 - selfs) * f64::from(homestead.reliant_exit) / WEEKS_PER_YEAR
            } else {
                0.0
            };

            let exact = births - deaths - exits + cohort.carry;
            let net = exact.trunc();
            cohort.carry = exact - net;

            let after = (people + births - deaths - exits).max(1.0);
            cohort.self_sufficient =
                ((selfs * people + new_self - selfs * deaths) / after).clamp(0.0, 1.0);
            // The people by schooling: births in at the bottom, deaths and exits
            // from all.
            let mut heads = cohort.share.map(|share| share * people);
            heads[0] += births;
            for (head, share) in heads.iter_mut().zip(cohort.share) {
                *head = (*head - (deaths + exits) * share).max(0.0);
            }
            let total: f64 = heads.iter().sum();
            if total > 0.0 {
                cohort.share = heads.map(|head| head / total);
            }
            self.put_cohort(cohort);
            changes.push(Growth {
                province: entry.province,
                net: net as i64,
                births,
                deaths,
                exits,
            });
        }
        changes
    }

    /// What each province offered and lacked at the end of last week.
    pub fn labour(&self) -> &[ProvinceLabour] {
        &self.labour
    }

    /// How each school fared last week.
    pub fn schools(&self) -> &[SchoolReport] {
        &self.schools
    }

    /// Whether a province may open a school of this level.
    ///
    /// High school is open to anyone. A province may open a college or a
    /// university only if it already has graduates of that level, or if enough of
    /// its people are at the level below to fill one: a quarter, by default. That
    /// is a rule of the game rather than of the world, and it exists to keep a
    /// province from opening a university with nobody to teach or be taught.
    pub fn can_teach(
        &self,
        level: crate::economy::Level,
        province: u32,
        catalogue: &Catalogue,
    ) -> Result<(), String> {
        let Some(education) = catalogue.education() else {
            return Ok(());
        };
        let (Some(schooling), Some(below)) = (education.levels[level.index()], level.below())
        else {
            return Ok(());
        };
        let share = self.education_in(province, catalogue);
        if share[level.index()] > 0.0 || share[below.index()] >= f64::from(schooling.prerequisite) {
            return Ok(());
        }
        Err(format!(
            "A province needs {:.0}% of its people to be {} graduates before it can \\
             open its first {} school; this one has {:.1}%.",
            schooling.prerequisite * 100.0,
            below.name().to_lowercase(),
            level.name().to_lowercase(),
            share[below.index()] * 100.0
        ))
    }

    /// Runs the schools for a week: graduates, then refills.
    ///
    /// Each school's students graduate at one over its years a year, scaled by how
    /// well taught they are, and the seats they leave are refilled at once from
    /// the people one level below who are looking for this level. A school with no
    /// teachers takes no new students and graduates none.
    ///
    /// Efficiency is the teachers a school has per student against the teachers it
    /// needs per student, to a ceiling of one. Teachers who are not of the level
    /// above count for less (`unqualified_teaching`).
    fn advance_education(
        &mut self,
        population: &Population,
        catalogue: &Catalogue,
        operations: &[Operation],
    ) {
        const WEEKS_PER_YEAR: f64 = 52.0;
        self.learning = [0.0; 4];
        self.schools.clear();
        let (Some(education), Some(income)) = (catalogue.education(), catalogue.income()) else {
            return;
        };
        // Each province's school of each kind, so that it need not be searched for among every workplace.
        let mut school_in: HashMap<(u32, GoodId), &Operation> = HashMap::new();
        for operation in operations {
            if operation.building == Building::School {
                school_in
                    .entry((operation.province, operation.product))
                    .or_insert(operation);
            }
        }
        let mut updated: Vec<Cohort> = Vec::with_capacity(population.iter().count());
        let mut headcount = [0.0_f64; 4];
        for (province, people) in population.iter() {
            let mut cohort = self.cohort_in(province, catalogue);
            let people = people as f64;
            if people > 0.0 {
                let mut heads = cohort.share.map(|share| share * people);
                for level in crate::economy::Level::ALL {
                    let (Some(schooling), Some(below)) =
                        (education.levels[level.index()], level.below())
                    else {
                        continue;
                    };
                    let Some(&operation) = school_in.get(&(province, schooling.good)) else {
                        continue;
                    };
                    let staff = self.staff_record(operation);
                    let teachers = staff.map_or(0.0, |staff| staff.workers);
                    let qualified = staff.map_or(0.0, |staff| staff.qualified.min(staff.workers));
                    let effective =
                        qualified + (teachers - qualified) * f64::from(income.unqualified_teaching);
                    let count = f64::from(operation.count);
                    let seats = f64::from(schooling.seats) * count;
                    let needed = f64::from(schooling.teachers) * count;
                    let students = cohort.students[level.index()].min(seats);
                    // Teachers per student, against what a full school needs.
                    let efficiency = if students <= 0.0 {
                        1.0
                    } else if needed <= 0.0 {
                        0.0
                    } else {
                        ((effective / students) / (needed / seats)).min(1.0)
                    };
                    let graduating = (students * efficiency
                        / (f64::from(schooling.years) * WEEKS_PER_YEAR))
                        .min(students);
                    let mut now = students - graduating;
                    heads[below.index()] -= graduating;
                    heads[level.index()] += graduating;
                    self.learning[level.index()] += graduating;
                    // Refilled at once, from those looking for this level, so long
                    // as there is somebody to teach them.
                    if effective > 0.0 {
                        let looking =
                            (heads[below.index()] * f64::from(schooling.seeking) - now).max(0.0);
                        now += (seats - now).max(0.0).min(looking);
                    }
                    cohort.students[level.index()] = now;
                    self.schools.push(SchoolReport {
                        province,
                        level,
                        seats,
                        students: now,
                        teachers: teachers,
                        required: needed,
                        qualified,
                        efficiency,
                        graduated: graduating,
                    });
                }
                for heads in &mut heads {
                    *heads = heads.max(0.0);
                }
                cohort.share = heads.map(|count| count / people);
            }
            for (total, share) in headcount.iter_mut().zip(cohort.share) {
                *total += share * people;
            }
            updated.push(cohort);
        }
        let people = population.total() as f64;
        if people > 0.0 {
            self.education_total = headcount.map(|count| count / people);
        }
        updated.sort_by_key(|cohort| cohort.province);
        self.education = updated;
        // Tell the migrants where there is room: a school with nobody teaching in
        // it takes no students, so it has no places to offer.
        for entry in &mut self.labour {
            entry.vacant_seats = [0.0; 4];
            entry.has_school = [false; 4];
            for school in self
                .schools
                .iter()
                .filter(|school| school.province == entry.province)
            {
                entry.has_school[school.level.index()] = true;
                if school.teachers > 0.0 {
                    entry.vacant_seats[school.level.index()] =
                        (school.seats - school.students).max(0.0);
                }
            }
        }
    }

    /// The staffing record for a workplace, if it has one.
    /// Fills the jobs of new buildings at once, managers and all, for what a campaign opens with already at work.
    pub(crate) fn staff_fully(
        &mut self,
        province: u32,
        building: Building,
        product: GoodId,
        count: u32,
        catalogue: &Catalogue,
        has_technology: &dyn Fn(&str) -> bool,
    ) {
        let needs = catalogue.job_level(building, product, has_technology);
        let workers = f64::from(catalogue.jobs(building)) * f64::from(count);
        let mut by_level = [0.0; 4];
        by_level[needs.index()] = workers;
        let mut managers = [0.0; 4];
        managers[needs.managed_by().index()] =
            f64::from(catalogue.managers(building)) * f64::from(count);
        self.staff.push(Staffing {
            province,
            building,
            product,
            workers,
            qualified: 0.0,
            by_level,
            managers,
            needs,
        });
        self.staff_index = StaffIndex::default();
    }

    fn staff_record(&self, operation: &Operation) -> Option<Staffing> {
        let index = self.staff_index.0.get_or_init(|| {
            let mut index = HashMap::with_capacity(self.staff.len());
            for (at, staff) in self.staff.iter().enumerate() {
                index
                    .entry((staff.province, staff.building, staff.product))
                    .or_insert(at);
            }
            index
        });
        index
            .get(&(operation.province, operation.building, operation.product))
            .map(|&at| self.staff[at])
    }

    /// What people earn this week, as groups who earn alike.
    ///
    /// Each building's workers are paid a share of what it adds: what it sells,
    /// less what it consumes and what it costs to keep up, at this market's
    /// prices and at the output its staff actually produce. The pay is the share
    /// divided among the people who work there, and never less than subsistence;
    /// it is bounded by what those people make, so it cannot spiral. Everyone
    /// who has no job, in every province, lives on subsistence.
    ///
    /// Public so that the caller can place every country against the world before
    /// any of them is resolved: the world's middle income is a fact about all of
    /// them at once. Called before a week's hiring it reports the week before's
    /// staffing, which is all that placement needs.
    pub fn earnings<'a>(
        &self,
        operations: impl IntoIterator<Item = &'a Operation>,
        population: impl Into<Population>,
        catalogue: &Catalogue,
    ) -> Vec<Earnings> {
        self.earnings_taxed(operations, population, catalogue).0
    }

    /// What people take home this week, and what the country's taxes raise on it.
    ///
    /// Wages are taxed before anyone spends them, so every earner's income is their
    /// pay less the wage tax; pay below the tax-free floor of subsistence is not
    /// topped up. A building's profit is what is left of what it adds when its
    /// staff and managers are paid, and the profit tax takes its share; a loss is
    /// not taxed and is not refunded.
    fn earnings_taxed<'a>(
        &self,
        operations: impl IntoIterator<Item = &'a Operation>,
        population: impl Into<Population>,
        catalogue: &Catalogue,
    ) -> (Vec<Earnings>, crate::tax::Raised, f64) {
        let mut raised = crate::tax::Raised::default();
        // Everything the workplaces add, for what of it goes unspent.
        let mut all_added = 0.0;
        let Some(income) = catalogue.income() else {
            return (Vec::new(), raised, all_added);
        };
        let population: Population = population.into();
        if population.total() + population.semicontacted_total() == 0 {
            return (Vec::new(), raised, all_added);
        }
        let wage_rate = self.taxes.wage_rate();
        let profit_rate = self.taxes.profit_rate();
        let mut earnings = Vec::new();
        let merged = merge(operations, population.is_national());
        for operation in merged.iter() {
            let capacity = capacity(operation, catalogue);
            let workers = self.workers_of(&operation).min(capacity);
            if workers <= 0.0 {
                // Nobody is hired to be a house, but what it is let for is its owner's.
                if operation.building == Building::Housing {
                    let rent = f64::from(self.added_by(operation, 1.0));
                    all_added += rent;
                    raised.add(crate::tax::Source {
                        province: operation.province,
                        building: operation.building,
                        product: operation.product,
                        gross: rent,
                        wages: 0.0,
                        profits: rent.max(0.0) * f64::from(profit_rate),
                    });
                }
                continue;
            }
            let staff = self.staff_record(operation);
            let managers = staff.map_or([0.0; 4], |staff| staff.managers);
            let needs = staff.map_or(crate::economy::Level::Uneducated, |staff| staff.needs);
            let managed = if school_level(operation, catalogue).is_some() {
                1.0
            } else {
                managed_factor(
                    needs,
                    &managers,
                    managers_required(operation, catalogue) * (workers / capacity),
                    income,
                )
            };
            let share = (workers / capacity * managed) as f32;
            let added = self.added_by(operation, share);
            all_added += f64::from(added);
            raised.subsidies += f64::from(self.support_value(operation) * share);
            let pay = if school_level(operation, catalogue).is_some() {
                income.subsistence * income.teacher_pay
            } else if added > 0.0 {
                (income.wage_share * added / workers as f32).max(income.subsistence)
            } else {
                income.subsistence
            };
            let mut source = crate::tax::Source {
                province: operation.province,
                building: operation.building,
                product: operation.product,
                gross: 0.0,
                wages: workers * f64::from(pay) * f64::from(wage_rate),
                profits: 0.0,
            };
            earnings.push(Earnings {
                headcount: workers,
                income: pay * (1.0 - wage_rate),
                self_fed: false,
            });
            // Its managers are paid more.
            let bosses: f64 = managers.iter().sum();
            let boss_pay = income.subsistence * income.manager_pay;
            if bosses > 0.0 {
                source.wages += bosses * f64::from(boss_pay) * f64::from(wage_rate);
                earnings.push(Earnings {
                    headcount: bosses,
                    income: boss_pay * (1.0 - wage_rate),
                    self_fed: false,
                });
            }
            // What the building keeps once everyone is paid. A school and a substation
            // are public and keep nothing.
            if school_level(operation, catalogue).is_none()
                && !matches!(
                    operation.building,
                    Building::Substation | Building::Pipeline | Building::Canal
                )
            {
                let profit =
                    f64::from(added) - workers * f64::from(pay) - bosses * f64::from(boss_pay);
                source.gross = profit;
                source.profits = profit.max(0.0) * f64::from(profit_rate);
            }
            raised.add(source);
        }
        // Everyone without a job is either reliant, and lives on subsistence and
        // buys their food, or self-sufficient and works a homestead.
        let employed = self.employed_by_province(&merged, catalogue);
        let idle = self.idle_by_province(&employed, &population, catalogue);
        let reliant: f64 = idle.iter().map(|(_, reliant, _)| reliant).sum();
        let homesteaders: f64 = idle.iter().map(|(_, _, homesteaders)| homesteaders).sum();
        if reliant > 0.5 {
            earnings.push(Earnings {
                headcount: reliant,
                income: income.subsistence,
                self_fed: false,
            });
        }
        if homesteaders > 0.5 {
            earnings.push(Earnings {
                headcount: homesteaders,
                // What a homestead brings in depends on what grows where it stands, so
                // the group's income is the average over the provinces it is in.
                income: (idle
                    .iter()
                    .map(|(province, _, count)| {
                        count * f64::from(self.homestead_income(*province, &population, catalogue))
                    })
                    .sum::<f64>()
                    / homesteaders) as f32,
                self_fed: true,
            });
        }
        (earnings, raised, all_added)
    }

    /// How many people hold a job in each province: workers, managers and
    /// teachers, as last week's staffing has them.
    fn employed_by_province(
        &self,
        operations: &[Operation],
        catalogue: &Catalogue,
    ) -> std::collections::BTreeMap<u32, f64> {
        let mut employed = std::collections::BTreeMap::new();
        for operation in operations {
            let workers = self
                .workers_of(operation)
                .min(capacity(operation, catalogue));
            let managers: f64 = self
                .staff_record(operation)
                .map_or(0.0, |staff| staff.managers.iter().sum());
            if workers + managers > 0.0 {
                *employed.entry(operation.province).or_insert(0.0) += workers + managers;
            }
        }
        employed
    }

    /// The people with no job in each province, as (province, reliant,
    /// self-sufficient).
    ///
    /// Of the people who have no job in a province, the share the province's people
    /// have of being self-sufficient are, on average, self-sufficient: a province whose
    /// self-sufficient people have found work has fewer of them left idle, because
    /// jobs are taken without regard to which kind a person is. The semi-contacted
    /// are homesteaders whatever the jobs: they hold none.
    fn idle_by_province(
        &self,
        employed: &std::collections::BTreeMap<u32, f64>,
        population: &Population,
        catalogue: &Catalogue,
    ) -> Vec<(u32, f64, f64)> {
        let mut idle = Vec::new();
        for (province, people) in population.iter() {
            let jobless =
                (people as f64 - employed.get(&province).copied().unwrap_or(0.0)).max(0.0);
            let share = self.self_sufficient_in(province, catalogue).clamp(0.0, 1.0);
            idle.push((
                province,
                jobless * (1.0 - share),
                jobless * share + population.semicontacted_in(province) as f64,
            ));
        }
        // Semi-contacted people in a province with nobody else listed.
        for (province, people) in population.semicontacted.iter() {
            if !idle.iter().any(|(id, _, _)| id == province) {
                idle.push((*province, 0.0, *people as f64));
            }
        }
        idle
    }

    /// What a person working a homestead in a province brings in a week: the cash
    /// it yields, and what they sell of what grows there, at the going prices.
    fn homestead_income(
        &self,
        province: u32,
        population: &Population,
        catalogue: &Catalogue,
    ) -> f32 {
        let (Some(income), Some(homestead)) = (catalogue.income(), catalogue.homestead()) else {
            return catalogue.income().map_or(0.0, |income| income.subsistence);
        };
        let sold: f32 = homestead_amounts(province, population, homestead)
            .into_iter()
            .map(|(good, amount)| {
                amount * self.sold_share(good, province) * self.price_or_assumed(good)
            })
            .sum();
        income.subsistence * homestead.cash + sold
    }

    /// How many people work in this workplace now.
    fn workers_of(&self, operation: &Operation) -> f64 {
        self.staff_record(operation)
            .map_or(0.0, |staff| staff.workers)
    }

    /// What a workplace adds in a week at `share` of full staffing: what it sells,
    /// less what it consumes, less what it costs to keep standing.
    /// What one week of this operation adds to the economy at today's prices, when it is fully staffed: what it
    /// sells less what it buys and what it costs to keep up. The wages come out of this, and so does the profit.
    pub fn value_added(&self, operation: &Operation) -> f32 {
        self.added_by(operation, 1.0)
    }

    fn added_by(&self, operation: &Operation, share: f32) -> f32 {
        // Nothing comes of nothing: with none of its materials or fuel to be had there is nothing to sell. A depot
        // short of fuel only hauls less, which its own share sees to.
        let starved = operation.building != Building::FreightDepot
            && operation.inputs.iter().any(|&(good, amount)| {
                amount > 0.0
                    && self.essential.contains(&(operation.building, good))
                    && self.none_to_be_had(good, operation.province)
            });
        // What is made and finds no buyer brings in nothing.
        let sold: f32 = operation
            .outputs
            .iter()
            .map(|&(good, amount)| {
                amount
                    * self.sold_share(good, operation.province)
                    * self.price_or_assumed_in(good, operation.province)
            })
            .sum();
        let sold = if starved { 0.0 } else { sold };
        let bought: f32 = operation
            .inputs
            .iter()
            .map(|(good, amount)| amount * self.price_or_assumed_in(*good, operation.province))
            .sum();
        (sold - bought + self.support_value(operation)) * share - operation.overhead
    }

    /// Notes, from last week's quotes, how much of what was offered of each good found a buyer.
    fn note_sales(&mut self, catalogue: &Catalogue) {
        let share = |quote: &Quote| {
            if quote.supply <= 0.0 {
                1.0
            } else {
                (quote.demand.min(quote.available()) / quote.supply).clamp(0.0, 1.0)
            }
        };
        let freight = catalogue.freight();
        self.sold = self
            .quotes
            .iter()
            .enumerate()
            .map(|(index, quote)| {
                let good = GoodId(index as u16);
                // What ports, pipelines and canals give is used, not bought.
                let used = catalogue.get(good).is_some_and(|entry| {
                    entry.category == "trade"
                        || (entry.category == "transport" && Some(good) != freight)
                });
                // Before the first week nothing has been offered to anyone.
                if used || self.pulses == 0 {
                    1.0
                } else {
                    share(quote)
                }
            })
            .collect();
        // Power sent down the wires has found its buyer as much as what is used where it was made.
        self.power_sold = self
            .power
            .iter()
            .map(|(&province, quote)| {
                let sent = self.flows.get(&province).map_or(0.0, |&(sent, _)| sent);
                let used = quote.demand.min(quote.available());
                let offered = quote.supply + sent;
                let sold = if offered <= 0.0 {
                    1.0
                } else {
                    ((used + sent) / offered).clamp(0.0, 1.0)
                };
                (province, sold)
            })
            .collect();
        self.homes_sold = self
            .homes
            .iter()
            .map(|(&province, quote)| (province, share(quote)))
            .collect();
    }

    /// Whether a good has been wanted or traded and there is none of it at all, for a buyer in a province.
    fn none_to_be_had(&self, good: GoodId, province: u32) -> bool {
        let quote = if self.electricity == Some(good) {
            self.power.get(&province).copied().unwrap_or_default()
        } else {
            self.input_quote(good)
        };
        quote.price > 0.0 && quote.available() <= 0.0
    }

    /// The share of a good made in a province that finds a buyer, by last week.
    fn sold_share(&self, good: GoodId, province: u32) -> f32 {
        let share = if self.electricity == Some(good) {
            self.power_sold.get(&province)
        } else if self.housing == Some(good) {
            self.homes_sold.get(&province)
        } else {
            self.sold.get(good.index())
        };
        share.copied().unwrap_or(1.0)
    }

    /// What one worker at this workplace is paid, with `workers` of them and
    /// `managed` of its output kept by management (see [`managed_factor`]).
    ///
    /// A share of what the workers add, divided among them, and never below
    /// subsistence. Zero if nobody works there.
    fn pay_at(
        &self,
        operation: &Operation,
        workers: f64,
        capacity: f64,
        managed: f64,
        income: &Income,
    ) -> f64 {
        if workers <= 0.0 || capacity <= 0.0 {
            return 0.0;
        }
        if operation.building == Building::School {
            return f64::from(income.subsistence) * f64::from(income.teacher_pay);
        }
        let added = self.added_by(operation, (workers / capacity * managed) as f32);
        if added <= 0.0 {
            return f64::from(income.subsistence);
        }
        (f64::from(income.wage_share) * f64::from(added) / workers)
            .max(f64::from(income.subsistence))
    }

    /// Hires, fires, and moves people between jobs, province by province.
    ///
    /// Jobs belong to buildings and buildings belong to provinces, so a workplace
    /// is staffed from the people who live in its own province, and moves people
    /// only between workplaces in that province.
    ///
    /// A workplace is productive when what it adds in a week at full staffing
    /// covers what it costs to staff: its workers' pay (never below subsistence)
    /// and its managers' out of the money it makes after the bill for its inputs
    /// and its upkeep. Pay is a share of what the workers add, so it cannot run
    /// away from what they produce; and a workplace that cannot cover even
    /// subsistence for all its jobs is not productive at all.
    ///
    /// How fast a workplace that buys inputs takes people on, or lets them go, goes by how much it stands to
    /// make or lose.
    ///
    /// In order, each week, in each province:
    ///
    /// 1. An unproductive workplace lets a fixed fraction of its jobs go, until
    ///    it is productive again or has no one left, and then waits until its
    ///    product would pay for staff again.
    /// 2. Workers move towards better pay, between workplaces that ask the same
    ///    schooling of their workers, a trickle for a small gap and a rush for a
    ///    large one.
    /// 3. Schools hire teachers from the level above (see `education.rs`).
    /// 4. Every workplace with workers hires **managers**, a level above what its
    ///    workers need. A manager of the workers' own level will do until someone
    ///    of the right level is free, at a discount, and is replaced by them.
    /// 5. What jobs remain are filled from the province's people who have no work
    ///    and are not in school, and who have at least the schooling the job
    ///    asks: the least educated of those who qualify first, so that the
    ///    educated are left for the jobs that need them. Jobs that ask for more
    ///    schooling are filled first, since fewer people qualify for them.
    ///    Where more are wanted than there are, each gets the same share.
    fn adjust_staffing(
        &mut self,
        operations: &[Operation],
        population: &Population,
        catalogue: &Catalogue,
        has_technology: &dyn Fn(&str) -> bool,
    ) {
        use crate::economy::Level;
        let Some(income) = catalogue.income() else {
            return;
        };
        struct Place {
            province: u32,
            building: Building,
            product: GoodId,
            capacity: f64,
            productive: bool,
            /// How hard it hires, or lets go: the share of the full rate, by how far it is from breaking even.
            pace: f64,
            /// Pay for a worker if the place were full and fully managed.
            pay_full: f64,
            /// The level a school teaches, for a school.
            school: Option<Level>,
            /// The schooling its ordinary workers need.
            needs: Level,
            /// Managers a full workplace has.
            managers: f64,
            /// People working there: teachers, for a school.
            workers: f64,
            /// For a school, teachers who are of the level above.
            qualified: f64,
            /// Workers by schooling, and managers by schooling.
            by_level: [f64; 4],
            mgr: [f64; 4],
        }
        impl Place {
            fn staff(&self) -> f64 {
                self.workers + self.mgr.iter().sum::<f64>()
            }
            fn scale(&mut self, keep: f64) {
                self.workers *= keep;
                self.qualified *= keep;
                for part in self.by_level.iter_mut().chain(self.mgr.iter_mut()) {
                    *part *= keep;
                }
            }
        }
        let mut places: Vec<Place> = Vec::with_capacity(operations.len());
        let mut kept: Vec<usize> = Vec::with_capacity(operations.len());
        for (index, operation) in operations.iter().enumerate() {
            let capacity = capacity(operation, catalogue);
            if operation.count == 0 || capacity <= 0.0 {
                continue;
            }
            let school = school_level(operation, catalogue);
            let needs = if school.is_some() {
                Level::Uneducated
            } else {
                catalogue.job_level(operation.building, operation.product, has_technology)
            };
            let managers = if school.is_some() {
                0.0
            } else {
                managers_required(operation, catalogue)
            };
            let record = self.staff_record(operation);
            let workers = record.map_or(0.0, |staff| staff.workers).min(capacity);
            let mut by_level = record.map_or([0.0; 4], |staff| staff.by_level);
            if school.is_none() && workers > 0.0 {
                // A record from before workers had schooling: call them all the
                // level the job asks.
                let known: f64 = by_level.iter().sum();
                if known <= 0.0 {
                    by_level[needs.index()] = workers;
                } else if (known - workers).abs() > 1e-6 {
                    let fix = workers / known;
                    by_level = by_level.map(|part| part * fix);
                }
            }
            let at_full = self.added_by(operation, 1.0);
            let wages = (f64::from(income.wage_share) * f64::from(at_full))
                .max(f64::from(income.subsistence) * capacity);
            let bosses = managers * f64::from(income.subsistence) * f64::from(income.manager_pay);
            // Nothing has a price until it is traded, so demanding a profit before
            // the first week would deadlock the economy: no price, so no profit,
            // so nobody is hired, so no price. A workplace whose product has never
            // sold anywhere hires on spec and finds out.
            let untried = operation.outputs.iter().any(|(good, _)| {
                self.price_in(*good, operation.province)
                    .is_some_and(|price| price <= 0.0)
            });
            // A school is public: it sells nothing, so what it earns says nothing
            // about whether it should run, and it is never let go for want of a
            // profit.
            // A substation is public too: it moves power and sells none, so nothing
            // it earns says whether it should be staffed. Freight depots open and
            // close by how much there is to haul, so they keep their drivers.
            let public = school.is_some()
                || matches!(
                    operation.building,
                    Building::Substation
                        | Building::Pipeline
                        | Building::Canal
                        | Building::Port
                        | Building::FreightDepot
                );
            let productive = public || untried || f64::from(at_full) > wages + bosses;
            // A workplace a long way into profit or loss moves at the full rate, and one that hardly makes or
            // loses anything edges. Without this every plant of a kind takes people on together, floods the
            // market, lets them all go together, and the price swings for ever.
            let sales: f64 = operation
                .outputs
                .iter()
                .map(|(good, amount)| {
                    f64::from(amount * self.price_or_assumed_in(*good, operation.province))
                })
                .sum();
            // Only for those that buy what they work on, who are the ones squeezed between two prices: farms
            // and mines take people on as fast as ever.
            let pace = if public || untried || sales <= 0.0 || operation.inputs.is_empty() {
                1.0
            } else {
                ((f64::from(at_full) - wages - bosses).abs() / (FULL_PACE_MARGIN * sales))
                    .clamp(SLOWEST_PACE, 1.0)
            };
            places.push(Place {
                province: operation.province,
                building: operation.building,
                product: operation.product,
                capacity,
                productive,
                pace,
                pay_full: self.pay_at(operation, capacity, capacity, 1.0, income),
                school,
                needs,
                managers,
                workers,
                qualified: record.map_or(0.0, |staff| staff.qualified.min(workers)),
                by_level,
                mgr: record.map_or([0.0; 4], |staff| staff.managers),
            });
            kept.push(index);
        }

        // 1. The unproductive let people go.
        for place in &mut places {
            if !place.productive {
                let before = place.workers;
                let after =
                    (before - place.capacity * f64::from(income.firing_rate) * place.pace).max(0.0);
                let after = if after < 0.5 { 0.0 } else { after };
                if before > 0.0 {
                    let keep = after / before;
                    place.scale(keep);
                } else {
                    // Nobody left to manage.
                    place.mgr = [0.0; 4];
                }
            }
        }

        // Everything below is within one province.
        let mut by_province: std::collections::BTreeMap<u32, Vec<usize>> =
            std::collections::BTreeMap::new();
        for (at, place) in places.iter().enumerate() {
            by_province.entry(place.province).or_default().push(at);
        }
        let mut labour: Vec<ProvinceLabour> = Vec::new();
        for (province, members) in by_province {
            let people = population.in_province(province) as f64;
            // If the province shrank below what is employed in it, everyone is let
            // go in proportion.
            let employed: f64 = members.iter().map(|&at| places[at].staff()).sum();
            if employed > people && employed > 0.0 {
                let keep = people / employed;
                for &at in &members {
                    places[at].scale(keep);
                }
            }

            // What each place pays the people it has now.
            let pay_now: Vec<f64> = members
                .iter()
                .map(|&at| {
                    let place = &places[at];
                    let managed = managed_factor(
                        place.needs,
                        &place.mgr,
                        place.managers * (place.workers / place.capacity),
                        income,
                    );
                    self.pay_at(
                        &operations[kept[at]],
                        place.workers,
                        place.capacity,
                        managed,
                        income,
                    )
                })
                .collect();
            let mut intake: Vec<f64> = members
                .iter()
                .map(|&at| {
                    if places[at].productive {
                        places[at].capacity * f64::from(income.hiring_rate) * places[at].pace
                    } else {
                        0.0
                    }
                })
                .collect();

            // 2. Movers go to the best-paid openings first, between workplaces that
            // ask the same schooling.
            let mut order: Vec<usize> = (0..members.len())
                .filter(|&i| places[members[i]].productive && places[members[i]].school.is_none())
                .collect();
            order.sort_by(|&a, &b| {
                places[members[b]]
                    .pay_full
                    .total_cmp(&places[members[a]].pay_full)
            });
            for &to in &order {
                let to_at = members[to];
                let open = (places[to_at].capacity - places[to_at].workers).min(intake[to]);
                if open <= 0.0 {
                    continue;
                }
                let mut leaving: Vec<(usize, f64)> = Vec::new();
                for from in 0..members.len() {
                    let from_at = members[from];
                    if from == to
                        || places[from_at].school.is_some()
                        || places[from_at].needs != places[to_at].needs
                        || places[from_at].workers <= 0.0
                        || pay_now[from] <= 0.0
                    {
                        continue;
                    }
                    let gap = (places[to_at].pay_full - pay_now[from]) / pay_now[from];
                    if gap <= 0.0 {
                        continue;
                    }
                    let quit = f64::from(income.quit_rate(gap as f32));
                    leaving.push((from, places[from_at].workers * quit));
                }
                let total: f64 = leaving.iter().map(|(_, count)| count).sum();
                if total <= 0.0 {
                    continue;
                }
                let share = (open / total).min(1.0);
                for (from, count) in leaving {
                    let moved = count * share;
                    let from_at = members[from];
                    let fraction = moved / places[from_at].workers;
                    let carried = places[from_at].by_level.map(|part| part * fraction);
                    for level in 0..4 {
                        places[from_at].by_level[level] -= carried[level];
                        places[to_at].by_level[level] += carried[level];
                    }
                    places[from_at].workers -= moved;
                    places[to_at].workers += moved;
                    intake[to] -= moved;
                }
            }

            // 3. Teachers come first. A school hires people of the level above the
            // one it teaches, and graduates of a level the province has not had
            // before are drawn into teaching ahead of other work.
            let cohort = self.cohort_in(province, catalogue);
            let heads = cohort.share.map(|share| share * people);
            let studying: f64 = cohort.students.iter().sum();
            let mut taken = [0.0_f64; 4];
            let mut teaching: Vec<usize> = members
                .iter()
                .copied()
                .filter(|&at| places[at].school.is_some())
                .collect();
            teaching.sort_by_key(|&at| places[at].school);
            for &at in &teaching {
                let level = places[at].school.expect("filtered to schools");
                taken[teacher_source(level).index()] += places[at].qualified;
                if let Some(below) = level.below().filter(|_| level != Level::HighSchool) {
                    taken[below.index()] += places[at].workers - places[at].qualified;
                }
            }
            for &at in &teaching {
                let level = places[at].school.expect("filtered to schools");
                let source = teacher_source(level);
                let budget = places[at].capacity * f64::from(income.hiring_rate);
                let mut room = (places[at].capacity - places[at].workers)
                    .max(0.0)
                    .min(budget);
                // Of the level above, who are not already teaching and not studying
                // for something higher.
                let studying_above = if source == level {
                    0.0
                } else {
                    cohort.students[source.index() + 1..].iter().sum::<f64>()
                };
                let mut qualified_free =
                    (heads[source.index()] - studying_above - taken[source.index()]).max(0.0);
                let hired = room.min(qualified_free);
                places[at].workers += hired;
                places[at].qualified += hired;
                taken[source.index()] += hired;
                qualified_free -= hired;
                room -= hired;
                // Teachers from further down are replaced by qualified ones as they
                // come available.
                let unqualified = places[at].workers - places[at].qualified;
                let swapped = unqualified
                    .min(qualified_free)
                    .min((budget - hired).max(0.0));
                if swapped > 0.0 {
                    places[at].qualified += swapped;
                    taken[source.index()] += swapped;
                    if let Some(below) = level.below().filter(|_| level != Level::HighSchool) {
                        taken[below.index()] -= swapped;
                    }
                }
                // Where there are none of the right level, the next one down will
                // do, at a discount.
                if room > 0.0 {
                    let from_below = match level.below() {
                        Some(below) if level != Level::HighSchool => {
                            let studying_for_this = cohort.students[level.index()];
                            (heads[below.index()] - studying_for_this - taken[below.index()])
                                .max(0.0)
                        }
                        _ => {
                            // High school: anyone with nothing else to do.
                            let employed: f64 = members.iter().map(|&m| places[m].staff()).sum();
                            (people - employed - studying).max(0.0)
                        }
                    };
                    let hired = room.min(from_below);
                    places[at].workers += hired;
                    if let Some(below) = level.below().filter(|_| level != Level::HighSchool) {
                        taken[below.index()] += hired;
                    }
                }
            }

            // Who is free to be hired, by schooling: not working, and not in school.
            let mut employed = [0.0_f64; 4];
            for &at in &members {
                let place = &places[at];
                if let Some(level) = place.school {
                    employed[teacher_source(level).index()] += place.qualified;
                    let rest = (place.workers - place.qualified).max(0.0);
                    let below = match level.below() {
                        Some(below) if level != Level::HighSchool => below,
                        _ => Level::Uneducated,
                    };
                    employed[below.index()] += rest;
                } else {
                    for level in 0..4 {
                        employed[level] += place.by_level[level] + place.mgr[level];
                    }
                }
            }
            let studying_from = [
                cohort.students[1],
                cohort.students[2],
                cohort.students[3],
                0.0,
            ];
            let mut free = [0.0_f64; 4];
            for level in 0..4 {
                free[level] = (heads[level] - studying_from[level] - employed[level]).max(0.0);
            }

            // What each ordinary workplace would like to hire this week.
            let wanted: Vec<f64> = members
                .iter()
                .zip(&intake)
                .map(|(&at, intake)| {
                    if places[at].productive && places[at].school.is_none() {
                        intake
                            .min(places[at].capacity - places[at].workers)
                            .max(0.0)
                    } else {
                        0.0
                    }
                })
                .collect();

            // 4. Managers. As soon as there is a worker, a workplace goes looking
            // for a manager of the level above its workers.
            let managing: Vec<(usize, usize)> = members
                .iter()
                .enumerate()
                .filter(|(i, at)| {
                    let place = &places[**at];
                    place.productive
                        && place.school.is_none()
                        && place.managers > 0.0
                        && (place.workers > 0.0 || wanted[*i] > 0.0)
                })
                .map(|(i, &at)| (i, at))
                .collect();
            // A workplace needs managers in proportion to the people it has to
            // manage, so a half-staffed one needs half as many. Where there are
            // not enough people to fill every job, the workers it will actually
            // get are what it is managing, and each worker comes with the share of
            // a manager that goes with them: otherwise the managers would be
            // hired first and take everybody.
            let supply: f64 = free.iter().sum();
            let demand: f64 = members
                .iter()
                .zip(&wanted)
                .map(|(&at, &want)| want * (1.0 + places[at].managers / places[at].capacity))
                .sum();
            let reach = if demand > supply && demand > 0.0 {
                supply / demand
            } else {
                1.0
            };
            let room: Vec<f64> = managing
                .iter()
                .map(|&(i, at)| {
                    let place = &places[at];
                    let have: f64 = place.mgr.iter().sum();
                    let staffed = (place.workers + wanted[i] * reach) / place.capacity;
                    (place.managers * staffed - have)
                        .max(0.0)
                        .min(place.managers * f64::from(income.hiring_rate))
                })
                .collect();
            // Of the right level first.
            let asks: Vec<Ask> = managing
                .iter()
                .zip(&room)
                .map(|(&(_, at), &room)| Ask {
                    lo: places[at].needs.managed_by().index(),
                    hi: 3,
                    want: room,
                })
                .collect();
            let grants = allocate(&mut free, &asks);
            let mut left: Vec<f64> = Vec::with_capacity(managing.len());
            for ((&(_, at), grant), room) in managing.iter().zip(&grants).zip(&room) {
                for level in 0..4 {
                    places[at].mgr[level] += grant[level];
                }
                left.push(room - grant.iter().sum::<f64>());
            }
            // Then of the workers' own level, where that is a rung below.
            let asks: Vec<Ask> = managing
                .iter()
                .zip(&left)
                .map(|(&(_, at), &want)| {
                    let needs = places[at].needs;
                    let own = if needs.managed_by() == needs {
                        // Nobody is below the top rung.
                        0.0
                    } else {
                        want
                    };
                    Ask {
                        lo: needs.index(),
                        hi: needs.index(),
                        want: own,
                    }
                })
                .collect();
            let grants = allocate(&mut free, &asks);
            for (&(_, at), grant) in managing.iter().zip(&grants) {
                for level in 0..4 {
                    places[at].mgr[level] += grant[level];
                }
            }
            // And managers of the wrong level are replaced by the right one as one
            // comes free.
            let asks: Vec<Ask> = managing
                .iter()
                .zip(room.iter().zip(&left))
                .map(|(&(_, at), (&room, &left))| {
                    let place = &places[at];
                    let right = place.needs.managed_by().index();
                    let wrong: f64 = place.mgr[..right].iter().sum();
                    // As many as this week's hiring allows, less the managers just
                    // taken on.
                    let budget =
                        (place.managers * f64::from(income.hiring_rate) - (room - left)).max(0.0);
                    Ask {
                        lo: right,
                        hi: 3,
                        want: wrong.min(budget),
                    }
                })
                .collect();
            let grants = allocate(&mut free, &asks);
            for (&(_, at), grant) in managing.iter().zip(&grants) {
                let swapped: f64 = grant.iter().sum();
                if swapped <= 0.0 {
                    continue;
                }
                // Let go the wrong-level managers, the highest first, and take on
                // the new ones.
                let right = places[at].needs.managed_by().index();
                let mut owed = swapped;
                for level in (0..right).rev() {
                    let out = owed.min(places[at].mgr[level]);
                    places[at].mgr[level] -= out;
                    owed -= out;
                }
                for level in 0..4 {
                    places[at].mgr[level] += grant[level];
                }
            }

            // 5. The jobs that remain are filled from those who qualify.
            let asks: Vec<Ask> = members
                .iter()
                .zip(&wanted)
                .map(|(&at, &want)| Ask {
                    lo: places[at].needs.index(),
                    hi: 3,
                    want,
                })
                .collect();
            let grants = allocate(&mut free, &asks);
            for (&at, grant) in members.iter().zip(&grants) {
                for level in 0..4 {
                    places[at].by_level[level] += grant[level];
                }
                places[at].workers += grant.iter().sum::<f64>();
            }

            // What this province is left needing, for people to read.
            let mut openings = [0.0_f64; 4];
            for &at in &members {
                let place = &places[at];
                if let Some(level) = place.school {
                    openings[teacher_source(level).index()] +=
                        (place.capacity - place.workers).max(0.0);
                } else if place.productive {
                    openings[place.needs.index()] += (place.capacity - place.workers).max(0.0);
                    let wanted = place.managers * (place.workers / place.capacity);
                    let have: f64 = place.mgr.iter().sum();
                    openings[place.needs.managed_by().index()] += (wanted - have).max(0.0);
                }
            }
            labour.push(ProvinceLabour {
                province,
                people,
                self_sufficient: cohort.self_sufficient,
                semicontacted: population.semicontacted_in(province) as f64,
                free,
                openings,
                ..ProvinceLabour::default()
            });
        }
        // Provinces with no workplaces have no jobs, and everyone not in school is
        // free.
        for (province, people) in population.iter() {
            if labour.iter().any(|entry| entry.province == province) {
                continue;
            }
            let cohort = self.cohort_in(province, catalogue);
            let mut free = [0.0_f64; 4];
            for level in 0..4 {
                let studying = if level + 1 < 4 {
                    cohort.students[level + 1]
                } else {
                    0.0
                };
                free[level] = (cohort.share[level] * people as f64 - studying).max(0.0);
            }
            labour.push(ProvinceLabour {
                province,
                people: people as f64,
                self_sufficient: cohort.self_sufficient,
                semicontacted: population.semicontacted_in(province) as f64,
                free,
                ..ProvinceLabour::default()
            });
        }
        self.labour = labour;
        self.staff_index = StaffIndex::default();
        self.staff = places
            .into_iter()
            .map(|place| Staffing {
                province: place.province,
                building: place.building,
                product: place.product,
                workers: place.workers,
                qualified: place.qualified,
                by_level: place.by_level,
                managers: place.mgr,
                needs: place.needs,
            })
            .collect();
    }

    /// The workplace as it is actually staffed this week, or `None` if nobody
    /// works there.
    ///
    /// A workplace short of workers loses output in proportion: it makes that
    /// share of what it would make and burns that share of what it would burn,
    /// because understaffed buildings are half-idle, not slower at the same
    /// work. Upkeep is not scaled; the buildings are standing either way.
    fn staffed(&self, operation: &Operation, catalogue: &Catalogue) -> Option<Operation> {
        if operation.count == 0 {
            return None;
        }
        if operation.building == Building::School {
            // A school makes no goods. It is running if there is anybody teaching,
            // and what it does is for the education flow to say.
            return (self.workers_of(operation) > 0.0).then(|| Operation {
                outputs: Vec::new(),
                inputs: Vec::new(),
                ..operation.clone()
            });
        }
        // A home stands whether or not it pays: nobody has to be hired for a house to be lived in.
        if operation.building == Building::Housing {
            return Some(operation.clone());
        }
        if catalogue.income().is_none() || capacity(operation, catalogue) <= 0.0 {
            // No jobs are defined here, so staffing cannot be the limit: the
            // workplace runs if it pays its way, which is how the market worked
            // before there were wages.
            return self.pays_its_way(operation).then(|| operation.clone());
        }
        let share = self.share_of(operation, catalogue);
        if share <= 0.0 {
            return None;
        }
        let scale = |lines: &[(GoodId, f32)], share: f32| -> Vec<(GoodId, f32)> {
            lines
                .iter()
                .map(|(good, amount)| (*good, amount * share))
                .collect()
        };
        let fuelled = self.output_share(operation, catalogue);
        Some(Operation {
            province: operation.province,
            building: operation.building,
            product: operation.product,
            count: operation.count,
            outputs: scale(&operation.outputs, share * fuelled),
            inputs: scale(&operation.inputs, share),
            overhead: operation.overhead,
            jobs_scale: operation.jobs_scale,
        })
    }

    /// The share of a full week this workplace works: how much of its jobs are
    /// filled, and how well it is managed. One for a catalogue with no jobs in it.
    fn share_of(&self, operation: &Operation, catalogue: &Catalogue) -> f32 {
        if catalogue.income().is_none() || capacity(operation, catalogue) <= 0.0 {
            return 1.0;
        }
        let staff = self.staff_record(operation);
        let managed = match (catalogue.income(), staff) {
            (Some(income), Some(staff)) => managed_factor(
                staff.needs,
                &staff.managers,
                managers_required(operation, catalogue)
                    * (staff.workers / capacity(operation, catalogue)).min(1.0),
                income,
            ),
            (Some(income), None) => f64::from(income.unmanaged_output),
            _ => 1.0,
        };
        (self.workers_of(operation) / capacity(operation, catalogue)).min(1.0) as f32
            * managed as f32
    }

    /// Whether a workplace earns more than it spends, with no wages in it.
    ///
    /// A building whose product has never been sold anywhere runs on spec.
    /// Nothing has a price until it is traded, so demanding a profit before the
    /// first week would deadlock the whole economy — no price, so no profit, so
    /// nothing runs, so no price. Somebody has to take the first olives to market
    /// and find out.
    fn pays_its_way(&self, operation: &Operation) -> bool {
        let price =
            |good: GoodId| -> f32 { self.price_in(good, operation.province).unwrap_or(1.0) };
        let revenue: f32 = operation
            .outputs
            .iter()
            .map(|(good, amount)| amount * price(*good))
            .sum();
        let bill: f32 = operation
            .inputs
            .iter()
            .map(|(good, amount)| amount * price(*good))
            .sum::<f32>()
            + operation.overhead;
        let untried = operation
            .outputs
            .iter()
            .any(|(good, _)| price(*good) <= 0.0);
        // Strictly greater otherwise: a building that exactly breaks even is not
        // worth the trouble, and this keeps a zero-output operation out.
        untried || revenue > bill
    }

    /// Splits the country into classes by where each group's income puts it, and
    /// plans what each will buy.
    ///
    /// Without an income in the catalogue there is one class with no budget
    /// limit, which is how the market behaved before there were wages.
    fn plan_classes(
        &self,
        earnings: &[Earnings],
        population: u64,
        catalogue: &Catalogue,
        world_median: Option<f32>,
    ) -> (Vec<Plan>, f32) {
        let Some(income) = catalogue.income() else {
            // Nobody has a budget, and every tier of food is on offer at the old
            // fixed appetites.
            return (
                vec![Plan {
                    headcount: population as f64,
                    income: f32::INFINITY,
                    budget: f32::INFINITY,
                    savings: 0.0,
                    tier: 0,
                    global_tier: 0,
                    self_fed: false,
                    food: Vec::new(),
                    set_aside: 0.0,
                    spent: 0.0,
                }],
                0.0,
            );
        };
        let median = median(earnings);
        let world = world_median.filter(|value| *value > 0.0).unwrap_or(median);
        // Merge groups that land in the same domestic tier.
        // Groups who feed themselves are kept apart from those who buy their food,
        // whatever tier they land in.
        let mut merged: Vec<(u8, bool, f64, f64)> = Vec::new(); // tier, self-fed, heads, income
        for group in earnings {
            let tier = income.tier_of(group.income, median);
            match merged
                .iter_mut()
                .find(|(t, fed, _, _)| *t == tier && *fed == group.self_fed)
            {
                Some(entry) => {
                    entry.2 += group.headcount;
                    entry.3 += group.headcount * f64::from(group.income);
                }
                None => merged.push((
                    tier,
                    group.self_fed,
                    group.headcount,
                    group.headcount * f64::from(group.income),
                )),
            }
        }
        // Richest first, which is the order the shortages are shared out in.
        merged.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let mut plans: Vec<Plan> = merged
            .into_iter()
            .map(|(tier, self_fed, headcount, total)| {
                let per_head = (total / headcount) as f32;
                let global_tier = income.tier_of(per_head, world);
                let home = income.tier(tier);
                Plan {
                    headcount,
                    income: per_head,
                    budget: per_head * (1.0 - home.savings),
                    savings: home.savings,
                    tier,
                    global_tier,
                    self_fed,
                    food: Vec::new(),
                    set_aside: 0.0,
                    spent: 0.0,
                }
            })
            .collect();
        // Shares are held where the money is, so what they pay is spread as incomes are.
        let earned: f64 = plans
            .iter()
            .map(|plan| plan.headcount * f64::from(plan.income))
            .sum();
        // Dividends, and last week's unspent money lent on.
        let extra = self.dividends + self.recycled;
        if extra > 0.0 && earned > 0.0 {
            for plan in &mut plans {
                plan.budget += (f64::from(extra) * f64::from(plan.income) / earned) as f32;
            }
        }
        (plans, median)
    }

    /// Adds what the population wants: what it eats, then everything else.
    ///
    /// Each class has a budget: its weekly income less what it saves. It spends
    /// that on needs first, food before anything, and on luxuries only with what
    /// is left; where the money runs out, what it would have bought is simply not
    /// bought. That is how a poor class goes hungry in a country with food in it,
    /// and why a price rise falls hardest on the bottom tiers.
    ///
    /// Eating is worked out from what the goods deliver (see
    /// [`Market::food_plan`]). Everything else is a need with a list of goods
    /// that will do, and the substitution rule lives here: within one need,
    /// demand splits in inverse proportion to price, so the cheapest acceptable
    /// good takes the largest share. When one good's price runs away the demand
    /// moves off it rather than following it up, which is what a household
    /// actually does — and a need with only one good in it has nowhere to go,
    /// which is what a monoculture actually suffers.
    fn add_population_demand(
        &mut self,
        plans: &mut [Plan],
        catalogue: &Catalogue,
        has_technology: &dyn Fn(&str) -> bool,
    ) {
        let goods = catalogue.len();
        let has_diet = catalogue.diet().is_some();
        for plan in plans.iter_mut() {
            if plan.headcount <= 0.0 {
                continue;
            }
            let people = plan.headcount as f32;
            let (basic, luxuries) = self.needs_plan(people, plan.tier, catalogue, has_technology);
            let mut left = plan.budget * people;
            // What a class eats is what its money reaches, at today's prices. It
            // takes the widest diet that still leaves enough for the other needs:
            // luxury foods if it can, otherwise comfort foods, otherwise staples
            // alone — and then, if even those cost more than it has, as much of
            // them as it can pay for. Nothing here looks at a tier.
            // A home comes right after food: what it costs is set aside before anything else is wanted.
            // Those who grow their own food build their own homes.
            let rent = if plan.self_fed {
                0.0
            } else {
                self.rent * people
            };
            let food = if plan.self_fed {
                // They grow their own and buy none.
                vec![0.0; goods]
            } else if has_diet {
                let for_food = (left - rent - self.basket_cost(&basic)).max(0.0);
                let mut chosen = None;
                for reach in [Tier::Luxury, Tier::Comfort] {
                    let menu = self.food_plan(people, reach, catalogue);
                    if self.basket_cost(&menu) <= for_food {
                        chosen = Some(menu);
                        break;
                    }
                }
                chosen.unwrap_or_else(|| self.food_plan(people, Tier::Staple, catalogue))
            } else {
                vec![0.0; goods]
            };
            let mut stages = [food, vec![0.0; goods], basic, luxuries];
            self.apply_appetites(&mut stages, people, catalogue);
            for (index, stage) in stages.iter_mut().enumerate() {
                if index == 1 {
                    left -= rent.min(left.max(0.0));
                }
                let cost = self.basket_cost(stage);
                let afford = if cost <= left || cost <= 0.0 {
                    1.0
                } else {
                    left / cost
                };
                for units in stage.iter_mut() {
                    *units *= afford;
                }
                left -= cost * afford;
            }
            for stage in &stages {
                for (index, units) in stage.iter().enumerate() {
                    if *units > 0.0
                        && let Some(quote) = self.quotes.get_mut(index)
                    {
                        quote.demand += units;
                    }
                }
            }
            // What is eaten includes the food that was put first.
            let [mut food, favoured, ..] = stages;
            for (eaten, first) in food.iter_mut().zip(&favoured) {
                *eaten += first;
            }
            plan.food = food;
            if plan.budget.is_finite() {
                // What was set aside, and what could not be spent, both leave the
                // economy for now. A class with more money than wants has savings.
                plan.set_aside = plan.income * plan.savings * people + left.max(0.0);
                plan.spent = plan.budget * people - left.max(0.0);
            }
        }
    }

    /// Bends what a class would ask for to what its country's peoples and faiths will and will not buy.
    ///
    /// A taboo takes its group's share off what is asked for. Where that is a food, the energy it
    /// would have supplied is made up from the foods nobody refuses, so a people that gives up pork
    /// is not left hungry. A liking multiplies what is asked for, and a craving adds servings on top
    /// of it, among the luxuries, which is what puts a fashionable food on tables that never had it.
    fn apply_appetites(&self, stages: &mut [Vec<f32>; 4], people: f32, catalogue: &Catalogue) {
        let appetites = &self.appetites;
        if appetites.is_empty() {
            return;
        }
        let good = |index: usize| GoodId(index as u16);
        let calories = |index: usize| {
            catalogue
                .get(good(index))
                .and_then(|good| good.food.as_ref())
                .map_or(0.0, |food| food.calories)
        };
        let [food, favoured, basic, luxuries] = stages;
        // The foods people give up, and the energy that leaves the table with them.
        let mut lost = 0.0_f32;
        for (index, units) in food.iter_mut().enumerate() {
            let scale = appetites.scale_of(good(index));
            if *units > 0.0 && scale < 1.0 {
                lost += *units * (1.0 - scale) * calories(index);
                *units *= scale;
            }
        }
        if lost > 0.0 {
            let kept: f32 = food
                .iter()
                .enumerate()
                .filter(|(index, _)| appetites.scale_of(good(*index)) >= 1.0)
                .map(|(index, units)| units * calories(index))
                .sum();
            if kept > 0.0 {
                let more = 1.0 + lost / kept;
                for (index, units) in food.iter_mut().enumerate() {
                    if appetites.scale_of(good(index)) >= 1.0 {
                        *units *= more;
                    }
                }
            }
        }
        for (index, units) in food.iter_mut().enumerate() {
            *units *= appetites.scale_of(good(index)).max(1.0);
        }
        for stage in [&mut *basic, &mut *luxuries] {
            for (index, units) in stage.iter_mut().enumerate() {
                *units *= appetites.scale_of(good(index));
            }
        }
        for index in 0..luxuries.len() {
            let craving = appetites.craving_of(good(index));
            if craving > 0.0 {
                luxuries[index] +=
                    craving * crate::taste::serving_of(good(index), catalogue) * people;
            }
        }
        // What a people is fixed on, or taken with, is bought right after food and before anything else
        // they want: the share of the people who have the taste take all they want of it out of the
        // other stages and into this one, which the money reaches second. They still buy the rest after.
        for index in 0..favoured.len() {
            let first = appetites.priority_of(good(index)).clamp(0.0, 1.0);
            if first <= 0.0 {
                continue;
            }
            for stage in [&mut *food, &mut *basic, &mut *luxuries] {
                let moved = stage[index] * first;
                stage[index] -= moved;
                favoured[index] += moved;
            }
        }
    }

    /// Shares out what was made of a good among buyers who will not take all of it.
    ///
    /// A good is sold at one price whatever it came from, but some of its buyers will not take some of
    /// its sources: a Muslim will not take the pork in meat. Each such people takes what it wants from
    /// what it can have, the strictest first, and everyone else, buildings included, takes what is left.
    /// Ten meat that is five beef and five pork gives a people that wants eight only five. Where a
    /// people goes short while some of the good is left over, that much is recorded as unsold, and the
    /// price is set as if it had not been made.
    fn ration_sources(&mut self, for_buildings: &[f32]) {
        for quote in &mut self.quotes {
            quote.unsold = 0.0;
        }
        let goods: std::collections::BTreeSet<GoodId> = self
            .appetites
            .segments()
            .iter()
            .map(|segment| segment.good)
            .collect();
        for good in goods {
            let Some(quote) = self.quotes.get(good.index()).copied() else {
                continue;
            };
            let made = self.sources.get(&good).cloned().unwrap_or_default();
            let labelled: f32 = made.values().sum();
            let mut left: Vec<(Option<GoodId>, f32)> = made
                .iter()
                .map(|(source, amount)| (Some(*source), *amount))
                .collect();
            // What came from no particular source, a homestead's say, can be had by anybody.
            left.push((None, (quote.supply - labelled).max(0.0)));
            let buildings = for_buildings.get(good.index()).copied().unwrap_or(0.0);
            let households = (quote.demand - buildings).max(0.0);

            let mut segments: Vec<&crate::taste::Segment> = self
                .appetites
                .segments()
                .iter()
                .filter(|segment| segment.good == good)
                .collect();
            // The strictest choose first.
            segments.sort_by(|a, b| {
                b.refused
                    .len()
                    .cmp(&a.refused.len())
                    .then(b.share.total_cmp(&a.share))
            });
            let (mut sold, mut reached) = (0.0_f32, 0.0_f32);
            for segment in segments {
                let share = segment.share.min(1.0 - reached).max(0.0);
                reached += share;
                let allowed = |source: &Option<GoodId>| {
                    source.is_none_or(|source| !segment.refused.contains(&source))
                };
                let can: f32 = left
                    .iter()
                    .filter(|(source, _)| allowed(source))
                    .map(|(_, amount)| amount)
                    .sum();
                let take = (households * share).min(can);
                if can > 0.0 {
                    let kept = 1.0 - take / can;
                    for (source, amount) in &mut left {
                        if allowed(source) {
                            *amount *= kept;
                        }
                    }
                }
                sold += take;
            }
            let rest: f32 = left.iter().map(|(_, amount)| amount).sum();
            sold += (households * (1.0 - reached) + buildings).min(rest);
            // Somebody went short while some of it was left over: what was left is what nobody who was
            // short could take, and so is no use to the price, which is set by what could be sold.
            let unmet = (quote.demand - sold).max(0.0);
            if let Some(quote) = self.quotes.get_mut(good.index()) {
                quote.unsold = if unmet > 1e-6 {
                    (quote.supply - sold).max(0.0)
                } else {
                    0.0
                };
            }
        }
    }

    /// What the goods in a basket cost at today's prices.
    ///
    /// Only goods that are on sale count. A class's wish for something nobody is
    /// selling stays on the books — it is what pushes that price up — but it
    /// takes no money, because nothing was bought.
    fn basket_cost(&self, units: &[f32]) -> f32 {
        units
            .iter()
            .enumerate()
            .filter(|(index, amount)| {
                **amount > 0.0
                    && self
                        .quotes
                        .get(*index)
                        .is_some_and(|quote| quote.supply > 0.0)
            })
            .map(|(index, amount)| {
                let price = self.price_or_assumed(GoodId(index as u16));
                amount * price
            })
            .sum()
    }

    /// What `people` ask for outside the table: the needs that are not food, and
    /// the luxuries, which are told apart because they are what is given up first.
    ///
    fn needs_plan(
        &self,
        people: f32,
        tier: u8,
        catalogue: &Catalogue,
        has_technology: &dyn Fn(&str) -> bool,
    ) -> (Vec<f32>, Vec<f32>) {
        let mut basic = vec![0.0_f32; catalogue.len()];
        let mut luxuries = vec![0.0_f32; catalogue.len()];
        let has_diet = catalogue.diet().is_some();
        for need in catalogue.needs() {
            // A catalogue with a diet feeds people from nutrition, so a `food`
            // need in it would count everyone's dinner twice.
            if has_diet && need.key == "food" {
                continue;
            }
            // Some things only the better off want at all, and only once there is such a thing to want.
            if need.min_tier > tier
                || need
                    .requires
                    .as_deref()
                    .is_some_and(|technology| !has_technology(technology))
            {
                continue;
            }
            // What only the rich want is a luxury too. A car is not: those who can want one want it as they want a coat.
            let is_luxury = need.key == LUXURY_NEED || need.min_tier >= LUXURY_TIER;
            // Where the people are wired they buy electricity and no lamp goods, so
            // only the share that is not lit asks for any.
            let unlit = if need.electric.is_some() {
                1.0 - self.lit
            } else {
                1.0
            };
            let wanted = need.per_capita * people * unlit;
            if wanted <= 0.0 {
                continue;
            }
            // A good the country has outgrown no longer answers the need.
            let goods: Vec<GoodId> = need
                .goods
                .iter()
                .copied()
                .filter(|good| {
                    !need
                        .obsolete
                        .iter()
                        .any(|(gone, technology)| gone == good && has_technology(technology))
                })
                .collect();
            // Weight each good by the reciprocal of its price. Cheap things are
            // bought in quantity; dear things are bought when there is nothing
            // else.
            let weights: Vec<f32> = goods
                .iter()
                .map(|good| {
                    if self.not_yet_made(*good, catalogue) {
                        0.0
                    } else {
                        1.0 / self.price_or_assumed(*good)
                    }
                })
                .collect();
            let total: f32 = weights.iter().sum();
            if total <= 0.0 {
                continue;
            }
            let target = if is_luxury { &mut luxuries } else { &mut basic };
            for (good, weight) in goods.iter().zip(&weights) {
                target[good.index()] += wanted * (weight / total);
            }
        }
        (basic, luxuries)
    }

    /// Tallies a week of electricity, province by province, and works out how much
    /// of each province's homes were lit.
    ///
    /// A province's homes want electricity at the rate the needs give, and want it
    /// alongside its buildings: nobody is served first. Whatever share of the
    /// province's demand its plants met is the share of its people who were lit, and
    /// the share of all people who were is what stops the country buying lamp oil.
    fn settle_power(
        &mut self,
        supply: std::collections::BTreeMap<u32, f32>,
        mut demand: std::collections::BTreeMap<u32, f32>,
        population: &Population,
        operations: &[Operation],
        catalogue: &Catalogue,
    ) {
        self.lit = 0.0;
        self.flows.clear();
        if self.electricity.is_none() {
            return;
        }
        let rate: f32 = catalogue
            .needs()
            .iter()
            .filter_map(|need| need.electric)
            .sum();
        let mut buyers = std::collections::BTreeMap::<u32, f64>::new();
        if rate > 0.0 {
            for (province, people) in population.iter() {
                // Some peoples will have no electricity in their homes whatever it costs.
                let refusing = f64::from(self.appetites.home_power_refused(province));
                let wired =
                    (people as f64 - self.homesteaders_in(province)).max(0.0) * (1.0 - refusing);
                if wired > 0.0 {
                    *demand.entry(province).or_default() += wired as f32 * rate;
                    buyers.insert(province, wired);
                }
            }
        }
        // What each province's substations let through: a level of substation passes a
        // fixed amount, and a short-staffed one passes a short-staffed amount.
        let mut capacity = std::collections::BTreeMap::<u32, f32>::new();
        if let Some(grid) = catalogue.power_grid() {
            for operation in operations
                .iter()
                .filter(|operation| operation.building == Building::Substation)
            {
                let working = operation.count as f32 * self.share_of(operation, catalogue);
                *capacity.entry(operation.province).or_default() += working * grid.per_level;
            }
        }
        let routed = crate::grid::route(&supply, &demand, &capacity, &self.links);
        for province in routed.sent.keys().chain(routed.received.keys()) {
            self.flows.insert(
                *province,
                (routed.sent_by(*province), routed.received_by(*province)),
            );
        }
        let provinces: std::collections::BTreeSet<u32> = supply
            .keys()
            .chain(demand.keys())
            .chain(self.flows.keys())
            .copied()
            .collect();
        let mut lit = 0.0_f64;
        for province in provinces {
            let wanted = demand.get(&province).copied().unwrap_or(0.0);
            // What it made, less what it sent away, plus what came in.
            let made = routed.available(province, supply.get(&province).copied().unwrap_or(0.0));
            let quote = self.power.entry(province).or_default();
            quote.supply = made;
            quote.demand = wanted;
            if let Some(wired) = buyers.get(&province) {
                let served = if wanted > 0.0 {
                    (made / wanted).min(1.0)
                } else {
                    1.0
                };
                lit += wired * f64::from(served);
            }
        }
        let people = population.total() as f64;
        if people > 0.0 {
            self.lit = (lit / people).clamp(0.0, 1.0) as f32;
        }
    }

    /// Puts down who needs a home in each province, and what a home cost them: everyone but those who build their
    /// own on a homestead.
    fn settle_homes(&mut self, population: &Population, catalogue: &Catalogue) {
        self.rent = 0.0;
        let rate = catalogue
            .income()
            .map_or(0.0, |income| income.housing_per_capita);
        if self.housing.is_none() || rate <= 0.0 {
            return;
        }
        let value = self
            .housing
            .map_or(EQUILIBRIUM_PRICE, |good| catalogue.base_value(good));
        let (mut paid, mut housed) = (0.0_f64, 0.0_f64);
        for (province, people) in population.iter() {
            let wanting = (people as f64 - self.homesteaders_in(province)).max(0.0);
            if wanting <= 0.0 {
                continue;
            }
            let quote = self.homes.entry(province).or_default();
            quote.demand = wanting as f32 * rate;
            let price = if quote.price > 0.0 {
                quote.price
            } else {
                value
            };
            paid += f64::from(quote.supply.min(quote.demand) * price);
            housed += wanting;
        }
        if housed > 0.0 {
            self.rent = (paid / housed) as f32;
        }
    }

    /// What this good is worth in this province, as recorded: zero if it has never
    /// traded there. Everything is the country's price except electricity, which is
    /// the province's own.
    fn price_in(&self, good: GoodId, province: u32) -> Option<f32> {
        if self.electricity == Some(good) {
            return Some(self.power.get(&province).map_or(0.0, |quote| quote.price));
        }
        if self.housing == Some(good) {
            return Some(self.homes.get(&province).map_or(0.0, |quote| quote.price));
        }
        if self.splits.contains_key(&good) {
            return Some(self.input_quote(good).price);
        }
        self.quotes
            .get(good.index())
            .map(|quote| quote.price * (1.0 + self.delivery.charge(good, province)))
    }

    /// How much of what it could haul a freight depot does, and all of it for any other building.
    fn output_share(&self, operation: &Operation, catalogue: &Catalogue) -> f32 {
        if operation.building != Building::FreightDepot {
            return 1.0;
        }
        catalogue
            .recipe_for(Building::FreightDepot, operation.product)
            .map_or(1.0, |recipe| self.hauling_share(recipe))
    }

    /// How much of what they could haul depots run this way do. Their fuel or feed sets the pace, and vehicles that
    /// cannot be replaced cost a little more: a fleet wears out, it does not stop.
    pub(crate) fn hauling_share(&self, recipe: &crate::economy::Recipe) -> f32 {
        let supplied = |good: GoodId| {
            if self.input_quote(good).traded() {
                self.supplied(good)
            } else {
                1.0
            }
        };
        // Electric vehicles draw on the grid where they stand, which the grid sees to.
        let fuel = if recipe.also.is_empty() {
            1.0
        } else {
            recipe
                .also
                .iter()
                .map(|&(good, _)| supplied(good))
                .sum::<f32>()
                / recipe.also.len() as f32
        };
        fuel.max(LEAST_HAULING) * (1.0 - WORN + WORN * supplied(recipe.input))
    }

    /// The share of last week's hauling that freight depots did; the rest was carried by hand. All of it, where
    /// there was nothing to haul or the catalogue has no freight.
    pub fn freight_served(&self, catalogue: &Catalogue) -> f32 {
        catalogue
            .freight()
            .and_then(|good| self.quotes.get(good.index()))
            .filter(|quote| quote.demand > 0.0)
            .map_or(1.0, |quote| (quote.supply / quote.demand).clamp(0.0, 1.0))
    }

    /// What carrying costs this week against what it ordinarily does: what depots charge for the share they haul,
    /// and several times that for what people carry themselves. Goods always get there.
    fn carrying_rate(&self, catalogue: &Catalogue) -> f32 {
        let served = self.freight_served(catalogue);
        let price = catalogue
            .freight()
            .and_then(|good| self.quotes.get(good.index()))
            .map_or(0.0, |quote| quote.price);
        let asked = if price > 0.0 {
            let value = catalogue
                .freight()
                .map_or(EQUILIBRIUM_PRICE, |good| catalogue.base_value(good));
            (price / value).clamp(CHEAPEST_HAULING, DEAREST_HAULING)
        } else {
            1.0
        };
        served * asked + (1.0 - served) * BY_HAND
    }

    /// What there is to haul: every good made and wanted, as far as it has to come.
    fn set_freight_demand(&mut self, catalogue: &Catalogue) {
        let Some(freight) = catalogue.freight() else {
            return;
        };
        let hauls: f32 = self
            .quotes
            .iter()
            .enumerate()
            .map(|(index, quote)| (GoodId(index as u16), quote))
            .filter(|(good, _)| catalogue.get(*good).is_some_and(|good| good.is_traded()))
            .map(|(good, quote)| quote.demand.min(quote.supply) * self.delivery.mean_km(good))
            .sum::<f32>()
            / HAUL_UNIT_KM;
        if let Some(quote) = self.quotes.get_mut(freight.index()) {
            quote.demand = hauls;
        }
    }

    /// Works out what delivery costs this week, from where each good is made and where the people are.
    fn update_delivery(&mut self, operations: &[Operation], population: &Population) {
        if !self.delivery.mapped() {
            return;
        }
        let mut makers = Vec::new();
        for operation in operations.iter().filter(|op| op.province != NATIONAL) {
            // A depot's freight is the carrying itself.
            if operation.building == Building::FreightDepot {
                continue;
            }
            for &(good, amount) in &operation.outputs {
                // Electricity and homes are priced province by province on their own.
                if amount > 0.0 && self.electricity != Some(good) && self.housing != Some(good) {
                    makers.push((good, operation.province));
                }
            }
        }
        let people = population
            .iter()
            .map(|(province, people)| (province, people as f64));
        self.delivery.update(people, makers);
    }

    /// Like [`Self::price_or_assumed`], for a workplace in `province`.
    fn price_or_assumed_in(&self, good: GoodId, province: u32) -> f32 {
        match self.price_in(good, province) {
            Some(price) if price > 0.0 => price,
            _ => self.value_of(good),
        }
    }

    /// Whether a flour, bread or cloth has never been made or sold in this market: it is not an option for a
    /// household until it is (`Catalogue::is_made_to_order`). Once made it stays one, so a mill that stops does
    /// not make the demand for its flour vanish with it.
    fn not_yet_made(&self, good: GoodId, catalogue: &Catalogue) -> bool {
        catalogue.is_made_to_order(good)
            && !self.made.contains(&good)
            && self
                .quotes
                .get(good.index())
                .is_none_or(|quote| quote.supply <= 0.0)
    }

    /// A good's price, or what things cost where it has none.
    ///
    /// A good with no price yet is not free, it is unknown, and weighting it as
    /// free would pile the entire need onto whatever nobody has traded — every
    /// good at once, in the first week of every campaign. An unknown thing is
    /// assumed to cost what it is worth.
    fn price_or_assumed(&self, good: GoodId) -> f32 {
        let price = self
            .quotes
            .get(good.index())
            .map_or(0.0, |quote| quote.price * (1.0 + self.delivery.mean(good)));
        if price > 0.0 {
            price
        } else {
            self.value_of(good)
        }
    }

    /// What a good is worth when as much is offered as wanted ([`Catalogue::base_value`]), as of the last week
    /// worked out.
    fn value_of(&self, good: GoodId) -> f32 {
        self.values
            .get(good.index())
            .copied()
            .unwrap_or(EQUILIBRIUM_PRICE)
    }

    /// What `people` would buy to eat, in units of each good.
    ///
    /// People do not want "food", they want energy, and the carbohydrate,
    /// protein, fat and fibre it comes in. So each nutrient is bought on its own,
    /// in that order, from the goods that are mostly made of it, and what a
    /// purchase brings along counts towards the nutrients still to come: the
    /// grain that supplies the carbohydrate also supplies some protein, and the
    /// protein bought afterwards is only what was still missing.
    ///
    /// Within a nutrient, demand splits across its goods in proportion to what a
    /// point of that nutrient costs, which is the substitution rule again, and
    /// then by how far up the price ladder a food stands: a good that is dear next
    /// to the cheapest staple in this country is in the diet only if `reach` goes
    /// that far, which is for the caller to decide from what the class can pay.
    /// Nothing here says which goods are staples. Rice
    /// is bread in a country that grows it and a luxury in one that does not, and
    /// the same code writes both.
    ///
    /// Oil is bought as fat and as nothing else, so a country can never live on
    /// it: it answers the fat a body wants and none of the energy and protein the
    /// rest is for.
    fn food_plan(&self, people: f32, reach: Tier, catalogue: &Catalogue) -> Vec<f32> {
        let mut wanted = vec![0.0_f32; catalogue.len()];
        let Some(diet) = catalogue.diet().copied() else {
            return wanted;
        };
        let energy = diet.calories_per_capita * people;
        if energy <= 0.0 {
            return wanted;
        }
        let reference = self.cheapest_staple(catalogue);
        // What a good must be made of, as a share, to be bought for a nutrient.
        const THRESHOLD: [f32; 4] = [0.5, 0.3, 0.4, 0.10];

        let mut brought = [0.0_f32; 4];
        for nutrient in Nutrient::ALL {
            let need =
                (energy * diet.target[nutrient.index()] - brought[nutrient.index()]).max(0.0);
            if need <= 0.0 {
                continue;
            }
            let candidates: Vec<(GoodId, crate::economy::Food, f32)> = catalogue
                .goods()
                .iter()
                .filter_map(|good| {
                    let food = good.food?;
                    if food.share[nutrient.index()] < THRESHOLD[nutrient.index()] {
                        return None;
                    }
                    // A bread nobody bakes is not on the table.
                    if self.not_yet_made(good.id, catalogue) {
                        return None;
                    }
                    let price = self.price_or_assumed(good.id);
                    let tier = reference.map_or(Tier::Staple, |reference| {
                        Tier::of(price / food.calories / reference)
                    });
                    // A food the class cannot reach is not in its diet at all.
                    let appetite = if tier.rank() <= reach.rank() {
                        1.0
                    } else {
                        0.0
                    };
                    // The reciprocal of what a point of this nutrient costs here.
                    let weight = appetite * food.points(nutrient) / price;
                    Some((good.id, food, weight))
                })
                .collect();
            let total: f32 = candidates.iter().map(|(_, _, weight)| weight).sum();
            if total <= 0.0 {
                continue;
            }
            for (good, food, weight) in candidates {
                let points = need * weight / total;
                let units = points / food.points(nutrient).max(0.0001);
                wanted[good.index()] += units;
                for other in Nutrient::ALL {
                    brought[other.index()] += units * food.points(other);
                }
            }
        }
        // The purchases overlap, because grain brings fat and meat brings both;
        // buying every nutrient in full would feed people more than once.
        let eaten: f32 = catalogue
            .goods()
            .iter()
            .filter_map(|good| {
                good.food
                    .map(|food| wanted[good.id.index()] * food.calories)
            })
            .sum();
        let scale = if eaten > energy { energy / eaten } else { 1.0 };
        for units in &mut wanted {
            *units *= scale;
        }
        wanted
    }

    /// Turns the week's shortages back into what each class actually ate.
    ///
    /// A good that was wanted by more than there was is shared out richest class
    /// first, so a shortage is felt at the bottom: the poor are the first to go
    /// hungry and the last to be fed again. Then each class that is still short of
    /// energy makes it up from anything real that is left over. What that adds up
    /// to — the energy, and what it was made of — says how fed the class was and
    /// what its diet lacked. This is the measurement; what a country does about
    /// hunger is for the rest of the game.
    ///
    /// `plans` must be richest first.
    fn measure_nutrition(&mut self, plans: &[Plan], catalogue: &Catalogue) -> Vec<Nutrition> {
        let Some(diet) = catalogue.diet().copied() else {
            self.nutrition = Nutrition::default();
            return vec![Nutrition::default(); plans.len()];
        };
        let goods = catalogue.len();
        // How much of each good is left for the food plans after everyone else
        // with a claim on it has taken a proportional share (a press wanting
        // olives, a family wanting lamp oil).
        let mut pool = vec![0.0_f32; goods];
        for (index, left) in pool.iter_mut().enumerate() {
            let quote = self.quotes.get(index).copied().unwrap_or_default();
            let food_total: f32 = plans
                .iter()
                .map(|plan| plan.food.get(index).copied().unwrap_or(0.0))
                .sum();
            if food_total <= 0.0 || quote.demand <= 0.0 {
                continue;
            }
            *left = (quote.available() * (food_total / quote.demand)).min(food_total);
        }
        // What nobody asked for is also on the table. A class short of energy may
        // take from the one pool as well as from the other, and since classes are
        // taken richest first, it is the rich who are fed from what the poor were
        // counting on when there is not enough for both.
        for (index, left) in pool.iter_mut().enumerate() {
            let quote = self.quotes.get(index).copied().unwrap_or_default();
            *left += (quote.available() - quote.demand).max(0.0);
        }

        let mut results = Vec::with_capacity(plans.len());
        for plan in plans {
            let energy = diet.calories_per_capita * plan.headcount as f32;
            if energy <= 0.0 {
                results.push(Nutrition::default());
                continue;
            }
            if plan.self_fed {
                // They eat what they grow. Counted as fed, with a whole diet.
                results.push(Nutrition {
                    energy: 1.0,
                    cover: [1.0; 4],
                    measured: true,
                });
                continue;
            }
            let mut eaten = [0.0_f32; 4];
            for good in catalogue.goods() {
                let Some(food) = good.food else {
                    continue;
                };
                let index = good.id.index();
                let wanted = plan.food.get(index).copied().unwrap_or(0.0);
                if wanted <= 0.0 {
                    continue;
                }
                let got = wanted.min(pool[index]);
                pool[index] -= got;
                for nutrient in Nutrient::ALL {
                    eaten[nutrient.index()] += got * food.points(nutrient);
                }
            }
            // A people short of energy do not sit hungry beside a full granary
            // because they would rather have had meat. What the plan could not
            // buy it makes up from anything real that is left over, cheapest
            // energy first, and goes short of the nutrients that food lacks —
            // but only if they can pay for it. Oil and the other additives do
            // not count: nobody dines on lard.
            let mut total: f32 = eaten.iter().sum();
            let mut purse = if plan.budget.is_finite() {
                // Whatever the plan left unspent.
                (plan.set_aside - plan.income * plan.savings * plan.headcount as f32).max(0.0)
            } else {
                f32::INFINITY
            };
            if total < energy {
                let mut spare: Vec<(f32, usize, crate::economy::Food)> = catalogue
                    .goods()
                    .iter()
                    .filter_map(|good| {
                        let food = good.food?;
                        let real = food.share[Nutrient::Carbs.index()] >= 0.3
                            || food.share[Nutrient::Protein.index()] >= 0.3;
                        if !real || pool[good.id.index()] <= 0.0 {
                            return None;
                        }
                        let per_calorie = self.price_or_assumed(good.id) / food.calories;
                        Some((per_calorie, good.id.index(), food))
                    })
                    .collect();
                spare.sort_by(|a, b| a.0.total_cmp(&b.0));
                for (per_calorie, index, food) in spare {
                    let missing = energy - total;
                    if missing <= 0.0 || purse <= 0.0 {
                        break;
                    }
                    let price = per_calorie * food.calories;
                    let units = (missing / food.calories)
                        .min(pool[index])
                        .min(purse / price.max(f32::EPSILON));
                    pool[index] -= units;
                    purse -= units * price;
                    for nutrient in Nutrient::ALL {
                        eaten[nutrient.index()] += units * food.points(nutrient);
                    }
                    total += units * food.calories;
                }
            }
            let mut cover = [0.0_f32; 4];
            if total > 0.0 {
                for nutrient in Nutrient::ALL {
                    let share = eaten[nutrient.index()] / total;
                    let minimum = diet.minimum[nutrient.index()];
                    cover[nutrient.index()] = if minimum <= 0.0 {
                        1.0
                    } else {
                        (share / minimum).min(1.0)
                    };
                }
            }
            results.push(Nutrition {
                energy: (total / energy).min(1.0),
                cover,
                measured: true,
            });
        }

        // The country as a whole: each class counts by its numbers.
        let people: f64 = plans.iter().map(|plan| plan.headcount).sum();
        let mut whole = Nutrition::default();
        if people > 0.0 {
            whole.measured = true;
            for (plan, nutrition) in plans.iter().zip(&results) {
                let weight = (plan.headcount / people) as f32;
                whole.energy += nutrition.energy * weight;
                for index in 0..4 {
                    whole.cover[index] += nutrition.cover[index] * weight;
                }
            }
        }
        self.nutrition = whole;
        results
    }

    /// Grows the table to the catalogue.
    ///
    /// A good added since the save was written starts at zero like everything
    /// else, which is exactly right: nobody has traded it here either.
    fn fit(&mut self, catalogue: &Catalogue) {
        if self.quotes.len() < catalogue.len() {
            self.quotes.resize(catalogue.len(), Quote::default());
        }
        self.electricity = catalogue.electricity();
        self.housing = catalogue.housing();
        self.values = catalogue
            .goods()
            .iter()
            .map(|good| catalogue.base_value(good.id))
            .collect();
        self.essential = catalogue
            .recipes()
            .iter()
            .flat_map(|recipe| {
                std::iter::once(recipe.input)
                    .chain(recipe.also.iter().map(|&(good, _)| good))
                    .chain(recipe.energy.map(|(fuel, _)| fuel))
                    .chain(recipe.fuels.iter().copied())
                    .map(|good| (recipe.building, good))
            })
            .collect();
        self.splits = catalogue
            .goods()
            .iter()
            .filter(|good| catalogue.is_hidden(good.id))
            .map(|good| (good.id, catalogue.split_of(good.id).to_vec()))
            .filter(|(_, kinds)| !kinds.is_empty())
            .collect();
    }
}

/// Builds the week's work for one country from what it has standing.
///
/// This is the join between the ledger, which knows what is built and what it
/// is set to, and the catalogue, which knows what that means. Buildings of the
/// same kind and specialisation are summed across the whole country, because
/// the market is national: a wheat field in Kansas and one in Ohio are the same
/// line on the same ledger.
pub fn operations(
    industry: &crate::industry::IndustryLedger,
    owner: crate::country::CountryTag,
    catalogue: &Catalogue,
) -> Vec<Operation> {
    operations_with_stocks(
        industry,
        owner,
        catalogue,
        &crate::stock::StockLedger::default(),
    )
}

/// What one building of this kind, set to this good and worked these ways (`modes` is the ledger's record: keys
/// comma separated, blank for the plain ways), makes and uses in a week and how many people it takes, as the
/// market sees it. `None` for a building that cannot be set to the good.
///
/// For those who have to compare ways of earning a living before building one, such as a country run by an AI.
pub fn unit_operation(
    catalogue: &Catalogue,
    building: Building,
    product: GoodId,
    modes: &str,
) -> Option<Operation> {
    use crate::country::CountryTag;
    use crate::industry::{IndustryLedger, Plot};
    catalogue.get(product)?.yield_from(building)?;
    let owner = CountryTag::new("AAA").ok()?;
    let plot = Plot {
        state: 0,
        province: 0,
        owner,
    };
    let mut ledger = IndustryLedger::default();
    ledger.place(plot, building, 1);
    ledger.assign(plot, building, product, 1);
    if !modes.is_empty() {
        ledger.set_mode(plot, building, product, Some(modes));
    }
    operations(&ledger, owner, catalogue).into_iter().next()
}

/// [`operations`], for a world where forests and game can be used up: a building on a
/// stock that has thinned makes less, and one on a stock that is gone makes nothing.
pub fn operations_with_stocks(
    industry: &crate::industry::IndustryLedger,
    owner: crate::country::CountryTag,
    catalogue: &Catalogue,
    stocks: &crate::stock::StockLedger,
) -> Vec<Operation> {
    operations_by_owner(industry, Some(owner), catalogue, stocks, false)
        .remove(&owner)
        .unwrap_or_default()
}

/// The workplaces of every country, or of `only` one, from a single pass over the buildings. The week asks for all
/// of them: going through the whole world's buildings once for each country is most of a week's work wasted.
///
/// With `countries_differ`, each country's buildings make as much as its workers and fields do
/// ([`Catalogue::productivity`]); without, every country works alike.
pub fn operations_by_owner(
    industry: &crate::industry::IndustryLedger,
    only: Option<crate::country::CountryTag>,
    catalogue: &Catalogue,
    stocks: &crate::stock::StockLedger,
    countries_differ: bool,
) -> std::collections::BTreeMap<crate::country::CountryTag, Vec<Operation>> {
    let wanted = |owner: crate::country::CountryTag| only.is_none_or(|only| only == owner);
    /// A week's output from one building, before yields and outputs are
    /// applied. One unit a week keeps the arithmetic legible; everything else
    /// in the economy is a multiple of it.
    const PER_BUILDING: f32 = crate::economy::OUTPUT_PER_BUILDING;
    /// Upkeep is quoted per year, and a week is a fifty-second of one.
    const WEEKS_PER_YEAR: f32 = 52.0;

    let mut operations: std::collections::BTreeMap<_, Vec<Operation>> = Default::default();
    // A school nobody has set to a level is a high school until they do.
    let default_school = catalogue
        .education()
        .and_then(|education| education.levels[crate::economy::Level::HighSchool.index()])
        .map(|schooling| schooling.good);
    // And a substation has only the one thing to do.
    let default_substation = catalogue.id_of(crate::economy::TRANSMISSION);
    // And so has a port: to be the one that carries trade.
    let default_port = catalogue.trade_capacity();
    let unset = industry
        .idle()
        .filter(|(plot, ..)| wanted(plot.owner))
        .filter_map(|(plot, building, count)| match building {
            Building::School => Some((plot, building, default_school?, count)),
            Building::Substation => Some((plot, building, default_substation?, count)),
            Building::Port => Some((plot, building, default_port?, count)),
            _ => None,
        });
    // A product's buildings can be in several groups worked different ways: three logging
    // camps on coal and one on oil. They are one workplace to the market, whose jobs,
    // output and inputs are the groups' added together.
    let assigned = industry
        .specialised()
        .filter(|(plot, ..)| wanted(plot.owner))
        .map(|(plot, building, product, _)| {
            (
                plot,
                building,
                product,
                industry.groups(plot, building, product),
            )
        });
    let idle = unset.map(|(plot, building, product, count)| {
        (plot, building, product, vec![(String::new(), count)])
    });
    for (plot, building, product, groups) in assigned.chain(idle) {
        let count: u32 = groups.iter().map(|(_, count)| count).sum();
        if count == 0 {
            continue;
        }
        let Some(good) = catalogue.get(product) else {
            continue;
        };
        let Some(yield_fraction) = good.yield_from(building) else {
            continue;
        };
        // What a stock that can be used up still has to give.
        let stock = if building.renews() && catalogue.regrowth(product).is_some() {
            stocks.yield_factor(plot.province, product)
        } else {
            1.0
        };
        let recipe = catalogue.recipe_for(building, product);
        let ability = if countries_differ {
            catalogue.productivity(plot.owner.as_str(), building, product)
        } else {
            1.0
        };

        let mut outputs: Vec<(GoodId, f32)> = Vec::new();
        let mut inputs: Vec<(GoodId, f32)> = Vec::new();
        let mut people = 0.0f32;
        let add = |lines: &mut Vec<(GoodId, f32)>, good: GoodId, amount: f32| match lines
            .iter_mut()
            .find(|(have, _)| *have == good)
        {
            Some((_, there)) => *there += amount,
            None => lines.push((good, amount)),
        };
        for (modes, group) in &groups {
            let group = *group;
            let scale =
                PER_BUILDING * building.output_share() * yield_fraction * ability * group as f32;
            // The way this group of buildings is worked: on each choice the building has,
            // the plain way unless somebody chose a better one. The choices stack: a
            // lumber camp's tool and its method of harvest both change what it makes.
            let working = catalogue.working_modes(building, product, Some(modes.as_str()));
            let throughput: f32 = working.iter().map(|mode| mode.output).product();
            let jobs: f32 = working.iter().map(|mode| mode.jobs).product();
            people += jobs * group as f32;

            // A school teaches rather than makes: it has jobs and students, and sells
            // nothing.
            if !matches!(building, Building::School | Building::Substation) {
                for output in catalogue.outputs_of(product, building) {
                    // A way of working may give up one of the usual outputs for something else.
                    if working.iter().any(|mode| mode.drops.contains(&output.good)) {
                        continue;
                    }
                    let amount = output.amount * scale * throughput * stock;
                    add(&mut outputs, output.good, amount);
                    // A herd in the home of a protected cheese gives marked milk for it besides.
                    if is_milk(catalogue, output.good) {
                        for &mark in industry.marks_in(plot.province) {
                            if catalogue
                                .protected()
                                .iter()
                                .any(|row| row.mark == mark && row.herd == product)
                            {
                                add(&mut outputs, mark, amount);
                            }
                        }
                    }
                }
            }
            if let Some(recipe) = recipe {
                // A recipe says how much output comes off a unit of input, so the
                // input needed for this much output is the other way up. More made
                // takes more of what it is made from.
                let made = scale * throughput;
                add(&mut inputs, recipe.input, made / recipe.per_unit.max(0.001));
                for &(good, per_unit) in &recipe.also {
                    add(&mut inputs, good, made / per_unit.max(0.001));
                }
                if let Some(mark) = recipe.mark {
                    add(&mut inputs, mark, made / recipe.per_unit.max(0.001));
                }
                // Fuel burned against it, per unit made.
                if let Some((fuel, per_unit)) = catalogue.fuel_for(recipe, &working) {
                    add(&mut inputs, fuel, made * per_unit);
                }
            }
            // What the way of working itself uses and gives besides: the carts' iron,
            // the shovel's coal, the gas that comes up with the coal.
            for mode in &working {
                for &(good, amount) in &mode.inputs {
                    add(
                        &mut inputs,
                        good,
                        amount * building.output_share() * ability * group as f32,
                    );
                }
                for &(good, amount) in &mode.outputs {
                    add(
                        &mut outputs,
                        good,
                        amount * building.output_share() * ability * group as f32 * stock,
                    );
                }
            }
        }
        let overhead = catalogue.upkeep(building).0 as f32 * count as f32 / WEEKS_PER_YEAR;

        operations.entry(plot.owner).or_default().push(Operation {
            province: plot.province,
            building,
            product,
            count,
            outputs,
            inputs,
            overhead,
            // The people the groups need, over the buildings they are in: the same jobs
            // as the groups have, taken together.
            jobs_scale: people / count as f32,
        });
    }
    operations
}

/// Whether a good is milk, or one of the kinds milk is sold as when goods are expanded.
fn is_milk(catalogue: &Catalogue, good: GoodId) -> bool {
    catalogue
        .id_of("milk")
        .is_some_and(|milk| good == milk || catalogue.split_of(milk).contains(&good))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::economy::GoodId;

    /// A two-good catalogue: olives, and the oil pressed from them.
    fn catalogue() -> Catalogue {
        let directory = std::env::temp_dir().join(format!(
            "moc-market-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let economy = directory.join(crate::economy::ECONOMY_DIRECTORY);
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&economy).unwrap();
        std::fs::write(
            economy.join(crate::economy::GOODS_FILE),
            "key,name,category,description,from_year,until_year\n\
             olives,Olives,oil_crop,Fruit\n\
             olive_oil,Olive Oil,oil,Pressed\n\
             meat,Meat,product,Food\n\
             cattle,Cattle,livestock,Herd\n\
             pigs,Pigs,livestock,Pen\n",
        )
        .unwrap();
        std::fs::write(
            economy.join(crate::economy::EXTRACTION_FILE),
            "good,building,yield,requires\nolives,field,1.0,\ncattle,pasture,1.0,\npigs,pasture,1.0,\n",
        )
        .unwrap();
        let mut prices = String::from("building,cost,upkeep,requires\n");
        for building in Building::ALL {
            prices.push_str(&format!("{},100,52,\n", building.key()));
        }
        std::fs::write(economy.join(crate::economy::BUILDINGS_FILE), prices).unwrap();
        std::fs::write(
            economy.join(crate::economy::RECIPES_FILE),
            "building,output,input,per_unit,requires\noil_press,olive_oil,olives,0.2,\n",
        )
        .unwrap();
        std::fs::write(
            economy.join(crate::economy::OUTPUTS_FILE),
            "source,building,good,amount\ncattle,,meat,1.0\npigs,,meat,1.0\n",
        )
        .unwrap();
        std::fs::write(
            economy.join(crate::economy::NEEDS_FILE),
            "need,per_capita,goods\nfood,0.001,meat olives\n",
        )
        .unwrap();
        let catalogue = Catalogue::load(&directory).unwrap();
        let _ = std::fs::remove_dir_all(&directory);
        catalogue
    }

    fn good(catalogue: &Catalogue, key: &str) -> GoodId {
        catalogue.id_of(key).unwrap()
    }

    /// A field of olives, produced directly with no inputs.
    fn grove(catalogue: &Catalogue, count: u32) -> Operation {
        Operation {
            province: 0,
            building: Building::Field,
            product: good(catalogue, "olives"),
            count,
            outputs: vec![(good(catalogue, "olives"), count as f32)],
            inputs: Vec::new(),
            overhead: 0.0,
            jobs_scale: 1.0,
        }
    }

    /// A press turning five olives into one oil.
    fn press(catalogue: &Catalogue, count: u32) -> Operation {
        Operation {
            province: 0,
            building: Building::OilPress,
            product: good(catalogue, "olive_oil"),
            count,
            outputs: vec![(good(catalogue, "olive_oil"), count as f32)],
            inputs: vec![(good(catalogue, "olives"), count as f32 * 5.0)],
            overhead: 0.0,
            jobs_scale: 1.0,
        }
    }

    #[test]
    fn a_home_nobody_works_in_still_earns_rent_for_whoever_owns_it() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let catalogue = Catalogue::load(&assets).unwrap();
        let housing = good(&catalogue, "housing");
        let homes = Operation {
            province: 0,
            building: Building::Housing,
            product: housing,
            count: 10,
            outputs: vec![(housing, 10.0)],
            inputs: Vec::new(),
            overhead: 0.0,
            jobs_scale: 1.0,
        };
        let mut market = Market::default();
        market.taxes = crate::tax::Taxes::default();
        market.resolve(&[homes], 100_000, &catalogue, &|_| false, None);
        let rent: f64 = market
            .raised()
            .sources
            .iter()
            .filter(|source| source.building == Building::Housing)
            .map(|source| source.gross)
            .sum();
        assert!(rent > 0.0, "the landlord was paid nothing");
    }

    #[test]
    fn what_is_produced_shows_up_as_supply() {
        let catalogue = catalogue();
        let mut market = Market::default();
        market.resolve(&[grove(&catalogue, 3)], 0, &catalogue, &|_| false, None);
        assert_eq!(market.quote(good(&catalogue, "olives")).supply, 3.0);
    }

    #[test]
    fn more_buildings_produce_more() {
        // The user's own example, in the simplest terms: two hunting posts put
        // in a certain amount and three put in more.
        let catalogue = catalogue();
        let mut two = Market::default();
        two.resolve(&[grove(&catalogue, 2)], 0, &catalogue, &|_| false, None);
        let mut three = Market::default();
        three.resolve(&[grove(&catalogue, 3)], 0, &catalogue, &|_| false, None);
        assert!(
            three.quote(good(&catalogue, "olives")).supply
                > two.quote(good(&catalogue, "olives")).supply
        );
    }

    #[test]
    fn a_press_consumes_its_input_and_makes_its_output() {
        let catalogue = catalogue();
        let mut market = Market::default();
        market.resolve(
            &[grove(&catalogue, 20), press(&catalogue, 1)],
            0,
            &catalogue,
            &|_| false,
            None,
        );
        let olives = market.quote(good(&catalogue, "olives"));
        let oil = market.quote(good(&catalogue, "olive_oil"));
        assert_eq!(olives.supply, 20.0);
        assert_eq!(olives.demand, 5.0, "the press eats five to make one");
        assert_eq!(oil.supply, 1.0);
    }

    #[test]
    fn a_good_nobody_has_touched_is_worth_nothing() {
        // The design's own starting point: a price is something a market does,
        // not something a good has.
        let catalogue = catalogue();
        let market = Market::default();
        let quote = market.quote(good(&catalogue, "olive_oil"));
        assert_eq!(quote.price, 0.0);
        assert!(!quote.traded());
    }

    #[test]
    fn a_hundred_olives_nobody_wants_are_nearly_free() {
        // And the same hundred in a country that lives on them are dear. The
        // two halves of the user's example, and nothing anywhere says what an
        // olive is worth.
        let catalogue = catalogue();
        let olives = good(&catalogue, "olives");

        let mut unwanted = Market::default();
        for _ in 0..12 {
            unwanted.resolve(&[grove(&catalogue, 100)], 0, &catalogue, &|_| false, None);
        }

        let mut wanted = Market::default();
        for _ in 0..12 {
            // A hundred olives against a population that eats a great many.
            wanted.resolve(
                &[grove(&catalogue, 100)],
                4_000_000,
                &catalogue,
                &|_| false,
                None,
            );
        }

        let cheap = unwanted.quote(olives).price;
        let dear = wanted.quote(olives).price;
        assert!(cheap > 0.0, "they were traded, so they have a price");
        assert!(
            dear > cheap * 5.0,
            "the same harvest should be worth far more where it is wanted: \
             {cheap} against {dear}"
        );
    }

    #[test]
    fn scarcity_is_the_whole_of_the_price() {
        let catalogue = catalogue();
        let olives = good(&catalogue, "olives");

        // Wanted and unsupplied: the ceiling.
        let mut short = Market::default();
        for _ in 0..20 {
            short.resolve(&[press(&catalogue, 1)], 0, &catalogue, &|_| false, None);
        }
        // Supplied and unwanted: the floor.
        let mut glut = Market::default();
        for _ in 0..20 {
            glut.resolve(&[grove(&catalogue, 500)], 0, &catalogue, &|_| false, None);
        }
        // Ten times the floor to the ceiling in price, for a hundred times in scarcity.
        assert!(short.quote(olives).price > glut.quote(olives).price * 9.9);
        assert!(glut.quote(olives).price >= EQUILIBRIUM_PRICE * MIN_SCARCITY - 0.001);
        assert!(short.quote(olives).price <= EQUILIBRIUM_PRICE * MAX_SCARCITY + 0.001);
    }

    #[test]
    fn a_price_never_leaves_its_bounds() {
        let catalogue = catalogue();
        let olives = good(&catalogue, "olives");
        let mut market = Market::default();
        for _ in 0..200 {
            market.resolve(&[press(&catalogue, 40)], 0, &catalogue, &|_| false, None);
        }
        let price = market.quote(olives).price;
        assert!(
            price <= EQUILIBRIUM_PRICE * MAX_SCARCITY + 0.001,
            "a shortage must not run away: {price}"
        );
        assert!(price >= EQUILIBRIUM_PRICE * MIN_SCARCITY - 0.001);
    }

    #[test]
    fn a_press_stops_when_its_input_costs_more_than_its_output() {
        // The design's own case. A press that cannot buy olives is not a press
        // running at a loss; it is a press standing still.
        let catalogue = catalogue();
        let mut market = Market::default();
        // Nothing grows olives, so their price climbs week on week until the
        // five it takes to make one oil are worth more than the oil.
        let mut stopped = false;
        for _ in 0..40 {
            market.resolve(&[press(&catalogue, 1)], 0, &catalogue, &|_| false, None);
            if !market.idle().is_empty() {
                stopped = true;
                break;
            }
        }
        assert!(stopped, "the press should have given up");
        let idled = market.idle()[0];
        assert_eq!(idled.building, Building::OilPress);
        assert_eq!(idled.product, good(&catalogue, "olive_oil"));
        // And having stopped, it stops asking for olives too.
        assert_eq!(market.quote(good(&catalogue, "olives")).demand, 0.0);
    }

    #[test]
    fn people_want_things_whether_or_not_anyone_makes_them() {
        let catalogue = catalogue();
        let mut market = Market::default();
        market.resolve(&[], 1_000_000, &catalogue, &|_| false, None);
        let food = market.quote(good(&catalogue, "meat"));
        assert!(food.demand > 0.0, "a million people have to eat");
        assert_eq!(food.supply, 0.0);
        assert!(food.shortfall() > 0.9, "and nothing is feeding them");
    }

    #[test]
    fn demand_moves_off_a_good_whose_price_runs_away() {
        // The substitution the design asks for: when venison gets dear, people
        // do not pay double for venison, they eat something else.
        let catalogue = catalogue();
        let meat = good(&catalogue, "meat");
        let olives = good(&catalogue, "olives");

        let mut market = Market::default();
        // One week with both at base, to see the even split.
        market.resolve(&[], 1_000_000, &catalogue, &|_| false, None);
        let even = market.quote(meat).demand;

        // Now flood the market with olives so they get cheap, and starve it of
        // meat so meat gets dear.
        for _ in 0..12 {
            market.resolve(
                &[grove(&catalogue, 4_000)],
                1_000_000,
                &catalogue,
                &|_| false,
                None,
            );
        }
        let after = market.quote(meat).demand;
        assert!(
            after < even,
            "demand for the dear good should fall: {even} then {after}"
        );
        assert!(
            market.quote(olives).demand > market.quote(meat).demand,
            "and move to the cheap one"
        );
    }

    #[test]
    fn a_market_that_has_never_run_has_no_prices_at_all() {
        let catalogue = catalogue();
        let market = Market::default();
        assert!(!market.has_run());
        for key in ["olives", "olive_oil", "meat"] {
            assert_eq!(market.quote(good(&catalogue, key)).price, 0.0);
        }
    }

    #[test]
    fn an_untried_industry_runs_once_to_find_out() {
        // The bootstrap. Nothing has a price until it is traded, so a press
        // that demanded a profit before its first week would never have one:
        // no price, no profit, nothing runs, no price. Somebody takes the first
        // olives to market.
        let catalogue = catalogue();
        let mut market = Market::default();
        market.resolve(&[press(&catalogue, 1)], 0, &catalogue, &|_| false, None);
        assert!(market.idle().is_empty(), "it should have tried");
        assert!(market.quote(good(&catalogue, "olive_oil")).supply > 0.0);
    }

    /// Ten meat, five of it beef and five pork, with `want` of it wanted by a people that will not take the pork
    /// (`share` of everyone) and the rest by everyone else, and nothing wanted by buildings.
    fn ten_meat(demand: f32, share: f32) -> (Market, GoodId) {
        let catalogue = catalogue();
        let (meat, cattle, pigs) = (
            good(&catalogue, "meat"),
            good(&catalogue, "cattle"),
            good(&catalogue, "pigs"),
        );
        let mut market = Market::default();
        market.fit(&catalogue);
        market.quotes[meat.index()] = Quote {
            supply: 10.0,
            demand,
            price: 10.0,
            unsold: 0.0,
        };
        market.sources.insert(
            meat,
            std::collections::BTreeMap::from([(cattle, 5.0), (pigs, 5.0)]),
        );
        market.appetites =
            crate::taste::Appetites::default().with_segments(vec![crate::taste::Segment {
                good: meat,
                group: crate::taste::Group::Culture("muslim".to_owned()),
                refused: vec![pigs],
                share,
            }]);
        market.ration_sources(&vec![0.0; catalogue.len()]);
        (market, meat)
    }

    #[test]
    fn what_a_people_is_fixed_on_is_bought_right_after_food_and_before_anything_else() {
        let catalogue = catalogue();
        // Meat is the food; olives are a basic need the people are fixed on; oil is what else is wanted.
        let (oil, meat, tallow) = (
            good(&catalogue, "olive_oil"),
            good(&catalogue, "meat"),
            good(&catalogue, "olives"),
        );
        let mut market = Market::default();
        market.fit(&catalogue);
        // Half the people are fixed on olives, which sit among the basic needs, and no one on anything else.
        market.appetites =
            crate::taste::Appetites::default().with_priority(tallow, 0.5, catalogue.len());
        let goods = catalogue.len();
        let mut stages = [
            vec![0.0; goods],
            vec![0.0; goods],
            vec![0.0; goods],
            vec![0.0; goods],
        ];
        stages[0][meat.index()] = 10.0;
        stages[2][tallow.index()] = 8.0;
        stages[3][oil.index()] = 4.0;
        market.apply_appetites(&mut stages, 100.0, &catalogue);
        assert!(
            (stages[1][tallow.index()] - 4.0).abs() < 1e-5,
            "half of it goes first"
        );
        assert!(
            (stages[2][tallow.index()] - 4.0).abs() < 1e-5,
            "and half stays where it was"
        );
        assert_eq!(stages[0][meat.index()], 10.0, "nothing else moves");
        assert_eq!(stages[3][oil.index()], 4.0);
    }

    #[test]
    fn a_people_that_will_not_take_the_pork_can_have_only_the_beef() {
        // Ten meat, five beef and five pork. Four fifths of the people will not take the pork, and between them
        // want eight: they can have five. The others want two and have all they want. Three of the ten could
        // not be sold, though three of what was wanted was not had.
        let (market, meat) = ten_meat(10.0, 0.8);
        let quote = market.quote(meat);
        assert!((quote.unsold - 3.0).abs() < 1e-5, "{quote:?}");
        assert!((quote.available() - 7.0).abs() < 1e-5);
    }

    #[test]
    fn nothing_is_left_over_when_those_who_can_take_it_all_take_it() {
        // Those who will not take the pork want three, which the beef covers; the pork goes to the others.
        let (market, meat) = ten_meat(10.0, 0.3);
        assert_eq!(market.quote(meat).unsold, 0.0);
        // And when too little is wanted for anyone to go short, it is only a glut.
        let (market, meat) = ten_meat(4.0, 0.8);
        assert_eq!(market.quote(meat).unsold, 0.0);
    }

    #[test]
    fn if_everyone_will_not_take_the_pork_the_pork_is_wasted() {
        let (market, meat) = ten_meat(10.0, 1.0);
        let quote = market.quote(meat);
        assert!((quote.unsold - 5.0).abs() < 1e-5, "{quote:?}");
        assert!((quote.available() - 5.0).abs() < 1e-5);
    }

    #[test]
    fn what_is_left_over_is_not_counted_when_the_price_moves() {
        let mut crowded = Quote {
            supply: 10.0,
            demand: 10.0,
            price: 10.0,
            unsold: 5.0,
        };
        let mut plain = Quote {
            unsold: 0.0,
            ..crowded
        };
        crowded.reprice(EQUILIBRIUM_PRICE);
        plain.reprice(EQUILIBRIUM_PRICE);
        assert!(crowded.price > plain.price, "{crowded:?} against {plain:?}");
    }

    #[test]
    fn twice_the_scarcity_is_the_square_root_of_two_in_price() {
        let double = price_at(10.0, 2.0);
        assert!((double - 10.0 * 2.0_f32.sqrt()).abs() < 0.001);
        assert_eq!(price_at(10.0, 100.0), price_at(10.0, MAX_SCARCITY));
    }

    #[test]
    fn only_what_sells_is_paid_for_and_what_is_not_spent_is_lent_on() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let catalogue = Catalogue::load(&assets).unwrap();
        let wheat = good(&catalogue, "wheat");
        // Far more wheat than a thousand people could eat.
        let fields = Operation {
            province: 0,
            building: Building::Field,
            product: wheat,
            count: 1_000,
            outputs: vec![(wheat, 10_000.0)],
            inputs: Vec::new(),
            overhead: 0.0,
            jobs_scale: 1.0,
        };
        let mut market = Market::default();
        let week = |market: &mut Market| {
            market.resolve(
                std::slice::from_ref(&fields),
                1_000,
                &catalogue,
                &|_| false,
                None,
            );
        };
        // The first week is worked on spec and paid in full, and what of it is saved or kept is lent on.
        week(&mut market);
        assert!(market.recycled > 0.0, "nothing was lent on");
        week(&mut market);
        let paid = market.added_by(&fields, 1.0);
        let offered = 10_000.0 * market.price_or_assumed_in(wheat, 0);
        assert!(paid < offered * 0.2, "paid {paid} for {offered} of wheat");
    }
}
