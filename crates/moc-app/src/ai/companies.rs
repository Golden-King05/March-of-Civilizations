//! What a country's companies put up for themselves (`docs/companies.md`).
//!
//! Each week, on its country's day, the companies look over a spread of the provinces they could build in with the
//! construction labour their government leaves them. They reckon what a building would add the way a country's AI
//! does, counting what is already on the way, and pay for it out of their own banks. A company short of something it
//! uses may go and make it itself; a gap nobody can pay to fill brings a new company.

use std::collections::{BTreeMap, HashMap, HashSet};

use moc_core::exchange::EXCHANGE_COST;
use moc_core::market::PULSE_DAYS;
use moc_core::{Building, CompanyId, CountryTag, Event, GoodId, Money, Plot, Sector};
use moc_map::ProvinceId;

use super::{BUILDINGS, Coming, PAYBACK_WEEKS, Prices, country_day};
use crate::session::{GameSession, GroupRef, SwitchTo};

/// How many provinces a country's companies look at in a week.
const PROVINCES_PER_WEEK: usize = 60;
/// The most orders a country's companies place in a week, each for a different good.
const ORDERS_PER_WEEK: usize = 6;
/// The most buildings in one order.
const MOST_PER_ORDER: u32 = 4;
/// The most company sites under way in one state, and the labour a week each site should at least have, so that
/// a state with little to build with is not left with many sites that never finish.
const SITES_AT_ONCE: usize = 8;
const LABOUR_A_SITE: f32 = 4.0;
/// The least weeks between two companies being founded in a country, and how many companies of a line a country
/// has before no more are founded in it.
const WEEKS_BETWEEN_FOUNDINGS: u64 = 8;
const COMPANIES_A_LINE: usize = 5;
/// A gap is worth founding a company for if the building pays for itself in this many weeks.
const FOUNDING_PAYBACK_WEEKS: f32 = 104.0;
/// A country opens a stock exchange with this many times its price in the treasury, and this many companies.
const EXCHANGE_SPARE: i64 = 2;
const COMPANIES_FOR_AN_EXCHANGE: usize = 5;

/// What is gathered about one country's companies, for all the countries thinking today in one walk of the world.
#[derive(Default)]
struct Week {
    /// What its sites under way will add to what it makes.
    coming: Coming,
    /// All its construction labour.
    labour: f32,
    /// Which of its companies use each good.
    users: HashMap<GoodId, Vec<CompanyId>>,
}

/// A building some company means to put up.
struct Plan {
    province: u32,
    state: u16,
    building: Building,
    good: GoodId,
    count: u32,
    cost: Money,
    /// What one building is worth a week, over what it cost.
    ratio: f32,
    /// Whether the country is short of what it makes.
    short: bool,
}

impl GameSession {
    /// Has each country's companies decide what to build, once a week. The player's companies always do; other
    /// countries' only while the countries nobody plays run their economies.
    pub(crate) fn run_companies(&mut self) {
        if self.state.companies.is_empty() || self.state.player.is_none() && self.choosing_nation {
            return;
        }
        let today = self.state.days_elapsed;
        let first = self.ai.company_day.max(today.saturating_sub(PULSE_DAYS)) + 1;
        if today < first {
            return;
        }
        self.ai.company_day = today;
        let due: HashSet<u64> = (first..=today).map(|day| day % PULSE_DAYS).collect();
        let mut owned: BTreeMap<CountryTag, Vec<u32>> = BTreeMap::new();
        for (province, owner) in self.state.province_owners.iter().enumerate() {
            if let Some(tag) = owner
                && due.contains(&country_day(*tag))
                && (self.state.ai_enabled || Some(*tag) == self.state.player)
            {
                owned.entry(*tag).or_default().push(province as u32);
            }
        }
        if owned.is_empty() {
            return;
        }
        let mut idle: BTreeMap<CountryTag, Vec<(Plot, Building, u32)>> = BTreeMap::new();
        for (plot, building, count) in self.state.industry.idle() {
            if owned.contains_key(&plot.owner) {
                idle.entry(plot.owner)
                    .or_default()
                    .push((plot, building, count));
            }
        }
        let mut weeks = self.gather_the_week(&owned);
        for (tag, provinces) in owned {
            let idle = idle.remove(&tag).unwrap_or_default();
            let week = weeks.remove(&tag).unwrap_or_default();
            self.run_country_companies(tag, &provinces, &idle, &week);
        }
    }

