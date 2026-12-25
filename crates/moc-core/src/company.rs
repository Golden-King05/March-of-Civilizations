//! Companies: who owns a country's farms, mines and works (`docs/companies.md`).
//!
//! A building stands where it stands whoever owns it; this is only the record of whose it is. A company holds a
//! number of the buildings of one building subtype in one province, and the state has what no company holds. So
//! nothing that changes the buildings has to know about owners: whatever is left after a change is put right by
//! [`CompanyBook::reconcile`], and anything new is the state's until somebody is given it.
//!
//! The state keeps the schools, public works, power stations and the lines of transport. Everything else is the
//! business of one line or another ([`Sector`]), and starts a campaign in the hands of companies.
//!
//! Each week a company is credited with its share of what its buildings made or lost. The company pays the company
//! tax on the total, if there is one, rather than a tax on each building: a building the state owns pays the state
//! its share of that building's profit, as before.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use crate::country::CountryTag;
use crate::economy::{Building, Catalogue, GoodId};
use crate::exchange::{Exchange, ExchangeId, ExchangeName, Listing};
use crate::industry::{IndustryLedger, Plot};

pub type CompanyId = u32;

/// One lot of buildings that can have owners: a building subtype in a province. The good is none for buildings not
/// yet set to anything.
pub type Lot = (Plot, Building, Option<GoodId>);

/// A line of business: what a company sets out to make.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Sector {
    Grain,
    Produce,
    Plantation,
    Ranching,
    Fishing,
    Hunting,
    Timber,
    Mining,
    Materials,
    Energy,
    Metals,
    Machinery,
    Food,
    Dairy,
    Textiles,
    Candles,
    Vehicles,
    Shipbuilding,
    Housing,
    /// Buying and selling the shares of other companies. No building is of this line.
    Finance,
}

impl Sector {
    pub const ALL: &[Sector] = &[
        Sector::Grain,
        Sector::Produce,
        Sector::Plantation,
        Sector::Ranching,
        Sector::Fishing,
        Sector::Hunting,
        Sector::Timber,
        Sector::Mining,
        Sector::Materials,
        Sector::Energy,
        Sector::Metals,
        Sector::Machinery,
        Sector::Food,
        Sector::Dairy,
        Sector::Textiles,
        Sector::Candles,
        Sector::Vehicles,
        Sector::Shipbuilding,
        Sector::Housing,
        Sector::Finance,
    ];

