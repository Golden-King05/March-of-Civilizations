//! Digging a ship canal: picking its way on the map, what it will cost, and the canals dug so far
//! (`docs/canals.md`).

use std::collections::VecDeque;

use moc_core::dug::{BUILDINGS_PER_PROVINCE, CanalPlan, DugCanal, PAYBACK_YEARS};
use moc_core::{CountryTag, Money, tr};
use moc_map::{NO_PROVINCE, ProvinceId};

use crate::session::{CanalHere, CanalMark, GameSession};

/// The most provinces a country the game runs will dig a canal through.
const AI_LONGEST: usize = 3;
/// The least a canal must shorten a voyage, in kilometres, for such a country to think about it.
const AI_LEAST_SAVED: f64 = 3000.0;
/// It digs only with this many times the price in the treasury.
const AI_RESERVE: i64 = 3;

/// The way being picked on the map, as the card over it shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct CanalPreview {
    pub provinces: usize,
    pub from: String,
    pub to: String,
    /// What it would be, or why it cannot be dug as it stands.
    pub plan: Result<CanalPlan, String>,
    pub treasury: Money,
}

/// One canal a country dug or is digging.
#[derive(Debug, Clone, PartialEq)]
pub struct DugRow {
    pub id: u32,
    pub name: String,
    /// How much is dug, from none to 1.
    pub progress: f32,
    pub weeks_left: u32,
    /// The year ships could first use it.
    pub opened: Option<i32>,
    /// The material the digging ran short of last week.
    pub waiting: Option<String>,
    /// Whether it is the player's to give up.
    pub mine: bool,
    /// Whether its builder still holds all the land it runs through.
    pub held: bool,
}

/// A canal not yet open, as the map shows it: the centres of its provinces, and how much of each is dug.
#[derive(Debug, Clone, PartialEq)]
pub struct CanalWorks {
    pub points: Vec<[f32; 2]>,
    pub dug: Vec<f32>,
}

impl GameSession {
    /// Whether the player could start a canal in this province: it is theirs and on water a ship can use.
    pub fn can_dig_from(&self, province: ProvinceId) -> bool {
        self.state.player.is_some()
            && self.state.province_owner(province.0) == self.state.player
            && self
                .state
                .sea
                .as_ref()
                .is_some_and(|sea| sea.is_port(province.0))
    }

    /// Starts picking the way of a canal from this province.
    pub fn begin_canal(&mut self, province: ProvinceId) {
        if self.can_dig_from(province) {
            self.cancel_placing();
            self.placing_canal = Some(vec![province.0]);
        }
    }

    /// Takes the way being picked on to `province`: by the shortest way over the player's own land, or back to
    /// it where the way already passes it.
    pub fn extend_canal(&mut self, province: ProvinceId) -> Result<(), String> {
        let player = self.state.player;
        let Some(route) = self.placing_canal.as_mut() else {
            return Ok(());
        };
        if let Some(at) = route.iter().position(|&passed| passed == province.0) {
            route.truncate(at + 1);
            return Ok(());
        }
        let state = &self.state;
        if state.province_owner(province.0) != player {
            return Err(tr!("canal.dig.not_yours"));
        }
        let (Some(&last), Some(map)) = (route.last(), state.freight_map.as_ref()) else {
            return Ok(());
        };
        if map.step(last, province.0).is_some() {
            route.push(province.0);
            return Ok(());
        }
        let (way, _) = map
            .path(last, province.0, |next| {
                state.province_owner(next) == player && (next == last || !route.contains(&next))
            })
            .ok_or_else(|| tr!("canal.dig.gap"))?;
        route.extend(&way[1..]);
        Ok(())
    }

    /// Takes the last province off the way being picked; the first stays.
    pub fn shorten_canal(&mut self) {
        if let Some(route) = self.placing_canal.as_mut()
            && route.len() > 1
        {
            route.pop();
        }
    }

    /// Whether a drag from this province would draw the canal on: it is where the way being picked ends.
    pub fn canal_ends_at(&self, province: ProvinceId) -> bool {
        self.placing_canal
            .as_ref()
            .is_some_and(|route| route.last() == Some(&province.0))
    }

