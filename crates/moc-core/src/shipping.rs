//! Voyages by sea: how far one country's ports are from another's, which canals a cargo goes through, and what it
//! pays for them (`docs/shipping.md`).
//!
//! The distances are data (`assets/map/sea_routes.csv`, from `generate-sea-routes`). A voyage takes merchant capacity
//! by its length in days, at both ends; a canal shortens it, and its owner sets what passing costs ([`TollBook`]).
//! A cargo goes the way that costs least: the running of the ships for the days at sea, and the tolls.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::country::CountryTag;
use crate::economy::GoodId;
use crate::trade::{Due, Voyage};

/// Days spent loading and unloading, whatever the distance.
pub const PORT_DAYS: f64 = 4.0;
/// How far a merchant ship makes in a day, in kilometres.
pub const KM_PER_DAY: f64 = 600.0;
/// The voyage that takes one unit of capacity for one unit of goods, in days: about 8,400 km.
pub const REFERENCE_DAYS: f64 = 18.0;
/// A ship creeps through a canal: each of its kilometres counts as this many.
pub const CANAL_SLOWNESS: f64 = 2.0;
/// The capacity a unit takes between two countries that share a border: it goes over land.
pub const BORDER_LOAD: f64 = 0.25;
/// The least a unit of capacity is taken to cost to run, so that a canal is worth something even in a market with
/// no price for ships yet.
pub const LEAST_RUNNING_COST: f64 = 0.01;

/// The capacity a unit takes when the sea offers nothing but a canal it will not pay for: it is hauled overland.
pub const OVERLAND_LOAD: f64 = 3.0;

/// The merchant capacity one unit of goods takes, carried this far (canal kilometres already counted slow).
pub fn load_of(km: f64) -> f64 {
    (PORT_DAYS + km / KM_PER_DAY) / REFERENCE_DAYS
}

/// What the key of a canal a country dug starts with (`crate::dug`).
pub const DUG_PREFIX: &str = "dug:";

/// A canal that ships can use, between two nodes of the route table.
#[derive(Debug, Clone, PartialEq)]
pub struct SeaCanal {
    /// Its key in `canals.csv`.
    pub key: String,
    pub name: String,
    pub km: f64,
    ends: [usize; 2],
    /// The provinces it crosses, each with the canal buildings that stood there at first: who holds most of them
    /// holds the canal.
    pub stretches: Vec<(u32, u32)>,
}

impl SeaCanal {
    pub(crate) fn new(
        key: String,
        name: String,
        km: f64,
        ends: (u16, u16),
        stretches: Vec<(u32, u32)>,
    ) -> Self {
        SeaCanal {
            key,
            name,
            km,
            ends: [usize::from(ends.0), usize::from(ends.1)],
            stretches,
        }
    }
}

/// The measured ways over the sea.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SeaRoutes {
    /// The anchorages off each harbour province.
    ports: BTreeMap<u32, Vec<u16>>,
    /// Kilometres of open water between every two nodes, row by row; `u32::MAX` where there is no way.
    table: Vec<u32>,
    nodes: usize,
    canals: Vec<SeaCanal>,
}

/// Where a country's ships sail from, and how far each canal end is from there.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Harbours {
    anchorages: Vec<u16>,
    /// To each canal end, two to a canal; `u32::MAX` where there is no way.
    to_ends: Vec<u32>,
}

impl Harbours {
    pub fn is_empty(&self) -> bool {
        self.anchorages.is_empty()
    }
}

/// One way between two countries.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Route {
    /// Kilometres, canal kilometres counted slow.
    pub km: f64,
    /// The canals on the way, by their place in [`SeaRoutes::canals`].
    pub canals: Vec<usize>,
    /// What the way was judged to cost a unit: the running of the ships and the tolls.
    pub cost: f64,
}