    /// The key the data files use.
    pub fn key(self) -> &'static str {
        match self {
            Sector::Grain => "grain",
            Sector::Produce => "produce",
            Sector::Plantation => "plantation",
            Sector::Ranching => "ranching",
            Sector::Fishing => "fishing",
            Sector::Hunting => "hunting",
            Sector::Timber => "timber",
            Sector::Mining => "mining",
            Sector::Materials => "materials",
            Sector::Energy => "energy",
            Sector::Metals => "metals",
            Sector::Machinery => "machinery",
            Sector::Food => "food",
            Sector::Dairy => "dairy",
            Sector::Textiles => "textiles",
            Sector::Candles => "candles",
            Sector::Vehicles => "vehicles",
            Sector::Shipbuilding => "shipbuilding",
            Sector::Housing => "housing",
            Sector::Finance => "finance",
        }
    }

    pub fn from_key(key: &str) -> Option<Sector> {
        Sector::ALL
            .iter()
            .copied()
            .find(|sector| sector.key() == key)
    }

    /// The line of business of a building making a good of this category (`goods.csv`), or none where the state
    /// keeps it: schools, public works, power and transport.
    pub fn of(building: Building, category: Option<&str>) -> Option<Sector> {
        Some(match building {
            Building::School
            | Building::PublicWorks
            | Building::FossilPowerPlant
            | Building::RenewablePowerPlant
            | Building::NuclearPowerPlant
            | Building::Substation
            | Building::Pipeline
            | Building::Canal
            | Building::Port
            | Building::FreightDepot => return None,
            Building::Field => match category {
                Some("produce" | "flower") => Sector::Produce,
                Some("stimulant" | "industrial" | "oil_crop" | "fibre") => Sector::Plantation,
                _ => Sector::Grain,
            },
            Building::Pasture => Sector::Ranching,
            Building::Fishery => Sector::Fishing,
            Building::HuntingPost => Sector::Hunting,
            Building::LumberCamp | Building::Sawmill => Sector::Timber,
            Building::SurfaceMine | Building::Mineshaft | Building::BoreWell => Sector::Mining,
            Building::Quarry | Building::Kiln => Sector::Materials,
            Building::OilWell | Building::Refinery => Sector::Energy,
            Building::Smelter => Sector::Metals,
            Building::IndustrialMill => match category {
                Some("equipment") => Sector::Machinery,
                _ => Sector::Metals,
            },
            Building::OilPress
            | Building::FoodWorks
            | Building::Cannery
            | Building::FlourMill
            | Building::Bakery
            | Building::IndustrialBakery
            | Building::LeavenWorks => Sector::Food,
            Building::Creamery | Building::FactoryCreamery => Sector::Dairy,
            Building::TextileMill | Building::SpinningMill => Sector::Textiles,
            Building::Apiary | Building::CandleMaker => Sector::Candles,
            Building::PartsWorks | Building::VehiclePlant => Sector::Vehicles,
            Building::DryDock => Sector::Shipbuilding,
            Building::Housing => Sector::Housing,
        })
    }

    /// The line of business of one lot.
    pub fn of_lot(
        building: Building,
        good: Option<GoodId>,
        catalogue: &Catalogue,
    ) -> Option<Sector> {
        let category = good
            .and_then(|good| catalogue.get(good))
            .map(|good| good.category.as_str());
        Sector::of(building, category)
    }

    /// What it is called in a list.
    pub fn label(self) -> String {
        match self {
            Sector::Grain => crate::tr!("company.sector.grain"),
            Sector::Produce => crate::tr!("company.sector.produce"),
            Sector::Plantation => crate::tr!("company.sector.plantation"),
            Sector::Ranching => crate::tr!("company.sector.ranching"),
            Sector::Fishing => crate::tr!("company.sector.fishing"),
            Sector::Hunting => crate::tr!("company.sector.hunting"),
            Sector::Timber => crate::tr!("company.sector.timber"),
            Sector::Mining => crate::tr!("company.sector.mining"),
            Sector::Materials => crate::tr!("company.sector.materials"),
            Sector::Energy => crate::tr!("company.sector.energy"),
            Sector::Metals => crate::tr!("company.sector.metals"),
            Sector::Machinery => crate::tr!("company.sector.machinery"),
            Sector::Food => crate::tr!("company.sector.food"),
            Sector::Dairy => crate::tr!("company.sector.dairy"),
            Sector::Textiles => crate::tr!("company.sector.textiles"),
            Sector::Candles => crate::tr!("company.sector.candles"),
            Sector::Vehicles => crate::tr!("company.sector.vehicles"),
            Sector::Shipbuilding => crate::tr!("company.sector.shipbuilding"),
            Sector::Housing => crate::tr!("company.sector.housing"),
            Sector::Finance => crate::tr!("company.sector.finance"),
        }
    }

    /// The name of a company of this line that is called after a place.
    fn named_after(self, place: &str) -> String {
        match self {
            Sector::Grain => crate::tr!("company.local.grain", place = place),
            Sector::Produce => crate::tr!("company.local.produce", place = place),
            Sector::Plantation => crate::tr!("company.local.plantation", place = place),
            Sector::Ranching => crate::tr!("company.local.ranching", place = place),
            Sector::Fishing => crate::tr!("company.local.fishing", place = place),
            Sector::Hunting => crate::tr!("company.local.hunting", place = place),
            Sector::Timber => crate::tr!("company.local.timber", place = place),
            Sector::Mining => crate::tr!("company.local.mining", place = place),
            Sector::Materials => crate::tr!("company.local.materials", place = place),
            Sector::Energy => crate::tr!("company.local.energy", place = place),
            Sector::Metals => crate::tr!("company.local.metals", place = place),
            Sector::Machinery => crate::tr!("company.local.machinery", place = place),
            Sector::Food => crate::tr!("company.local.food", place = place),
            Sector::Dairy => crate::tr!("company.local.dairy", place = place),
            Sector::Textiles => crate::tr!("company.local.textiles", place = place),
            Sector::Candles => crate::tr!("company.local.candles", place = place),
            Sector::Vehicles => crate::tr!("company.local.vehicles", place = place),
            Sector::Shipbuilding => crate::tr!("company.local.shipbuilding", place = place),
            Sector::Housing => crate::tr!("company.local.housing", place = place),
            Sector::Finance => crate::tr!("company.local.finance", place = place),
        }
    }
}

/// A company with a name of its own, from `companies.csv`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedCompany {
    pub key: String,
    /// The name as the file has it; [`NamedCompany::name`] is it in the language in use.
    pub english: String,
    pub country: CountryTag,
    pub from: Option<i32>,
    pub until: Option<i32>,
    pub sectors: Vec<Sector>,
}

impl NamedCompany {
    pub fn name(&self) -> String {
        crate::i18n::data(&format!("company.{}.name", self.key), &self.english)
    }

    pub fn trading_in(&self, year: i32) -> bool {
        self.from.is_none_or(|from| year >= from) && self.until.is_none_or(|until| year <= until)
    }
}

/// What a company is called.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompanyName {
    /// One of `companies.csv`, by its key.
    Named(String),
    /// After the state it mostly works in. `number` tells apart several of one line in one state, from one.
    Local {
        state: u16,
        sector: Sector,
        number: u8,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Company {
    pub id: CompanyId,
    pub country: CountryTag,
    pub name: CompanyName,
    /// Its lines of business: what it makes, and so what it buys and builds.
    pub sectors: Vec<Sector>,
    /// What it has in the bank, in GSC. It can go below nothing.
    pub cash: f64,
    /// What its buildings made last week, before tax. A loss is below nothing.
    #[serde(default)]
    pub profit: f64,
    /// The company tax it paid last week.
    #[serde(default)]
    pub tax: f64,
    /// How many weeks running it has had less than nothing in the bank.
    #[serde(default)]
    pub broke_weeks: u16,
    /// What it has been making a week, smoothed over some months.
    #[serde(default)]
    pub average: f64,
    /// What other companies' shares paid it last week.
    #[serde(default)]
    pub received: f64,
    /// Its place on a stock exchange. None is a private company.
    #[serde(default)]
    pub listing: Option<Listing>,
}

/// Something that happened among a country's companies.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct News {
    /// The day of the campaign it happened on.
    pub day: u64,
    pub event: Event,
}

