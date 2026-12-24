//! Ship canals a country digs for itself (`docs/canals.md`).
//!
//! The route is a run of the country's own provinces from water to water, and every province of it costs the same: the
//! price is paid when the digging starts, the materials are bought from the country's market as it goes, and it is dug
//! from both ends at once, about a year to a province. A province's stretch stands as canal buildings once it is dug,
//! and when the last one is, ships can use the whole canal.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::country::CountryTag;
use crate::economy::{Building, Catalogue, GoodId};
use crate::industry::Plot;
use crate::money::Money;
use crate::scenario::ScenarioId;
use crate::shipping::{DUG_PREFIX, Margins, Passage, SeaCanal, best_flat_rate};
use crate::state::GameState;
use crate::tr;

/// What each province of a canal costs, paid when the digging starts.
pub const PRICE_PER_PROVINCE: i64 = 20_000;
/// The weeks a province's stretch takes with every material to hand.
pub const WEEKS_PER_PROVINCE: u32 = 52;
/// The canal buildings a dug province gets: the people who run it.
pub const BUILDINGS_PER_PROVINCE: u32 = 5;
/// The length taken for a canal that never leaves one province.
const ONE_PROVINCE_KM: f32 = 100.0;
/// The years of what a canal brings that must cover its price before a country the game runs will dig it.
pub const PAYBACK_YEARS: f64 = 10.0;
/// The building subtype a dug canal is.
const SUBTYPE: &str = "ship_canal";

/// The materials one province's stretch takes, by good: what the age builds with.
pub fn materials(scenario: ScenarioId) -> &'static [(&'static str, f32)] {
    match scenario {
        ScenarioId::GrandCampaign1836 => &[("stone", 100.0), ("lumber", 60.0)],
        _ => &[("stone", 100.0), ("cement", 60.0), ("steel", 30.0)],
    }
}

/// One canal a country has dug or is digging.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DugCanal {
    pub id: u32,
    /// Who is digging it. Once open, whoever holds most of it holds it, like any canal.
    pub builder: CountryTag,
    /// The provinces it runs through, from water to water.
    pub route: Vec<u32>,
    pub km: f32,
    /// The anchorages it joins, one off each end.
    pub ends: (u16, u16),
    /// How much of each province's stretch is dug, from none to 1.
    pub dug: Vec<f32>,
    /// The day ships could first use it.
    #[serde(default)]
    pub opened: Option<u64>,
    /// The material the digging ran short of last week.
    #[serde(default)]
    pub waiting: Option<GoodId>,
}

impl DugCanal {
    /// Its name among the canals, for tolls.
    pub fn key(&self) -> String {
        format!("{DUG_PREFIX}{}", self.id)
    }

    /// The stretches being dug now: the first unfinished one from each end.
    pub fn faces(&self) -> Vec<usize> {
        let unfinished = |&at: &usize| self.dug[at] < 1.0;
        let front = (0..self.dug.len()).find(unfinished);
        let back = (0..self.dug.len()).rev().find(unfinished);
        match (front, back) {
            (Some(front), Some(back)) if front != back => vec![front, back],
            (Some(front), _) => vec![front],
            _ => Vec::new(),
        }
    }

    /// How much of the whole is dug, from none to 1.
    pub fn progress(&self) -> f32 {
        if self.dug.is_empty() {
            return 0.0;
        }
        self.dug.iter().sum::<f32>() / self.dug.len() as f32
    }

    /// The weeks left with every material to hand: the two faces work towards each other.
    pub fn weeks_left(&self) -> u32 {
        let left: f32 = self.dug.iter().map(|dug| 1.0 - dug).sum();
        let faces = if self.dug.iter().filter(|dug| **dug < 1.0).count() > 1 {
            2.0
        } else {
            1.0
        };
        (left * WEEKS_PER_PROVINCE as f32 / faces).ceil() as u32
    }

    fn sea_canal(&self, name: String) -> SeaCanal {
        SeaCanal::new(
            self.key(),
            name,
            f64::from(self.km),
            self.ends,
            self.route
                .iter()
                .map(|&province| (province, BUILDINGS_PER_PROVINCE))
                .collect(),
        )
    }
}

/// What digging a route would take and give.
#[derive(Debug, Clone, PartialEq)]
pub struct CanalPlan {
    pub km: f32,
    pub ends: (u16, u16),
    /// The kilometres a voyage between the two waters is shortened by (below nothing if the canal is the longer way),
    /// or `None` where no water joins them now.
    pub saved: Option<f64>,
    pub price: Money,
    pub weeks: u32,
}

