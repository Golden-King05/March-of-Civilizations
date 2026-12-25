//! What companies do with each other and with the state once a week's takings are in: the ones that have run out of
//! money too long are broken up, the state's offers are taken up, and now and then one company buys another's
//! buildings, or the whole of it (`docs/companies.md`). Building is the game's to order, since it needs the map.

use std::collections::{BTreeMap, HashMap};

use crate::company::{CompanyId, Event, Lot, Sector, standing};
use crate::country::CountryTag;
use crate::economy::{Building, Catalogue, GoodId};
use crate::money::Money;
use crate::state::GameState;

/// Weeks running a company may have less than nothing in the bank before it is broken up.
pub const WEEKS_BROKE_BEFORE_CLOSING: u16 = 26;
/// A standing building is worth this share of what it costs to put up, before anything it earns,
const STANDING_WORTH: f64 = 0.6;
/// and this many weeks of what it earns besides.
const WEEKS_OF_EARNINGS: f64 = 52.0;
/// What an owner doing well asks over what its building is worth, and what one that is losing money takes.
const ASKING_WHEN_WELL: f64 = 1.2;
const ASKING_WHEN_POOR: f64 = 0.8;
/// What is paid for a closed company's buildings, as a share of what they cost to put up.
const BREAKING_UP_PRICE: f64 = 0.5;
/// What a company is bought outright for, over what its buildings are worth.
const BUYOUT_PREMIUM: f64 = 1.2;
/// How often, in weeks, a country's companies look to buy from each other.
const WEEKS_BETWEEN_DEALS: u64 = 4;
/// The most buildings that change hands between a country's companies at one such look.
const SALES_A_LOOK: usize = 3;
/// The most of one lot sold at once between companies.
const BUILDINGS_A_SALE: u32 = 4;

/// What one building of each subtype in each province made last week, after what it consumed and paid.
pub type Earnings = HashMap<(u32, Building, GoodId), f64>;

impl GameState {
    /// Which state each province with a building set to something is filed under.
    fn states_of_provinces(&self) -> HashMap<u32, u16> {
        self.industry
            .specialised()
            .map(|(plot, ..)| (plot.province, plot.state))
            .collect()
    }

    /// What each building of a country's made last week, by the market's reckoning. `states` says which state
    /// each province is in, gathered once for many countries.
    fn building_earnings(&self, tag: CountryTag, states: &HashMap<u32, u16>) -> Earnings {
        let Some(country) = self.country(tag) else {
            return Earnings::new();
        };
        let mut earnings = Earnings::new();
        for source in &country.market.raised().sources {
            let lot = (source.province, source.building, source.product);
            *earnings.entry(lot).or_default() += source.gross;
        }
        for (&(province, building, good), total) in &mut earnings {
            let Some(&state) = states.get(&province) else {
                continue;
            };
            let plot = crate::industry::Plot {
                state,
                province,
                owner: tag,
            };
            *total /= f64::from(standing(&self.industry, (plot, building, Some(good))).max(1));
        }
        earnings
    }

    /// What each building of one kind on a plot made last week: [`GameState::building_earnings`] for one place,
    /// for a screen that asks every frame.
    pub fn earnings_on(&self, plot: crate::industry::Plot, building: Building) -> Earnings {
        let mut earnings = Earnings::new();
        let Some(country) = self.country(plot.owner) else {
            return earnings;
        };
        for source in &country.market.raised().sources {
            if source.province == plot.province && source.building == building {
                *earnings
                    .entry((plot.province, building, source.product))
                    .or_default() += source.gross;
            }
        }
        for (&(_, _, good), total) in &mut earnings {
            *total /= f64::from(standing(&self.industry, (plot, building, Some(good))).max(1));
        }
        earnings
    }

    /// What one building of a lot is worth.
    pub fn building_worth(&self, catalogue: &Catalogue, earnings: &Earnings, lot: Lot) -> f64 {
        let (plot, building, good) = lot;
        let cost = catalogue.subtype_cost(building, good).0 as f64;
        let earned = good
            .and_then(|good| earnings.get(&(plot.province, building, good)))
            .copied()
            .unwrap_or(0.0);
        (cost * STANDING_WORTH + earned.max(0.0) * WEEKS_OF_EARNINGS).max(1.0)
    }

    /// What a company wants for one building of a lot: more than it is worth, unless it is losing money.
    pub fn asking_price(
        &self,
        catalogue: &Catalogue,
        earnings: &Earnings,
        lot: Lot,
        owner: CompanyId,
    ) -> f64 {
        let poor = self
            .companies
            .get(owner)
            .is_some_and(|company| company.profit < 0.0 || company.cash < 0.0);
        let over = if poor {
            ASKING_WHEN_POOR
        } else {
            ASKING_WHEN_WELL
        };
        self.building_worth(catalogue, earnings, lot) * over
    }

