//! The countries nobody plays.
//!
//! Each runs its own economy the way a player does and through the same doors: it builds (and pays), sets what an
//! idle building makes, picks the ways its buildings are worked, and pulls down what loses money. There is nothing a
//! country's AI can do that the player cannot, and nothing it is let off: it pays the cost, needs the room, the
//! technology, the people, and construction labour like anybody else.
//!
//! What it wants is the most money. A country's income is a flat share of every wage and every profit (`docs/taxes.md`),
//! so what is worth having is whatever *adds* the most to the economy: what a building sells less what it uses, less
//! what its people could earn doing nothing at all. That is worked out the way the market works out whether a building
//! pays (`Market::value_added`) at the prices the country sees now, with one correction: a building that adds to the
//! supply of a good pushes its price down, so the price it is worth at is the middle of today's and the one it would
//! leave behind. A country that builds a hundred fields of the one crop everyone wants stops when it is no longer the
//! crop everyone wants.
//!
//! Once a week every country looks at a slice of its provinces (the rest in the weeks after), and does at most a few
//! things: that keeps two hundred countries from costing more than one.
//!
//! See `docs/country-ai.md`.

mod companies;

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use moc_core::market::{EQUILIBRIUM_PRICE, MAX_SCARCITY, MIN_SCARCITY, PULSE_DAYS};
use moc_core::{Building, CountryTag, GoodId, Market, Money, Operation, Plot, Quote};
use moc_map::ProvinceId;

use crate::session::{GameSession, GroupRef, SwitchTo};

/// What a country's AI builds. Everything that earns by making or digging something, and nothing a government
/// builds for its own sake: schools, public works, power and substations are a player's to decide.
const BUILDINGS: [Building; 32] = [
    Building::Field,
    Building::Pasture,
    Building::Fishery,
    Building::HuntingPost,
    Building::LumberCamp,
    Building::SurfaceMine,
    Building::Mineshaft,
    Building::BoreWell,
    Building::OilWell,
    Building::Quarry,
    Building::OilPress,
    Building::FlourMill,
    Building::FoodWorks,
    Building::Cannery,
    Building::Creamery,
    Building::FactoryCreamery,
    Building::Apiary,
    Building::CandleMaker,
    Building::Refinery,
    Building::LeavenWorks,
    Building::Bakery,
    Building::IndustrialBakery,
    Building::SpinningMill,
    Building::TextileMill,
    Building::Smelter,
    Building::Sawmill,
    Building::IndustrialMill,
    Building::Kiln,
    Building::PartsWorks,
    Building::VehiclePlant,
    Building::Housing,
    Building::DryDock,
];

/// How many of a country's provinces it looks at in a week.
const PROVINCES_PER_WEEK: usize = 60;
/// The most it starts building in a week.
const ORDERS_PER_WEEK: usize = 4;
/// The most of one kind in one order, so a price has the chance to answer before the next.
const MOST_PER_ORDER: u32 = 4;
/// Of what is in the treasury, the share it may lay out in a week.
const SPEND_SHARE: f64 = 0.2;
/// How many of the best things for a kind of building a country keeps in mind.
const RANKED_PER_BUILDING: usize = 40;
/// How many of those it tries in one province before settling.
const CANDIDATES_PER_PLACE: usize = 4;
/// A building is worth building if it pays for itself in this many weeks (a little under five years).
const PAYBACK_WEEKS: f32 = 250.0;
/// Sites under way in one holding, past which it waits for the works to catch up.
const SITES_AT_ONCE: usize = 24;
/// Weeks a building stands idle and unprofitable before it is pulled down: a year, so that no season's glut razes a
/// country's industry.
const WEEKS_BEFORE_DEMOLISHING: u32 = 52;
/// How much better a way of working has to be before it is changed to: a way that is no better is not worth the
/// churn.
const WORTH_CHANGING: f32 = 1.05;
/// The least of what it takes that a country will let a forest or a herd put back, in the ways it works them: it
/// does not take game and trees faster than they grow, which is what would end its income from them in the end.
const LEAST_PUT_BACK: f32 = 0.6;
/// Weeks a group is left as it is after its way of working has been changed, so that a price that swings does not make
/// the country swing with it.
const WEEKS_BETWEEN_CHANGES: u64 = 8;
/// What is left idle with nothing it can make, in the idle record, instead of a good.
const NOTHING: u16 = u16::MAX;

/// What an AI has done, for a country.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Tally {
    /// Buildings it has ordered.
    pub built: u32,
    /// Buildings it has set to something.
    pub set: u32,
    /// Ways of working it has changed.
    pub reworked: u32,
    /// Buildings it has pulled down.
    pub demolished: u32,
}

/// What the AIs remember between weeks. Not saved: a loaded game starts them fresh, which costs them nothing but the
/// count of weeks a building has stood idle.
#[derive(Default)]
pub struct AiMemory {
    /// The last day they ran on.
    day: u64,
    /// Where in its provinces each country is.
    cursor: HashMap<CountryTag, usize>,
    /// How many weeks running a building has been idle: by province, kind, and what it was set to.
    idle_weeks: HashMap<(u32, Building, u16), u32>,
    /// What one building of a kind set to a good and worked a way makes and uses. Rules, so kept for good.
    operations: HashMap<(Building, GoodId, String), Option<Arc<Operation>>>,
    /// What each has done.
    tally: HashMap<CountryTag, Tally>,
    /// How many times a group has had its way of working changed, by province, kind and what it is set to.
    switches: HashMap<(u32, Building, u16), (u32, u64)>,
    /// The last day the companies were looked at.
    company_day: u64,
    /// Where in its provinces each country's companies are.
    company_cursor: HashMap<CountryTag, usize>,
    /// The day each country last had a new company founded to fill a gap.
    company_founded: HashMap<CountryTag, u64>,
}

impl AiMemory {
    /// What a country's AI has done so far.
    pub fn tally(&self, tag: CountryTag) -> Tally {
        self.tally.get(&tag).copied().unwrap_or_default()
    }

    /// Every country's, for a report.
    pub fn tallies(&self) -> impl Iterator<Item = (CountryTag, Tally)> + '_ {
        self.tally.iter().map(|(tag, tally)| (*tag, *tally))
    }

    fn operation(
        &mut self,
        catalogue: &moc_core::Catalogue,
        building: Building,
        good: GoodId,
        modes: &str,
    ) -> Option<Arc<Operation>> {
        self.operations
            .entry((building, good, modes.to_owned()))
            .or_insert_with(|| {
                moc_core::market::unit_operation(catalogue, building, good, modes).map(Arc::new)
            })
            .clone()
    }
}

/// What is on the way to being made, of each good: in one province for a good that stays where it is made.
type Coming = HashMap<(Option<u32>, GoodId), f32>;

fn coming_key(
    catalogue: &moc_core::Catalogue,
    good: GoodId,
    province: u32,
) -> (Option<u32>, GoodId) {
    let local = catalogue.electricity() == Some(good) || catalogue.housing() == Some(good);
    (local.then_some(province), good)
}

/// A country's market as an AI reads it.
struct Prices<'a> {
    market: &'a Market,
    catalogue: &'a moc_core::Catalogue,
    /// What a person earns doing nothing at all, which is what a job has to beat.
    subsistence: f32,
    /// What a manager costs, as a multiple of that.
    manager_pay: f32,
    /// What is being built already, to be counted as supply.
    coming: Option<&'a Coming>,
}