impl SeaRoutes {
    /// Reads `sea_routes.csv`. `province` finds a province by its colour; `canal` gives a canal's name and the
    /// provinces it crosses, or `None` for one that does not stand in this campaign.
    pub fn parse(
        text: &str,
        province: impl Fn(&str) -> Option<u32>,
        canal: impl Fn(&str) -> Option<(String, Vec<(u32, u32)>)>,
    ) -> Result<Self, String> {
        let mut routes = SeaRoutes::default();
        let mut rows: Vec<Vec<u32>> = Vec::new();
        for (number, line) in text.lines().enumerate() {
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let bad = |what: &str| format!("sea_routes.csv line {}: {what}", number + 1);
            let mut fields = line.trim().split(',');
            match fields.next().unwrap_or_default() {
                "anchorage" => {}
                "port" => {
                    let hex = fields.next().ok_or_else(|| bad("no province"))?;
                    let near = fields
                        .next()
                        .ok_or_else(|| bad("no anchorages"))?
                        .split(';')
                        .map(|id| id.parse().map_err(|_| bad("not an anchorage")))
                        .collect::<Result<Vec<u16>, _>>()?;
                    if let Some(id) = province(hex) {
                        routes.ports.insert(id, near);
                    }
                }
                "canal" => {
                    let [key, km, a, b] = fields.collect::<Vec<_>>()[..] else {
                        return Err(bad("a canal has a key, a length and two ends"));
                    };
                    let node = |text: &str| text.parse::<usize>().map_err(|_| bad("not a node"));
                    let km = km.parse().map_err(|_| bad("not a length"))?;
                    let ends = [node(a)?, node(b)?];
                    if let Some((name, stretches)) = canal(key) {
                        routes.canals.push(SeaCanal {
                            key: key.to_owned(),
                            name,
                            km,
                            ends,
                            stretches,
                        });
                    }
                }
                "dist" => {
                    let index: usize = fields
                        .next()
                        .and_then(|text| text.parse().ok())
                        .ok_or_else(|| bad("no node"))?;
                    if index != rows.len() {
                        return Err(bad("nodes out of order"));
                    }
                    let row = fields
                        .map(|text| match text {
                            "-1" => Ok(u32::MAX),
                            km => km.parse().map_err(|_| bad("not a distance")),
                        })
                        .collect::<Result<Vec<u32>, _>>()?;
                    rows.push(row);
                }
                _ => return Err(bad("unknown row")),
            }
        }
        let nodes = rows.len();
        let mut table = vec![u32::MAX; nodes * nodes];
        for (i, row) in rows.iter().enumerate() {
            if row.len() != nodes - i - 1 {
                return Err(format!(
                    "sea_routes.csv: node {i} has the wrong number of distances"
                ));
            }
            table[i * nodes + i] = 0;
            for (k, &km) in row.iter().enumerate() {
                let j = i + 1 + k;
                table[i * nodes + j] = km;
                table[j * nodes + i] = km;
            }
        }
        let known = |node: &usize| *node < nodes;
        if !routes
            .canals
            .iter()
            .all(|canal| canal.ends.iter().all(known))
            || !routes
                .ports
                .values()
                .flatten()
                .all(|&node| known(&usize::from(node)))
        {
            return Err("sea_routes.csv: a node with no distances".to_owned());
        }
        routes.table = table;
        routes.nodes = nodes;
        Ok(routes)
    }

    pub fn canals(&self) -> &[SeaCanal] {
        &self.canals
    }

    /// The canal of this key, and its place.
    pub fn canal(&self, key: &str) -> Option<(usize, &SeaCanal)> {
        self.canals
            .iter()
            .enumerate()
            .find(|(_, canal)| canal.key == key)
    }

    /// Whether a province lies on water a ship can use.
    pub fn is_port(&self, province: u32) -> bool {
        self.ports.contains_key(&province)
    }

    /// These routes with the dug canals `open` in them, in place of any dug canal they had.
    pub fn with_dug(&self, open: impl IntoIterator<Item = SeaCanal>) -> Self {
        let mut routes = self.clone();
        routes
            .canals
            .retain(|canal| !canal.key.starts_with(DUG_PREFIX));
        routes.canals.extend(open);
        routes
    }

    /// Where a canal `km` long from province `from` to province `to` would let out: the two waters it joins, being
    /// the pair off those shores that it shortens the most, and the kilometres it saves between them (`None` where no
    /// water joins them now). `None` if both shores only reach the same water.
    pub fn best_ends(&self, from: u32, to: u32, km: f64) -> Option<((u16, u16), Option<f64>)> {
        let mut best: Option<((u16, u16), u32)> = None;
        for &a in self.ports.get(&from)? {
            for &b in self.ports.get(&to)? {
                let apart = self.between(usize::from(a), usize::from(b));
                if a != b && best.is_none_or(|(_, far)| apart > far) {
                    best = Some(((a, b), apart));
                }
            }
        }
        let (ends, apart) = best?;
        let saved = (apart != u32::MAX).then(|| f64::from(apart) - km * CANAL_SLOWNESS);
        Some((ends, saved))
    }