/// Companies are named rather than pointed at, since some of these are the end of one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Event {
    Founded {
        company: CompanyName,
    },
    /// It began putting up buildings, or changing them to another building subtype.
    Building {
        company: CompanyName,
        building: Building,
        good: Option<GoodId>,
        province: u32,
        count: u32,
    },
    /// Buildings changed hands, from the state if `from` is none.
    Bought {
        company: CompanyName,
        from: Option<CompanyName>,
        building: Building,
        good: Option<GoodId>,
        count: u32,
    },
    /// It bought another company outright.
    Absorbed {
        company: CompanyName,
        other: CompanyName,
    },
    Bankrupt {
        company: CompanyName,
    },
    /// The government opened a stock exchange.
    ExchangeOpened {
        exchange: ExchangeName,
    },
    /// A company's shares went on sale on an exchange.
    Listed {
        company: CompanyName,
        exchange: ExchangeName,
    },
    /// A company bought more than half of another's shares. The other carries on.
    TookControl {
        company: CompanyName,
        other: CompanyName,
    },
}

/// How many happenings are remembered for each country.
const NEWS_KEPT: usize = 20;

impl Company {
    /// What the player sees it called. `place` names a state.
    pub fn title(&self, catalogue: &Catalogue, place: impl Fn(u16) -> String) -> String {
        self.name.title(catalogue, place)
    }
}

impl CompanyName {
    /// What the player sees. `place` names a state.
    pub fn title(&self, catalogue: &Catalogue, place: impl Fn(u16) -> String) -> String {
        match self {
            CompanyName::Named(key) => catalogue
                .named_company(key)
                .map_or_else(|| key.clone(), NamedCompany::name),
            CompanyName::Local {
                state,
                sector,
                number,
            } => {
                let name = sector.named_after(&place(*state));
                if *number > 1 {
                    crate::tr!("company.local.numbered", name = name, number = number)
                } else {
                    name
                }
            }
        }
    }
}

/// Who holds the lots of one country, by province, to credit a week's profits by.
pub type ProfitIndex = HashMap<(CountryTag, u32, Building, GoodId), (u32, Vec<(CompanyId, u32)>)>;

/// The share of the price of its buildings a company starts a campaign with in the bank.
const STARTING_CASH_SHARE: f64 = 0.2;
/// How many buildings of a line a country has for each company of it, roughly, and the most it starts with.
const BUILDINGS_PER_COMPANY: u32 = 200;
const MOST_COMPANIES_A_LINE: usize = 5;

/// Every company, and which buildings are whose.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CompanyBook {
    companies: BTreeMap<CompanyId, Company>,
    #[serde(default, with = "crate::serde_pairs")]
    holdings: BTreeMap<Lot, Vec<(CompanyId, u32)>>,
    #[serde(default)]
    next: CompanyId,
    /// The countries whose companies have been set up, so that a saved game does not do it twice.
    #[serde(default)]
    seeded: BTreeSet<CountryTag>,
    /// The state's buildings its government has put up for sale.
    #[serde(default, with = "crate::serde_pairs")]
    for_sale: BTreeMap<Lot, u32>,
    /// What has happened lately among each country's companies, the latest last.
    #[serde(default)]
    news: BTreeMap<CountryTag, Vec<News>>,
    /// The stock exchanges standing (`exchange.rs`).
    #[serde(default)]
    pub(crate) exchanges: BTreeMap<ExchangeId, Exchange>,
    #[serde(default)]
    pub(crate) next_exchange: ExchangeId,
    /// Whether the exchanges a campaign starts with have been opened.
    #[serde(default)]
    pub(crate) exchanges_opened: bool,
    /// What households were paid for their shares and have yet to spend.
    #[serde(default)]
    pub(crate) household_dividends: BTreeMap<CountryTag, f64>,
    /// What the tax on share trades raised, and what the government's shares paid it, last week.
    #[serde(default)]
    pub(crate) trade_tax: BTreeMap<CountryTag, f64>,
    #[serde(default)]
    pub(crate) state_dividends: BTreeMap<CountryTag, f64>,
    /// Counts the changes made, so that a screen knows when to read the book again. Not saved.
    #[serde(skip)]
    revision: u64,
}

/// How many buildings of a lot stand.
pub fn standing(industry: &IndustryLedger, lot: Lot) -> u32 {
    let (plot, building, good) = lot;
    industry.get(plot, building).map_or(0, |here| match good {
        Some(good) => here.count_of(good),
        None => here.unassigned,
    })
}