impl Prices<'_> {
    fn coming_of(&self, good: GoodId, province: u32) -> f32 {
        let key = coming_key(self.catalogue, good, province);
        self.coming
            .and_then(|coming| coming.get(&key))
            .copied()
            .unwrap_or(0.0)
    }

    fn quote(&self, good: GoodId, province: u32) -> Quote {
        if self.catalogue.electricity() == Some(good) {
            self.market.power_quote(province)
        } else if self.catalogue.housing() == Some(good) {
            self.market.home_quote(province)
        } else {
            self.market.input_quote(good)
        }
    }

    /// What a good costs here now: its price, or the base price for something nobody has traded yet.
    fn price(&self, good: GoodId, province: u32) -> f32 {
        if self.coming_of(good, province) > 0.0 {
            return self.after(good, province, 0.0);
        }
        let quote = self.quote(good, province);
        if quote.price > 0.0 {
            quote.price
        } else {
            EQUILIBRIUM_PRICE
        }
    }

    /// What the price would be if this much more (or less) of a good were made.
    fn after(&self, good: GoodId, province: u32, change: f32) -> f32 {
        let quote = self.quote(good, province);
        if quote.price <= 0.0 {
            return EQUILIBRIUM_PRICE;
        }
        let supply = (quote.available() + self.coming_of(good, province) + change).max(0.0);
        let scarcity = if supply <= 0.0 {
            if quote.demand > 0.0 {
                MAX_SCARCITY
            } else {
                return quote.price;
            }
        } else {
            (quote.demand / supply).clamp(MIN_SCARCITY, MAX_SCARCITY)
        };
        EQUILIBRIUM_PRICE * scarcity
    }

    /// What one building of this kind adds in a week, over what its people could earn without it, when `count` of
    /// them are made or changed together. `replacing` is what the same buildings made before, if they are being
    /// changed rather than built.
    fn net(
        &self,
        operation: &Operation,
        province: u32,
        count: u32,
        replacing: Option<&Operation>,
    ) -> f32 {
        let count = count.max(1) as f32;
        let sold: f32 = operation
            .outputs
            .iter()
            .map(|(good, amount)| {
                let was: f32 = replacing.map_or(0.0, |before| {
                    before
                        .outputs
                        .iter()
                        .filter(|(made, _)| made == good)
                        .map(|(_, amount)| amount)
                        .sum()
                });
                let now = self.price(*good, province);
                let then = self.after(*good, province, (amount - was) * count);
                amount * (now + then) / 2.0
            })
            .sum();
        let bought: f32 = operation
            .inputs
            .iter()
            .map(|(good, amount)| amount * self.price(*good, province))
            .sum();
        let jobs = self.catalogue.jobs(operation.building) as f32 * operation.jobs_scale;
        let managers = self.catalogue.managers(operation.building) as f32 * operation.jobs_scale;
        let labour = (jobs + managers * self.manager_pay) * self.subsistence;
        sold - bought - operation.overhead - labour
    }

    /// Whether what a new building would use is there to be had: a building of any kind that is not fed does not run.
    fn fed(&self, operation: &Operation, province: u32, count: u32) -> bool {
        operation.inputs.iter().all(|(good, amount)| {
            let quote = self.quote(*good, province);
            quote.supply - quote.demand >= amount * count as f32 * 0.5
        })
    }
}

/// The day of the week a country does its thinking on: the same one every week.
pub(crate) fn country_day(tag: CountryTag) -> u64 {
    tag.as_str().bytes().map(u64::from).sum::<u64>() % PULSE_DAYS
}

/// What a country has standing, found once for all of those thinking today.
struct Seen {
    /// Buildings that have been built and set to nothing.
    idle: Vec<(Plot, Building, u32)>,
    /// Buildings set to something, by province, kind and thing.
    groups: Vec<(Plot, Building, GoodId, u32)>,
}

/// For each kind of building, what it could be set to and what one building of it would add, best first.
#[derive(Default)]
struct Ranked {
    by_building: HashMap<Building, Vec<(GoodId, f32, Arc<Operation>)>>,
}

/// What an AI means to do with one place to build.
struct Plan {
    province: u32,
    building: Building,
    /// What they will make.
    key: String,
    count: u32,
    cost: Money,
    /// What one building is worth a week, over what its cost.
    ratio: f32,
}

impl GameSession {
    /// Runs the countries nobody plays, each once a week, on a day of its own so that a week's worth of thinking is
    /// not done in one frame. Cheap when nothing has changed.
    pub(crate) fn run_country_ais(&mut self) {
        if !self.state.ai_enabled || self.state.player.is_none() && self.choosing_nation {
            return;
        }
        let today = self.state.days_elapsed;
        // A fast clock can pass several days between looks; a long gap (a loaded game) is taken as one week.
        let first = self.ai.day.max(today.saturating_sub(PULSE_DAYS)) + 1;
        if today < first {
            return;
        }
        self.ai.day = today;
        let days: Vec<u64> = (first..=today).collect();
        let buckets: Vec<u64> = days.iter().map(|day| day % PULSE_DAYS).collect();

        let mut owned: BTreeMap<CountryTag, Vec<u32>> = BTreeMap::new();
        for (province, owner) in self.state.province_owners.iter().enumerate() {
            if let Some(tag) = owner
                && buckets.contains(&country_day(*tag))
                && Some(*tag) != self.state.player
            {
                owned.entry(*tag).or_default().push(province as u32);
            }
        }
        if owned.is_empty() {
            return;
        }
        // What these countries have standing, found in one walk of the ledger rather than one for each.
        let mut idle: BTreeMap<CountryTag, Vec<(Plot, Building, u32)>> = BTreeMap::new();
        for (plot, building, count) in self.state.industry.idle() {
            if owned.contains_key(&plot.owner) {
                idle.entry(plot.owner)
                    .or_default()
                    .push((plot, building, count));
            }
        }
        let mut groups: BTreeMap<CountryTag, Vec<(Plot, Building, GoodId, u32)>> = BTreeMap::new();
        for group in self.state.industry.specialised() {
            // Freight depots open, close and choose their vehicles on their own, and a canal is what it is.
            if owned.contains_key(&group.0.owner)
                && !matches!(group.1, Building::FreightDepot | Building::Canal)
            {
                groups.entry(group.0.owner).or_default().push(group);
            }
        }
        for (tag, provinces) in owned {
            let seen = Seen {
                idle: idle.remove(&tag).unwrap_or_default(),
                groups: groups.remove(&tag).unwrap_or_default(),
            };
            self.run_country_ai(tag, &provinces, seen);
        }
    }