    /// Offers a company `price_each` for `count` buildings of a lot, for the state, paid from the treasury.
    /// Returns how many changed hands, or the price it would take.
    pub fn buy_from_company(
        &mut self,
        catalogue: &Catalogue,
        lot: Lot,
        owner: CompanyId,
        count: u32,
        price_each: f64,
    ) -> Result<u32, f64> {
        let tag = lot.0.owner;
        let earnings = self.earnings_on(lot.0, lot.1);
        let asking = self.asking_price(catalogue, &earnings, lot, owner);
        if price_each < asking {
            return Err(asking);
        }
        let bought = self
            .companies
            .transfer(&self.industry, lot, Some(owner), None, count);
        let paid = price_each * f64::from(bought);
        self.companies.pay(owner, paid);
        if let Some(country) = self.countries.get_mut(&tag) {
            country.treasury -= Money(paid.round() as i64);
        }
        Ok(bought)
    }

    /// The week's dealings, after what was made has been counted.
    pub fn run_company_market(&mut self, catalogue: &Catalogue) {
        if self.companies.is_empty() {
            return;
        }
        let closing = self.companies.count_the_broke(WEEKS_BROKE_BEFORE_CLOSING);
        for id in closing {
            self.close_company(catalogue, id);
        }
        let week = self.days_elapsed / 7;
        let mut offers: BTreeMap<CountryTag, Vec<(Lot, u32)>> = BTreeMap::new();
        for (lot, count) in self.companies.offers() {
            offers.entry(lot.0.owner).or_default().push((lot, count));
        }
        let tags: Vec<CountryTag> = self.countries.keys().copied().collect();
        let states = self.states_of_provinces();
        for (turn, tag) in tags.into_iter().enumerate() {
            let offered = offers.remove(&tag).unwrap_or_default();
            // Countries take their turns in different weeks, so they are not all dealt with at once.
            let dealing = (week + turn as u64) % WEEKS_BETWEEN_DEALS == 0;
            if offered.is_empty() && !dealing {
                continue;
            }
            let earnings = self.building_earnings(tag, &states);
            for (lot, count) in offered {
                self.sell_for_the_state(catalogue, &earnings, lot, count);
            }
            if dealing {
                self.buy_out_the_struggling(catalogue, &earnings, tag);
                self.sell_off_losers(catalogue, &earnings, tag);
            }
        }
    }

    /// The richest company of a country in a line of business that has `price` in the bank.
    fn richest_in(
        &self,
        tag: CountryTag,
        sector: Sector,
        price: f64,
        but: Option<CompanyId>,
    ) -> Option<(CompanyId, f64)> {
        self.companies
            .of_country(tag)
            .filter(|company| Some(company.id) != but && company.sectors.contains(&sector))
            .filter(|company| company.cash >= price)
            .max_by(|a, b| a.cash.total_cmp(&b.cash))
            .map(|company| (company.id, company.cash))
    }

    /// Moves buildings from one owner (none being the state) to a company that pays `price` each, as many as it
    /// can, and says so.
    fn sell_to(
        &mut self,
        lot: Lot,
        from: Option<CompanyId>,
        to: CompanyId,
        count: u32,
        price: f64,
    ) -> u32 {
        let cash = self.companies.get(to).map_or(0.0, |company| company.cash);
        let affordable = (cash / price).floor().clamp(0.0, f64::from(u32::MAX)) as u32;
        let sold =
            self.companies
                .transfer(&self.industry, lot, from, Some(to), count.min(affordable));
        if sold == 0 {
            return 0;
        }
        let paid = price * f64::from(sold);
        self.companies.pay(to, -paid);
        let tag = lot.0.owner;
        match from {
            Some(id) => self.companies.pay(id, paid),
            None => {
                if let Some(country) = self.countries.get_mut(&tag) {
                    country.treasury += Money(paid.round() as i64);
                }
            }
        }
        let name = |id: CompanyId| self.companies.get(id).map(|company| company.name.clone());
        if let Some(company) = name(to) {
            let event = Event::Bought {
                company,
                from: from.and_then(name),
                building: lot.1,
                good: lot.2,
                count: sold,
            };
            self.companies.report(tag, self.days_elapsed, event);
        }
        sold
    }

