//! Stock exchanges, shares, and what a listed company is worth (`docs/companies.md`).
//!
//! An exchange stands in a province and carries the companies listed on it. A listed company has a number of shares
//! and a price for one. The price follows what the company is worth (its bank, its buildings, the shares it holds
//! and ten years of what it has been making, or less one year of what it has been losing), a tenth of the way there
//! each week, with no chance in it: it falls when the company earns less and for no other reason.
//!
//! Shares not held by the government, households or another company are with the company's founders, who stand
//! outside the game's money: what is paid to them leaves the economy, and what they pay for shares sold back comes
//! from nowhere.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::company::{Company, CompanyBook, CompanyId, CompanyName, Event, NamedCompany, Sector};
use crate::country::CountryTag;
use crate::economy::Catalogue;
use crate::money::Money;
use crate::state::GameState;

pub type ExchangeId = u32;

/// What it costs a government to open a stock exchange.
pub const EXCHANGE_COST: i64 = 100_000;
/// The most of a company's shares a government may hold, in hundredths.
pub const STATE_MOST: u64 = 49;
/// Founders do not sell below this many hundredths at the market price; only a take-over buys them out.
const FOUNDERS_KEEP: u64 = 40;
/// The hundredths of a company households own when a campaign starts with it already listed.
const HOUSEHOLDS_AT_START: u64 = 30;
/// What a share is priced at, roughly, when a company is first listed.
const FIRST_PRICE: f64 = 25.0;
const FEWEST_SHARES: f64 = 1_000.0;
/// The least a share can be worth.
const LOWEST_PRICE: f64 = 0.01;
/// A standing building counts for this share of what it costs to put up,
const ASSET_SHARE: f64 = 0.6;
/// earnings count for this many weeks of them, ten years,
const WEEKS_OF_EARNINGS: f64 = 520.0;
/// and losses for one year.
const WEEKS_OF_LOSSES: f64 = 52.0;
/// No share is priced until a campaign is a quarter old: the first weeks' earnings are those of an economy still
/// finding its feet, and shares priced on them would be worth several times as much by summer.
pub const FIRST_PRICING_DAY: u64 = 91;
/// How far the price moves toward what the company is worth in a week.
const PRICE_STEP: f64 = 0.1;
/// How many weeks the earnings a price rests on are smoothed over.
const SMOOTHED_OVER: f64 = 12.0;
/// The share of its earnings a listed company pays to its shareholders.
const DIVIDEND_SHARE: f64 = 0.5;
/// The share of what households save in a week that goes into shares.
const HOUSEHOLDS_INVEST: f64 = 0.02;
/// Shares also pass from one holder to another. This is the part of an untaxed market that does so in a week, about
/// one and a half times over in a year,
const TURNOVER: f64 = 0.03;
/// and at this tax on a trade there is half as much of it.
const TURNOVER_HALVED_AT: f64 = 0.0025;
/// How many weeks of prices and of an exchange's worth are kept, to be drawn: five years.
pub const HISTORY_WEEKS: usize = 260;
/// An investment company keeps this much in the bank, and puts a tenth of the rest into shares each week.
const INVESTOR_RESERVE: f64 = 1_000.0;
const INVESTORS_START_WITH: f64 = 0.02;
/// The most of a company an investment company buys short of taking it over, and what it takes to take it over.
const INVESTOR_MOST: u64 = 30;
const TAKEOVER_FROM: u64 = 25;
const TAKEOVER_PREMIUM: f64 = 1.2;
const WEEKS_BETWEEN_TAKEOVERS: u64 = 12;
/// How often a country's exchanges take on a new company, and what one must be worth.
const WEEKS_BETWEEN_LISTINGS: u64 = 4;
const WORTH_LISTING: f64 = 10_000.0;

/// The part of the shares that changes hands in a week when each trade is taxed `tax`. The tax on it rises with the
/// rate but ever more slowly, and never passes what [`TURNOVER_HALVED_AT`] of an untaxed week's trading would be.
pub fn turnover(tax: f64) -> f64 {
    TURNOVER / (1.0 + tax.max(0.0) / TURNOVER_HALVED_AT)
}

/// An exchange with a name of its own, from `exchanges.csv`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedExchange {
    pub key: String,
    /// The name as the file has it; [`NamedExchange::name`] is it in the language in use.
    pub english: String,
    /// The key of the state it stands in.
    pub state: String,
    pub from: Option<i32>,
}