impl GameState {
    /// What a canal along `route` would be, or why it cannot be dug.
    pub fn plan_canal(&self, builder: CountryTag, route: &[u32]) -> Result<CanalPlan, String> {
        let (Some(sea), Some(map)) = (self.sea.as_ref(), self.freight_map.as_ref()) else {
            return Err(tr!("canal.dig.no_sea"));
        };
        let (Some(&from), Some(&to)) = (route.first(), route.last()) else {
            return Err(tr!("canal.dig.no_route"));
        };
        if route
            .iter()
            .any(|&province| self.province_owner(province) != Some(builder))
        {
            return Err(tr!("canal.dig.not_yours"));
        }
        if route.iter().collect::<BTreeSet<_>>().len() != route.len() {
            return Err(tr!("canal.dig.crosses_itself"));
        }
        let mut km = 0.0;
        for pair in route.windows(2) {
            km += map
                .step(pair[0], pair[1])
                .ok_or_else(|| tr!("canal.dig.gap"))?;
        }
        if route.len() == 1 {
            km = ONE_PROVINCE_KM;
        }
        if !sea.is_port(from) || !sea.is_port(to) {
            return Err(tr!("canal.dig.ends_on_water"));
        }
        let (ends, saved) = sea
            .best_ends(from, to, f64::from(km))
            .ok_or_else(|| tr!("canal.dig.same_water"))?;
        if self.dug_canals.iter().any(|canal| {
            let (a, b) = (canal.route[0], canal.route[canal.route.len() - 1]);
            (a == from && b == to) || (a == to && b == from)
        }) {
            return Err(tr!("canal.dig.already"));
        }
        let provinces = route.len() as u32;
        Ok(CanalPlan {
            km,
            ends,
            saved,
            price: Money(PRICE_PER_PROVINCE * i64::from(provinces)),
            weeks: provinces.div_ceil(2) * WEEKS_PER_PROVINCE,
        })
    }

    /// Pays for a canal and starts digging it. Returns its number.
    pub fn dig_canal(&mut self, builder: CountryTag, route: &[u32]) -> Result<u32, String> {
        let plan = self.plan_canal(builder, route)?;
        let country = self
            .countries
            .get_mut(&builder)
            .ok_or_else(|| tr!("canal.dig.not_yours"))?;
        if !country.treasury.covers(plan.price) {
            return Err(tr!(
                "canal.dig.cannot_afford",
                price = plan.price,
                treasury = country.treasury
            ));
        }
        country.treasury += Money(-plan.price.0);
        let id = self
            .dug_canals
            .iter()
            .map(|canal| canal.id + 1)
            .max()
            .unwrap_or(1);
        self.dug_canals.push(DugCanal {
            id,
            builder,
            route: route.to_vec(),
            km: plan.km,
            ends: plan.ends,
            dug: vec![0.0; route.len()],
            opened: None,
            waiting: None,
        });
        Ok(id)
    }

    /// Gives up a canal that is not yet open. What was dug is lost, and nothing is paid back.
    pub fn abandon_canal(&mut self, by: CountryTag, id: u32) -> Result<(), String> {
        let index = self
            .dug_canals
            .iter()
            .position(|canal| canal.id == id && canal.builder == by && canal.opened.is_none())
            .ok_or_else(|| tr!("canal.dig.nothing_to_abandon"))?;
        let canal = self.dug_canals.remove(index);
        for (&province, &dug) in canal.route.iter().zip(&canal.dug) {
            let (Some(plot), true) = (self.canal_plot(province), dug >= 1.0) else {
                continue;
            };
            let subtypes: Vec<GoodId> = self
                .industry
                .specialised()
                .filter(|(at, building, ..)| *at == plot && *building == Building::Canal)
                .map(|(_, _, subtype, _)| subtype)
                .collect();
            for subtype in subtypes {
                let loose =
                    self.industry
                        .unassign(plot, Building::Canal, subtype, BUILDINGS_PER_PROVINCE);
                self.industry.demolish(plot, Building::Canal, loose);
            }
        }
        Ok(())
    }

    fn canal_plot(&self, province: u32) -> Option<Plot> {
        let owner = self.province_owner(province)?;
        let state = self.freight_map.as_ref()?.state_of(province);
        Some(Plot {
            state,
            province,
            owner,
        })
    }

    /// Whether the builder still holds the whole route: a canal is not dug across a border.
    pub fn canal_route_held(&self, canal: &DugCanal) -> bool {
        canal
            .route
            .iter()
            .all(|&province| self.province_owner(province) == Some(canal.builder))
    }