impl CompanyBook {
    pub fn is_empty(&self) -> bool {
        self.companies.is_empty()
    }

    /// Changes whenever the companies or what they hold may have.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn get(&self, id: CompanyId) -> Option<&Company> {
        self.companies.get(&id)
    }

    pub fn companies(&self) -> impl Iterator<Item = &Company> {
        self.companies.values()
    }

    pub(crate) fn get_mut(&mut self, id: CompanyId) -> Option<&mut Company> {
        self.companies.get_mut(&id)
    }

    pub(crate) fn companies_mut(&mut self) -> impl Iterator<Item = &mut Company> {
        self.companies.values_mut()
    }

    pub(crate) fn changed(&mut self) {
        self.revision += 1;
    }

    /// Moves each company's smoothed earnings toward what it made last week.
    pub(crate) fn smooth_earnings(&mut self, weeks: f64) {
        for company in self.companies.values_mut() {
            if company.average == 0.0 {
                company.average = company.profit;
            } else {
                company.average += (company.profit - company.average) / weeks;
            }
        }
    }

    pub fn of_country(&self, tag: CountryTag) -> impl Iterator<Item = &Company> {
        self.companies()
            .filter(move |company| company.country == tag)
    }

    /// Who holds how many of a lot. The state has the rest.
    pub fn owners(&self, lot: Lot) -> &[(CompanyId, u32)] {
        self.holdings.get(&lot).map_or(&[], Vec::as_slice)
    }

    /// Every lot companies hold buildings of, with who holds how many.
    pub fn lots(&self) -> impl Iterator<Item = (Lot, &[(CompanyId, u32)])> {
        self.holdings
            .iter()
            .map(|(lot, owners)| (*lot, owners.as_slice()))
    }

    /// Every company holding buildings on a plot, once for each lot it holds there.
    pub fn owners_on(&self, plot: Plot) -> impl Iterator<Item = (CompanyId, u32)> + '_ {
        let first = *Building::ALL.iter().min().expect("there are buildings");
        self.holdings
            .range((plot, first, None)..)
            .take_while(move |((at, ..), _)| *at == plot)
            .flat_map(|(_, owners)| owners.iter().copied())
    }

    /// How many of a lot companies hold.
    pub fn privately_owned(&self, lot: Lot) -> u32 {
        self.owners(lot).iter().map(|(_, count)| count).sum()
    }

    /// How many of a lot the state holds.
    pub fn state_owned(&self, industry: &IndustryLedger, lot: Lot) -> u32 {
        standing(industry, lot).saturating_sub(self.privately_owned(lot))
    }

    /// Every lot a company holds buildings of, and how many.
    pub fn holdings_of(&self, id: CompanyId) -> impl Iterator<Item = (Lot, u32)> + '_ {
        self.holdings.iter().filter_map(move |(lot, owners)| {
            owners
                .iter()
                .find(|(owner, _)| *owner == id)
                .map(|(_, count)| (*lot, *count))
        })
    }

    /// [`CompanyBook::holdings_of`] for several companies at once: it reads every lot there is, so one reading
    /// does for all of them.
    pub(crate) fn holdings_of_each(
        &self,
        ids: &[CompanyId],
    ) -> BTreeMap<CompanyId, Vec<(Lot, u32)>> {
        let mut each: BTreeMap<CompanyId, Vec<(Lot, u32)>> =
            ids.iter().map(|&id| (id, Vec::new())).collect();
        if each.is_empty() {
            return each;
        }
        for (lot, owners) in &self.holdings {
            for (owner, count) in owners {
                if let Some(lots) = each.get_mut(owner)
                    && lots.last().is_none_or(|(last, _)| last != lot)
                {
                    lots.push((*lot, *count));
                }
            }
        }
        each
    }

    /// Moves up to `count` buildings of a lot from one owner to another; none is the state. Returns how many
    /// went: a company gives up no more than it holds. The caller settles the money.
    pub fn transfer(
        &mut self,
        industry: &IndustryLedger,
        lot: Lot,
        from: Option<CompanyId>,
        to: Option<CompanyId>,
        count: u32,
    ) -> u32 {
        let count = match from {
            Some(id) => self.take(lot, id, count),
            None => count.min(self.state_owned(industry, lot)),
        };
        if let Some(id) = to {
            self.give(lot, id, count);
        }
        count
    }

    /// Adds to (or, below nothing, takes from) what a company has in the bank.
    pub fn pay(&mut self, id: CompanyId, amount: f64) {
        if let Some(company) = self.companies.get_mut(&id) {
            company.cash += amount;
            self.revision += 1;
        }
    }

    /// Ends a company. Whatever it still holds is the state's.
    pub fn close(&mut self, id: CompanyId) -> Option<Company> {
        let company = self.companies.remove(&id)?;
        self.revision += 1;
        self.holdings.retain(|_, owners| {
            owners.retain(|(owner, _)| *owner != id);
            !owners.is_empty()
        });
        for other in self.companies.values_mut() {
            if let Some(listing) = &mut other.listing {
                listing.investors.remove(&id);
            }
        }
        Some(company)
    }

    /// Sets up a new company named after a state, with `cash` to start on.
    pub fn open(
        &mut self,
        country: CountryTag,
        state: u16,
        sector: Sector,
        cash: f64,
    ) -> CompanyId {
        let others = self
            .of_country(country)
            .filter(|company| {
                matches!(company.name, CompanyName::Local { state: at, sector: of, .. }
                    if at == state && of == sector)
            })
            .count();
        let number = u8::try_from(others + 1).unwrap_or(u8::MAX);
        let name = CompanyName::Local {
            state,
            sector,
            number,
        };
        let id = self.found(country, name, vec![sector]);
        self.pay(id, cash);
        id
    }

    /// Takes a company into another line of business.
    pub fn take_up(&mut self, id: CompanyId, sector: Sector) {
        if let Some(company) = self.companies.get_mut(&id)
            && !company.sectors.contains(&sector)
        {
            company.sectors.push(sector);
            self.revision += 1;
        }
    }

    /// Counts another week for every company with less than nothing in the bank, and lists those it has been
    /// too long for.
    pub fn count_the_broke(&mut self, too_long: u16) -> Vec<CompanyId> {
        let mut closing = Vec::new();
        for company in self.companies.values_mut() {
            if company.cash < 0.0 {
                company.broke_weeks = company.broke_weeks.saturating_add(1);
                if company.broke_weeks >= too_long {
                    closing.push(company.id);
                }
            } else {
                company.broke_weeks = 0;
            }
        }
        closing
    }

    /// Puts `count` of the state's buildings of a lot up for sale, or withdraws them with none.
    pub fn put_up(&mut self, lot: Lot, count: u32) {
        if count == 0 {
            self.for_sale.remove(&lot);
        } else {
            self.for_sale.insert(lot, count);
        }
        self.revision += 1;
    }

    /// How many of a lot the state is offering.
    pub fn on_sale(&self, lot: Lot) -> u32 {
        self.for_sale.get(&lot).copied().unwrap_or(0)
    }

    /// Everything on offer.
    pub fn offers(&self) -> impl Iterator<Item = (Lot, u32)> + '_ {
        self.for_sale.iter().map(|(lot, count)| (*lot, *count))
    }

    /// Remembers something that happened among a country's companies.
    pub fn report(&mut self, country: CountryTag, day: u64, event: Event) {
        let news = self.news.entry(country).or_default();
        news.push(News { day, event });
        if news.len() > NEWS_KEPT {
            news.remove(0);
        }
        self.revision += 1;
    }

    /// What has happened lately in a country, the latest first.
    pub fn news(&self, tag: CountryTag) -> impl Iterator<Item = &News> {
        self.news.get(&tag).into_iter().flatten().rev()
    }

    /// What each company of a country holds of each building subtype, found in one pass.
    pub fn portfolios(
        &self,
        tag: CountryTag,
    ) -> BTreeMap<CompanyId, BTreeMap<(Building, Option<GoodId>), u32>> {
        let mut portfolios: BTreeMap<CompanyId, BTreeMap<_, u32>> = BTreeMap::new();
        for (&(plot, building, good), owners) in &self.holdings {
            if plot.owner != tag {
                continue;
            }
            for &(id, count) in owners {
                *portfolios
                    .entry(id)
                    .or_default()
                    .entry((building, good))
                    .or_default() += count;
            }
        }
        portfolios
    }

    /// How many buildings each company holds.
    pub fn sizes(&self) -> BTreeMap<CompanyId, u32> {
        let mut sizes = BTreeMap::new();
        for owners in self.holdings.values() {
            for (id, count) in owners {
                *sizes.entry(*id).or_insert(0) += count;
            }
        }
        sizes
    }

    /// Gives a company `count` more buildings of a lot.
    pub fn give(&mut self, lot: Lot, id: CompanyId, count: u32) {
        if count == 0 || !self.companies.contains_key(&id) {
            return;
        }
        self.revision += 1;
        let owners = self.holdings.entry(lot).or_default();
        match owners.iter_mut().find(|(owner, _)| *owner == id) {
            Some((_, have)) => *have += count,
            None => owners.push((id, count)),
        }
    }

    /// Takes up to `count` buildings of a lot from a company, to the state. Returns how many.
    pub fn take(&mut self, lot: Lot, id: CompanyId, count: u32) -> u32 {
        let Some(owners) = self.holdings.get_mut(&lot) else {
            return 0;
        };
        self.revision += 1;
        let mut taken = 0;
        if let Some((_, have)) = owners.iter_mut().find(|(owner, _)| *owner == id) {
            taken = count.min(*have);
            *have -= taken;
        }
        owners.retain(|(_, have)| *have > 0);
        if owners.is_empty() {
            self.holdings.remove(&lot);
        }
        taken
    }

    /// Puts the record right after buildings have changed: nobody holds more of a lot than stands, and nobody
    /// holds buildings in a country that is not its own (a province that changes hands becomes its new state's).
    pub fn reconcile(&mut self, industry: &IndustryLedger) {
        self.revision += 1;
        let companies = &self.companies;
        self.holdings.retain(|lot, owners| {
            owners.retain(|(id, count)| {
                *count > 0
                    && companies
                        .get(id)
                        .is_some_and(|company| company.country == lot.0.owner)
            });
            let stands = standing(industry, *lot);
            let mut held: u32 = owners.iter().map(|(_, count)| count).sum();
            while held > stands {
                // The biggest holder gives up first.
                let Some(most) = owners.iter_mut().max_by_key(|(_, count)| *count) else {
                    break;
                };
                let give_up = (held - stands).min(most.1);
                most.1 -= give_up;
                held -= give_up;
                owners.retain(|(_, count)| *count > 0);
            }
            !owners.is_empty()
        });
        let offers: Vec<(Lot, u32)> = self.offers().collect();
        for (lot, count) in offers {
            let left = count.min(self.state_owned(industry, lot));
            if left < count {
                self.put_up(lot, left);
            }
        }
    }

    /// Shares out owners when buildings of province `parent` have gone to a new province `child`: what a lot
    /// holds more of than now stands in the parent goes with them.
    pub fn split_off(&mut self, parent: u32, child: Plot, industry: &IndustryLedger) {
        let lots: Vec<Lot> = self
            .holdings
            .keys()
            .filter(|(plot, ..)| plot.province == parent)
            .copied()
            .collect();
        for lot in lots {
            let stands = standing(industry, lot);
            let mut excess = self.privately_owned(lot).saturating_sub(stands);
            let there = (child, lot.1, lot.2);
            let mut room = standing(industry, there).saturating_sub(self.privately_owned(there));
            while excess > 0 && room > 0 {
                let Some(&(id, have)) = self.owners(lot).iter().max_by_key(|(_, count)| *count)
                else {
                    break;
                };
                let moving = excess.min(have).min(room);
                self.take(lot, id, moving);
                if child.owner == lot.0.owner {
                    self.give(there, id, moving);
                }
                excess -= moving;
                room -= moving;
            }
        }
    }

    /// The owners of every lot set to a good, by country and province, to credit a week's profits by.
    pub fn profit_index(&self, industry: &IndustryLedger) -> ProfitIndex {
        self.holdings
            .iter()
            .filter_map(|(&lot, owners)| {
                let (plot, building, good) = lot;
                let good = good?;
                let stands = standing(industry, lot);
                (stands > 0).then(|| {
                    (
                        (plot.owner, plot.province, building, good),
                        (stands, owners.clone()),
                    )
                })
            })
            .collect()
    }

    /// Settles a country's week: each company is credited with its share of what its buildings made or lost, and
    /// pays `company_tax` of the total if it made anything. The state's tax on a building's profit is left only on
    /// the state's own share of it. Changes `raised` to match, and returns the company tax raised.
    pub fn settle(
        &mut self,
        tag: CountryTag,
        index: &ProfitIndex,
        raised: &mut crate::tax::Raised,
        company_tax: f32,
    ) -> f64 {
        let mut earned: BTreeMap<CompanyId, f64> = self
            .of_country(tag)
            .map(|company| (company.id, 0.0))
            .collect();
        for source in &mut raised.sources {
            let key = (tag, source.province, source.building, source.product);
            let Some((stands, owners)) = index.get(&key) else {
                continue;
            };
            let mut private = 0.0;
            for (id, count) in owners {
                let share = f64::from((*count).min(*stands)) / f64::from(*stands);
                private += share;
                if let Some(total) = earned.get_mut(id) {
                    *total += source.gross * share;
                }
            }
            let spared = source.profits * private.min(1.0);
            source.profits -= spared;
            raised.profits -= spared;
        }
        self.revision += 1;
        let rate = f64::from(company_tax.clamp(0.0, 1.0));
        let mut all = 0.0;
        for (id, profit) in earned {
            if let Some(company) = self.companies.get_mut(&id) {
                let tax = profit.max(0.0) * rate;
                company.profit = profit;
                company.tax = tax;
                company.cash += profit - tax;
                all += tax;
            }
        }
        raised.company = all;
        all
    }

    /// Whether a country's companies have been set up.
    pub fn is_seeded(&self, tag: CountryTag) -> bool {
        self.seeded.contains(&tag)
    }

    pub(crate) fn found(
        &mut self,
        country: CountryTag,
        name: CompanyName,
        sectors: Vec<Sector>,
    ) -> CompanyId {
        self.next += 1;
        let id = self.next;
        self.companies.insert(
            id,
            Company {
                id,
                country,
                name,
                sectors,
                cash: 0.0,
                profit: 0.0,
                tax: 0.0,
                broke_weeks: 0,
                average: 0.0,
                received: 0.0,
                listing: None,
            },
        );
        id
    }

    /// Sets up a country's companies and hands them every building that is not the state's to keep: those with
    /// names of their own first, the bigger ones taking more, and as many more named after their states as there
    /// is business for. Does nothing for a country already set up.
    pub fn seed(
        &mut self,
        tag: CountryTag,
        industry: &IndustryLedger,
        catalogue: &Catalogue,
        year: i32,
    ) {
        if !self.seeded.insert(tag) {
            return;
        }
        let mut lines: BTreeMap<Sector, Vec<(Lot, u32)>> = BTreeMap::new();
        let worked = industry
            .specialised()
            .map(|(plot, building, good, count)| ((plot, building, Some(good)), count));
        let idle = industry
            .idle()
            .map(|(plot, building, count)| ((plot, building, None), count));
        for (lot, count) in worked.chain(idle) {
            if lot.0.owner != tag || count == 0 {
                continue;
            }
            if let Some(sector) = Sector::of_lot(lot.1, lot.2, catalogue) {
                lines.entry(sector).or_default().push((lot, count));
            }
        }

        let mut by_key: BTreeMap<String, CompanyId> = BTreeMap::new();
        // The companies called after a place, to be named once it is known where each mostly works.
        let mut local: Vec<(CompanyId, Sector)> = Vec::new();
        for (sector, lots) in lines {
            let total: u32 = lots.iter().map(|(_, count)| count).sum();
            // Who competes in this line, and how strong a claim each has on the next building: those with names
            // of their own work the whole country, and each of the others a part of it.
            let mut national: Vec<(CompanyId, f64)> = Vec::new();
            let named: Vec<NamedCompany> = catalogue
                .named_companies()
                .iter()
                .filter(|company| {
                    company.country == tag
                        && company.trading_in(year)
                        && company.sectors.contains(&sector)
                })
                .cloned()
                .collect();
            for (rank, company) in named.iter().take(total as usize).enumerate() {
                let id = match by_key.get(&company.key) {
                    Some(&id) => id,
                    None => {
                        let id = self.found(
                            tag,
                            CompanyName::Named(company.key.clone()),
                            company.sectors.clone(),
                        );
                        by_key.insert(company.key.clone(), id);
                        id
                    }
                };
                national.push((id, 1.0 / (1.0 + 0.25 * rank as f64)));
            }
            let wanted = (1 + (total / BUILDINGS_PER_COMPANY) as usize)
                .min(MOST_COMPANIES_A_LINE)
                .min(total as usize);
            let regional: Vec<CompanyId> = (national.len()..wanted)
                .map(|_| {
                    let name = CompanyName::Local {
                        state: 0,
                        sector,
                        number: 1,
                    };
                    let id = self.found(tag, name, vec![sector]);
                    local.push((id, sector));
                    id
                })
                .collect();

            let mut states: BTreeMap<u16, Vec<(Lot, u32)>> = BTreeMap::new();
            for (lot, count) in lots {
                states.entry(lot.0.state).or_default().push((lot, count));
            }
            // The states with the most of this line are shared out first, each to the local company with the
            // least so far.
            let size = |lots: &[(Lot, u32)]| lots.iter().map(|(_, count)| count).sum::<u32>();
            let mut states: Vec<(u16, Vec<(Lot, u32)>)> = states.into_iter().collect();
            states.sort_by_key(|(state, lots)| (std::cmp::Reverse(size(lots)), *state));
            let mut covered = vec![0u32; regional.len()];
            for (_, lots) in states {
                let mut rivals = national.clone();
                let here = (0..regional.len()).min_by_key(|&i| (covered[i], i));
                if let Some(here) = here {
                    covered[here] += size(&lots);
                    rivals.push((regional[here], 0.5));
                }
                // Each building goes to whoever has the strongest claim left in the state, which shares them
                // out in proportion.
                let mut held = vec![0u32; rivals.len()];
                for (lot, count) in lots {
                    for _ in 0..count {
                        let next = (0..rivals.len())
                            .max_by(|&a, &b| {
                                let claim = |i: usize| rivals[i].1 / f64::from(held[i] + 1);
                                claim(a).total_cmp(&claim(b)).then(b.cmp(&a))
                            })
                            .unwrap_or(0);
                        held[next] += 1;
                        self.give(lot, rivals[next].0, 1);
                    }
                }
            }
        }
        // A local company with no state left to work in owns nothing, and is not one.
        let sizes = self.sizes();
        local.retain(|(id, _)| {
            let kept = sizes.contains_key(id);
            if !kept {
                self.companies.remove(id);
            }
            kept
        });

        // Where each mostly works, what it is worth, and so what it starts with in the bank.
        let mut worth: BTreeMap<CompanyId, f64> = BTreeMap::new();
        let mut in_state: BTreeMap<CompanyId, BTreeMap<u16, u32>> = BTreeMap::new();
        for (&(plot, building, good), owners) in &self.holdings {
            if plot.owner != tag {
                continue;
            }
            let price = catalogue.subtype_cost(building, good).0 as f64;
            for &(id, count) in owners {
                *worth.entry(id).or_default() += price * f64::from(count);
                *in_state
                    .entry(id)
                    .or_default()
                    .entry(plot.state)
                    .or_default() += count;
            }
        }
        for (id, value) in worth {
            if let Some(company) = self.companies.get_mut(&id) {
                company.cash = value * STARTING_CASH_SHARE;
            }
        }
        let mut taken: BTreeMap<(Sector, u16), u8> = BTreeMap::new();
        for (id, sector) in local {
            let home = in_state
                .get(&id)
                .and_then(|states| states.iter().max_by_key(|(_, count)| **count))
                .map_or(0, |(&state, _)| state);
            let number = taken.entry((sector, home)).or_default();
            *number = number.saturating_add(1);
            if let Some(company) = self.companies.get_mut(&id) {
                company.name = CompanyName::Local {
                    state: home,
                    sector,
                    number: *number,
                };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tax::{Raised, Source};

    fn tag() -> CountryTag {
        CountryTag::new("USA").unwrap()
    }

    fn plot(province: u32) -> Plot {
        Plot {
            state: 7,
            province,
            owner: tag(),
        }
    }

    fn book_with_one() -> (CompanyBook, CompanyId) {
        let mut book = CompanyBook::default();
        let id = book.found(
            tag(),
            CompanyName::Named("x".to_owned()),
            vec![Sector::Grain],
        );
        (book, id)
    }

    #[test]
    fn a_country_starts_with_companies_holding_everything_but_what_the_state_keeps() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let catalogue = Catalogue::load(&assets).unwrap();
        let wheat = catalogue.id_of("wheat").unwrap();
        let mut industry = IndustryLedger::default();
        industry.place(plot(1), Building::Field, 900);
        industry.assign(plot(1), Building::Field, wheat, 900);
        industry.place(plot(1), Building::PublicWorks, 5);
        let mut book = CompanyBook::default();
        book.seed(tag(), &industry, &catalogue, 2016);

        let lot = (plot(1), Building::Field, Some(wheat));
        assert_eq!(book.privately_owned(lot), 900);
        assert_eq!(
            book.privately_owned((plot(1), Building::PublicWorks, None)),
            0
        );
        // The country's own grain companies, the first of them the biggest, and others after its states.
        let sizes = book.sizes();
        assert!(sizes.len() >= 3 && sizes.len() <= 5, "{sizes:?}");
        let first = book.of_country(tag()).next().unwrap();
        assert_eq!(first.name, CompanyName::Named("cargoyle".to_owned()));
        assert!(sizes[&first.id] >= *sizes.values().max().unwrap());
        assert!(first.cash > 0.0);
        assert!(
            book.of_country(tag())
                .all(|company| { company.sectors.contains(&Sector::Grain) })
        );

        // Setting up again changes nothing.
        let again = book.clone();
        book.seed(tag(), &industry, &catalogue, 2016);
        assert_eq!(book, again);

        // Every line of business has a company of the file or a name for one, and the file names none twice.
        for company in catalogue.named_companies() {
            assert!(!company.name().is_empty() && !company.sectors.is_empty());
        }
    }

    #[test]
    fn the_state_has_what_no_company_holds_and_nobody_holds_more_than_stands() {
        let (mut book, id) = book_with_one();
        let good = GoodId(0);
        let mut industry = IndustryLedger::default();
        industry.place(plot(1), Building::Field, 5);
        industry.assign(plot(1), Building::Field, good, 5);
        let lot = (plot(1), Building::Field, Some(good));
        book.give(lot, id, 3);
        assert_eq!(book.state_owned(&industry, lot), 2);
        industry.demolish(plot(1), Building::Field, 4);
        book.reconcile(&industry);
        assert_eq!(book.privately_owned(lot), 1);
        assert_eq!(book.state_owned(&industry, lot), 0);
    }

    #[test]
    fn a_company_is_taxed_on_the_whole_of_what_it_made_and_the_state_on_its_own_buildings() {
        let (mut book, id) = book_with_one();
        let good = GoodId(0);
        let mut industry = IndustryLedger::default();
        for province in [1, 2] {
            industry.place(plot(province), Building::Field, 4);
            industry.assign(plot(province), Building::Field, good, 4);
        }
        // Half of the first province's fields, and all of the second's.
        book.give((plot(1), Building::Field, Some(good)), id, 2);
        book.give((plot(2), Building::Field, Some(good)), id, 4);
        let mut raised = Raised::default();
        for (province, gross) in [(1, 100.0), (2, -20.0)] {
            raised.add(Source {
                province,
                building: Building::Field,
                product: good,
                gross,
                wages: 0.0,
                profits: f64::max(gross, 0.0) * 0.2,
            });
        }
        let index = book.profit_index(&industry);
        let tax = book.settle(tag(), &index, &mut raised, 0.5);
        // It made 50 of the first province's profit and lost the 20 of the second.
        let company = book.get(id).unwrap();
        assert!((company.profit - 30.0).abs() < 1e-9);
        assert!((tax - 15.0).abs() < 1e-9);
        assert!((company.cash - 15.0).abs() < 1e-9);
        // The state still taxes its own two fields: half of the 20 it would have taken.
        assert!((raised.profits - 10.0).abs() < 1e-9);
        assert!((raised.total() - 25.0).abs() < 1e-9);
    }
}