    /// A part of the country the sea divides, with people and a coast, whose ports cannot carry what it needs
    /// carried, gets a port: one at a time, on its best shore, where there is none already being built. Ports earn
    /// nothing a country's AI can see, so this is the one thing it builds for the sake of a thing it cannot price.
    fn port_the_cut_off_lands(&mut self, tag: CountryTag, done: &mut Tally) {
        let reports = self.state.lands.get(&tag).map_or(&[][..], Vec::as_slice);
        let Some(provinces) = self.world.provinces.as_ref() else {
            return;
        };
        let shore = reports
            .iter()
            .filter(|report| !report.home && report.need > 0.0 && report.served < 0.9)
            .filter_map(|report| {
                report
                    .provinces
                    .iter()
                    .copied()
                    .filter(|province| provinces.resources.marine_space(ProvinceId(*province)) > 0)
                    .max_by_key(|province| {
                        (
                            self.state.province_population(*province),
                            provinces.resources.marine_space(ProvinceId(*province)),
                        )
                    })
            })
            .next();
        // Or an island province whose own ports cannot carry what passes between its islands.
        let shore = shore.or_else(|| {
            self.state
                .archipelagos
                .get(&tag)?
                .iter()
                .find(|report| report.served < 0.9)
                .map(|report| report.province)
        });
        let Some(shore) = shore else {
            return;
        };
        // Not while one is already on its way there.
        if let Some(plot) = self.plot_at(ProvinceId(shore))
            && self
                .under_construction(plot, Building::Port)
                .into_iter()
                .next()
                .is_some()
        {
            return;
        }
        if self.build(ProvinceId(shore), Building::Port, 1).is_ok() {
            done.built += 1;
        }
    }

    fn run_country_ai(&mut self, tag: CountryTag, provinces: &[u32], seen: Seen) {
        let Some(country) = self.state.country(tag) else {
            return;
        };
        if !country.market.has_run() || self.catalogue.income().is_none() || provinces.is_empty() {
            return;
        }
        let catalogue = std::sync::Arc::clone(&self.catalogue);

        self.run_country_trade(tag);
        self.run_country_tolls(tag);
        self.run_country_canals(tag);
        self.run_country_exchange(tag, provinces);
        self.run_country_diplomacy(tag);
        self.seat_every_state(provinces);

        // Where it looks this week: the next stretch of its provinces, round and round.
        let start = self.ai.cursor.get(&tag).copied().unwrap_or(0) % provinces.len();
        let slice: Vec<u32> = provinces
            .iter()
            .cycle()
            .skip(start)
            .take(PROVINCES_PER_WEEK.min(provinces.len()))
            .copied()
            .collect();
        self.ai
            .cursor
            .insert(tag, (start + PROVINCES_PER_WEEK) % provinces.len());

        let ranked = self.rank_what_could_be_made(tag, &catalogue, provinces[0]);
        let mut done = Tally::default();
        self.port_the_cut_off_lands(tag, &mut done);
        self.pull_down_what_loses(tag, &catalogue, &seen.idle, &mut done);
        self.set_idle_buildings(tag, &catalogue, &ranked, seen.idle, &mut done);
        self.rework_what_is_worked(tag, &catalogue, &slice, seen.groups, &mut done);
        self.build_what_pays(tag, &catalogue, &ranked, &slice, &mut done);

        let tally = self.ai.tally.entry(tag).or_default();
        tally.built += done.built;
        tally.set += done.set;
        tally.reworked += done.reworked;
        tally.demolished += done.demolished;
    }

    /// For every kind of building, the things it could be set to that its country has the technology for, with
    /// what one building of each would add at today's prices, the best first. A province then has only to say which
    /// of them its ground allows, rather than the country working out what its ground allows for every good.
    fn rank_what_could_be_made(
        &mut self,
        tag: CountryTag,
        catalogue: &moc_core::Catalogue,
        proxy: u32,
    ) -> Ranked {
        let mut ranked = Ranked::default();
        let Some(country) = self.state.country(tag) else {
            return ranked;
        };
        let income = catalogue.income().expect("checked by the caller");
        let prices = Prices {
            market: &country.market,
            catalogue,
            subsistence: income.subsistence,
            manager_pay: income.manager_pay,
            coming: None,
        };
        let year = self.state.date.year();
        for building in BUILDINGS {
            let mut list: Vec<(GoodId, f32, Arc<Operation>)> = Vec::new();
            for good in catalogue.extractable_by(building) {
                if !good.exists_in(year)
                    || good
                        .method_requires(building)
                        .is_some_and(|key| !self.researched_at(ProvinceId(proxy), key))
                {
                    continue;
                }
                let Some(operation) = self.ai.operation(catalogue, building, good.id, "") else {
                    continue;
                };
                // What it would add if built where there is room and people, ignoring for now whether it is fed.
                let net = prices.net(&operation, proxy, 1, None);
                if net > 0.0 {
                    list.push((good.id, net, operation));
                }
            }
            list.sort_by(|a, b| b.1.total_cmp(&a.1));
            list.truncate(RANKED_PER_BUILDING);
            ranked.by_building.insert(building, list);
        }
        ranked
    }

    /// Gives every state that has no seat one: the most populous of its provinces. Nothing is built where there is
    /// nobody to build it, and seating a state is free.
    fn seat_every_state(&mut self, provinces: &[u32]) {
        let mut best: BTreeMap<moc_core::Holding, (u32, u32)> = BTreeMap::new();
        for &province in provinces {
            let Some((_, holding)) = self.holding_at(ProvinceId(province)) else {
                continue;
            };
            if self.state.state_capitals.contains_key(&holding) {
                continue;
            }
            let people = self.state.province_population(province);
            let entry = best.entry(holding).or_insert((province, people));
            if people > entry.1 {
                *entry = (province, people);
            }
        }
        for (province, _) in best.into_values() {
            let _ = self.set_state_capital(ProvinceId(province));
        }
    }

    /// What has stood idle for half a year, and would lose money if it ran, goes.
    fn pull_down_what_loses(
        &mut self,
        tag: CountryTag,
        catalogue: &moc_core::Catalogue,
        unset: &[(Plot, Building, u32)],
        done: &mut Tally,
    ) {
        let Some(country) = self.state.country(tag) else {
            return;
        };
        let income = catalogue.income().expect("checked by the caller");
        let prices = Prices {
            market: &country.market,
            catalogue,
            subsistence: income.subsistence,
            manager_pay: income.manager_pay,
            coming: None,
        };
        // Idle this week: what the market could not staff, and what nobody has set to anything.
        let mut idle_now: Vec<(u32, Building, u16, u32)> = country
            .market
            .idle()
            .iter()
            .filter(|idled| !matches!(idled.building, Building::FreightDepot | Building::Canal))
            .map(|idled| (idled.province, idled.building, idled.product.0, idled.count))
            .collect();
        for &(plot, building, count) in unset {
            idle_now.push((plot.province, building, NOTHING, count));
        }
        // The record is of provinces nobody else shares, so a country only ever touches its own.
        let mine: std::collections::HashSet<u32> = idle_now.iter().map(|idle| idle.0).collect();
        self.ai
            .idle_weeks
            .retain(|(province, building, product), _| {
                !mine.contains(province)
                    || idle_now.iter().any(|idle| {
                        idle.0 == *province && idle.1 == *building && idle.2 == *product
                    })
            });
        let mut doomed: Vec<(u32, Building, u16, u32)> = Vec::new();
        for &(province, building, product, count) in &idle_now {
            let weeks = self
                .ai
                .idle_weeks
                .entry((province, building, product))
                .or_insert(0);
            *weeks += 1;
            if *weeks < WEEKS_BEFORE_DEMOLISHING {
                continue;
            }
            // A building with something it could make that would pay is kept: it is merely waiting for a buyer.
            let pays = if product == NOTHING {
                false
            } else {
                let good = GoodId(product);
                let modes = self
                    .state
                    .industry
                    .modes_chosen(self.plot_of(province, tag), building, good)
                    .join(",");
                self.ai
                    .operation(catalogue, building, good, &modes)
                    .is_some_and(|op| prices.net(&op, province, count, None) > 0.0)
            };
            if !pays {
                doomed.push((province, building, product, count));
            }
        }
        for (province, building, product, count) in doomed {
            let plot = self.plot_of(province, tag);
            // A government pulls down only its own.
            let good = (product != NOTHING).then_some(GoodId(product));
            let count = count.min(
                self.state
                    .companies
                    .state_owned(&self.state.industry, (plot, building, good)),
            );
            if count == 0 {
                continue;
            }
            if product != NOTHING {
                self.state
                    .industry
                    .unassign(plot, building, GoodId(product), count);
            }
            let gone = self.state.industry.demolish(plot, building, count);
            done.demolished += gone;
            self.ai.idle_weeks.remove(&(province, building, product));
        }
    }