    /// The materials the digging wants this week, by country.
    pub(crate) fn canal_demand(
        &self,
        catalogue: &Catalogue,
    ) -> BTreeMap<CountryTag, BTreeMap<GoodId, f32>> {
        let mut wanted: BTreeMap<CountryTag, BTreeMap<GoodId, f32>> = BTreeMap::new();
        for canal in &self.dug_canals {
            let faces = canal.faces().len();
            if faces == 0 || !self.canal_route_held(canal) {
                continue;
            }
            for &(key, amount) in materials(self.scenario) {
                if let Some(good) = catalogue.id_of(key) {
                    *wanted
                        .entry(canal.builder)
                        .or_default()
                        .entry(good)
                        .or_default() += amount * faces as f32 / WEEKS_PER_PROVINCE as f32;
                }
            }
        }
        wanted
    }

    /// A week's digging, as fast as the scarcest material allows.
    pub fn tick_canals(&mut self, catalogue: &Catalogue) {
        let Some(subtype) = catalogue.id_of(SUBTYPE) else {
            return;
        };
        for index in 0..self.dug_canals.len() {
            let canal = &self.dug_canals[index];
            if canal.opened.is_some() || !self.canal_route_held(canal) {
                continue;
            }
            let Some(country) = self.countries.get(&canal.builder) else {
                continue;
            };
            let mut fill = 1.0f32;
            let mut waiting = None;
            for &(key, _) in materials(self.scenario) {
                let Some(good) = catalogue.id_of(key) else {
                    continue;
                };
                let got = country.market.supplied(good);
                if got < fill {
                    fill = got;
                    waiting = Some(good);
                }
            }
            let faces = canal.faces();
            let mut finished = Vec::new();
            let canal = &mut self.dug_canals[index];
            canal.waiting = waiting;
            for face in faces {
                // A hair over, so that a year of whole weeks is not left a rounding short.
                let dug = canal.dug[face] + fill / WEEKS_PER_PROVINCE as f32;
                canal.dug[face] = if dug >= 0.999 { 1.0 } else { dug };
                if canal.dug[face] >= 1.0 {
                    finished.push(canal.route[face]);
                }
            }
            if canal.dug.iter().all(|&dug| dug >= 1.0) {
                canal.opened = Some(u64::from(self.days_elapsed));
                self.canals_changed = true;
            }
            for province in finished {
                if let Some(plot) = self.canal_plot(province) {
                    self.industry
                        .place(plot, Building::Canal, BUILDINGS_PER_PROVINCE);
                    self.industry
                        .assign(plot, Building::Canal, subtype, BUILDINGS_PER_PROVINCE);
                }
            }
        }
    }

    /// Whether a canal has opened since this was last asked: the sea then needs measuring again.
    pub fn take_canals_changed(&mut self) -> bool {
        std::mem::take(&mut self.canals_changed)
    }

    /// Puts the open dug canals into the sea, each under the name `name` gives it.
    pub fn refresh_sea(&mut self, name: impl Fn(&DugCanal) -> String) {
        let Some(sea) = self.sea.as_ref() else {
            return;
        };
        let open = self
            .dug_canals
            .iter()
            .filter(|canal| canal.opened.is_some())
            .map(|canal| canal.sea_canal(name(canal)));
        self.sea = Some(Arc::new(sea.with_dug(open)));
    }