    fn between(&self, a: usize, b: usize) -> u32 {
        self.table[a * self.nodes + b]
    }

    /// Where ships sail from, for a country whose ports are in these provinces.
    pub fn harbours(&self, provinces: impl IntoIterator<Item = u32>) -> Harbours {
        let mut anchorages: Vec<u16> = provinces
            .into_iter()
            .filter_map(|province| self.ports.get(&province))
            .flatten()
            .copied()
            .collect();
        anchorages.sort_unstable();
        anchorages.dedup();
        let to_ends = self
            .canals
            .iter()
            .flat_map(|canal| canal.ends)
            .map(|end| {
                anchorages
                    .iter()
                    .map(|&from| self.between(usize::from(from), end))
                    .min()
                    .unwrap_or(u32::MAX)
            })
            .collect();
        Harbours {
            anchorages,
            to_ends,
        }
    }

    /// The shortest way over open water between two countries' anchorages.
    pub fn open_water(&self, from: &Harbours, to: &Harbours) -> Option<f64> {
        from.anchorages
            .iter()
            .flat_map(|&a| {
                to.anchorages
                    .iter()
                    .map(move |&b| self.between(usize::from(a), usize::from(b)))
            })
            .min()
            .filter(|&km| km != u32::MAX)
            .map(f64::from)
    }

    /// The cheapest way between two countries, when a kilometre costs `per_km` a unit and passing canal `i` costs
    /// `toll(i)` a unit (`None` for a canal that is shut). `open` is [`SeaRoutes::open_water`] between the two,
    /// which the caller may keep, for it does not change with the price.
    pub fn route(
        &self,
        from: &Harbours,
        to: &Harbours,
        open: Option<f64>,
        per_km: f64,
        toll: impl Fn(usize) -> Option<f64>,
    ) -> Option<Route> {
        let ends = self.canals.len() * 2;
        let tolls: Vec<Option<f64>> = (0..self.canals.len()).map(&toll).collect();
        // Cheapest first over the canal ends. `arrive` is an end reached by water, about to pass; the other end of
        // its canal is where the pass comes out.
        let mut cost = vec![f64::INFINITY; ends];
        let mut km = vec![0.0f64; ends];
        let mut via: Vec<Vec<usize>> = vec![Vec::new(); ends];
        let mut done = vec![false; ends];
        for (end, &far) in from.to_ends.iter().enumerate() {
            if far != u32::MAX {
                cost[end] = f64::from(far) * per_km;
                km[end] = f64::from(far);
            }
        }
        let mut best = open.map(|km| Route {
            km,
            canals: Vec::new(),
            cost: km * per_km,
        });
        let node = |end: usize| self.canals[end / 2].ends[end % 2];
        while let Some(at) = (0..ends)
            .filter(|&end| !done[end] && cost[end].is_finite())
            .min_by(|&a, &b| cost[a].total_cmp(&cost[b]))
        {
            done[at] = true;
            if best.as_ref().is_some_and(|best| best.cost <= cost[at]) {
                break;
            }
            let canal = at / 2;
            let Some(due) = tolls[canal] else {
                continue;
            };
            if via[at].contains(&canal) {
                continue;
            }
            let out = at ^ 1;
            let slow = self.canals[canal].km * CANAL_SLOWNESS;
            let through = cost[at] + slow * per_km + due;
            let far = km[at] + slow;
            let mut canals = via[at].clone();
            canals.push(canal);
            // From the far end: home, or on to the next canal.
            if to.to_ends[out] != u32::MAX {
                let last = f64::from(to.to_ends[out]);
                let total = through + last * per_km;
                if best.as_ref().is_none_or(|best| total < best.cost) {
                    best = Some(Route {
                        km: far + last,
                        canals: canals.clone(),
                        cost: total,
                    });
                }
            }
            for next in (0..ends).filter(|&next| !done[next] && next / 2 != canal) {
                let gap = self.between(node(out), node(next));
                if gap == u32::MAX {
                    continue;
                }
                let total = through + f64::from(gap) * per_km;
                if total < cost[next] {
                    cost[next] = total;
                    km[next] = far + f64::from(gap);
                    via[next] = canals.clone();
                }
            }
        }
        best
    }
}

/// What passing a canal costs a unit of goods.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Toll {
    /// So much money a unit, half from the seller and half from the buyer.
    Flat(f32),
    /// This share of what each side makes on the unit by trading it.
    Share(f32),
    /// Not let through at any price.
    Barred,
}