    fn plot_of(&self, province: u32, tag: CountryTag) -> Plot {
        let state = self
            .holding_at(ProvinceId(province))
            .map_or(0, |(state, _)| state.0);
        Plot {
            state,
            province,
            owner: tag,
        }
    }

    /// Sets every idle building to the thing that adds the most where it stands.
    fn set_idle_buildings(
        &mut self,
        tag: CountryTag,
        catalogue: &moc_core::Catalogue,
        ranked: &Ranked,
        idle: Vec<(Plot, Building, u32)>,
        done: &mut Tally,
    ) {
        for (plot, building, count) in idle {
            let province = ProvinceId(plot.province);
            // A deposit takes only what it can bear, so what is left over goes to the next best.
            let mut left = count;
            for _ in 0..4 {
                if left == 0 {
                    break;
                }
                let best = {
                    let Some(country) = self.state.country(tag) else {
                        return;
                    };
                    let income = catalogue.income().expect("checked by the caller");
                    let prices = Prices {
                        market: &country.market,
                        catalogue,
                        subsistence: income.subsistence,
                        manager_pay: income.manager_pay,
                        coming: None,
                    };
                    self.best_here(&prices, ranked, province, building, left)
                        .map(|(_, key)| key)
                };
                let Some(key) = best else {
                    break;
                };
                let before = self.idle_count(province, building);
                let to = SwitchTo {
                    building,
                    good: key,
                    ways: None,
                };
                if self
                    .switch_subtype(province, building, &GroupRef::default(), &to, left)
                    .is_err()
                {
                    break;
                }
                let moved = before.saturating_sub(self.idle_count(province, building));
                if moved == 0 {
                    break;
                }
                done.set += moved;
                left = left.saturating_sub(moved);
            }
        }
    }

    /// Of what a kind of building could be set to, the one that adds the most in this province, with what it adds
    /// and the key of the good. Only what the ground allows, and what the country can feed it.
    fn best_here(
        &self,
        prices: &Prices<'_>,
        ranked: &Ranked,
        province: ProvinceId,
        building: Building,
        count: u32,
    ) -> Option<(f32, String)> {
        let mut best: Option<(f32, String)> = None;
        let mut tried = 0;
        for (good, _, operation) in ranked.by_building.get(&building)? {
            let Some(entry) = prices.catalogue.get(*good) else {
                continue;
            };
            if !self.ground_allows(province, building, entry) {
                continue;
            }
            let room = self.deposit_room(province, building, entry).min(count);
            if room == 0 || !prices.fed(operation, province.0, room) {
                continue;
            }
            let net = prices.net(operation, province.0, room, None);
            if net > 0.0 && best.as_ref().is_none_or(|(was, _)| net > *was) {
                best = Some((net, entry.key.clone()));
            }
            // The list is sorted by what one adds, so the best few that fit are the best that do.
            tried += 1;
            if tried >= CANDIDATES_PER_PLACE {
                break;
            }
        }
        best
    }

    /// Changes the way a group of buildings is worked where another way adds more.
    fn rework_what_is_worked(
        &mut self,
        tag: CountryTag,
        catalogue: &moc_core::Catalogue,
        slice: &[u32],
        groups: Vec<(Plot, Building, GoodId, u32)>,

        done: &mut Tally,
    ) {
        let slice: std::collections::HashSet<u32> = slice.iter().copied().collect();
        for (plot, building, good, count) in groups {
            if !slice.contains(&plot.province) {
                continue;
            }
            let province = ProvinceId(plot.province);
            let Some(key) = catalogue.get(good).map(|good| good.key.clone()) else {
                continue;
            };
            // Something still being put in is left to finish before anything else is thought of.
            let installing = self
                .state
                .construction
                .sites(plot.holding())
                .iter()
                .any(|site| {
                    site.install.is_some()
                        && site.province == plot.province
                        && site.building == building
                        && site.good == Some(good)
                });
            if installing {
                continue;
            }
            if self
                .ai
                .switches
                .get(&(plot.province, building, good.0))
                .is_some_and(|(_, when)| {
                    self.state.days_elapsed < when + WEEKS_BETWEEN_CHANGES * PULSE_DAYS
                })
            {
                continue;
            }
            for (_, ways) in catalogue.axes(building, good) {
                if ways.len() < 2 {
                    continue;
                }
                let axis_keys: Vec<&str> = ways.iter().map(|way| way.key.as_str()).collect();
                let chosen = self
                    .state
                    .industry
                    .modes_chosen(plot, building, good)
                    .join(",");
                let Some(country) = self.state.country(tag) else {
                    return;
                };
                let income = catalogue.income().expect("checked by the caller");
                let prices = Prices {
                    market: &country.market,
                    catalogue,
                    subsistence: income.subsistence,
                    manager_pay: income.manager_pay,
                    coming: None,
                };
                let Some(current) = self.ai.operation(catalogue, building, good, &chosen) else {
                    continue;
                };
                let now = prices.net(&current, plot.province, count, Some(&current));
                // A way of working whose inputs are not there to be had does not run, however well it would pay:
                // ports "worked" as nuclear freighters, with no freighters or uranium to be had, carry nothing.
                let running = prices.fed(&current, plot.province, count);
                let mut best: Option<(f32, &str)> = None;
                for (position, way) in ways.iter().enumerate() {
                    // Game and trees are taken no faster than they come back.
                    if building.renews() && way.axis == "harvest" && way.renewal < LEAST_PUT_BACK {
                        continue;
                    }
                    if way
                        .requires
                        .as_deref()
                        .is_some_and(|tech| !self.researched_at(province, tech))
                    {
                        continue;
                    }
                    let modes = moc_core::industry::replace_axis(
                        &chosen,
                        &way.key,
                        &axis_keys,
                        position == 0,
                    );
                    let Some(operation) = self.ai.operation(catalogue, building, good, &modes)
                    else {
                        continue;
                    };
                    if !prices.fed(&operation, plot.province, count) {
                        continue;
                    }
                    let net = prices.net(&operation, plot.province, count, Some(&current));
                    // A way that has to be built must pay for it, out of what may be spent in a week.
                    let build = way.build.0;
                    if build > 0 && !chosen.split(',').any(|have| have == way.key) {
                        let gain = net - if running { now.max(0.0) } else { 0.0 };
                        let spare = (country.treasury.0 as f64 * SPEND_SHARE) as i64;
                        if build * i64::from(count) > spare || gain * PAYBACK_WEEKS < build as f32 {
                            continue;
                        }
                    }
                    if best.is_none_or(|(was, _)| net > was) {
                        best = Some((net, way.key.as_str()));
                    }
                }
                let Some((net, way)) = best else {
                    continue;
                };
                let better = if !running {
                    // What is worked now makes nothing: anything that can run and pays is better.
                    net > 0.0
                } else if now > 0.0 {
                    net > now * WORTH_CHANGING
                } else {
                    net > now + now.abs() * (WORTH_CHANGING - 1.0) + 1e-4
                };
                let way = way.to_owned();
                if better && self.set_mode(province, building, &key, &way).is_ok() {
                    done.reworked += count;
                    let record = self
                        .ai
                        .switches
                        .entry((plot.province, building, good.0))
                        .or_default();
                    record.0 += 1;
                    record.1 = self.state.days_elapsed;
                }
            }
        }
    }