    /// A country with no stock exchange opens one once it can spare the price twice over and has companies to
    /// list, in its capital or else where most of its people are. One is all a country the game runs wants.
    pub(super) fn run_country_exchange(&mut self, tag: CountryTag, provinces: &[u32]) {
        if self.state.companies.exchanges_of(tag).next().is_some() {
            return;
        }
        let Some(country) = self.state.country(tag) else {
            return;
        };
        if country.treasury.0 < EXCHANGE_COST * EXCHANGE_SPARE
            || self.state.companies.of_country(tag).count() < COMPANIES_FOR_AN_EXCHANGE
        {
            return;
        }
        let capital = country
            .capital
            .filter(|province| provinces.contains(province));
        let Some(province) = capital.or_else(|| {
            provinces
                .iter()
                .copied()
                .max_by_key(|&province| self.state.province_population(province))
        }) else {
            return;
        };
        let Some(state) = self.plot_at(ProvinceId(province)).map(|plot| plot.state) else {
            return;
        };
        let catalogue = std::sync::Arc::clone(&self.catalogue);
        // It can pay, as was just seen.
        let _ = self
            .state
            .found_exchange(tag, province, state, Some(&catalogue));
    }

    /// The labour, the works under way and the users of each good, for each of the countries thinking today.
    fn gather_the_week(
        &mut self,
        owned: &BTreeMap<CountryTag, Vec<u32>>,
    ) -> BTreeMap<CountryTag, Week> {
        let catalogue = std::sync::Arc::clone(&self.catalogue);
        let labour = self.state.labour_by_country();
        let mut weeks: BTreeMap<CountryTag, Week> = owned
            .keys()
            .map(|&tag| {
                let week = Week {
                    labour: labour.get(&tag).copied().unwrap_or(0.0),
                    ..Week::default()
                };
                (tag, week)
            })
            .collect();
        for holding in self.state.construction.holdings() {
            let Some(week) = weeks.get_mut(&holding.owner) else {
                continue;
            };
            for site in self.state.construction.sites(holding) {
                let Some(good) = site.good else {
                    continue;
                };
                if !site.adds_a_building() {
                    continue;
                }
                let modes = site.modes.as_deref().unwrap_or("");
                let Some(operation) = self.ai.operation(&catalogue, site.building, good, modes)
                else {
                    continue;
                };
                for &(made, amount) in &operation.outputs {
                    let key = super::coming_key(&catalogue, made, site.province);
                    *week.coming.entry(key).or_default() += amount;
                }
            }
        }
        for ((plot, building, good), owners) in self.state.companies.lots() {
            let (Some(week), Some(good)) = (weeks.get_mut(&plot.owner), good) else {
                continue;
            };
            let Some(operation) = self.ai.operation(&catalogue, building, good, "") else {
                continue;
            };
            for &(input, _) in &operation.inputs {
                let list = week.users.entry(input).or_default();
                list.extend(owners.iter().map(|&(company, _)| company));
            }
        }
        for week in weeks.values_mut() {
            for list in week.users.values_mut() {
                list.sort_unstable();
                list.dedup();
            }
        }
        weeks
    }

    fn run_country_companies(
        &mut self,
        tag: CountryTag,
        provinces: &[u32],
        idle: &[(Plot, Building, u32)],
        week: &Week,
    ) {
        let catalogue = std::sync::Arc::clone(&self.catalogue);
        let Some(country) = self.state.country(tag) else {
            return;
        };
        if !country.market.has_run() || catalogue.income().is_none() || provinces.is_empty() {
            return;
        }
        let ranked = self.rank_what_could_be_made(tag, &catalogue, provinces[0]);
        self.work_idle_company_buildings(tag, &ranked, idle);
        self.build_for_companies(tag, &ranked, provinces, week);
    }