impl Default for Toll {
    fn default() -> Self {
        Toll::Flat(0.0)
    }
}

impl Toll {
    /// What one side of a trade pays a unit, making `profit` on it.
    pub fn due(self, profit: f64) -> f64 {
        match self {
            Toll::Flat(rate) => f64::from(rate) / 2.0,
            Toll::Share(share) => f64::from(share) * profit.max(0.0),
            Toll::Barred => 0.0,
        }
    }
}

/// One rate a canal's owner has set: for everybody or one country, for every good or one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TollRule {
    pub canal: String,
    pub country: Option<CountryTag>,
    pub good: Option<GoodId>,
    pub toll: Toll,
}

/// Every rate set on every canal. The most exact rule decides: one naming the country and the good, then the
/// country, then the good, then the rate for all. A bar on a country or on a good holds against any rate that does not
/// name both.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TollBook {
    rules: Vec<TollRule>,
}

impl TollBook {
    /// Puts a rule in, in place of any with the same canal, country and good.
    pub fn set(&mut self, rule: TollRule) -> Result<(), String> {
        let (most, rate) = match rule.toll {
            Toll::Flat(rate) => (f32::MAX, rate),
            Toll::Share(share) => (1.0, share),
            Toll::Barred => (0.0, 0.0),
        };
        if !(0.0..=most).contains(&rate) {
            return Err("a toll is nothing or more, and a share is at most all of it".to_owned());
        }
        self.clear(&rule.canal, rule.country, rule.good);
        self.rules.push(rule);
        Ok(())
    }

    /// Takes the rule with exactly this canal, country and good out, if there is one.
    pub fn clear(
        &mut self,
        canal: &str,
        country: Option<CountryTag>,
        good: Option<GoodId>,
    ) -> bool {
        let before = self.rules.len();
        self.rules
            .retain(|rule| !(rule.canal == canal && rule.country == country && rule.good == good));
        self.rules.len() != before
    }

    /// What `country` pays to take `good` through `canal`.
    pub fn rate(&self, canal: &str, country: CountryTag, good: GoodId) -> Toll {
        let fits = || {
            self.rules.iter().filter(move |rule| {
                rule.canal == canal
                    && rule.country.is_none_or(|named| named == country)
                    && rule.good.is_none_or(|named| named == good)
            })
        };
        let Some(narrowest) =
            fits().max_by_key(|rule| (rule.country.is_some(), rule.good.is_some()))
        else {
            return Toll::default();
        };
        let exact = narrowest.country.is_some() && narrowest.good.is_some();
        let barred = fits().any(|rule| {
            rule.toll == Toll::Barred && (rule.country.is_some() || rule.good.is_some())
        });
        if barred && !exact {
            Toll::Barred
        } else {
            narrowest.toll
        }
    }

    pub fn of<'a>(&'a self, canal: &'a str) -> impl Iterator<Item = &'a TollRule> + 'a {
        self.rules.iter().filter(move |rule| rule.canal == canal)
    }

    /// The rate for everybody and everything, if the owner has set one.
    pub fn standard(&self, canal: &str) -> Option<Toll> {
        self.of(canal)
            .find(|rule| rule.country.is_none() && rule.good.is_none())
            .map(|rule| rule.toll)
    }

    pub fn rules(&self) -> &[TollRule] {
        &self.rules
    }
}

/// What one side of a cargo makes a unit by trading it: what the seller gets over its own price, and what the buyer
/// saves on theirs.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Margins {
    pub seller: f64,
    pub buyer: f64,
}

/// Which tolls to leave out in working out a way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Free {
    None,
    One(usize),
    All,
}

/// The way one cargo goes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Way {
    pub voyage: Voyage,
    /// What the voyage costs a unit, the running of both sides' ships and the tolls.
    pub cost: f64,
    /// The canals passed, by their place in [`SeaRoutes::canals`].
    pub canals: Vec<usize>,
    /// Kilometres sailed (canal kilometres counted slow); 0 overland.
    pub km: f64,
}

