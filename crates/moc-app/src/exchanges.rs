//! Stock exchanges on screen: opening one on the map, what trades on each, and the government's shares
//! (`docs/companies.md`).

use std::cell::RefCell;
use std::rc::Rc;

use moc_core::exchange::{EXCHANGE_COST, Refused, STATE_MOST};
use moc_core::{CompanyId, CountryTag, Money, tr};
use moc_map::ProvinceId;

use crate::session::GameSession;

/// One company as an exchange lists it.
#[derive(Debug, Clone)]
pub struct ShareRow {
    pub id: CompanyId,
    pub name: String,
    pub lines: String,
    pub price: f64,
    /// How far the price moved last week, as a share of what it was.
    pub change: f64,
    /// What all its shares are worth.
    pub worth: f64,
    /// What a year of last week's payment comes to, as a share of the price.
    pub yields: f64,
    /// What the government and households hold of it, as shares of all.
    pub state: f64,
    pub households: f64,
    /// The company holding more than half of it, if one does.
    pub controller: Option<String>,
    /// Whether the government may and can buy more, and has any to sell.
    pub can_buy: bool,
    pub at_most: bool,
    pub can_sell: bool,
    /// What a share cost week by week, oldest first.
    pub history: Vec<f32>,
}

#[derive(Debug, Clone)]
pub struct ExchangeRow {
    pub id: u32,
    pub name: String,
    pub place: String,
    /// The most valuable first.
    pub companies: Vec<ShareRow>,
    /// What all of them are worth.
    pub worth: f64,
    /// How many are listed and have no price yet.
    pub waiting: usize,
    /// What all of them were worth week by week, oldest first.
    pub history: Vec<f32>,
}

#[derive(Debug, Default)]
pub struct ExchangeList {
    pub rows: Vec<ExchangeRow>,
    /// The country's companies with no shares on any exchange.
    pub private: usize,
    /// Whether the player could open an exchange now, and what it takes.
    pub affordable: bool,
    /// Whether there is a player to buy and sell for.
    pub mine: bool,
    /// What the shares on all the country's exchanges were worth, week by week, oldest first.
    pub history: Vec<f32>,
}

/// The list as last made, and what it was made from: the country, the changes to the book and its treasury.
pub type ExchangeCache = RefCell<Option<((Option<CountryTag>, u64, i64), Rc<ExchangeList>)>>;

impl GameSession {
    /// The exchanges of the country shown, with what trades on each.
    pub fn exchange_list(&self) -> Rc<ExchangeList> {
        let tag = self.shown_country();
        let treasury = tag
            .and_then(|tag| self.state.country(tag))
            .map_or(0, |country| country.treasury.0);
        let key = (tag, self.state.companies.revision(), treasury);
        if let Some((at, list)) = self.exchange_cache.borrow().as_ref()
            && *at == key
        {
            return Rc::clone(list);
        }
        let list = Rc::new(tag.map_or_else(ExchangeList::default, |tag| self.list_exchanges(tag)));
        *self.exchange_cache.borrow_mut() = Some((key, Rc::clone(&list)));
        list
    }

