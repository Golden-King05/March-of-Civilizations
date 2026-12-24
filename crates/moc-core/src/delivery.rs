//! What it costs to get a good from where it is made to where it is wanted, province by province.
//!
//! The market's supply and demand set the price **where a good is made**. Everywhere else it costs that much and a
//! delivery charge that grows with the distance over land to the nearest maker. The country's price is the average of
//! its provinces' prices, weighted by their people, so a good made in one corner of a large country is dearer to it
//! than one made everywhere.
//!
//! Electricity and housing are priced in each province on their own and take no part.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};
use std::sync::Arc;

use crate::economy::GoodId;

/// What leaving the province a good is made in adds to its price, however short the trip.
const LEAVING: f32 = 0.02;
/// What each thousand kilometres adds.
const PER_THOUSAND_KM: f32 = 0.06;
/// The most distance can add.
const MOST: f32 = 0.5;
/// What it adds to reach land that no road joins to a maker: it goes by water.
const OVERSEAS: f32 = 0.25;
/// The most delivery adds however it is carried.
const DEAREST: f32 = 1.0;

/// Which provinces touch, and how far apart they are. Read from the map, so it is never saved.
#[derive(Debug, Default, PartialEq)]
pub struct FreightMap {
    /// The provinces beside each province, by province, with the kilometres between their middles.
    links: Vec<Vec<(u32, f32)>>,
    /// The state each province is in, by province. Freight depots are spread over a country's states.
    states: Vec<u16>,
}

impl FreightMap {
    /// A map of `provinces` provinces from the pairs that touch over land, each with the kilometres between them.
    pub fn new(provinces: usize, pairs: impl IntoIterator<Item = (u32, u32, f32)>) -> Self {
        let mut links = vec![Vec::new(); provinces];
        for (a, b, km) in pairs {
            if (a as usize) < provinces && (b as usize) < provinces && a != b {
                links[a as usize].push((b, km));
                links[b as usize].push((a, km));
            }
        }
        Self {
            links,
            states: Vec::new(),
        }
    }

    /// Says which state each province is in, by province number.
    pub fn with_states(mut self, states: Vec<u16>) -> Self {
        self.states = states;
        self
    }

    /// The state a province is in, and the first state for one nobody has placed.
    pub fn state_of(&self, province: u32) -> u16 {
        self.states.get(province as usize).copied().unwrap_or(0)
    }

    /// The kilometres between two provinces that touch, or `None` where they do not.
    pub fn step(&self, a: u32, b: u32) -> Option<f32> {
        self.beside(a)
            .iter()
            .find(|&&(next, _)| next == b)
            .map(|&(_, km)| km)
    }

    /// The provinces that touch a province over land.
    pub fn neighbours(&self, province: u32) -> impl Iterator<Item = u32> + '_ {
        self.beside(province).iter().map(|&(next, _)| next)
    }

    fn beside(&self, province: u32) -> &[(u32, f32)] {
        self.links.get(province as usize).map_or(&[], Vec::as_slice)
    }

    /// The shortest way over land from one province to another through provinces `allowed` lets in, with its
    /// length in kilometres. Both ends are in the route. None where there is no such way.
    pub fn path(
        &self,
        from: u32,
        to: u32,
        allowed: impl Fn(u32) -> bool,
    ) -> Option<(Vec<u32>, f32)> {
        if !allowed(from) || !allowed(to) {
            return None;
        }
        // The kilometres to each province reached and the one before it on the way.
        let mut best: BTreeMap<u32, (f32, u32)> = BTreeMap::from([(from, (0.0, from))]);
        let mut queue = BinaryHeap::from([Reverse((0_u64, from))]);
        while let Some(Reverse((so_far, at))) = queue.pop() {
            let km = best[&at].0;
            if so_far > tenths(km) {
                continue;
            }
            if at == to {
                let mut route = vec![to];
                let mut here = to;
                while here != from {
                    here = best[&here].1;
                    route.push(here);
                }
                route.reverse();
                return Some((route, km));
            }
            for &(next, step) in self.beside(at) {
                let there = km + step;
                if allowed(next) && best.get(&next).is_none_or(|&(known, _)| there < known) {
                    best.insert(next, (there, at));
                    queue.push(Reverse((tenths(there), next)));
                }
            }
        }
        None
    }
}