/// The sea as it stands in one week: who sails from where, what their ships cost to run, and who holds each canal.
pub struct Sailing<'a> {
    pub routes: &'a SeaRoutes,
    pub tolls: &'a TollBook,
    /// Who holds each canal; `None` for one that is not there.
    pub owners: Vec<Option<CountryTag>>,
    pub harbours: BTreeMap<CountryTag, Harbours>,
    /// What a unit of capacity costs to run for a week, the world over: ships, fuel and crews are hired on one market,
    /// so a voyage costs the same whoever's cargo it is.
    pub rate: f64,
    /// Countries that share a land border, each pair with the lesser tag first.
    pub borders: BTreeSet<(CountryTag, CountryTag)>,
    open: RefCell<BTreeMap<(CountryTag, CountryTag), Option<f64>>>,
}

impl<'a> Sailing<'a> {
    pub fn new(routes: &'a SeaRoutes, tolls: &'a TollBook) -> Self {
        Sailing {
            routes,
            tolls,
            owners: vec![None; routes.canals().len()],
            harbours: BTreeMap::new(),
            rate: LEAST_RUNNING_COST,
            borders: BTreeSet::new(),
            open: RefCell::default(),
        }
    }

    /// What a voyage that takes one unit of capacity costs a unit of goods: the seller's ships and the buyer's.
    fn both(&self) -> f64 {
        2.0 * self.rate.max(LEAST_RUNNING_COST)
    }

    /// Whether canal `index` alone would make a shorter way between two countries than the open water does: a quick
    /// look, before working out what it is worth to their cargoes.
    pub fn shortens(&self, seller: CountryTag, buyer: CountryTag, index: usize) -> bool {
        let (Some(from), Some(to)) = (self.harbours.get(&seller), self.harbours.get(&buyer)) else {
            return false;
        };
        let through = self.routes.canals()[index].km * CANAL_SLOWNESS;
        let via = [0, 1]
            .into_iter()
            .filter_map(|end| {
                let near = *from.to_ends.get(index * 2 + end)?;
                let far = *to.to_ends.get(index * 2 + (end ^ 1))?;
                (near != u32::MAX && far != u32::MAX)
                    .then(|| f64::from(near) + through + f64::from(far))
            })
            .min_by(f64::total_cmp);
        let Some(via) = via else {
            return false;
        };
        let open = *self
            .open
            .borrow_mut()
            .entry((seller, buyer))
            .or_insert_with(|| self.routes.open_water(from, to));
        open.is_none_or(|open| via < open)
    }

    /// The way from `seller` to `buyer` with a cargo of `good`. `shut` leaves a canal out, and `free` asks nothing
    /// for one or all: for working out what a canal is worth to a cargo.
    pub fn way(
        &self,
        seller: CountryTag,
        buyer: CountryTag,
        good: GoodId,
        margins: Margins,
        shut: Option<usize>,
        free: Free,
    ) -> Way {
        let both = self.both();
        let plain = |load: f64| Way {
            voyage: Voyage {
                load: load as f32,
                dues: Vec::new(),
            },
            cost: load * both,
            canals: Vec::new(),
            km: 0.0,
        };
        let pair = if seller < buyer {
            (seller, buyer)
        } else {
            (buyer, seller)
        };
        if self.borders.contains(&pair) {
            return plain(BORDER_LOAD);
        }
        let (Some(from), Some(to)) = (self.harbours.get(&seller), self.harbours.get(&buyer)) else {
            return plain(1.0);
        };
        let open = *self
            .open
            .borrow_mut()
            .entry((seller, buyer))
            .or_insert_with(|| self.routes.open_water(from, to));
        // Whether the holder turns this cargo away. Its own trade always passes.
        let barred = |index: usize| {
            let key = &self.routes.canals()[index].key;
            self.owners[index].is_some_and(|owner| {
                owner != seller
                    && owner != buyer
                    && [seller, buyer]
                        .into_iter()
                        .any(|side| self.tolls.rate(key, side, good) == Toll::Barred)
            })
        };
        // What passing each canal asks of each side.
        let asks = |index: usize| -> Option<(CountryTag, f64, f64)> {
            let owner = self.owners[index].filter(|_| shut != Some(index) && !barred(index))?;
            let key = &self.routes.canals()[index].key;
            let ask = |payer: CountryTag, margin: f64| {
                if payer == owner || free == Free::All || free == Free::One(index) {
                    0.0
                } else {
                    self.tolls.rate(key, payer, good).due(margin)
                }
            };
            Some((
                owner,
                ask(seller, margins.seller),
                ask(buyer, margins.buyer),
            ))
        };
        // Running cost is by the day, so by the kilometre beyond the days in port.
        let per_km = both / (KM_PER_DAY * REFERENCE_DAYS);
        let found = self.routes.route(from, to, open, per_km, |index| {
            asks(index).map(|(_, a, b)| a + b)
        });
        let Some(route) = found else {
            // Turned away from the only water there is, it goes overland.
            let turned_away = (0..self.routes.canals().len()).any(barred)
                && self
                    .routes
                    .route(from, to, open, per_km, |index| {
                        self.owners[index].map(|_| 0.0)
                    })
                    .is_some();
            return plain(if turned_away { OVERLAND_LOAD } else { 1.0 });
        };
        let load = load_of(route.km);
        let dues: Vec<Due> = route
            .canals
            .iter()
            .filter_map(|&index| asks(index))
            .map(|(owner, seller_pays, buyer_pays)| Due {
                owner,
                seller_pays,
                buyer_pays,
            })
            .collect();
        let tolls: f64 = dues
            .iter()
            .map(|due| due.seller_pays + due.buyer_pays)
            .sum();
        let cost = load * both + tolls;
        // With no way round by water, a toll beyond the cost of hauling overland is not paid.
        if open.is_none() && cost > OVERLAND_LOAD * both {
            return plain(OVERLAND_LOAD);
        }
        Way {
            voyage: Voyage {
                load: load as f32,
                dues,
            },
            cost,
            canals: route.canals,
            km: route.km,
        }
    }