    /// Takes up what a government is offering, if a company in that line can pay what it is worth.
    fn sell_for_the_state(
        &mut self,
        catalogue: &Catalogue,
        earnings: &Earnings,
        lot: Lot,
        count: u32,
    ) {
        let Some(sector) = Sector::of_lot(lot.1, lot.2, catalogue) else {
            return;
        };
        let price = self.building_worth(catalogue, earnings, lot);
        let Some((buyer, _)) = self.richest_in(lot.0.owner, sector, price, None) else {
            return;
        };
        let sold = self.sell_to(lot, None, buyer, count, price);
        self.companies.put_up(lot, count - sold);
    }

    /// One company that is losing money and has little left is bought whole by a richer one in its line, which
    /// takes its buildings and what it has in the bank.
    fn buy_out_the_struggling(
        &mut self,
        catalogue: &Catalogue,
        earnings: &Earnings,
        tag: CountryTag,
    ) {
        let struggling: Vec<(CompanyId, Vec<Sector>)> = self
            .companies
            .of_country(tag)
            .filter(|company| company.profit < 0.0 && company.cash < -company.profit * 8.0)
            .map(|company| (company.id, company.sectors.clone()))
            .collect();
        // Nothing changes hands before the one buyout there can be, so what each holds is read once.
        let ids: Vec<CompanyId> = struggling.iter().map(|&(id, _)| id).collect();
        let mut holdings = self.companies.holdings_of_each(&ids);
        for (id, sectors) in struggling {
            let lots = holdings.remove(&id).unwrap_or_default();
            let worth: f64 = lots
                .iter()
                .map(|&(lot, count)| {
                    self.building_worth(catalogue, earnings, lot) * f64::from(count)
                })
                .sum();
            // A company with shares on an exchange is not to be had below what they trade at.
            let traded = self
                .companies
                .get(id)
                .and_then(|company| company.listing.as_ref())
                .map_or(0.0, |listing| listing.worth());
            let price = worth.max(traded) * BUYOUT_PREMIUM;
            let Some(&sector) = sectors.first() else {
                continue;
            };
            let Some((buyer, _)) = self.richest_in(tag, sector, price, Some(id)) else {
                continue;
            };
            for &(lot, count) in &lots {
                self.companies
                    .transfer(&self.industry, lot, Some(id), Some(buyer), count);
            }
            let Some(bought) = self.companies.close(id) else {
                continue;
            };
            self.companies.pay(buyer, bought.cash - price);
            if let Some(listing) = &bought.listing
                && listing.shares > 0
            {
                self.pay_off_shareholders(listing, tag, price / listing.shares as f64);
            }
            for sector in bought.sectors {
                self.companies.take_up(buyer, sector);
            }
            if let Some(company) = self
                .companies
                .get(buyer)
                .map(|company| company.name.clone())
            {
                let event = Event::Absorbed {
                    company,
                    other: bought.name,
                };
                self.companies.report(tag, self.days_elapsed, event);
            }
            // One at a time is news enough.
            return;
        }
    }

    /// A company losing money sells some of its worst buildings to one that can make more of them.
    fn sell_off_losers(&mut self, catalogue: &Catalogue, earnings: &Earnings, tag: CountryTag) {
        let losing: Vec<CompanyId> = self
            .companies
            .of_country(tag)
            .filter(|company| company.profit < 0.0)
            .map(|company| company.id)
            .collect();
        let mut sales = 0;
        // What each holds, read again only after a sale has changed it.
        let mut holdings = self.companies.holdings_of_each(&losing);
        for (turn, &id) in losing.iter().enumerate() {
            if sales >= SALES_A_LOOK {
                break;
            }
            let earned = |lot: &Lot| {
                lot.2
                    .and_then(|good| earnings.get(&(lot.0.province, lot.1, good)))
                    .copied()
                    .unwrap_or(0.0)
            };
            let Some(&(lot, count)) = holdings
                .get(&id)
                .into_iter()
                .flatten()
                .min_by(|a, b| earned(&a.0).total_cmp(&earned(&b.0)))
            else {
                continue;
            };
            let Some(sector) = Sector::of_lot(lot.1, lot.2, catalogue) else {
                continue;
            };
            let price = self.asking_price(catalogue, earnings, lot, id);
            // A buyer keeps something in the bank after paying.
            let Some((buyer, _)) = self.richest_in(tag, sector, price * 2.0, Some(id)) else {
                continue;
            };
            if self.sell_to(lot, Some(id), buyer, count.min(BUILDINGS_A_SALE), price) > 0 {
                sales += 1;
                holdings = self.companies.holdings_of_each(&losing[turn + 1..]);
            }
        }
    }