/// One good's delivery charges across a country.
#[derive(Debug, Clone, Default)]
struct Charges {
    /// Where it is made.
    makers: Vec<u32>,
    /// The charge in each province, as a share of the price where it is made, in the order of the country's
    /// provinces.
    by_province: Vec<f32>,
    /// The kilometres each province is from a maker.
    km: Vec<f32>,
    /// The charge averaged over the country's people.
    mean: f32,
    /// The kilometres averaged over the country's people: how far the good has to be hauled.
    mean_km: f32,
    /// The dearest charge anywhere people live.
    most: f32,
}

/// The delivery charges of one country's market. Worked out from the map and from where things are made, so it is not
/// saved and takes no part in comparing two markets.
#[derive(Debug, Clone, Default)]
pub struct Delivery {
    map: Option<Arc<FreightMap>>,
    /// The country's provinces, in order, and where each is in that order.
    provinces: Vec<u32>,
    /// By province number, counted from the country's first: looked up for every price a workplace asks, so it is a
    /// plain table. `NOWHERE` for a province that is not the country's.
    places: Vec<u32>,
    people: Vec<f64>,
    /// By good.
    goods: Vec<Option<Charges>>,
    /// What carrying costs against what it costs with enough vehicles at an ordinary price: one is ordinary, more
    /// is vehicles short or dear (see [`crate::market::Market::freight_served`]).
    rate: Option<f32>,
    /// The pipelines that carry: the good, and the two provinces it goes between without being hauled. In order.
    pipes: Vec<(GoodId, u32, u32)>,
}

const NOWHERE: u32 = u32::MAX;

impl PartialEq for Delivery {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Delivery {
    /// Gives the market the map to measure distances on. Without one nothing costs more anywhere.
    pub fn set_map(&mut self, map: Option<Arc<FreightMap>>) {
        let same = match (&self.map, &map) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.map = map;
            self.goods.clear();
        }
    }

    /// Sets which goods go between which provinces down a pipeline.
    pub fn set_pipes(&mut self, mut pipes: Vec<(GoodId, u32, u32)>) {
        pipes.sort_unstable();
        pipes.dedup();
        if pipes != self.pipes {
            self.pipes = pipes;
            self.goods.clear();
        }
    }

    /// Sets what carrying costs this week against what it ordinarily does.
    pub fn set_rate(&mut self, rate: f32) {
        self.rate = Some(rate.max(0.0));
    }

    /// Whether there is a map to measure on. Without one there is nothing to work out.
    pub fn mapped(&self) -> bool {
        self.map.is_some()
    }