    /// The canals that would shorten or cheapen this cargo's way, each with the most a unit would pay to pass it
    /// and what it does pay.
    pub fn worth(
        &self,
        seller: CountryTag,
        buyer: CountryTag,
        good: GoodId,
        margins: Margins,
    ) -> Vec<(usize, f64, f64, bool)> {
        let actual = self.way(seller, buyer, good, margins, None, Free::None);
        // Only a canal on the way that would be taken if none charged, or the one that is, can be worth anything.
        let mut candidates = self
            .way(seller, buyer, good, margins, None, Free::All)
            .canals;
        candidates.extend(&actual.canals);
        candidates.sort_unstable();
        candidates.dedup();
        let mut found = Vec::new();
        for index in candidates {
            let Some(owner) = self.owners[index] else {
                continue;
            };
            let free = self.way(seller, buyer, good, margins, None, Free::One(index));
            if !free.canals.contains(&index) {
                continue;
            }
            let without = self.way(seller, buyer, good, margins, Some(index), Free::None);
            // Without it, a way with no water at all is a haul overland.
            let without = if without.km == 0.0 && free.km > 0.0 {
                OVERLAND_LOAD * self.both()
            } else {
                without.cost
            };
            let worth = without - free.cost;
            if worth <= 1e-9 {
                continue;
            }
            let used = actual.canals.contains(&index);
            let paid = if used {
                let key = &self.routes.canals()[index].key;
                [(seller, margins.seller), (buyer, margins.buyer)]
                    .into_iter()
                    .filter(|(payer, _)| *payer != owner)
                    .map(|(payer, margin)| self.tolls.rate(key, payer, good).due(margin))
                    .sum()
            } else {
                0.0
            };
            found.push((index, worth, paid, used));
        }
        found
    }
}

/// A canal whose price for everybody follows the cost of sailing: what it charged at the start date
/// (`canal_tolls.csv`), until its holder sets a price of their own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoricToll {
    pub canal: String,
    pub year: i32,
    /// The toll on a unit of cargo over what a voyage that takes one unit of capacity of each side costs.
    pub share_of_voyage: f32,
}

/// Reads `canal_tolls.csv`. A line that does not hold two sound figures is left out.
pub fn parse_history(text: &str) -> Vec<HistoricToll> {
    text.lines()
        .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
        .skip(1)
        .filter_map(|line| {
            let mut fields = line.split(',').map(str::trim);
            let canal = fields.next()?.to_owned();
            let year = fields.next()?.parse().ok()?;
            let toll: f32 = fields.next()?.parse().ok()?;
            let freight: f32 = fields.next()?.parse().ok()?;
            (toll >= 0.0 && freight > 0.0).then(|| HistoricToll {
                canal,
                year,
                share_of_voyage: toll / freight,
            })
        })
        .collect()
}

/// A cargo of last week that a canal would shorten the voyage of, whether or not it went through.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Passage {
    pub canal: String,
    pub exporter: CountryTag,
    pub importer: CountryTag,
    pub good: GoodId,
    pub units: f32,
    /// The most a unit would pay to pass before going round was cheaper.
    pub worth: f32,
    /// What a unit paid the canal's owner; 0 if it went round, or went through free.
    pub paid: f32,
    /// Whether it went through.
    pub used: bool,
}