    /// The way being picked, as the card over the map shows it.
    pub fn canal_preview(&self) -> Option<CanalPreview> {
        let route = self.placing_canal.as_ref()?;
        let player = self.state.player?;
        let name = |id: Option<&u32>| {
            id.and_then(|&id| self.province_name(ProvinceId(id)))
                .unwrap_or_default()
                .to_owned()
        };
        Some(CanalPreview {
            provinces: route.len(),
            from: name(route.first()),
            to: name(route.last()),
            plan: self.state.plan_canal(player, route),
            treasury: self
                .state
                .country(player)
                .map_or(Money::ZERO, |country| country.treasury),
        })
    }

    /// Pays for the canal picked on the map and starts digging it.
    pub fn start_digging(&mut self) -> Result<String, String> {
        let (Some(route), Some(player)) = (self.placing_canal.clone(), self.state.player) else {
            return Err(tr!("canal.dig.no_route"));
        };
        let id = self.state.dig_canal(player, &route)?;
        self.placing_canal = None;
        let name = self
            .state
            .dug_canals
            .iter()
            .find(|canal| canal.id == id)
            .map(|canal| self.dug_canal_name(canal))
            .unwrap_or_default();
        Ok(tr!("canal.dig.started", name = name))
    }

    /// Gives up a canal of the player's that is not yet open.
    pub fn give_up_canal(&mut self, id: u32) -> Result<String, String> {
        let player = self
            .state
            .player
            .ok_or_else(|| tr!("canal.dig.nothing_to_abandon"))?;
        let name = self
            .state
            .dug_canals
            .iter()
            .find(|canal| canal.id == id)
            .map(|canal| self.dug_canal_name(canal))
            .unwrap_or_default();
        self.state.abandon_canal(player, id)?;
        Ok(tr!("canal.dig.given_up", name = name))
    }

    /// What a dug canal is called: after the two provinces it joins.
    pub fn dug_canal_name(&self, canal: &DugCanal) -> String {
        let name = |id: Option<&u32>| {
            id.and_then(|&id| self.province_name(ProvinceId(id)))
                .unwrap_or_default()
                .to_owned()
        };
        let (from, to) = (name(canal.route.first()), name(canal.route.last()));
        if from == to {
            tr!("canal.dug.name_one", place = from)
        } else {
            tr!("canal.dug.name", from = from, to = to)
        }
    }

    /// Puts the open dug canals into the sea under their names. Run after a load and when one opens.
    pub(crate) fn name_canals(&mut self) {
        self.state.take_canals_changed();
        let names: std::collections::BTreeMap<u32, String> = self
            .state
            .dug_canals
            .iter()
            .map(|canal| (canal.id, self.dug_canal_name(canal)))
            .collect();
        self.state
            .refresh_sea(|canal| names.get(&canal.id).cloned().unwrap_or_default());
    }

    fn dug_row(&self, canal: &DugCanal) -> DugRow {
        let start = self.state.scenario.start_date();
        DugRow {
            id: canal.id,
            name: self.dug_canal_name(canal),
            progress: canal.progress(),
            weeks_left: canal.weeks_left(),
            opened: canal
                .opened
                .map(|day| start.add_days(day.min(i32::MAX as u64) as _).year()),
            waiting: canal.waiting.map(|good| {
                self.catalogue
                    .get(good)
                    .map(|good| good.name.clone())
                    .unwrap_or_default()
            }),
            mine: Some(canal.builder) == self.state.player,
            held: self.state.canal_route_held(canal),
        }
    }

    /// The canals still being dug through this province.
    pub fn digs_at(&self, province: ProvinceId) -> Vec<DugRow> {
        self.state
            .dug_canals
            .iter()
            .filter(|canal| canal.opened.is_none() && canal.route.contains(&province.0))
            .map(|canal| self.dug_row(canal))
            .collect()
    }

    /// The canals the player is digging.
    pub fn my_digs(&self) -> Vec<DugRow> {
        self.state
            .dug_canals
            .iter()
            .filter(|canal| canal.opened.is_none() && Some(canal.builder) == self.state.player)
            .map(|canal| self.dug_row(canal))
            .collect()
    }

    /// The dug canals open through a province.
    pub(crate) fn dug_canals_at(&self, province: ProvinceId) -> Vec<CanalHere> {
        self.state
            .dug_canals
            .iter()
            .filter(|canal| canal.route.contains(&province.0))
            .filter_map(|canal| {
                let row = self.dug_row(canal);
                Some(CanalHere {
                    name: row.name,
                    opened: row.opened?,
                    workers: BUILDINGS_PER_PROVINCE * moc_core::canal::WORKERS_PER_BUILDING,
                })
            })
            .collect()
    }