impl NamedExchange {
    pub fn name(&self) -> String {
        crate::i18n::data(&format!("exchange.{}.name", self.key), &self.english)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExchangeName {
    /// One of `exchanges.csv`, by its key.
    Named(String),
    /// After the state it stands in. `number` tells apart several in one state, from one.
    Local { state: u16, number: u8 },
}

impl ExchangeName {
    /// What the player sees. `place` names a state.
    pub fn title(&self, catalogue: &Catalogue, place: impl Fn(u16) -> String) -> String {
        match self {
            ExchangeName::Named(key) => catalogue
                .named_exchange(key)
                .map_or_else(|| key.clone(), NamedExchange::name),
            ExchangeName::Local { state, number } => {
                let name = crate::tr!("company.exchange.local", place = place(*state));
                if *number > 1 {
                    crate::tr!("company.local.numbered", name = name, number = number)
                } else {
                    name
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Exchange {
    pub id: ExchangeId,
    pub country: CountryTag,
    pub province: u32,
    pub state: u16,
    pub name: ExchangeName,
    /// The day of the campaign it opened.
    pub opened: u64,
    /// What all the shares traded on it were worth, week by week, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<f32>,
}

/// A company's place on an exchange, and who holds its shares.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Listing {
    pub exchange: ExchangeId,
    /// Shares in all. None until the first week's reckoning sets a price.
    pub shares: u64,
    pub price: f64,
    /// What a share cost the week before.
    pub before: f64,
    /// What a share was paid last week.
    pub dividend: f64,
    /// Shares the government holds.
    pub state: u64,
    /// Shares households hold.
    pub households: u64,
    /// Shares other companies hold.
    #[serde(default)]
    pub investors: BTreeMap<CompanyId, u64>,
    /// The part of the company households are still to be given shares for, in hundredths, when it was listed
    /// before the first reckoning.
    #[serde(default)]
    pub households_due: u64,
    /// What a share cost, week by week, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<f32>,
}

/// Adds a week to a history, letting go of what is older than [`HISTORY_WEEKS`].
fn record(history: &mut Vec<f32>, value: f64) {
    if history.len() >= HISTORY_WEEKS {
        history.drain(..=history.len() - HISTORY_WEEKS);
    }
    history.push(value as f32);
}

impl Listing {
    fn others(&self) -> u64 {
        self.state + self.households + self.investors.values().sum::<u64>()
    }

    /// Shares still with the founders.
    pub fn founders(&self) -> u64 {
        self.shares.saturating_sub(self.others())
    }

    /// What all the shares are worth at today's price.
    pub fn worth(&self) -> f64 {
        self.price * self.shares as f64
    }

    /// Shares the founders will still sell at the market price.
    fn on_offer(&self) -> u64 {
        self.founders()
            .saturating_sub(self.shares * FOUNDERS_KEEP / 100)
    }

    /// The company holding more than half of it, if one does.
    pub fn controller(&self) -> Option<CompanyId> {
        self.investors
            .iter()
            .find(|&(_, &held)| held * 2 > self.shares)
            .map(|(&id, _)| id)
    }
}

impl CompanyBook {
    pub fn exchange(&self, id: ExchangeId) -> Option<&Exchange> {
        self.exchanges.get(&id)
    }

    pub fn exchanges_of(&self, tag: CountryTag) -> impl Iterator<Item = &Exchange> {
        self.exchanges
            .values()
            .filter(move |exchange| exchange.country == tag)
    }

    pub fn exchanges_at(&self, province: u32) -> impl Iterator<Item = &Exchange> {
        self.exchanges
            .values()
            .filter(move |exchange| exchange.province == province)
    }

    /// Opens an exchange. Paying for it is the caller's business.
    pub fn open_exchange(
        &mut self,
        country: CountryTag,
        province: u32,
        state: u16,
        name: Option<String>,
        day: u64,
    ) -> ExchangeId {
        let name = match name {
            Some(key) => ExchangeName::Named(key),
            None => {
                let others = self
                    .exchanges_of(country)
                    .filter(|other| matches!(other.name, ExchangeName::Local { state: at, .. } if at == state))
                    .count();
                ExchangeName::Local {
                    state,
                    number: u8::try_from(others + 1).unwrap_or(u8::MAX),
                }
            }
        };
        self.next_exchange += 1;
        let id = self.next_exchange;
        self.exchanges.insert(
            id,
            Exchange {
                id,
                country,
                province,
                state,
                name,
                opened: day,
                history: Vec::new(),
            },
        );
        self.changed();
        id
    }

    /// Lists a company on an exchange. Its shares and price are set at the next reckoning.
    pub fn list(&mut self, company: CompanyId, exchange: ExchangeId) {
        if let Some(company) = self.get_mut(company)
            && company.listing.is_none()
        {
            company.listing = Some(Listing {
                exchange,
                ..Listing::default()
            });
            self.changed();
        }
    }

    /// What every company is worth: its bank, its buildings, the shares it holds and ten years of what it has
    /// been making, or less a year of what it has been losing.
    pub fn values(&self, catalogue: &Catalogue) -> HashMap<CompanyId, f64> {
        let mut values: HashMap<CompanyId, f64> = self
            .companies()
            .map(|company| {
                let weeks = if company.average < 0.0 {
                    WEEKS_OF_LOSSES
                } else {
                    WEEKS_OF_EARNINGS
                };
                (company.id, company.cash + company.average * weeks)
            })
            .collect();
        for ((_, building, good), owners) in self.lots() {
            let each = catalogue.subtype_cost(building, good).0 as f64 * ASSET_SHARE;
            for &(id, count) in owners {
                if let Some(value) = values.get_mut(&id) {
                    *value += each * f64::from(count);
                }
            }
        }
        for company in self.companies() {
            let Some(listing) = &company.listing else {
                continue;
            };
            for (holder, &held) in &listing.investors {
                if let Some(value) = values.get_mut(holder) {
                    *value += listing.price * held as f64;
                }
            }
        }
        values
    }

    /// Brings each listed company's price toward what it is worth, and gives a newly listed one its shares and
    /// first price, if prices are being set yet.
    fn reprice(&mut self, values: &HashMap<CompanyId, f64>, pricing: bool) {
        for company in self.companies_mut() {
            let value = values.get(&company.id).copied().unwrap_or(0.0);
            let Some(listing) = &mut company.listing else {
                continue;
            };
            if listing.shares == 0 {
                if !pricing {
                    continue;
                }
                let shares = (value / FIRST_PRICE).round().clamp(FEWEST_SHARES, 1e12);
                listing.shares = shares as u64;
                listing.price = (value / shares).max(LOWEST_PRICE);
                listing.before = listing.price;
                listing.households = listing.shares * listing.households_due.min(100) / 100;
                listing.households_due = 0;
            } else {
                let target = (value / listing.shares as f64).max(LOWEST_PRICE);
                listing.before = listing.price;
                listing.price =
                    (listing.price + (target - listing.price) * PRICE_STEP).max(LOWEST_PRICE);
            }
            record(
                &mut listing.history,
                (listing.price * 100.0).round() / 100.0,
            );
        }
        self.record_exchanges();
        self.changed();
    }

    /// Writes down what the shares traded on each exchange are worth this week.
    fn record_exchanges(&mut self) {
        let mut worth: BTreeMap<ExchangeId, f64> = BTreeMap::new();
        for company in self.companies() {
            if let Some(listing) = &company.listing
                && listing.shares > 0
            {
                *worth.entry(listing.exchange).or_default() += listing.worth();
            }
        }
        for (id, exchange) in &mut self.exchanges {
            // Nothing is drawn of an exchange before it has had anything to trade.
            let now = worth.get(id).copied().unwrap_or(0.0);
            if now > 0.0 || !exchange.history.is_empty() {
                record(&mut exchange.history, now.round());
            }
        }
    }

    /// Each listed company pays its shareholders, by the share, half of what it has been making and half of what
    /// its own shares paid it, if it has the money. What the government is paid comes back by country; households' is kept for
    /// their next week's spending.
    fn pay_dividends(&mut self) -> BTreeMap<CountryTag, f64> {
        let mut treasury: BTreeMap<CountryTag, f64> = BTreeMap::new();
        let mut households: BTreeMap<CountryTag, f64> = BTreeMap::new();
        let mut investors: BTreeMap<CompanyId, f64> = BTreeMap::new();
        for company in self.companies_mut() {
            let country = company.country;
            let income = company.average.max(0.0) + company.received.max(0.0);
            let cash = company.cash;
            let Some(listing) = &mut company.listing else {
                continue;
            };
            listing.dividend = 0.0;
            if listing.shares == 0 || income <= 0.0 {
                continue;
            }
            // The founders leave their part in the company, so only the others' leaves its bank.
            let each = income * DIVIDEND_SHARE / listing.shares as f64;
            let paid = each * listing.others() as f64;
            if cash < paid {
                continue;
            }
            company.cash -= paid;
            listing.dividend = each;
            *treasury.entry(country).or_default() += each * listing.state as f64;
            *households.entry(country).or_default() += each * listing.households as f64;
            for (&holder, &held) in &listing.investors {
                *investors.entry(holder).or_default() += each * held as f64;
            }
        }
        for company in self.companies_mut() {
            company.received = investors.get(&company.id).copied().unwrap_or(0.0);
            company.cash += company.received;
        }
        for (tag, amount) in households {
            *self.household_dividends.entry(tag).or_default() += amount;
        }
        self.changed();
        treasury
    }

    /// What households were paid on their shares and have not yet spent.
    pub fn take_household_dividends(&mut self, tag: CountryTag) -> f64 {
        self.household_dividends.remove(&tag).unwrap_or(0.0)
    }

    /// What the tax on share trades raised for a country last week.
    pub fn trade_tax(&self, tag: CountryTag) -> f64 {
        self.trade_tax.get(&tag).copied().unwrap_or(0.0)
    }

    /// What the government's shares paid it last week.
    pub fn state_dividends(&self, tag: CountryTag) -> f64 {
        self.state_dividends.get(&tag).copied().unwrap_or(0.0)
    }

    /// The listed companies of a country.
    pub fn listed_in(&self, tag: CountryTag) -> impl Iterator<Item = (&Company, &Listing)> {
        self.of_country(tag).filter_map(|company| {
            company
                .listing
                .as_ref()
                .filter(|listing| listing.shares > 0)
                .map(|listing| (company, listing))
        })
    }

    /// The exchange a company going public would pick: one in its own state, or else the one carrying fewest.
    fn exchange_for(&self, company: &Company) -> Option<ExchangeId> {
        let home = match &company.name {
            CompanyName::Local { state, .. } => Some(*state),
            CompanyName::Named(_) => None,
        };
        let carried = |id: ExchangeId| {
            self.of_country(company.country)
                .filter(|other| other.listing.as_ref().is_some_and(|l| l.exchange == id))
                .count()
        };
        self.exchanges_of(company.country)
            .min_by_key(|exchange| {
                (
                    Some(exchange.state) != home,
                    carried(exchange.id),
                    exchange.id,
                )
            })
            .map(|exchange| exchange.id)
    }

    /// The most valuable private company of a country that means to go public does. A third never do.
    fn take_on_one(&mut self, tag: CountryTag, values: &HashMap<CompanyId, f64>, day: u64) {
        let worth = |id: CompanyId| values.get(&id).copied().unwrap_or(0.0);
        let Some(next) = self
            .of_country(tag)
            .filter(|company| {
                company.listing.is_none()
                    && company.id % 3 != 0
                    && company.average + company.received > 0.0
                    && worth(company.id) >= WORTH_LISTING
            })
            .max_by(|a, b| worth(a.id).total_cmp(&worth(b.id)))
        else {
            return;
        };
        let Some(exchange) = self.exchange_for(next) else {
            return;
        };
        let (id, company) = (next.id, next.name.clone());
        self.list(id, exchange);
        if let Some(at) = self.exchange(exchange).map(|at| at.name.clone()) {
            self.report(
                tag,
                day,
                Event::Listed {
                    company,
                    exchange: at,
                },
            );
        }
    }

    /// Sets up a country's investment companies, those of `companies.csv`, with money to start on.
    fn open_investors(&mut self, tag: CountryTag, catalogue: &Catalogue, year: i32) {
        let named: Vec<NamedCompany> = catalogue
            .named_companies()
            .iter()
            .filter(|company| {
                company.country == tag
                    && company.trading_in(year)
                    && company.sectors.contains(&Sector::Finance)
            })
            .cloned()
            .collect();
        if named.is_empty() {
            return;
        }
        let each = self.investment_fund(tag, catalogue) / named.len() as f64;
        for company in named {
            let id = self.found(tag, CompanyName::Named(company.key), company.sectors);
            self.pay(id, each);
        }
    }

    /// What a country's investment companies start with between them: a small part of what its companies have
    /// built.
    fn investment_fund(&self, tag: CountryTag, catalogue: &Catalogue) -> f64 {
        self.lots()
            .filter(|((plot, ..), _)| plot.owner == tag)
            .map(|((_, building, good), owners)| {
                let count: u32 = owners.iter().map(|(_, count)| count).sum();
                catalogue.subtype_cost(building, good).0 as f64 * f64::from(count)
            })
            .sum::<f64>()
            * INVESTORS_START_WITH
    }

    /// The week's dealing between one holder and another, which leaves each kind of holder with as much as before:
    /// only the tax on it moves. The government's shares are not dealt in. Households pay out of what they were
    /// saving, investment companies out of their banks, and founders from outside the game's money. Returns the tax.
    fn change_hands(&mut self, tag: CountryTag, tax: f64) -> f64 {
        let part = turnover(tax) * tax;
        let mut raised = 0.0;
        let mut investors: BTreeMap<CompanyId, f64> = BTreeMap::new();
        for (_, listing) in self.listed_in(tag) {
            raised += (listing.shares - listing.state) as f64 * listing.price * part;
            for (&holder, &held) in &listing.investors {
                *investors.entry(holder).or_default() += held as f64 * listing.price * part;
            }
        }
        for (holder, due) in investors {
            self.pay(holder, -due);
        }
        raised
    }

    /// Households put some of their savings into the shares on offer, more into the bigger companies, and get out
    /// of those losing money. Returns the tax raised.
    fn households_trade(&mut self, tag: CountryTag, savings: f64, tax: f64) -> f64 {
        let offered: f64 = self
            .listed_in(tag)
            .filter(|(company, listing)| listing.on_offer() > 0 && company.average >= 0.0)
            .map(|(_, listing)| listing.worth())
            .sum();
        let money = savings.max(0.0) * HOUSEHOLDS_INVEST;
        let mut raised = 0.0;
        let mut sold_for = 0.0;
        for company in self.companies_mut() {
            if company.country != tag {
                continue;
            }
            let (average, received) = (company.average, company.received);
            let Some(listing) = &mut company.listing else {
                continue;
            };
            if listing.shares == 0 {
                continue;
            }
            if average + received < 0.0 {
                let sold = listing.households.div_ceil(20);
                listing.households -= sold;
                let paid = sold as f64 * listing.price;
                sold_for += paid * (1.0 - tax);
                raised += paid * tax;
            } else if average >= 0.0 && offered > 0.0 && listing.on_offer() > 0 {
                let part = money * listing.worth() / offered;
                let bought =
                    ((part / (listing.price * (1.0 + tax))) as u64).min(listing.on_offer());
                listing.households += bought;
                raised += bought as f64 * listing.price * tax;
            }
        }
        *self.household_dividends.entry(tag).or_default() += sold_for;
        self.changed();
        raised
    }

    /// Investment companies buy what pays best for its price and sell what has stopped paying, and now and then
    /// one that already holds a good part of a company takes it over. Returns the tax raised.
    fn investors_trade(&mut self, tag: CountryTag, tax: f64, day: u64, takeovers: bool) -> f64 {
        let investors: Vec<(CompanyId, f64)> = self
            .of_country(tag)
            .filter(|company| company.sectors.contains(&Sector::Finance))
            .map(|company| (company.id, company.cash))
            .collect();
        let mut raised = 0.0;
        let mut taken = false;
        for (investor, cash) in investors {
            // Sells a tenth of what it holds in companies that are losing money.
            let mut got = 0.0;
            for company in self.companies_mut() {
                let losing = company.average + company.received < 0.0;
                let Some(listing) = &mut company.listing else {
                    continue;
                };
                if !losing {
                    continue;
                }
                if let Some(held) = listing.investors.get_mut(&investor) {
                    let sold = held.div_ceil(10);
                    *held -= sold;
                    let paid = sold as f64 * listing.price;
                    got += paid * (1.0 - tax);
                    raised += paid * tax;
                    if *held == 0 {
                        listing.investors.remove(&investor);
                    }
                }
            }
            self.pay(investor, got);

            let budget = (cash + got - INVESTOR_RESERVE).max(0.0) * 0.1;
            let best = self
                .listed_in(tag)
                .filter(|(company, listing)| {
                    company.id != investor
                        && !company.sectors.contains(&Sector::Finance)
                        && company.average > 0.0
                        && listing.on_offer() > 0
                        && listing.investors.get(&investor).copied().unwrap_or(0) * 100
                            < listing.shares * INVESTOR_MOST
                })
                .max_by(|a, b| (a.0.average / a.1.worth()).total_cmp(&(b.0.average / b.1.worth())))
                .map(|(company, _)| company.id);
            let mut spent = 0.0;
            if let Some(listing) = best
                .and_then(|id| self.get_mut(id))
                .and_then(|company| company.listing.as_mut())
            {
                let held = listing.investors.get(&investor).copied().unwrap_or(0);
                let room = (listing.shares * INVESTOR_MOST / 100).saturating_sub(held);
                let bought = ((budget / (listing.price * (1.0 + tax))) as u64)
                    .min(listing.on_offer())
                    .min(room);
                if bought > 0 {
                    *listing.investors.entry(investor).or_default() += bought;
                    spent = bought as f64 * listing.price;
                    raised += spent * tax;
                }
            }
            self.pay(investor, -spent * (1.0 + tax));

            if takeovers && !taken {
                let (paid, levied) = self.take_over(tag, investor, tax, day);
                taken = paid > 0.0;
                raised += levied;
            }
        }
        raised
    }

    /// `investor` buys a company it holds a quarter of up to just over half, at a fifth over the price, if it can
    /// pay. The company carries on under its own name. Returns what it paid and the tax on it.
    fn take_over(
        &mut self,
        tag: CountryTag,
        investor: CompanyId,
        tax: f64,
        day: u64,
    ) -> (f64, f64) {
        let cash = self.get(investor).map_or(0.0, |company| company.cash) - INVESTOR_RESERVE;
        let target = self
            .listed_in(tag)
            .filter(|(company, listing)| {
                let held = listing.investors.get(&investor).copied().unwrap_or(0);
                let need = (listing.shares / 2 + 1).saturating_sub(held);
                company.average > 0.0
                    && listing.controller().is_none()
                    && held * 100 >= listing.shares * TAKEOVER_FROM
                    // The government's shares are not to be had this way.
                    && need <= listing.founders() + listing.households
                    && need as f64 * listing.price * TAKEOVER_PREMIUM * (1.0 + tax) <= cash
            })
            .map(|(company, _)| company.id)
            .next();
        let Some(target) = target else {
            return (0.0, 0.0);
        };
        let Some(company) = self.get_mut(target) else {
            return (0.0, 0.0);
        };
        let other = company.name.clone();
        let Some(listing) = company.listing.as_mut() else {
            return (0.0, 0.0);
        };
        let held = listing.investors.get(&investor).copied().unwrap_or(0);
        let need = (listing.shares / 2 + 1).saturating_sub(held);
        let from_founders = need.min(listing.founders());
        let from_households = need - from_founders;
        let price = listing.price * TAKEOVER_PREMIUM;
        listing.households -= from_households;
        *listing.investors.entry(investor).or_default() += need;
        let paid = need as f64 * price;
        *self.household_dividends.entry(tag).or_default() += from_households as f64 * price;
        self.pay(investor, -paid * (1.0 + tax));
        if let Some(buyer) = self.get(investor).map(|company| company.name.clone()) {
            self.report(
                tag,
                day,
                Event::TookControl {
                    company: buyer,
                    other,
                },
            );
        }
        (paid, paid * tax)
    }
}

/// Why a government's order for shares or an exchange did not go through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// The treasury cannot pay.
    Money,
    /// It already holds all it may.
    Most,
    /// There is nobody to buy from, or nothing to sell.
    Nothing,
}

impl GameState {
    /// The week on the exchanges, once the companies have been paid and have dealt with each other: earnings are
    /// smoothed, prices move, dividends are paid, a company may go public, and households and investment companies
    /// trade.
    pub fn run_exchanges(&mut self, catalogue: &Catalogue) {
        if self.companies.exchanges.is_empty() {
            return;
        }
        // Until prices are set, only the latest week counts.
        let pricing = self.days_elapsed >= FIRST_PRICING_DAY;
        let smoothing = if pricing { SMOOTHED_OVER } else { 1.0 };
        self.companies.smooth_earnings(smoothing);
        let values = self.companies.values(catalogue);
        self.companies.reprice(&values, pricing);
        let dividends = self.companies.pay_dividends();
        for (&tag, &amount) in &dividends {
            if let Some(country) = self.countries.get_mut(&tag) {
                country.treasury += Money(amount.round() as i64);
            }
        }
        self.companies.state_dividends = dividends;
        self.companies.trade_tax.clear();

        let week = self.days_elapsed / 7;
        let day = self.days_elapsed;
        let tags: Vec<CountryTag> = self.countries.keys().copied().collect();
        for (turn, tag) in tags.into_iter().enumerate() {
            if self.companies.exchanges_of(tag).next().is_none() {
                continue;
            }
            // Countries take their turns in different weeks.
            let turn = week + turn as u64;
            if turn % WEEKS_BETWEEN_LISTINGS == 0 {
                self.companies.take_on_one(tag, &values, day);
            }
            let Some(country) = self.countries.get(&tag) else {
                continue;
            };
            let tax = if self.taxes_enabled {
                f64::from(country.tax_policy.share_trade.clamp(0.0, 1.0))
            } else {
                0.0
            };
            let savings: f64 = country
                .market
                .classes()
                .iter()
                .map(|class| f64::from(class.saved))
                .sum();
            let raised = self.companies.change_hands(tag, tax)
                + self.companies.households_trade(tag, savings, tax)
                + self.companies.investors_trade(
                    tag,
                    tax,
                    day,
                    turn % WEEKS_BETWEEN_TAKEOVERS == 0,
                );
            if raised > 0.0 {
                self.companies.trade_tax.insert(tag, raised);
                if let Some(country) = self.countries.get_mut(&tag) {
                    country.treasury += Money(raised.round() as i64);
                }
            }
        }
    }

    /// Opens a stock exchange for a government in one of its provinces, paid from the treasury.
    pub fn found_exchange(
        &mut self,
        tag: CountryTag,
        province: u32,
        state: u16,
        catalogue: Option<&Catalogue>,
    ) -> Result<ExchangeId, Refused> {
        let country = self.countries.get_mut(&tag).ok_or(Refused::Nothing)?;
        if country.treasury.0 < EXCHANGE_COST {
            return Err(Refused::Money);
        }
        country.treasury -= Money(EXCHANGE_COST);
        let id = self
            .companies
            .open_exchange(tag, province, state, None, self.days_elapsed);
        // Somebody to deal in the shares, if the country has nobody yet.
        let dealers = self
            .companies
            .of_country(tag)
            .any(|company| company.sectors.contains(&Sector::Finance));
        if let Some(catalogue) = catalogue
            && !dealers
        {
            let fund = self.companies.investment_fund(tag, catalogue);
            self.companies.open(tag, state, Sector::Finance, fund);
        }
        if let Some(exchange) = self.companies.exchange(id).map(|at| at.name.clone()) {
            self.companies
                .report(tag, self.days_elapsed, Event::ExchangeOpened { exchange });
        }
        Ok(id)
    }

    /// The government buys `percent` hundredths of a listed company's shares, or as much of that as it may hold,
    /// can pay for and can find. Returns how many shares.
    pub fn state_buys_shares(&mut self, company: CompanyId, percent: u32) -> Result<u64, Refused> {
        let found = self.companies.get(company).ok_or(Refused::Nothing)?;
        let tag = found.country;
        let listing = found.listing.as_ref().ok_or(Refused::Nothing)?;
        let may = (listing.shares * STATE_MOST / 100).saturating_sub(listing.state);
        if may == 0 {
            return Err(Refused::Most);
        }
        let price = listing.price;
        let treasury = self.countries.get(&tag).map_or(0, |c| c.treasury.0.max(0));
        let wanted = (listing.shares * u64::from(percent) / 100)
            .max(1)
            .min(may)
            .min(listing.founders() + listing.households);
        let count = wanted.min((treasury as f64 / price) as u64);
        if count == 0 {
            return Err(if wanted == 0 {
                Refused::Nothing
            } else {
                Refused::Money
            });
        }
        let cost = count as f64 * price;
        let listing = self
            .companies
            .get_mut(company)
            .and_then(|company| company.listing.as_mut())
            .ok_or(Refused::Nothing)?;
        let from_households = count - count.min(listing.founders());
        listing.households -= from_households;
        listing.state += count;
        *self.companies.household_dividends.entry(tag).or_default() +=
            from_households as f64 * price;
        self.companies.changed();
        if let Some(country) = self.countries.get_mut(&tag) {
            country.treasury -= Money((cost.round() as i64).min(treasury));
        }
        Ok(count)
    }

    /// The government sells `percent` hundredths of a company's shares, or all it holds if that is less.
    pub fn state_sells_shares(&mut self, company: CompanyId, percent: u32) -> Result<u64, Refused> {
        let found = self.companies.get_mut(company).ok_or(Refused::Nothing)?;
        let tag = found.country;
        let listing = found.listing.as_mut().ok_or(Refused::Nothing)?;
        let count = (listing.shares * u64::from(percent) / 100)
            .max(1)
            .min(listing.state);
        if count == 0 {
            return Err(Refused::Nothing);
        }
        listing.state -= count;
        let paid = count as f64 * listing.price;
        self.companies.changed();
        if let Some(country) = self.countries.get_mut(&tag) {
            country.treasury += Money(paid.round() as i64);
        }
        Ok(count)
    }

    /// Pays a listed company's shareholders `price` for each of its shares, as when it is bought outright: the
    /// government into its treasury, households for their next week, companies into their banks.
    pub(crate) fn pay_off_shareholders(&mut self, listing: &Listing, tag: CountryTag, price: f64) {
        if let Some(country) = self.countries.get_mut(&tag) {
            country.treasury += Money((listing.state as f64 * price).round() as i64);
        }
        *self.companies.household_dividends.entry(tag).or_default() +=
            listing.households as f64 * price;
        for (&holder, &held) in &listing.investors {
            self.companies.pay(holder, held as f64 * price);
        }
    }

    /// Lists on the exchanges of a new campaign the companies that were public already: those with names of their
    /// own, households holding some of each. Investment companies start with money to put into the others.
    pub fn open_first_exchanges(
        &mut self,
        catalogue: &Catalogue,
        exchanges: &[(String, CountryTag, u32, u16)],
    ) {
        if self.companies.exchanges_opened {
            return;
        }
        self.companies.exchanges_opened = true;
        for (key, tag, province, state) in exchanges {
            self.companies
                .open_exchange(*tag, *province, *state, Some(key.clone()), 0);
        }
        let tags: Vec<CountryTag> = self.countries.keys().copied().collect();
        let year = self.date.year();
        for tag in tags {
            if self.companies.exchanges_of(tag).next().is_none() {
                continue;
            }
            self.companies.open_investors(tag, catalogue, year);
            let public: Vec<CompanyId> = self
                .companies
                .of_country(tag)
                .filter(|company| matches!(company.name, CompanyName::Named(_)))
                .map(|company| company.id)
                .collect();
            for id in public {
                let company = self.companies.get(id);
                let Some(exchange) = company.and_then(|c| self.companies.exchange_for(c)) else {
                    continue;
                };
                self.companies.list(id, exchange);
                if let Some(listing) = self
                    .companies
                    .get_mut(id)
                    .and_then(|company| company.listing.as_mut())
                {
                    listing.households_due = HOUSEHOLDS_AT_START;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::ScenarioId;

    fn usa() -> CountryTag {
        CountryTag::new("USA").unwrap()
    }

    fn assets() -> Catalogue {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        Catalogue::load(&assets).unwrap()
    }

    /// A country with an exchange and one listed company with 100,000 in the bank making 100 a week.
    fn listed() -> (GameState, Catalogue, CompanyId) {
        let catalogue = assets();
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        state.days_elapsed = FIRST_PRICING_DAY;
        let mut country = crate::country::Country::new(usa(), "USA");
        country.treasury = Money(1_000_000);
        state.countries.insert(usa(), country);
        let exchange = state.companies.open_exchange(usa(), 1, 1, None, 0);
        let id = state.companies.open(usa(), 1, Sector::Food, 100_000.0);
        state.companies.get_mut(id).unwrap().profit = 100.0;
        state.companies.list(id, exchange);
        state.run_exchanges(&catalogue);
        (state, catalogue, id)
    }

    fn listing(state: &GameState, id: CompanyId) -> Listing {
        state.companies.get(id).unwrap().listing.clone().unwrap()
    }

    #[test]
    fn shares_change_hands_every_week_and_a_higher_tax_slows_it_without_raising_much_more() {
        let (mut state, catalogue, id) = listed();
        state
            .countries
            .get_mut(&usa())
            .unwrap()
            .tax_policy
            .share_trade = 0.01;
        state.run_exchanges(&catalogue);
        let now = listing(&state, id);
        let expected = (now.shares - now.state) as f64 * now.price * turnover(0.01) * 0.01;
        assert!(expected > 1.0);
        assert!((state.companies.trade_tax(usa()) - expected).abs() < 0.01);
        // Ten times the tax raises more, but nothing like ten times as much.
        let raised = |tax: f64| turnover(tax) * tax;
        assert!(raised(0.1) > raised(0.01) && raised(0.1) < 1.5 * raised(0.01));
        assert_eq!(raised(0.0), 0.0);

        // The government's own shares are not dealt in.
        let shares = now.shares;
        state
            .companies
            .get_mut(id)
            .unwrap()
            .listing
            .as_mut()
            .unwrap()
            .state = shares;
        state.run_exchanges(&catalogue);
        assert_eq!(state.companies.trade_tax(usa()), 0.0);
    }

    #[test]
    fn prices_and_an_exchanges_worth_are_written_down_each_week_for_five_years() {
        let (mut state, catalogue, id) = listed();
        for _ in 0..HISTORY_WEEKS + 3 {
            state.run_exchanges(&catalogue);
        }
        let now = listing(&state, id);
        assert_eq!(now.history.len(), HISTORY_WEEKS);
        assert!((f64::from(*now.history.last().unwrap()) - now.price).abs() < 0.01);
        let exchange = state.companies.exchange(now.exchange).unwrap();
        assert_eq!(exchange.history.len(), HISTORY_WEEKS);
        assert!((f64::from(*exchange.history.last().unwrap()) - now.worth()).abs() < 1.0);
    }

    #[test]
    fn a_listed_company_is_priced_on_what_it_has_and_makes_and_pays_its_shareholders() {
        let (mut state, catalogue, id) = listed();
        let first = listing(&state, id);
        // 100,000 in the bank and ten years of 100 a week.
        assert!(
            (first.worth() - 152_000.0).abs() < 1_000.0,
            "{}",
            first.worth()
        );
        assert!(first.dividend > 0.0);
        // It earns less, and the price eases toward the new worth without jumping there.
        state.companies.get_mut(id).unwrap().profit = -100.0;
        state.run_exchanges(&catalogue);
        let after = listing(&state, id);
        assert!(after.price < first.price && after.price > first.price * 0.9);
    }

    #[test]
    fn no_share_is_priced_before_a_campaign_is_a_quarter_old() {
        let (mut state, catalogue, id) = listed();
        state
            .companies
            .get_mut(id)
            .unwrap()
            .listing
            .as_mut()
            .unwrap()
            .shares = 0;
        state.days_elapsed = FIRST_PRICING_DAY - 7;
        state.run_exchanges(&catalogue);
        assert_eq!(listing(&state, id).shares, 0);
        // A year of losses is taken off what it has, not ten.
        state.companies.get_mut(id).unwrap().profit = -100.0;
        state.days_elapsed = FIRST_PRICING_DAY;
        state.run_exchanges(&catalogue);
        assert!(listing(&state, id).worth() > 80_000.0);
    }

    #[test]
    fn the_government_never_holds_more_than_forty_nine_hundredths() {
        let (mut state, _, id) = listed();
        let shares = listing(&state, id).shares;
        let before = state.country(usa()).unwrap().treasury;
        assert_eq!(state.state_buys_shares(id, 100).unwrap(), shares * 49 / 100);
        assert_eq!(state.state_buys_shares(id, 1), Err(Refused::Most));
        assert!(state.country(usa()).unwrap().treasury.0 < before.0);
        assert_eq!(
            state.state_sells_shares(id, 100).unwrap(),
            shares * 49 / 100
        );
        assert_eq!(state.state_sells_shares(id, 1), Err(Refused::Nothing));
    }

    #[test]
    fn households_and_investors_buy_shares_and_the_trades_are_taxed() {
        let (mut state, _, id) = listed();
        let shares = listing(&state, id).shares;
        let tax = state.companies.households_trade(usa(), 100_000.0, 0.01);
        let held = listing(&state, id).households;
        assert!(held > 0 && tax > 0.0);
        let investor = state.companies.open(usa(), 1, Sector::Finance, 1_000_000.0);
        for _ in 0..20 {
            state.companies.investors_trade(usa(), 0.01, 0, false);
        }
        let theirs = listing(&state, id).investors[&investor];
        assert!(theirs * 100 <= shares * INVESTOR_MOST);
        assert!(listing(&state, id).founders() * 100 >= shares * FOUNDERS_KEEP);
        // Holding a quarter, it takes the company over and lets it carry on.
        state.companies.investors_trade(usa(), 0.01, 0, true);
        assert_eq!(listing(&state, id).controller(), Some(investor));
        assert!(state.companies.get(id).is_some());
    }

    #[test]
    fn a_government_pays_for_an_exchange_and_cannot_open_one_it_cannot_pay_for() {
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        let mut country = crate::country::Country::new(usa(), "USA");
        country.treasury = Money(EXCHANGE_COST + 5);
        state.countries.insert(usa(), country);
        assert!(state.found_exchange(usa(), 1, 1, None).is_ok());
        assert_eq!(state.country(usa()).unwrap().treasury, Money(5));
        assert_eq!(state.found_exchange(usa(), 1, 1, None), Err(Refused::Money));
        assert_eq!(state.companies.exchanges_of(usa()).count(), 1);
    }

    #[test]
    fn a_private_company_goes_public_once_there_is_an_exchange_to_take_it() {
        let (mut state, catalogue, _) = listed();
        let other = state.companies.open(usa(), 1, Sector::Food, 500_000.0);
        // A third stay private whatever happens; this one does not.
        assert_ne!(other % 3, 0);
        state.companies.get_mut(other).unwrap().profit = 50.0;
        for week in 0..8 {
            state.days_elapsed = FIRST_PRICING_DAY + week * 7;
            state.run_exchanges(&catalogue);
        }
        assert!(listing(&state, other).shares > 0);
    }
}