/// The flat rate that would have brought the most from these cargoes: each pays it if it is no more than the canal
/// is worth to them, and goes round if it is.
pub fn best_flat_rate<'a>(passages: impl IntoIterator<Item = &'a Passage>) -> Option<f32> {
    let mut takers: Vec<(f32, f32)> = passages
        .into_iter()
        .filter(|passage| passage.worth > 0.0 && passage.units > 0.0)
        .map(|passage| (passage.worth, passage.units))
        .collect();
    takers.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut units = 0.0f32;
    let mut best: Option<(f32, f32)> = None;
    for (worth, amount) in takers {
        units += amount;
        // A shade under what it is worth, so that the last cargo counted still comes.
        let rate = worth * 0.95;
        if best.is_none_or(|(_, takings)| rate * units > takings) {
            best = Some((rate, rate * units));
        }
    }
    best.map(|(rate, _)| rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two coasts: ports 1 and 2 face each other across land, 10,000 km round, or 100 km by a canal.
    fn sea() -> SeaRoutes {
        let text = "anchorage,0,0,0\nanchorage,1,0,0\nport,a,0\nport,b,1\ncanal,cut,100,2,3\n\
                    dist,0,10000,0,-1\ndist,1,-1,0\ndist,2,-1\ndist,3\n";
        SeaRoutes::parse(
            text,
            |hex| match hex {
                "a" => Some(1),
                "b" => Some(2),
                _ => None,
            },
            |key| Some((key.to_owned(), vec![(9, 1)])),
        )
        .unwrap()
    }

    #[test]
    fn a_canal_is_taken_while_it_costs_less_than_going_round() {
        let sea = sea();
        let (a, b) = (sea.harbours([1]), sea.harbours([2]));
        let open = sea.open_water(&a, &b);
        assert_eq!(open, Some(10_000.0));
        let way = |toll: f64| sea.route(&a, &b, open, 0.001, |_| Some(toll)).unwrap();
        // Round costs 10; through, 0.2 and the toll.
        assert_eq!(way(0.0).canals, vec![0]);
        assert!((way(0.0).km - 200.0).abs() < 1e-9);
        assert_eq!(way(9.0).canals, vec![0]);
        assert!(way(11.0).canals.is_empty());
        assert!((way(11.0).km - 10_000.0).abs() < 1e-9);
        // Shut, there is only the long way.
        assert!(
            sea.route(&a, &b, open, 0.001, |_| None)
                .unwrap()
                .canals
                .is_empty()
        );
        // A longer voyage takes more merchant capacity.
        assert!(load_of(10_000.0) > load_of(200.0) * 3.0);
    }

    #[test]
    fn the_most_exact_toll_rule_decides() {
        let (egy, jpn) = (
            CountryTag::new("EGY").unwrap(),
            CountryTag::new("JPN").unwrap(),
        );
        let (cars, wheat) = (GoodId(1), GoodId(2));
        let mut book = TollBook::default();
        let mut set = |country, good, rate| {
            book.set(TollRule {
                canal: "suez".to_owned(),
                country,
                good,
                toll: Toll::Flat(rate),
            })
            .unwrap();
        };
        set(None, None, 1.0);
        set(None, Some(cars), 3.0);
        set(Some(jpn), None, 2.0);
        set(Some(jpn), Some(cars), 4.0);
        set(None, None, 1.5);
        assert_eq!(book.rate("suez", egy, wheat), Toll::Flat(1.5));
        assert_eq!(book.rate("suez", egy, cars), Toll::Flat(3.0));
        assert_eq!(book.rate("suez", jpn, wheat), Toll::Flat(2.0));
        assert_eq!(book.rate("suez", jpn, cars), Toll::Flat(4.0));
        assert_eq!(book.rate("panama", jpn, cars), Toll::Flat(0.0));
        assert_eq!(book.rules().len(), 4);
        assert!(book.clear("suez", Some(jpn), Some(cars)));
        assert_eq!(book.rate("suez", jpn, cars), Toll::Flat(2.0));
        // A bar on cars holds against a country's own rate, and is lifted only by naming both.
        let rule = |country, good, toll| TollRule {
            canal: "suez".to_owned(),
            country,
            good,
            toll,
        };
        let mut book = TollBook::default();
        book.set(rule(None, Some(cars), Toll::Barred)).unwrap();
        book.set(rule(Some(jpn), None, Toll::Flat(0.5))).unwrap();
        assert_eq!(book.rate("suez", jpn, cars), Toll::Barred);
        assert_eq!(book.rate("suez", jpn, wheat), Toll::Flat(0.5));
        book.set(rule(Some(jpn), Some(cars), Toll::Flat(9.0)))
            .unwrap();
        assert_eq!(book.rate("suez", jpn, cars), Toll::Flat(9.0));
        // Closed to all, save those given a rate.
        book.set(rule(None, None, Toll::Barred)).unwrap();
        assert_eq!(book.rate("suez", jpn, wheat), Toll::Flat(0.5));
    }

    #[test]
    fn a_share_toll_takes_from_profit_and_a_flat_one_is_split() {
        assert!((Toll::Flat(2.0).due(100.0) - 1.0).abs() < 1e-9);
        assert!((Toll::Share(0.1).due(30.0) - 3.0).abs() < 1e-6);
        assert_eq!(Toll::Share(0.1).due(-30.0), 0.0);
    }

    #[test]
    fn the_best_flat_rate_weighs_the_price_against_who_still_comes() {
        let cargo = |worth, units| Passage {
            canal: "suez".to_owned(),
            exporter: CountryTag::new("JPN").unwrap(),
            importer: CountryTag::new("EGY").unwrap(),
            good: GoodId(1),
            units,
            worth,
            paid: 0.0,
            used: false,
        };
        // One small cargo would pay a lot, a big one only a little: the little rate on both brings more.
        let rate = best_flat_rate(&[cargo(10.0, 1.0), cargo(2.0, 100.0)]).unwrap();
        assert!((rate - 1.9).abs() < 1e-4, "{rate}");
        assert_eq!(best_flat_rate(&[]), None);
    }

    #[test]
    fn the_shipped_starting_tolls_name_real_canals_and_read_as_shares_of_a_voyage() {
        let assets = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/map/");
        let text = std::fs::read_to_string(format!("{assets}canal_tolls.csv")).unwrap();
        let canals = std::fs::read_to_string(format!("{assets}canals.csv")).unwrap();
        let history = parse_history(&text);
        let rows = text
            .lines()
            .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
            .count();
        assert_eq!(history.len(), rows - 1, "a row did not read");
        for toll in &history {
            assert!(
                canals
                    .lines()
                    .any(|line| line.starts_with(&format!("{},", toll.canal))),
                "{}",
                toll.canal
            );
            assert!(toll.share_of_voyage > 0.0 && toll.share_of_voyage < 1.0);
        }
        let suez = history.iter().find(|toll| toll.canal == "suez").unwrap();
        assert!((suez.share_of_voyage - 6.11 / 18.0).abs() < 1e-6);
    }

    #[test]
    fn a_barred_cargo_goes_round_and_the_holders_own_passes() {
        let sea = sea();
        let tag = |code| CountryTag::new(code).unwrap();
        let (egy, jpn, deu) = (tag("EGY"), tag("JPN"), tag("DEU"));
        let (cars, wheat) = (GoodId(1), GoodId(2));
        let mut book = TollBook::default();
        book.set(TollRule {
            canal: "cut".to_owned(),
            country: None,
            good: Some(cars),
            toll: Toll::Barred,
        })
        .unwrap();
        let sailing = Sailing {
            routes: &sea,
            tolls: &book,
            owners: vec![Some(egy)],
            harbours: [
                (egy, sea.harbours([1])),
                (jpn, sea.harbours([1])),
                (deu, sea.harbours([2])),
            ]
            .into_iter()
            .collect(),
            rate: 1.0,
            borders: Default::default(),
            open: Default::default(),
        };
        let way =
            |seller, good| sailing.way(seller, deu, good, Margins::default(), None, Free::None);
        assert_eq!(way(jpn, wheat).canals, vec![0]);
        assert!(way(jpn, cars).canals.is_empty(), "turned away");
        assert!(way(jpn, cars).km > way(jpn, wheat).km);
        assert_eq!(
            way(egy, cars).canals,
            vec![0],
            "the holder's own trade passes"
        );
        // Turned away, the canal is worth nothing to a price on that cargo.
        assert!(sailing.worth(jpn, deu, cars, Margins::default()).is_empty());
    }
}