    /// Sets the companies' buildings that stand idle to what would add the most, at their owners' cost.
    fn work_idle_company_buildings(
        &mut self,
        tag: CountryTag,
        ranked: &super::Ranked,
        idle: &[(Plot, Building, u32)],
    ) {
        let catalogue = std::sync::Arc::clone(&self.catalogue);
        let mut orders = 0;
        for &(plot, building, _) in idle {
            let lot = (plot, building, None);
            let owners = self.state.companies.owners(lot).to_vec();
            for (company, count) in owners {
                if orders >= ORDERS_PER_WEEK {
                    return;
                }
                let province = ProvinceId(plot.province);
                let key = {
                    let Some(country) = self.state.country(tag) else {
                        return;
                    };
                    let income = catalogue.income().expect("checked by the caller");
                    let prices = Prices {
                        market: &country.market,
                        catalogue: &catalogue,
                        subsistence: income.subsistence,
                        manager_pay: income.manager_pay,
                        coming: None,
                    };
                    self.best_here(&prices, ranked, province, building, count)
                        .map(|(_, key)| key)
                };
                let Some(key) = key else {
                    continue;
                };
                let to = SwitchTo {
                    building,
                    good: key,
                    ways: None,
                };
                if self
                    .order_switch(
                        province,
                        building,
                        &GroupRef::default(),
                        &to,
                        count,
                        Some(company),
                    )
                    .is_ok()
                {
                    orders += 1;
                }
            }
        }
    }

    fn build_for_companies(
        &mut self,
        tag: CountryTag,
        ranked: &super::Ranked,
        provinces: &[u32],
        week: &Week,
    ) {
        let catalogue = std::sync::Arc::clone(&self.catalogue);
        let coming = &week.coming;
        // Where it looks this week: the next stretch of its provinces, round and round.
        // Every so-many-th province, moving along one each week: all are looked at in turn, and one week's look
        // takes in many states, each with its own labour, not one corner of the country.
        let step = provinces.len().div_ceil(PROVINCES_PER_WEEK).max(1);
        let start = self.ai.company_cursor.get(&tag).copied().unwrap_or(0) % step;
        let slice: Vec<u32> = provinces
            .iter()
            .skip(start)
            .step_by(step)
            .copied()
            .collect();
        self.ai.company_cursor.insert(tag, (start + 1) % step);

        let Some(country) = self.state.country(tag) else {
            return;
        };
        let income = catalogue.income().expect("checked by the caller");
        let allocation = country.company_building.clone();
        let people: HashMap<u32, (f64, f64)> = country
            .market
            .labour()
            .iter()
            .map(|row| (row.province, (row.people, row.free.iter().sum::<f64>())))
            .collect();
        let prices = Prices {
            market: &country.market,
            catalogue: &catalogue,
            subsistence: income.subsistence,
            manager_pay: income.manager_pay,
            coming: Some(coming),
        };

        let mut plans: Vec<Plan> = Vec::new();
        for &province in &slice {
            let id = ProvinceId(province);
            let Some((state, holding)) = self.holding_at(id) else {
                continue;
            };
            let labour = self.construction_labour(holding);
            let theirs = self
                .state
                .construction
                .sites(holding)
                .iter()
                .filter(|site| site.company.is_some())
                .count();
            let allotted = allocation.most(holding.state, labour, week.labour);
            let at_once = ((allotted / LABOUR_A_SITE).ceil() as usize).min(SITES_AT_ONCE);
            if theirs >= at_once {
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
                if jobless < jobs * 0.3 && headcount < jobs * 20.0 {
                    continue;
                }
                // Each building is a site of its own, and the state's sites share its labour.
                let count = room.min(MOST_PER_ORDER).min((at_once - theirs) as u32);
                let Some((net, key)) = self.best_here(&prices, ranked, id, building, count) else {
                    continue;
                };
                let Some(good) = catalogue.id_of(&key) else {
                    continue;
                };
                let supplied = catalogue
                    .materials(building, Some(good))
                    .iter()
                    .all(|&(material, _)| country.market.supplied(material) > 0.0);
                if !supplied {
                    continue;
                }
                let cost = self.build_price(id, building, good).0;
                let ratio = net / cost.0.max(1) as f32;
                if ratio * PAYBACK_WEEKS < 1.0 {
                    continue;
                }
                let quote = prices.quote(good, province);
                let pending = coming
                    .get(&super::coming_key(&catalogue, good, province))
                    .copied()
                    .unwrap_or(0.0);
                plans.push(Plan {
                    province,
                    state: state.0,
                    building,
                    good,
                    count,
                    cost,
                    ratio,
                    short: quote.demand > quote.supply + pending,
                });
            }
        }
        plans.sort_by(|a, b| b.ratio.total_cmp(&a.ratio));
        self.place_company_orders(tag, plans, &week.users);
    }