    /// Brings the charges up to date for a country whose people live in `people` and whose goods are made where
    /// `makers` says, as pairs of good and province. Only a good whose makers have moved is worked out again, unless
    /// the country itself has changed shape.
    pub fn update(
        &mut self,
        people: impl IntoIterator<Item = (u32, f64)>,
        mut makers: Vec<(GoodId, u32)>,
    ) {
        let Some(map) = self.map.clone() else {
            return;
        };
        makers.sort_unstable();
        makers.dedup();
        let mut counted: BTreeMap<u32, f64> = people.into_iter().collect();
        for &(_, province) in &makers {
            counted.entry(province).or_insert(0.0);
        }
        // A pipeline's ends take part whether or not anyone lives there.
        for &(_, a, b) in &self.pipes {
            counted.entry(a).or_insert(0.0);
            counted.entry(b).or_insert(0.0);
        }
        if !counted.keys().eq(self.provinces.iter()) {
            self.provinces = counted.keys().copied().collect();
            let first = self.provinces.first().copied().unwrap_or(0);
            let span = self.provinces.last().map_or(0, |last| last - first + 1);
            self.places = vec![NOWHERE; span as usize];
            for (at, province) in self.provinces.iter().enumerate() {
                self.places[(province - first) as usize] = at as u32;
            }
            self.goods.clear();
        }
        self.people = counted.values().copied().collect();
        let mut made = makers.as_slice();
        let mut kept = Vec::new();
        while let Some(&(good, _)) = made.first() {
            let count = made.partition_point(|pair| pair.0 == good);
            let (these, rest) = made.split_at(count);
            made = rest;
            let made_in: Vec<u32> = these.iter().map(|pair| pair.1).collect();
            kept.resize_with(good.index() + 1, || None);
            kept[good.index()] = Some(
                match self.goods.get_mut(good.index()).and_then(Option::take) {
                    Some(charges) if charges.makers == made_in => charges,
                    _ => {
                        let pipes: Vec<(u32, u32)> = self
                            .pipes
                            .iter()
                            .filter(|pipe| pipe.0 == good)
                            .map(|&(_, a, b)| (a, b))
                            .collect();
                        let (by_province, km) = self.route(&map, &made_in, &pipes);
                        Charges {
                            by_province,
                            km,
                            makers: made_in,
                            ..Charges::default()
                        }
                    }
                },
            );
        }
        self.goods = kept;
        // The averages are taken afresh from the people as they are now, so that a game loaded from a save prices
        // things as one left running does.
        for charges in self.goods.iter_mut().flatten() {
            let (mut sum, mut far, mut total, mut most) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f32);
            for ((charge, km), &people) in charges
                .by_province
                .iter()
                .zip(&charges.km)
                .zip(&self.people)
            {
                if people > 0.0 {
                    sum += f64::from(*charge) * people;
                    far += f64::from(*km) * people;
                    total += people;
                    most = most.max(*charge);
                }
            }
            let share = |sum: f64| {
                if total > 0.0 {
                    (sum / total) as f32
                } else {
                    0.0
                }
            };
            charges.mean = share(sum);
            charges.mean_km = share(far);
            charges.most = most;
        }
    }

    /// Where a province comes in the country's order.
    fn place(&self, province: u32) -> Option<usize> {
        let first = *self.provinces.first()?;
        let at = *self.places.get(province.checked_sub(first)? as usize)?;
        (at != NOWHERE).then_some(at as usize)
    }

    /// The charge in each of the country's provinces for a good made in `makers`, and the kilometres it is hauled:
    /// the shortest way over the country's own land from any of them, where going down one of `pipes` is no
    /// distance at all. Land no road joins to a maker is counted as no distance to haul, since it goes by water.
    fn route(
        &self,
        map: &FreightMap,
        makers: &[u32],
        pipes: &[(u32, u32)],
    ) -> (Vec<f32>, Vec<f32>) {
        let mut km = vec![f32::INFINITY; self.provinces.len()];
        // Distances are kept in whole tenths of a kilometre in the queue, which orders them exactly.
        let mut queue = BinaryHeap::new();
        for province in makers {
            if let Some(at) = self.place(*province) {
                km[at] = 0.0;
                queue.push(Reverse((0_u64, at)));
            }
        }
        while let Some(Reverse((so_far, at))) = queue.pop() {
            if so_far > tenths(km[at]) {
                continue;
            }
            let here = self.provinces[at];
            let piped = pipes.iter().filter_map(|&(a, b)| match here {
                p if p == a => Some((b, 0.0)),
                p if p == b => Some((a, 0.0)),
                _ => None,
            });
            for (next, step) in map.beside(here).iter().copied().chain(piped) {
                let Some(to) = self.place(next) else {
                    continue;
                };
                let there = km[at] + step;
                if there < km[to] {
                    km[to] = there;
                    queue.push(Reverse((tenths(there), to)));
                }
            }
        }
        let charges = self
            .provinces
            .iter()
            .zip(&km)
            .map(|(province, &km)| {
                // Where it is made, or at the far end of a line from there.
                if makers.binary_search(province).is_ok() || km == 0.0 {
                    0.0
                } else if km.is_finite() {
                    (LEAVING + km / 1000.0 * PER_THOUSAND_KM).min(MOST)
                } else {
                    OVERSEAS
                }
            })
            .collect();
        for km in &mut km {
            if !km.is_finite() {
                *km = 0.0;
            }
        }
        (charges, km)
    }

    fn charges(&self, good: GoodId) -> Option<&Charges> {
        self.goods.get(good.index())?.as_ref()
    }

    /// What delivery adds to a good's price in a province, as a share: nothing where it is made, or where it is made
    /// nowhere in the country and so has no distance to come.
    pub fn charge(&self, good: GoodId, province: u32) -> f32 {
        let ordinary = self
            .charges(good)
            .and_then(|charges| charges.by_province.get(self.place(province)?).copied())
            .unwrap_or(0.0);
        self.at_rate(ordinary)
    }

    /// What delivery adds on average across the country.
    pub fn mean(&self, good: GoodId) -> f32 {
        self.at_rate(self.charges(good).map_or(0.0, |charges| charges.mean))
    }

    /// What delivery adds where it adds most.
    pub fn most(&self, good: GoodId) -> f32 {
        self.at_rate(self.charges(good).map_or(0.0, |charges| charges.most))
    }

    /// The kilometres a good has to be hauled, on average across the country.
    pub fn mean_km(&self, good: GoodId) -> f32 {
        self.charges(good).map_or(0.0, |charges| charges.mean_km)
    }

    /// An ordinary charge at what carrying costs this week.
    fn at_rate(&self, ordinary: f32) -> f32 {
        (ordinary * self.rate.unwrap_or(1.0)).min(DEAREST)
    }
}