    /// What a canal would be worth a year to the country that dug it, at what was traded last week: what its own
    /// cargoes would save, and what the others would pay at the price that brings the most.
    pub fn canal_value(&self, builder: CountryTag, route: &[u32], plan: &CanalPlan) -> f64 {
        let Some(sea) = self.sea.as_ref() else {
            return 0.0;
        };
        let candidate = DugCanal {
            id: 0,
            builder,
            route: route.to_vec(),
            km: plan.km,
            ends: plan.ends,
            dug: Vec::new(),
            opened: None,
            waiting: None,
        };
        let key = candidate.key();
        let with = sea.with_dug(
            self.dug_canals
                .iter()
                .filter(|canal| canal.opened.is_some())
                .map(|canal| canal.sea_canal(String::new()))
                .chain([candidate.sea_canal(String::new())]),
        );
        let Some((place, _)) = with.canal(&key) else {
            return 0.0;
        };
        let mut sailing = self.sailing(&with, &self.canal_tolls, None);
        // Nothing stands on it yet: it is weighed as open and the builder's.
        sailing.owners.resize(with.canals().len(), None);
        sailing.owners[place] = Some(builder);
        // Goods between the same two countries go the same way, so each pair is looked at once.
        let mut pairs: BTreeMap<(CountryTag, CountryTag), (GoodId, f32)> = BTreeMap::new();
        for pair in &self.pair_flows {
            pairs
                .entry((pair.exporter, pair.importer))
                .or_insert((pair.good, 0.0))
                .1 += pair.units;
        }
        let mut own = 0.0;
        let mut others = Vec::new();
        for ((exporter, importer), (good, units)) in pairs {
            if !sailing.shortens(exporter, importer, place) {
                continue;
            }
            for (canal, worth, _, _) in sailing.worth(exporter, importer, good, Margins::default())
            {
                if canal != place {
                    continue;
                }
                if exporter == builder || importer == builder {
                    own += worth * f64::from(units);
                } else {
                    others.push(Passage {
                        canal: key.clone(),
                        exporter,
                        importer,
                        good,
                        units,
                        worth: worth as f32,
                        paid: 0.0,
                        used: true,
                    });
                }
            }
        }
        let takings = best_flat_rate(&others).map_or(0.0, |rate| {
            let units: f32 = others
                .iter()
                .filter(|passage| passage.worth >= rate)
                .map(|passage| passage.units)
                .sum();
            f64::from(rate) * f64::from(units)
        });
        (own + takings) * 52.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::country::Country;
    use crate::delivery::FreightMap;
    use crate::shipping::SeaRoutes;

    fn catalogue() -> Catalogue {
        Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue")
    }

    fn egypt() -> CountryTag {
        CountryTag::new("EGY").unwrap()
    }

    /// Five provinces in a row, all Egypt's, with a sea at each end that are 30,000 km apart round about.
    fn state() -> GameState {
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        let mut country = Country::new(egypt(), "Egypt".to_owned());
        country.treasury = Money(1_000_000);
        state.countries.insert(egypt(), country);
        for province in 0..5 {
            state.set_province_owner(province, egypt());
        }
        state.freight_map = Some(Arc::new(
            FreightMap::new(5, (0..4).map(|at| (at, at + 1, 100.0))).with_states(vec![0; 5]),
        ));
        let sea = SeaRoutes::parse(
            "anchorage,0,0,0\nanchorage,1,0,0\nport,a,0\nport,c,0\nport,e,1\ndist,0,30000\ndist,1\n",
            |hex| match hex {
                "a" => Some(0),
                "c" => Some(2),
                "e" => Some(4),
                _ => None,
            },
            |_| None,
        )
        .unwrap();
        state.sea = Some(Arc::new(sea));
        state
    }

    fn supply(state: &mut GameState, catalogue: &Catalogue) {
        let country = state.countries.get_mut(&egypt()).unwrap();
        for &(key, _) in materials(ScenarioId::ModernDay2016) {
            country
                .market
                .put_on_sale(catalogue.id_of(key).expect("a material"), 100.0);
        }
    }

    #[test]
    fn a_canal_is_dug_from_both_ends_and_then_ships_use_it() {
        let catalogue = catalogue();
        let mut state = state();
        let route = [0, 1, 2, 3, 4];
        let plan = state.plan_canal(egypt(), &route).unwrap();
        assert_eq!(plan.price, Money(5 * PRICE_PER_PROVINCE));
        assert_eq!(plan.weeks, 3 * WEEKS_PER_PROVINCE);
        assert_eq!(plan.saved, Some(30_000.0 - 800.0));
        state.dig_canal(egypt(), &route).unwrap();
        assert_eq!(
            state.countries[&egypt()].treasury,
            Money(1_000_000 - 5 * PRICE_PER_PROVINCE)
        );
        assert!(state.plan_canal(egypt(), &route).is_err(), "dug twice");

        supply(&mut state, &catalogue);
        for _ in 0..WEEKS_PER_PROVINCE {
            state.tick_canals(&catalogue);
        }
        let dug = &state.dug_canals[0].dug;
        assert_eq!((dug[0], dug[1], dug[4]), (1.0, 0.0, 1.0));
        assert!(state.dug_canals[0].opened.is_none());
        let canal_buildings = |state: &GameState| -> u32 {
            state
                .industry
                .specialised()
                .filter(|(_, building, ..)| *building == Building::Canal)
                .map(|(.., count)| count)
                .sum()
        };
        assert_eq!(canal_buildings(&state), 2 * BUILDINGS_PER_PROVINCE);

        for _ in 0..2 * WEEKS_PER_PROVINCE {
            state.tick_canals(&catalogue);
        }
        assert!(state.dug_canals[0].opened.is_some());
        assert_eq!(canal_buildings(&state), 5 * BUILDINGS_PER_PROVINCE);
        assert!(state.take_canals_changed());
        state.refresh_sea(|_| "The new canal".to_owned());
        // Again changes nothing: it stands once.
        state.refresh_sea(|_| "The new canal".to_owned());
        let sea = state.sea.as_ref().unwrap();
        assert_eq!(sea.canals().len(), 1);
        assert_eq!(sea.canals()[0].name, "The new canal");
        assert_eq!(state.canal_owners(), vec![Some(egypt())]);
        assert!(
            state.abandon_canal(egypt(), 1).is_err(),
            "an open canal stays"
        );
    }

    #[test]
    fn a_canal_is_worth_what_it_saves_and_what_others_would_pay() {
        let catalogue = catalogue();
        let mut state = state();
        let route = [2, 3, 4];
        let plan = state.plan_canal(egypt(), &route).unwrap();
        assert_eq!(
            state.canal_value(egypt(), &route, &plan),
            0.0,
            "nothing is carried"
        );

        // Two others trade between the two seas.
        let (west, east) = (
            CountryTag::new("AAA").unwrap(),
            CountryTag::new("BBB").unwrap(),
        );
        for (tag, province) in [(west, 0), (east, 4)] {
            let mut country = Country::new(tag, "Someone".to_owned());
            country.market.put_port(province, 10.0);
            state.countries.insert(tag, country);
        }
        state.pair_flows = vec![crate::trade::PairFlow {
            exporter: west,
            importer: east,
            good: catalogue.id_of("wheat").expect("wheat"),
            units: 100.0,
        }];
        let theirs = state.canal_value(egypt(), &route, &plan);
        assert!(theirs > 0.0, "{theirs}");
        // The same cargo of the builder's own saves them the whole of the voyage, which is worth at least as much.
        state.pair_flows[0].exporter = egypt();
        state
            .countries
            .get_mut(&egypt())
            .unwrap()
            .market
            .put_port(2, 10.0);
        assert!(state.canal_value(egypt(), &route, &plan) >= theirs);
    }

    #[test]
    fn digging_waits_for_its_materials() {
        let catalogue = catalogue();
        let mut state = state();
        state.dig_canal(egypt(), &[2, 3, 4]).unwrap();
        state.tick_canals(&catalogue);
        assert_eq!(state.dug_canals[0].progress(), 0.0);
        assert!(state.dug_canals[0].waiting.is_some());
        let demand = state.canal_demand(&catalogue);
        let cement = catalogue.id_of("cement").unwrap();
        assert!((demand[&egypt()][&cement] - 120.0 / 52.0).abs() < 1e-4);
    }

    #[test]
    fn a_canal_runs_from_water_to_water_through_your_own_land() {
        let mut state = state();
        let plan = |state: &GameState, route: &[u32]| state.plan_canal(egypt(), route);
        assert!(plan(&state, &[]).is_err());
        assert!(plan(&state, &[0, 1]).is_err(), "ends inland");
        assert!(plan(&state, &[0, 2]).is_err(), "not beside each other");
        assert!(plan(&state, &[0, 1, 0]).is_err(), "back over itself");
        assert!(
            plan(&state, &[0, 1, 2]).is_err(),
            "the same water at both ends"
        );
        assert!(plan(&state, &[2, 3, 4]).is_ok());
        state.set_province_owner(3, CountryTag::new("SDN").unwrap());
        assert!(plan(&state, &[2, 3, 4]).is_err(), "across a border");
        state.set_province_owner(3, egypt());
        state.countries.get_mut(&egypt()).unwrap().treasury = Money(PRICE_PER_PROVINCE);
        assert!(state.dig_canal(egypt(), &[2, 3, 4]).is_err(), "too poor");
        assert_eq!(
            state.countries[&egypt()].treasury,
            Money(PRICE_PER_PROVINCE)
        );
    }

    #[test]
    fn a_canal_given_up_takes_its_dug_stretches_with_it() {
        let catalogue = catalogue();
        let mut state = state();
        let id = state.dig_canal(egypt(), &[2, 3, 4]).unwrap();
        supply(&mut state, &catalogue);
        for _ in 0..WEEKS_PER_PROVINCE {
            state.tick_canals(&catalogue);
        }
        state.abandon_canal(egypt(), id).unwrap();
        assert!(state.dug_canals.is_empty());
        assert!(
            state
                .industry
                .specialised()
                .all(|(_, building, ..)| building != Building::Canal)
        );
    }
}