    /// Orders the buildings that would pay back soonest, in the provinces it is looking at.
    fn build_what_pays(
        &mut self,
        tag: CountryTag,
        catalogue: &moc_core::Catalogue,
        ranked: &Ranked,
        slice: &[u32],
        done: &mut Tally,
    ) {
        let Some(country) = self.state.country(tag) else {
            return;
        };
        let treasury = country.treasury;
        if treasury <= Money::ZERO {
            return;
        }
        let income = catalogue.income().expect("checked by the caller");
        let mut budget = (treasury.0 as f64 * SPEND_SHARE) as i64;
        let people: HashMap<u32, (f64, f64)> = country
            .market
            .labour()
            .iter()
            .map(|row| (row.province, (row.people, row.free.iter().sum::<f64>())))
            .collect();
        let prices = Prices {
            market: &country.market,
            catalogue,
            subsistence: income.subsistence,
            manager_pay: income.manager_pay,
            coming: None,
        };

        let mut plans: Vec<Plan> = Vec::new();
        for &province in slice {
            let id = ProvinceId(province);
            let Some((_, holding)) = self.holding_at(id) else {
                continue;
            };
            if self.construction_labour(holding) <= 0.0
                || self.state.construction.sites(holding).len() >= SITES_AT_ONCE
            {
                continue;
            }
            let Some(plot) = self.plot_at(id) else {
                continue;
            };
            let pools = self.pools(id);
            let (headcount, jobless) = people.get(&province).copied().unwrap_or((0.0, 0.0));
            for building in BUILDINGS {
                if catalogue.cost(building) <= Money::ZERO {
                    continue;
                }
                // What a forest or a herd can bear, not the most that could be put up: hunting can be pushed past
                // it, and a country that does ends up with nothing to hunt.
                let room = if building.renews() {
                    self.state.industry.free(plot, building, pools)
                } else {
                    self.state.industry.buildable(plot, building, pools)
                }
                .saturating_sub(self.queued(plot, building));
                if room == 0 {
                    continue;
                }
                let jobs = (catalogue.jobs(building) + catalogue.managers(building)) as f64;
                // Somebody has to work it: people with nothing to do, or a province big enough that they come.
                if jobless < jobs * 0.3 && headcount < jobs * 20.0 {
                    continue;
                }
                let count = room.min(MOST_PER_ORDER);
                let Some((net, key)) = self.best_here(&prices, ranked, id, building, count) else {
                    continue;
                };
                let Some(good) = catalogue.id_of(&key) else {
                    continue;
                };
                // No use laying out what nothing is there to build it from.
                let supplied = self.state.country(holding.owner).is_some_and(|country| {
                    catalogue
                        .materials(building, Some(good))
                        .iter()
                        .all(|&(material, _)| country.market.supplied(material) > 0.0)
                });
                if !supplied {
                    continue;
                }
                // With the methods it would be built with.
                let cost = self.build_price(id, building, good).0;
                let ratio = net / cost.0 as f32;
                if ratio * PAYBACK_WEEKS < 1.0 {
                    continue;
                }
                plans.push(Plan {
                    province,
                    building,
                    key,
                    count,
                    cost,
                    ratio,
                });
            }
        }
        plans.sort_by(|a, b| b.ratio.total_cmp(&a.ratio));
        // A state with nothing to build with gets its first works from its homesteaders, one state a week.
        let works = moc_core::Building::PublicWorks;
        let price = catalogue.cost(works).0 * moc_core::construction::HOMESTEAD_PRICE;
        if price <= budget
            && let Some(&province) = slice
                .iter()
                .find(|&&province| self.homestead_works(ProvinceId(province)))
            && self.build(ProvinceId(province), works, 1).is_ok()
        {
            budget -= price;
            done.built += 1;
        }
        let mut orders = 0;
        for plan in plans {
            if orders >= ORDERS_PER_WEEK || budget <= 0 {
                break;
            }
            let affordable = (budget / plan.cost.0.max(1)).max(0) as u32;
            let count = plan.count.min(affordable);
            if count == 0 {
                continue;
            }
            if self
                .build_subtype(ProvinceId(plan.province), plan.building, &plan.key, count)
                .is_ok()
            {
                budget -= plan.cost.0 * i64::from(count);
                orders += 1;
                done.built += count;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use moc_core::{CountryTag, ScenarioId, StartingLevels, TechTree};

    use super::*;
    use crate::world::WorldMap;

    fn assets() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
    }

    /// The real 2016 world with nobody in charge, run for some weeks.
    fn real_world(ai: bool, weeks: u32) -> GameSession {
        let assets = assets();
        let world = Arc::new(WorldMap::load(&assets).expect("the shipped map must load"));
        let cultures = Arc::new(moc_core::Cultures::load(&assets).unwrap());
        let catalogue = Arc::new(moc_core::Catalogue::load(&assets).unwrap());
        let tech = Arc::new(TechTree::load(&assets).unwrap());
        let mut session = GameSession::start(
            ScenarioId::ModernDay2016,
            None,
            false,
            true,
            world,
            tech,
            catalogue,
            cultures,
            &StartingLevels::load(&assets).unwrap_or_default(),
            (800, 600),
        );
        session.state.ai_enabled = ai;
        session.choosing_nation = false;
        session.state.clock.set_speed(moc_core::Speed::Speed1);
        for _ in 0..weeks * 7 {
            session.update(1.0);
        }
        session
    }

    /// What a game holds, for comparing two runs of the same world: the treasuries, and the buildings by kind.
    fn census(session: &GameSession) -> (i64, std::collections::BTreeMap<String, u32>) {
        let treasuries = session
            .state
            .countries
            .values()
            .map(|country| country.treasury.0)
            .sum();
        let mut kinds: std::collections::BTreeMap<String, u32> = Default::default();
        for (_, building, _, count) in session.state.industry.specialised() {
            *kinds.entry(building.key().to_owned()).or_default() += count;
        }
        for (_, building, count) in session.state.industry.idle() {
            *kinds
                .entry(format!("{}(idle)", building.key()))
                .or_default() += count;
        }
        (treasuries, kinds)
    }

    #[test]
    fn a_2016_game_starts_with_each_countrys_real_tariffs_and_the_ai_keeps_them() {
        let mut session = real_world(true, 0);
        let tag = |text: &str| CountryTag::new(text).unwrap();
        let rice = session.catalogue.id_of("rice").unwrap();
        let wheat = session.catalogue.id_of("wheat").unwrap();
        let book = &session.state.tariffs;
        // Japan keeps rice out; the EU's members trade freely and charge outsiders the same; NAFTA is free.
        assert!(book.rate(tag("JPN"), tag("USA"), rice) >= 2.9);
        assert_eq!(book.rate(tag("DEU"), tag("FRA"), wheat), 0.0);
        assert!(book.rate(tag("DEU"), tag("USA"), wheat) > 0.0);
        assert_eq!(book.rate(tag("MEX"), tag("USA"), wheat), 0.0);
        // The player sees it too.
        assert!(book.schedule_of(tag("USA")).is_some());
        let laws = book.all().iter().filter(|rule| rule.statutory).count();
        assert!(laws >= 5, "{laws} sector laws");
        // Run a month: the AI thinks, and neither lifts a country's law nor loses the schedules.
        session.state.clock.set_speed(moc_core::Speed::Speed1);
        for _ in 0..4 * 7 {
            session.update(1.0);
        }
        assert_eq!(
            session
                .state
                .tariffs
                .all()
                .iter()
                .filter(|rule| rule.statutory)
                .count(),
            laws
        );
        assert!(session.state.tariffs.rate(tag("JPN"), tag("USA"), rice) >= 2.9);
    }

    #[test]
    fn a_player_subsidises_part_of_a_group_and_the_session_says_so() {
        let mut session = real_world(false, 0);
        let province = (0..session.state.province_owners.len() as u32)
            .find(|province| {
                session.state.province_owner(*province).is_some()
                    && session.plot_at(ProvinceId(*province)).is_some()
            })
            .expect("somewhere somebody holds");
        let id = ProvinceId(province);
        let plot = session.plot_at(id).unwrap();
        session.state.player = Some(plot.owner);
        let wheat = session.catalogue.id_of("wheat").unwrap();
        session.state.industry.place(plot, Building::Field, 6);
        session
            .state
            .industry
            .assign(plot, Building::Field, wheat, 6);
        let group = crate::session::GroupRef {
            good: Some("wheat".to_owned()),
            modes: String::new(),
        };
        assert_eq!(session.subsidy_on(id, Building::Field, &group), None);
        // Four of the six.
        assert!(
            session
                .set_subsidy(id, Building::Field, &group, 4, 0.3)
                .is_ok()
        );
        assert_eq!(
            session.subsidy_on(id, Building::Field, &group),
            Some((4, 0.3))
        );
        // More than stand, nonsense rates, and idle buildings are refused.
        assert!(
            session
                .set_subsidy(id, Building::Field, &group, 9, 0.3)
                .is_err()
        );
        assert!(
            session
                .set_subsidy(id, Building::Field, &group, 2, 4.0)
                .is_err()
        );
        let idle = crate::session::GroupRef::default();
        assert!(
            session
                .set_subsidy(id, Building::Field, &idle, 1, 0.3)
                .is_err()
        );
        // Another country's buildings are not the player's to pay for.
        let other = session
            .state
            .countries
            .keys()
            .copied()
            .find(|tag| *tag != plot.owner)
            .unwrap();
        session.state.player = Some(other);
        assert!(
            session
                .set_subsidy(id, Building::Field, &group, 1, 0.3)
                .is_err()
        );
        // None takes it off.
        session.state.player = Some(plot.owner);
        assert!(
            session
                .set_subsidy(id, Building::Field, &group, 0, 0.3)
                .is_ok()
        );
        assert_eq!(session.subsidy_on(id, Building::Field, &group), None);
    }

    #[test]
    fn a_province_can_work_only_five_ports_with_personal_boats() {
        let mut session = real_world(false, 0);
        // Any province somebody holds, with six ports put up in it free.
        let province = (0..session.state.province_owners.len() as u32)
            .find(|province| {
                session.state.province_owner(*province).is_some()
                    && session.plot_at(ProvinceId(*province)).is_some()
                    && session.state.industry.count_with_mode(
                        session.plot_at(ProvinceId(*province)).unwrap(),
                        Building::Port,
                        "personal_boats",
                    ) == 0
                    && session
                        .state
                        .industry
                        .get(
                            session.plot_at(ProvinceId(*province)).unwrap(),
                            Building::Port,
                        )
                        .is_none()
            })
            .expect("somewhere to put them");
        let plot = session.plot_at(ProvinceId(province)).unwrap();
        let capacity = session.catalogue.trade_capacity().unwrap();
        session.state.industry.place(plot, Building::Port, 6);
        session
            .state
            .industry
            .assign(plot, Building::Port, capacity, 6);
        let refused = session.set_mode(
            ProvinceId(province),
            Building::Port,
            "trade_capacity",
            "personal_boats",
        );
        assert!(refused.is_err(), "six ports by personal boats: {refused:?}");
        assert!(refused.unwrap_err().contains("only 5"));
        // Let one go and the five that are left may.
        session.state.industry.move_between(
            plot,
            Building::Port,
            &moc_core::Slot::new(capacity, ""),
            &moc_core::Slot::idle(),
            1,
        );
        let allowed = session.set_mode(
            ProvinceId(province),
            Building::Port,
            "trade_capacity",
            "personal_boats",
        );
        assert!(allowed.is_ok(), "{allowed:?}");
        assert_eq!(
            session
                .state
                .industry
                .count_with_mode(plot, Building::Port, "personal_boats"),
            5
        );
        // And a sixth cannot be moved into that way.
        session.state.industry.place(plot, Building::Port, 1);
        session
            .state
            .industry
            .assign(plot, Building::Port, capacity, 1);
        let moved = session.move_buildings(
            ProvinceId(province),
            Building::Port,
            &crate::session::GroupRef {
                good: Some("trade_capacity".to_owned()),
                modes: String::new(),
            },
            &crate::session::GroupRef {
                good: Some("trade_capacity".to_owned()),
                modes: "personal_boats".to_owned(),
            },
            1,
        );
        assert!(moved.is_err(), "{moved:?}");
    }

    /// A year of the whole world with its countries run by their AIs and again without: what the AIs do to what a
    /// country earns. Takes minutes, so it is run by hand: `cargo test --release -p moc-app ai:: -- --ignored`.
    #[test]
    #[ignore = "runs a year of the whole world twice"]
    fn countries_that_run_themselves_earn_more_than_those_that_do_not() {
        let weeks: u32 = std::env::var("AIWEEKS")
            .ok()
            .and_then(|text| text.parse().ok())
            .unwrap_or(5);
        let start = std::time::Instant::now();
        let session = real_world(true, weeks);
        eprintln!("AI TIME {:?}", start.elapsed());
        let off = real_world(false, weeks);
        let raised = |session: &GameSession| -> f64 {
            session
                .state
                .countries
                .values()
                .map(|country| country.market.raised().total())
                .sum()
        };
        let (on_raised, off_raised) = (raised(&session), raised(&off));
        eprintln!("AI taxes raised last week: with {on_raised:.0}, without {off_raised:.0}");
        let (on_money, on_kinds) = census(&session);
        let (off_money, off_kinds) = census(&off);
        eprintln!("AI treasuries on {on_money} off {off_money}");
        for (kind, count) in &on_kinds {
            eprintln!(
                "AI kind {kind}: on {count} off {}",
                off_kinds.get(kind).copied().unwrap_or(0)
            );
        }
        let mut all: Vec<_> = session.ai.tallies().collect();
        all.sort_by_key(|(_, t)| std::cmp::Reverse(t.built + t.set + t.reworked + t.demolished));
        for (tag, tally) in all.iter().take(5) {
            eprintln!("AI {tag}: {tally:?}");
        }
        let total = all.iter().fold(Tally::default(), |mut sum, (_, t)| {
            sum.built += t.built;
            sum.set += t.set;
            sum.reworked += t.reworked;
            sum.demolished += t.demolished;
            sum
        });
        eprintln!("AI TOTAL {total:?} countries {}", all.len());
        let mut histogram = std::collections::BTreeMap::new();
        for (count, _) in session.ai.switches.values() {
            *histogram.entry(*count).or_insert(0u32) += 1;
        }
        eprintln!("AI switches per group: {histogram:?}");
        let capacity: f32 = session
            .state
            .countries
            .values()
            .map(|country| country.market.trade_capacity_total())
            .sum();
        let delivered: f32 = session
            .state
            .trades
            .all()
            .iter()
            .map(|t| t.last.delivered)
            .sum();
        let (imports, exports) =
            session
                .state
                .trades
                .all()
                .iter()
                .fold((0, 0), |(i, e), t| match t.direction {
                    moc_core::TradeDirection::Import => (i + 1, e),
                    moc_core::TradeDirection::Export => (i, e + 1),
                });
        eprintln!(
            "AI TRADE capacity {capacity:.0}, {imports} imports and {exports} exports, {delivered:.0} units moved, {} goods priced on the world market",
            session.state.world_market.quotes().count()
        );
        {
            let (mut idle, mut working, mut people) = (0u32, 0u32, 0.0f64);
            let (mut wood_dear, mut countries) = (0u32, 0u32);
            let wood = session.catalogue().id_of("wood").unwrap();
            for country in session.state.countries.values() {
                let docks_idle: u32 = country
                    .market
                    .idle()
                    .iter()
                    .filter(|i| i.building == Building::DryDock)
                    .map(|i| i.count)
                    .sum();
                let staffed: f64 = country
                    .market
                    .staffing()
                    .iter()
                    .filter(|s| s.building == Building::DryDock)
                    .map(|s| s.workers)
                    .sum();
                if docks_idle > 0 || staffed > 0.0 {
                    countries += 1;
                }
                idle += docks_idle;
                people += staffed;
                if staffed > 0.0 {
                    working += 1;
                }
                if docks_idle > 0 && country.market.quote(wood).price > 50.0 {
                    wood_dear += 1;
                }
            }
            let standing: u32 = session
                .state
                .industry
                .specialised()
                .filter(|(_, b, _, _)| *b == Building::DryDock)
                .map(|(_, _, _, n)| n)
                .sum();
            eprintln!(
                "AI DOCKS standing {standing}; {countries} countries with any; idle docks {idle}; {working} countries staffed ({people:.0} workers); {wood_dear} idle where wood is over 50"
            );
        }
        {
            let mut by_personality: std::collections::BTreeMap<String, (u32, u32, f32)> =
                Default::default();
            for trade in session.state.trades.all() {
                let entry = by_personality
                    .entry(crate::ai_trade::Personality::of(trade.country).name())
                    .or_default();
                match trade.direction {
                    moc_core::TradeDirection::Import => entry.0 += 1,
                    moc_core::TradeDirection::Export => entry.1 += 1,
                }
                entry.2 += trade.last.delivered;
            }
            eprintln!(
                "AI TRADE by personality (imports, exports, units moved): {by_personality:?}"
            );
            let (mut named, mut friends, mut foes, mut delivered) = (0u32, 0u32, 0u32, 0.0f32);
            for trade in session.state.trades.all() {
                if let moc_core::TradePartner::Country(seller) = trade.partner {
                    named += 1;
                    delivered += trade.last.delivered;
                    let opinion = session.state.diplomacy.opinion(trade.country, seller);
                    friends += u32::from(opinion > 0.0);
                    foes += u32::from(opinion < 0.0);
                }
            }
            eprintln!(
                "AI TRADE named-country imports {named} ({delivered:.0} units a week): {friends} from countries it likes, {foes} from ones it dislikes"
            );
            let cut_off = session
                .state
                .lands
                .values()
                .flat_map(|reports| reports.iter())
                .filter(|report| !report.home && report.need > 0.0 && report.served < 0.5)
                .count();
            let lands: usize = session.state.lands.values().map(Vec::len).sum();
            eprintln!(
                "AI LANDS countries in pieces: {}; {lands} lands, {cut_off} of them less than half served",
                session.state.lands.len()
            );
        }
        for ship in ["wooden_ship", "metal_ship"] {
            let id = session.catalogue().id_of(ship).unwrap();
            let (mut supply, mut demand, mut short, mut dockless) = (0.0f32, 0.0f32, 0u32, 0u32);
            for country in session.state.countries.values() {
                let quote = country.market.quote(id);
                supply += quote.supply;
                demand += quote.demand;
                if quote.demand > 0.0 && quote.supply < quote.demand * 0.5 {
                    short += 1;
                    if quote.supply == 0.0 {
                        dockless += 1;
                    }
                }
            }
            eprintln!(
                "AI SHIPS {ship}: supply {supply:.1} demand {demand:.1}; {short} countries short, {dockless} with none"
            );
        }
        {
            let transits = session.state.diplomacy.transits();
            let active = transits.iter().filter(|t| t.is_active()).count();
            eprintln!(
                "AI DIPLOMACY {} agreements or offers: {active} in force, {} still being talked over",
                transits.len(),
                transits.len() - active
            );
        }
        {
            // Why countries are cut off from one another, and who thinks what of whom.
            let diplomacy = &session.state.diplomacy;
            let mut by_reason: std::collections::BTreeMap<String, u32> = Default::default();
            let mut by_personality: std::collections::BTreeMap<String, u32> = Default::default();
            for embargo in diplomacy.embargoes() {
                let reason = match embargo.reason {
                    moc_core::EmbargoReason::Protect(_) => "protect",
                    moc_core::EmbargoReason::Leverage => "leverage",
                    moc_core::EmbargoReason::Spite => "spite",
                    moc_core::EmbargoReason::Unstated => "unstated",
                };
                *by_reason.entry(reason.to_owned()).or_default() += 1;
                *by_personality
                    .entry(crate::ai_trade::Personality::of(embargo.by).name())
                    .or_default() += 1;
            }
            eprintln!(
                "AI EMBARGOES {} standing; by reason {by_reason:?}; by personality {by_personality:?}; {} release talks",
                diplomacy.embargoes().len(),
                diplomacy.releases().len()
            );
            let (mut friends, mut foes, mut total) = (0u32, 0u32, 0u32);
            let (mut best, mut worst) = (0.0f32, 0.0f32);
            for country in session.state.countries.keys() {
                for opinion in diplomacy.opinions_of(*country) {
                    total += 1;
                    friends += u32::from(opinion.value >= 10.0);
                    foes += u32::from(opinion.value <= -10.0);
                    best = best.max(opinion.value);
                    worst = worst.min(opinion.value);
                }
            }
            let harmed = session
                .state
                .countries
                .values()
                .filter(|country| {
                    !moc_core::competition::harms(
                        country,
                        session.catalogue(),
                        &session.state.pair_flows,
                    )
                    .is_empty()
                })
                .count();
            let courting: usize = session
                .state
                .countries
                .keys()
                .map(|tag| diplomacy.campaigns_of(*tag).count())
                .sum();
            eprintln!(
                "AI OPINIONS {total} held; {friends} of 10 or more, {foes} of -10 or less; best {best:.1}, worst {worst:.1}; {harmed} countries have a main industry being undercut; {courting} campaigns running; {} pair flows last week",
                session.state.pair_flows.len()
            );
            {
                let book = &session.state.tariffs;
                let (mut global_on_good, mut specific, mut retaliation, mut everything) =
                    (0u32, 0u32, 0u32, 0u32);
                for tariff in book.all() {
                    match (tariff.good, tariff.on) {
                        (Some(_), None) => global_on_good += 1,
                        (Some(_), Some(_)) => specific += 1,
                        (None, Some(_)) => retaliation += 1,
                        (None, None) => everything += 1,
                    }
                }
                let duties: f64 = session
                    .state
                    .countries
                    .values()
                    .map(|country| country.market.duties())
                    .sum();
                let paid: f64 = session
                    .state
                    .countries
                    .values()
                    .map(|country| country.market.raised().subsidies)
                    .sum();
                let paying = session
                    .state
                    .countries
                    .values()
                    .filter(|country| country.market.raised().subsidies > 0.0)
                    .count();
                let mut by_personality: std::collections::BTreeMap<String, (u32, u32)> =
                    Default::default();
                for tariff in book.all() {
                    by_personality
                        .entry(crate::ai_trade::Personality::of(tariff.by).name())
                        .or_default()
                        .0 += 1;
                }
                for subsidy in session.state.subsidies.all() {
                    by_personality
                        .entry(crate::ai_trade::Personality::of(subsidy.plot.owner).name())
                        .or_default()
                        .1 += 1;
                }
                {
                    // Who is being hurt, and how much: (countries with any harm, worst pain) by personality.
                    let mut hurt: std::collections::BTreeMap<String, (u32, f32, u32)> =
                        Default::default();
                    for (tag, country) in &session.state.countries {
                        let harms = moc_core::competition::harms(
                            country,
                            session.catalogue(),
                            &session.state.pair_flows,
                        );
                        let entry = hurt
                            .entry(crate::ai_trade::Personality::of(*tag).name())
                            .or_default();
                        if let Some(worst) = harms.first() {
                            entry.0 += 1;
                            entry.1 = entry.1.max(worst.pain());
                            entry.2 += u32::from(worst.cover >= 0.2);
                        }
                    }
                    eprintln!(
                        "AI HURT (countries with a harm, worst pain, with cover over 0.2) {hurt:?}"
                    );
                }
                eprintln!(
                    "AI TARIFFS {} standing: {global_on_good} on a good from everywhere, {specific} on a good from one country, {retaliation} in reply, {everything} on everything; {duties:.0} raised last week",
                    book.all().len()
                );
                eprintln!(
                    "AI SUBSIDIES {} groups covered in {paying} countries paying {paid:.0} last week; (tariffs, subsidies) by personality {by_personality:?}",
                    session.state.subsidies.all().len()
                );
            }
            let (mut no_port, mut no_port_short, mut with_port, mut with_port_short) =
                (0u32, 0u32, 0u32, 0u32);
            for report in session
                .state
                .lands
                .values()
                .flat_map(|reports| reports.iter())
                .filter(|report| !report.home && report.need > 0.0)
            {
                let short = report.served < 0.5;
                if report.port <= 0.0 {
                    no_port += 1;
                    no_port_short += u32::from(short);
                } else {
                    with_port += 1;
                    with_port_short += u32::from(short);
                }
            }
            eprintln!(
                "AI LANDS BY PORT: without a port {no_port_short}/{no_port} under half served; with a port {with_port_short}/{with_port}"
            );
            // Of the lands with no port capacity: do they have port buildings at all, and are they set to anything?
            let (mut none_built, mut built_unset, mut built_set, mut building) =
                (0u32, 0u32, 0u32, 0u32);
            let port_good = session.catalogue().trade_capacity();
            for report in session
                .state
                .lands
                .values()
                .flat_map(|reports| reports.iter())
                .filter(|report| !report.home && report.need > 0.0 && report.port <= 0.0)
            {
                let (mut unset, mut set, mut site) = (0u32, 0u32, false);
                for province in &report.provinces {
                    let id = moc_map::ProvinceId(*province);
                    if let Some(plot) = session.plot_at(id) {
                        if let Some(industry) =
                            session.state.industry.get(plot, moc_core::Building::Port)
                        {
                            unset += industry.unassigned;
                            set += industry.assigned.values().sum::<u32>();
                        }
                        site |= !session
                            .under_construction(plot, moc_core::Building::Port)
                            .is_empty();
                    }
                }
                if set > 0 {
                    built_set += 1;
                } else if unset > 0 {
                    built_unset += 1;
                } else if site {
                    building += 1;
                } else {
                    none_built += 1;
                }
            }
            let _ = port_good;
            let ship = session.catalogue().id_of("wooden_ship").unwrap();
            let mut shown = 0;
            let mut modes: std::collections::BTreeMap<String, u32> = Default::default();
            let mut staffed_ports = 0u32;
            let mut unstaffed_ports = 0u32;
            for (tag, reports) in &session.state.lands {
                for report in reports
                    .iter()
                    .filter(|r| !r.home && r.need > 0.0 && r.port <= 0.0)
                {
                    let Some(country) = session.state.countries.get(tag) else {
                        continue;
                    };
                    for province in &report.provinces {
                        let Some(plot) = session.plot_at(moc_map::ProvinceId(*province)) else {
                            continue;
                        };
                        let Some(industry) =
                            session.state.industry.get(plot, moc_core::Building::Port)
                        else {
                            continue;
                        };
                        let chosen = session
                            .state
                            .industry
                            .modes_chosen(plot, moc_core::Building::Port, port_good.unwrap())
                            .join(",");
                        *modes.entry(chosen.clone()).or_default() += 1;
                        let workers: f64 = country
                            .market
                            .staffing()
                            .iter()
                            .filter(|s| {
                                s.province == *province && s.building == moc_core::Building::Port
                            })
                            .map(|s| s.workers)
                            .sum();
                        if workers > 0.0 {
                            staffed_ports += 1;
                        } else {
                            unstaffed_ports += 1;
                        }
                        if shown < 8 {
                            shown += 1;
                            let quote = country.market.quote(ship);
                            eprintln!(
                                "AI NOCAP {tag} province {province}: ports {:?} mode `{chosen}` workers {workers:.1} capacity there {:.2}; ship supply {:.2} demand {:.2} price {:.1}",
                                industry.assigned.values().sum::<u32>(),
                                country.market.trade_capacity_in(*province),
                                quote.supply,
                                quote.demand,
                                quote.price
                            );
                        }
                    }
                }
            }
            eprintln!(
                "AI NOCAP modes {modes:?}; ports staffed {staffed_ports}, unstaffed {unstaffed_ports}"
            );
            eprintln!(
                "AI LANDS NO CAPACITY: no port building {none_built}; port building unset {built_unset}; port building set to work {built_set}; one being built {building}"
            );
        }
        let _ = CountryTag::new("USA");
        assert!(
            on_raised > off_raised,
            "taxes a week with AIs {on_raised:.0}, without {off_raised:.0}"
        );
    }
}