    /// Breaks a company up: its buildings go to whoever in the same line can pay for them, and the rest to the
    /// state.
    fn close_company(&mut self, catalogue: &Catalogue, id: CompanyId) {
        let lots: Vec<(Lot, u32)> = self.companies.holdings_of(id).collect();
        let Some(tag) = self.companies.get(id).map(|company| company.country) else {
            return;
        };
        for (lot, count) in lots {
            let Some(sector) = Sector::of_lot(lot.1, lot.2, catalogue) else {
                continue;
            };
            let price =
                (catalogue.subtype_cost(lot.1, lot.2).0 as f64 * BREAKING_UP_PRICE).max(1.0);
            if let Some((buyer, _)) = self.richest_in(tag, sector, price, Some(id)) {
                self.sell_to(lot, Some(id), buyer, count, price);
            }
        }
        if let Some(company) = self.companies.close(id) {
            let event = Event::Bankrupt {
                company: company.name,
            };
            self.companies.report(tag, self.days_elapsed, event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::industry::Plot;
    use crate::{CompanyName, Slot};

    fn catalogue() -> Catalogue {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        Catalogue::load(&assets).unwrap()
    }

    fn usa() -> CountryTag {
        CountryTag::new("USA").unwrap()
    }

    /// A world with four wheat fields in one province and two companies, the first holding all of them.
    fn world(catalogue: &Catalogue) -> (GameState, Lot, CompanyId, CompanyId) {
        let mut state = GameState::new(crate::ScenarioId::ModernDay2016);
        let plot = Plot {
            state: 1,
            province: 5,
            owner: usa(),
        };
        let wheat = catalogue.id_of("wheat").unwrap();
        state.industry.place(plot, Building::Field, 4);
        state.industry.move_between(
            plot,
            Building::Field,
            &Slot::idle(),
            &Slot::new(wheat, ""),
            4,
        );
        let lot = (plot, Building::Field, Some(wheat));
        let poor = state.companies.open(usa(), 1, Sector::Grain, 10.0);
        let rich = state.companies.open(usa(), 1, Sector::Grain, 100_000.0);
        state.companies.give(lot, poor, 4);
        (state, lot, poor, rich)
    }

    #[test]
    fn a_company_out_of_money_for_half_a_year_is_broken_up() {
        let catalogue = catalogue();
        let (mut state, lot, poor, rich) = world(&catalogue);
        state.companies.pay(poor, -100.0);
        for week in 1..WEEKS_BROKE_BEFORE_CLOSING {
            state.companies.count_the_broke(WEEKS_BROKE_BEFORE_CLOSING);
            assert!(state.companies.get(poor).is_some(), "closed in week {week}");
        }
        state.run_company_market(&catalogue);
        assert!(state.companies.get(poor).is_none());
        // The richer one in the line took them, at half what they cost to put up.
        assert_eq!(state.companies.owners(lot), [(rich, 4)]);
        let cost = catalogue.subtype_cost(lot.1, lot.2).0 as f64;
        assert_eq!(
            state.companies.get(rich).unwrap().cash,
            100_000.0 - 2.0 * cost
        );
        assert!(matches!(
            state.companies.news(usa()).next().map(|news| &news.event),
            Some(Event::Bankrupt {
                company: CompanyName::Local { .. }
            })
        ));
    }

    #[test]
    fn what_the_state_offers_is_bought_by_a_company_that_can_pay() {
        let catalogue = catalogue();
        let (mut state, lot, poor, rich) = world(&catalogue);
        state.companies.take(lot, poor, 4);
        state
            .countries
            .insert(usa(), crate::Country::new(usa(), "USA"));
        state.companies.put_up(lot, 3);
        state.run_company_market(&catalogue);
        assert_eq!(state.companies.owners(lot), [(rich, 3)]);
        assert_eq!(state.companies.on_sale(lot), 0);
        let price = catalogue.subtype_cost(lot.1, lot.2).0 as f64 * STANDING_WORTH;
        assert_eq!(
            state.countries[&usa()].treasury,
            Money((price * 3.0).round() as i64)
        );
    }

    #[test]
    fn an_offer_too_low_is_turned_down_with_the_price_it_would_take() {
        let catalogue = catalogue();
        let (mut state, lot, poor, _) = world(&catalogue);
        state
            .countries
            .insert(usa(), crate::Country::new(usa(), "USA"));
        let asking = state
            .buy_from_company(&catalogue, lot, poor, 2, 0.0)
            .unwrap_err();
        assert!(asking > 0.0);
        assert_eq!(
            state.buy_from_company(&catalogue, lot, poor, 2, asking),
            Ok(2)
        );
        assert_eq!(state.companies.state_owned(&state.industry, lot), 2);
        assert!(state.countries[&usa()].treasury < Money::ZERO);
    }
}