    fn list_exchanges(&self, tag: CountryTag) -> ExchangeList {
        let book = &self.state.companies;
        let treasury = self.state.country(tag).map_or(0, |c| c.treasury.0);
        let mine = self.state.player == Some(tag);
        let mut rows: Vec<ExchangeRow> = book
            .exchanges_of(tag)
            .map(|exchange| ExchangeRow {
                id: exchange.id,
                name: exchange.name.title(&self.catalogue, |state| {
                    self.state_name(moc_map::StateId(state))
                }),
                place: self
                    .province_name(ProvinceId(exchange.province))
                    .unwrap_or_default()
                    .to_owned(),
                companies: Vec::new(),
                worth: 0.0,
                waiting: 0,
                history: exchange.history.clone(),
            })
            .collect();
        for company in book.of_country(tag) {
            if let Some(listing) = &company.listing
                && listing.shares == 0
                && let Some(row) = rows.iter_mut().find(|row| row.id == listing.exchange)
            {
                row.waiting += 1;
            }
        }
        for (company, listing) in book.listed_in(tag) {
            let Some(row) = rows.iter_mut().find(|row| row.id == listing.exchange) else {
                continue;
            };
            let share = |held: u64| held as f64 / listing.shares as f64;
            let at_most = listing.state >= listing.shares * STATE_MOST / 100;
            row.worth += listing.worth();
            row.companies.push(ShareRow {
                id: company.id,
                name: self.company_name_of(&company.name),
                lines: company
                    .sectors
                    .iter()
                    .map(|sector| sector.label())
                    .collect::<Vec<_>>()
                    .join(", "),
                price: listing.price,
                change: if listing.before > 0.0 {
                    listing.price / listing.before - 1.0
                } else {
                    0.0
                },
                worth: listing.worth(),
                yields: listing.dividend * 52.0 / listing.price,
                state: share(listing.state),
                households: share(listing.households),
                controller: listing
                    .controller()
                    .and_then(|id| book.get(id))
                    .map(|owner| self.company_name_of(&owner.name)),
                can_buy: mine && !at_most && treasury as f64 >= listing.price,
                at_most,
                can_sell: mine && listing.state > 0,
                history: listing.history.clone(),
            });
        }
        for row in &mut rows {
            row.companies
                .sort_by(|a, b| b.worth.total_cmp(&a.worth).then(a.id.cmp(&b.id)));
        }
        // Added up from the newest week back: a younger exchange has a shorter history.
        let weeks = rows.iter().map(|row| row.history.len()).max().unwrap_or(0);
        let mut history = vec![0.0; weeks];
        for row in &rows {
            for (total, value) in history.iter_mut().rev().zip(row.history.iter().rev()) {
                *total += value;
            }
        }
        ExchangeList {
            history,
            rows,
            private: book
                .of_country(tag)
                .filter(|company| company.listing.is_none())
                .count(),
            affordable: treasury >= EXCHANGE_COST,
            mine,
        }
    }

    /// The names of the exchanges standing in a province.
    pub fn exchanges_at(&self, province: ProvinceId) -> Vec<String> {
        self.state
            .companies
            .exchanges_at(province.0)
            .map(|exchange| {
                exchange.name.title(&self.catalogue, |state| {
                    self.state_name(moc_map::StateId(state))
                })
            })
            .collect()
    }

    /// Waits for a click on the map to say where a new exchange goes.
    pub fn start_placing_exchange(&mut self) {
        self.cancel_placing();
        if self.state.player.is_some() {
            self.placing_exchange = true;
        }
    }

    /// Opens a stock exchange in a province of the player's, paying for it.
    pub fn place_exchange(&mut self, province: ProvinceId) -> Result<String, String> {
        let tag = self
            .state
            .player
            .ok_or_else(|| tr!("session.exchange.not_yours"))?;
        let state = self
            .plot_at(province)
            .filter(|plot| plot.owner == tag)
            .map(|plot| plot.state)
            .ok_or_else(|| tr!("session.exchange.not_yours"))?;
        let id = self
            .state
            .found_exchange(tag, province.0, state, Some(&self.catalogue))
            .map_err(|_| {
                tr!(
                    "session.exchange.cannot_afford",
                    price = Money(EXCHANGE_COST).digits()
                )
            })?;
        self.placing_exchange = false;
        let name = self.state.companies.exchange(id).map(|exchange| {
            exchange.name.title(&self.catalogue, |state| {
                self.state_name(moc_map::StateId(state))
            })
        });
        Ok(tr!(
            "session.exchange.opened",
            name = name.unwrap_or_default(),
            place = self.province_name(province).unwrap_or_default()
        ))
    }

    /// Buys or sells `percent` hundredths of a company's shares for the player, and says why not if it cannot.
    pub fn trade_shares(&mut self, company: CompanyId, percent: u32, buy: bool) -> Option<String> {
        let player = self.state.player?;
        if self.state.companies.get(company)?.country != player {
            return None;
        }
        let traded = if buy {
            self.state.state_buys_shares(company, percent)
        } else {
            self.state.state_sells_shares(company, percent)
        };
        traded.err().map(|refused| match refused {
            Refused::Money => tr!("session.shares.money"),
            Refused::Most => tr!("session.shares.most"),
            Refused::Nothing => tr!("session.shares.nothing"),
        })
    }
}