    /// Finds a company for each of the best plans, and orders it.
    fn place_company_orders(
        &mut self,
        tag: CountryTag,
        plans: Vec<Plan>,
        users: &HashMap<GoodId, Vec<CompanyId>>,
    ) {
        if plans.is_empty() {
            return;
        }
        let catalogue = std::sync::Arc::clone(&self.catalogue);
        // The country's companies, found once; one founded on the way is added.
        let mut ours: Vec<CompanyId> = self
            .state
            .companies
            .of_country(tag)
            .map(|company| company.id)
            .collect();
        let day = self.state.days_elapsed;
        let mut may_found = self
            .ai
            .company_founded
            .get(&tag)
            .is_none_or(|last| day >= last + WEEKS_BETWEEN_FOUNDINGS * PULSE_DAYS);
        let mut busy: HashSet<CompanyId> = HashSet::new();
        let mut ordered: HashSet<GoodId> = HashSet::new();
        // One order a state a week, so two cannot fill the same room for sites.
        let mut states: HashSet<u16> = HashSet::new();
        for plan in plans {
            if ordered.len() >= ORDERS_PER_WEEK {
                break;
            }
            if ordered.contains(&plan.good) || states.contains(&plan.state) {
                continue;
            }
            let Some(sector) = Sector::of_lot(plan.building, Some(plan.good), &catalogue) else {
                continue;
            };
            let price = plan.cost.0.max(1) as f64;
            let companies = &self.state.companies;
            // Whoever uses a good in short supply has first claim to make it, and then those in that line, a
            // company already at work in the province before a richer one elsewhere.
            let user = users
                .get(&plan.good)
                .filter(|_| plan.short)
                .into_iter()
                .flatten()
                .filter_map(|&id| companies.get(id))
                .filter(|company| company.cash >= price && !busy.contains(&company.id))
                .max_by(|a, b| a.cash.total_cmp(&b.cash))
                .map(|company| company.id);
            let plot = Plot {
                state: plan.state,
                province: plan.province,
                owner: tag,
            };
            let here: HashSet<CompanyId> = companies.owners_on(plot).map(|(id, _)| id).collect();
            let buyer = user.or_else(|| {
                ours.iter()
                    .filter_map(|&id| companies.get(id))
                    .filter(|company| {
                        company.sectors.contains(&sector)
                            && company.cash >= price
                            && !busy.contains(&company.id)
                    })
                    .max_by(|a, b| {
                        (here.contains(&a.id), a.cash)
                            .partial_cmp(&(here.contains(&b.id), b.cash))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .map(|company| company.id)
            });
            let buyer = match buyer {
                Some(buyer) => buyer,
                None => {
                    if !may_found || !plan.short || plan.ratio * FOUNDING_PAYBACK_WEEKS < 1.0 {
                        continue;
                    }
                    let in_line = ours
                        .iter()
                        .filter_map(|&id| companies.get(id))
                        .filter(|company| company.sectors.contains(&sector))
                        .count();
                    if in_line >= COMPANIES_A_LINE {
                        continue;
                    }
                    // Its owners put up what it takes to start.
                    let stake = price * f64::from(plan.count);
                    let id = self.state.companies.open(tag, plan.state, sector, stake);
                    may_found = false;
                    ours.push(id);
                    self.ai.company_founded.insert(tag, day);
                    if let Some(company) = self.state.companies.get(id) {
                        let event = Event::Founded {
                            company: company.name.clone(),
                        };
                        self.state
                            .companies
                            .report(tag, self.state.days_elapsed, event);
                    }
                    id
                }
            };
            let Some(cash) = self.state.companies.get(buyer).map(|company| company.cash) else {
                continue;
            };
            let count = plan.count.min((cash / price).max(0.0) as u32);
            if count == 0 {
                continue;
            }
            let Some(key) = catalogue.get(plan.good).map(|good| good.key.clone()) else {
                continue;
            };
            let ordered_it = self
                .order_subtype(
                    ProvinceId(plan.province),
                    plan.building,
                    &key,
                    count,
                    Some(buyer),
                )
                .is_ok();
            if !ordered_it {
                continue;
            }
            busy.insert(buyer);
            ordered.insert(plan.good);
            states.insert(plan.state);
            self.state.companies.take_up(buyer, sector);
            if let Some(company) = self.state.companies.get(buyer) {
                let event = Event::Building {
                    company: company.name.clone(),
                    building: plan.building,
                    good: Some(plan.good),
                    province: plan.province,
                    count,
                };
                self.state
                    .companies
                    .report(tag, self.state.days_elapsed, event);
            }
        }
    }
}