    fn centre(&self, province: u32) -> Option<[f32; 2]> {
        let provinces = self.world.provinces.as_ref()?;
        Some(provinces.raster.shape(ProvinceId(province))?.center)
    }

    /// The point of a province's shore nearest its middle, where a canal runs out into the water. Worked out once.
    fn shore(&self, province: u32) -> Option<[f32; 2]> {
        if let Some(&known) = self.shores.borrow().get(&(province, false)) {
            return Some(known);
        }
        let point = self
            .water_beside(province, |_| true)
            .or_else(|| self.centre(province))?;
        self.shores.borrow_mut().insert((province, false), point);
        Some(point)
    }

    /// The shore on the other side of a province from [`shore`](Self::shore), for a canal that crosses just the one.
    fn far_shore(&self, province: u32) -> Option<[f32; 2]> {
        if let Some(&known) = self.shores.borrow().get(&(province, true)) {
            return Some(known);
        }
        let (near, centre) = (self.shore(province)?, self.centre(province)?);
        let away = [near[0] - centre[0], near[1] - centre[1]];
        let point = self.water_beside(province, |point| {
            (point[0] - centre[0]) * away[0] + (point[1] - centre[1]) * away[1] < 0.0
        })?;
        self.shores.borrow_mut().insert((province, true), point);
        Some(point)
    }

    /// The water touching `province` nearest its middle, among the points `accept` takes.
    fn water_beside(&self, province: u32, accept: impl Fn([f32; 2]) -> bool) -> Option<[f32; 2]> {
        let provinces = self.world.provinces.as_ref()?;
        let raster = &provinces.raster;
        let shape = raster.shape(ProvinceId(province))?;
        let (width, height) = (raster.width() as usize, raster.height() as usize);
        let ids = raster.ids();
        let water = |x: usize, y: usize| {
            let id = ids[y * width + x];
            id == NO_PROVINCE
                || provinces
                    .hierarchy
                    .province(ProvinceId(u32::from(id)))
                    .is_some_and(|other| other.is_water)
        };
        let (cx, cy) = raster.world_to_pixel(shape.center[0], shape.center[1])?;
        let mut best: Option<(u64, [f32; 2])> = None;
        for y in shape.min[1] as usize..=shape.max[1] as usize {
            for x in shape.min[0] as usize..=shape.max[0] as usize {
                if u32::from(ids[y * width + x]) != province {
                    continue;
                }
                let shore = [
                    (x.wrapping_sub(1), y),
                    (x + 1, y),
                    (x, y.wrapping_sub(1)),
                    (x, y + 1),
                ]
                .into_iter()
                .find(|&(a, b)| a < width && b < height && water(a, b));
                let Some((a, b)) = shore else { continue };
                let far = (a.abs_diff(cx as usize).pow(2) + b.abs_diff(cy as usize).pow(2)) as u64;
                let point = raster.pixel_to_world(a as u32, b as u32);
                if best.is_none_or(|(known, _)| far < known) && accept(point) {
                    best = Some((far, point));
                }
            }
        }
        best.map(|(_, point)| point)
    }

    /// The line a canal along `route` is drawn on: out of the water at one end, through the middle of each province
    /// and, where `through`, into the water at the other. Each point says which province of the route it belongs to.
    fn way(&self, route: &[u32], through: bool) -> Vec<(usize, [f32; 2])> {
        let port = |id: u32| self.state.sea.as_ref().is_some_and(|sea| sea.is_port(id));
        let mut way = Vec::new();
        if let Some(&first) = route.first().filter(|&&first| port(first))
            && let Some(mouth) = self.shore(first)
        {
            way.push((0, mouth));
        }
        way.extend(
            route
                .iter()
                .enumerate()
                .filter_map(|(index, &id)| Some((index, self.centre(id)?))),
        );
        if let Some(&last) = route.last().filter(|&&last| through && port(last)) {
            let mouth = if route.len() > 1 {
                self.shore(last)
            } else {
                self.far_shore(last)
            };
            way.extend(mouth.map(|mouth| (route.len() - 1, mouth)));
        }
        way
    }