fn tenths(km: f32) -> u64 {
    (f64::from(km) * 10.0) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: GoodId = GoodId(0);

    /// Four provinces in a row, 1,000 km apart, and a fifth no road reaches.
    fn country(makers: &[u32]) -> Delivery {
        let map = FreightMap::new(5, [(0, 1, 1000.0), (1, 2, 1000.0), (2, 3, 1000.0)]);
        let mut delivery = Delivery::default();
        delivery.set_map(Some(Arc::new(map)));
        delivery.update(
            (0..5).map(|province| (province, 100.0)),
            makers.iter().map(|&province| (GOOD, province)).collect(),
        );
        delivery
    }

    #[test]
    fn a_good_is_cheapest_where_it_is_made_and_dearer_the_farther_it_goes() {
        let delivery = country(&[0]);
        let charges: Vec<f32> = (0..5).map(|p| delivery.charge(GOOD, p)).collect();
        assert_eq!(charges[0], 0.0);
        assert!(charges[1] < charges[2] && charges[2] < charges[3]);
        assert!((charges[3] - (LEAVING + 3.0 * PER_THOUSAND_KM)).abs() < 1e-6);
        assert_eq!(charges[4], OVERSEAS);
        let mean = charges.iter().sum::<f32>() / 5.0;
        assert!((delivery.mean(GOOD) - mean).abs() < 1e-6);
        assert_eq!(delivery.most(GOOD), OVERSEAS);
    }

    #[test]
    fn a_pipeline_takes_a_good_to_its_far_end_without_hauling() {
        let mut delivery = country(&[0]);
        let hauled = delivery.mean_km(GOOD);
        delivery.set_pipes(vec![(GOOD, 3, 0)]);
        delivery.update((0..5).map(|province| (province, 100.0)), vec![(GOOD, 0)]);
        // Nothing to pay at the far end, and the province next to it is hauled to from there.
        assert_eq!(delivery.charge(GOOD, 3), 0.0);
        assert!((delivery.charge(GOOD, 2) - delivery.charge(GOOD, 1)).abs() < 1e-6);
        assert!(delivery.mean_km(GOOD) < hauled);
        // Another good is hauled as before.
        assert_eq!(delivery.charge(GoodId(1), 3), 0.0);
    }

    #[test]
    fn a_way_over_land_keeps_to_the_provinces_let_in() {
        let map = FreightMap::new(
            5,
            [(0, 1, 100.0), (1, 2, 100.0), (0, 3, 400.0), (3, 2, 400.0)],
        );
        assert_eq!(map.path(0, 2, |_| true), Some((vec![0, 1, 2], 200.0)));
        assert_eq!(map.path(0, 2, |p| p != 1), Some((vec![0, 3, 2], 800.0)));
        assert_eq!(map.path(0, 2, |p| p != 1 && p != 3), None);
        assert_eq!(map.path(0, 4, |_| true), None);
    }

    #[test]
    fn more_makers_bring_the_country_a_cheaper_good() {
        assert!(country(&[0, 3]).mean(GOOD) < country(&[0]).mean(GOOD));
    }

    #[test]
    fn a_good_made_nowhere_in_the_country_and_a_market_with_no_map_add_nothing() {
        assert_eq!(country(&[0]).charge(GoodId(1), 3), 0.0);
        let mut unmapped = Delivery::default();
        unmapped.update([(0, 1.0)], vec![(GOOD, 0)]);
        assert_eq!(unmapped.mean(GOOD), 0.0);
    }
}