    /// The dug canals that are open, to be drawn as the old ones are.
    pub(crate) fn dug_marks(&self) -> Vec<CanalMark> {
        self.state
            .dug_canals
            .iter()
            .filter(|canal| canal.opened.is_some())
            .filter_map(|canal| {
                let route: Vec<[f32; 2]> = self
                    .way(&canal.route, true)
                    .into_iter()
                    .map(|(_, point)| point)
                    .collect();
                if route.len() < 2 {
                    return None;
                }
                Some(CanalMark {
                    name: self.dug_canal_name(canal),
                    narrow: false,
                    middle: route[route.len() / 2],
                    legs: vec![moc_core::canal::Leg::Dug; route.len() - 1],
                    route,
                })
            })
            .collect()
    }

    /// The canals being dug, for the map.
    pub fn canal_works(&self) -> Vec<CanalWorks> {
        self.state
            .dug_canals
            .iter()
            .filter(|canal| canal.opened.is_none())
            .map(|canal| {
                let way = self.way(&canal.route, true);
                CanalWorks {
                    points: way.iter().map(|&(_, point)| point).collect(),
                    // The stretch out to the water is as dug as the province it leaves from.
                    dug: way
                        .iter()
                        .map(|&(index, _)| canal.dug.get(index).copied().unwrap_or(0.0))
                        .collect(),
                }
            })
            .collect()
    }

    /// Once a year a country the game runs looks for a short canal of its own worth digging: the one that shortens
    /// voyages most, if what it would bring (its own cargoes' saving and others' tolls) covers the price within
    /// [`PAYBACK_YEARS`]. Rare by design; to be looked at again.
    pub(crate) fn run_country_canals(&mut self, tag: CountryTag) {
        let weeks = self.state.days_elapsed / 7;
        if weeks % 52 != crate::ai::country_day(tag) % 52 {
            return;
        }
        let digging = self
            .state
            .dug_canals
            .iter()
            .any(|canal| canal.builder == tag && canal.opened.is_none());
        if digging {
            return;
        }
        let Some((route, plan)) = self.best_canal(tag) else {
            return;
        };
        let rich = self.state.country(tag).is_some_and(|country| {
            country
                .treasury
                .covers(Money(plan.price.0.saturating_mul(AI_RESERVE)))
        });
        if rich && self.state.canal_value(tag, &route, &plan) * PAYBACK_YEARS >= plan.price.0 as f64
        {
            // It was planned a moment ago, so it can be dug; if it cannot after all, nothing is lost.
            let _ = self.state.dig_canal(tag, &route);
        }
    }

    /// The short canal through a country's own land that would shorten voyages most.
    fn best_canal(&self, tag: CountryTag) -> Option<(Vec<u32>, CanalPlan)> {
        let sea = self.state.sea.as_ref()?;
        let map = self.state.freight_map.as_ref()?;
        let provinces = self.world.provinces.as_ref()?;
        let mine = |id: u32| self.state.province_owner(id) == Some(tag);
        let mut best: Option<(f64, Vec<u32>, CanalPlan)> = None;
        for from in provinces.hierarchy.provinces().iter().map(|p| p.id.0) {
            if !mine(from) || !sea.is_port(from) {
                continue;
            }
            let mut queue = VecDeque::from([vec![from]]);
            while let Some(route) = queue.pop_front() {
                let last = *route.last()?;
                // Each pair is looked at from its lower end.
                if last > from
                    && sea.is_port(last)
                    && let Ok(plan) = self.state.plan_canal(tag, &route)
                {
                    let saved = plan.saved.unwrap_or(f64::MAX);
                    if saved >= AI_LEAST_SAVED && best.as_ref().is_none_or(|b| saved > b.0) {
                        best = Some((saved, route.clone(), plan));
                    }
                }
                if route.len() == AI_LONGEST {
                    continue;
                }
                for next in map.neighbours(last) {
                    if mine(next) && !route.contains(&next) {
                        let mut longer = route.clone();
                        longer.push(next);
                        queue.push_back(longer);
                    }
                }
            }
        }
        best.map(|(_, route, plan)| (route, plan))
    }

    /// The centres of the provinces on the way being picked.
    pub fn picked_way(&self) -> Vec<[f32; 2]> {
        let (Some(route), Some(player)) = (self.placing_canal.as_deref(), self.state.player) else {
            return Vec::new();
        };
        // A way of one province runs out to a second water only if there is one to reach.
        let through = route.len() > 1 || self.state.plan_canal(player, route).is_ok();
        self.way(route, through)
            .into_iter()
            .map(|(_, point)| point)
            .collect()
    }
}
