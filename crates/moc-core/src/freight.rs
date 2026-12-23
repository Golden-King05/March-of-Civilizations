//! Freight depots: the buildings that haul goods over land, which open and close on their own.
//!
//! Every week a country's market says how much there was to haul (`freight` wanted) and its depots haul what they
//! can. Where that is too little, depots open, hauling with whatever costs least of what the country has; where there
//! is far too much, the least efficient close. A country's first depots arrive as a whole fleet, so that a campaign
//! begins with its goods moving. See `docs/logistics.md`.

use std::collections::BTreeMap;

use crate::country::CountryTag;
use crate::economy::{Building, Catalogue, GoodId, Recipe};
use crate::industry::Plot;
use crate::market::Population;
use crate::state::GameState;
use crate::tech::TechTree;

/// Capacity wanted against hauling done, so there is a little to spare.
const SPARE: f32 = 1.05;
/// The share of a shortfall made good in a week.
const OPENING: f32 = 0.25;
/// Depots are closed once they could haul this many times what there is.
const IDLE: f32 = 1.4;
/// The share of the excess closed in a week.
const CLOSING: f32 = 0.1;
/// However short of fuel, depots stop opening once they could haul this many times what there is with all of it.
const MOST_ROOM: f32 = 2.0;
/// Units of a vehicle bought for each depot that opens, beyond what it wears out.
const FLEET_PER_DEPOT: f32 = 0.02;

/// One thing a depot can haul with.
struct Way<'a> {
    recipe: &'a Recipe,
    subtype: GoodId,
    /// What one depot hauls in a week with all it needs.
    hauls: f32,
    /// What it uses up in a week.
    uses: Vec<(GoodId, f32)>,
}

/// One state of one country, as a place to put depots.
struct Home {
    plot: Plot,
    people: u64,
    /// The people of the province the plot is in, which is the state's largest.
    largest: u64,
    depots: u32,
}

/// What a depot hauling each way does, for the ways a country knows how to use.
fn ways<'a>(catalogue: &'a Catalogue, knows: &dyn Fn(&str) -> bool) -> Vec<Way<'a>> {
    let Some(freight) = catalogue.freight() else {
        return Vec::new();
    };
    catalogue
        .recipes()
        .iter()
        .filter(|recipe| recipe.building == Building::FreightDepot)
        .filter(|recipe| recipe.requires.as_deref().is_none_or(knows))
        .map(|recipe| {
            let hauls = catalogue
                .outputs_of(recipe.output, Building::FreightDepot)
                .iter()
                .filter(|output| output.good == freight)
                .map(|output| output.amount)
                .sum();
            let uses = std::iter::once((recipe.input, recipe.per_unit))
                .chain(recipe.also.iter().copied())
                .map(|(good, per_unit)| (good, 1.0 / per_unit.max(0.001)))
                // The power an electric vehicle draws is a cost like any other.
                .chain(recipe.energy)
                .collect();
            Way {
                recipe,
                subtype: recipe.output,
                hauls,
                uses,
            }
        })
        .filter(|way| way.hauls > 0.0)
        .collect()
}

impl GameState {
    /// Opens and closes freight depots for the week, and says what vehicles were bought for the new ones.
    pub(crate) fn run_freight_depots(
        &mut self,
        catalogue: &Catalogue,
        tech: &TechTree,
        populations: &BTreeMap<CountryTag, Population>,
    ) -> BTreeMap<CountryTag, BTreeMap<GoodId, f32>> {
        let mut bought: BTreeMap<CountryTag, BTreeMap<GoodId, f32>> = BTreeMap::new();
        let (Some(freight), Some(map)) = (catalogue.freight(), self.freight_map.clone()) else {
            return bought;
        };
        // Where each country's depots stand.
        let mut standing: BTreeMap<CountryTag, Vec<(Plot, GoodId, u32)>> = BTreeMap::new();
        for (plot, building, subtype, count) in self.industry.specialised() {
            if building == Building::FreightDepot {
                standing
                    .entry(plot.owner)
                    .or_default()
                    .push((plot, subtype, count));
            }
        }
        for (&tag, country) in &self.countries {
            let need = country.market.quote(freight).demand * SPARE;
            if need <= 0.0 {
                continue;
            }
            let Some(population) = populations.get(&tag) else {
                continue;
            };
            let researched = &country.technologies;
            let knows = |key: &str| tech.by_key(key).is_some_and(|id| researched.contains(id));
            let ways = ways(catalogue, &knows);
            let empty = Vec::new();
            let depots = standing.get(&tag).unwrap_or(&empty);
            let hauls_of = |subtype: GoodId| {
                ways.iter()
                    .find(|way| way.subtype == subtype)
                    .map_or(0.0, |way| way.hauls)
            };
            let room: f32 = depots
                .iter()
                .map(|&(_, subtype, count)| hauls_of(subtype) * count as f32)
                .sum();
            // What a depot run this way hauls with the fuel and vehicles there are.
            let hauled = |way: &Way| way.hauls * country.market.hauling_share(way.recipe);
            let capacity: f32 = depots
                .iter()
                .map(|&(_, subtype, count)| {
                    ways.iter()
                        .find(|way| way.subtype == subtype)
                        .map_or(0.0, &hauled)
                        * count as f32
                })
                .sum();
            let first = !self.freight_fleets.contains(&tag);
            // What a way costs to haul one unit, at this country's prices.
            let cost = |way: &Way| {
                way.uses
                    .iter()
                    .map(|&(good, amount)| {
                        let price = country.market.input_quote(good).price;
                        let price = if price > 0.0 { price } else { 10.0 };
                        price * amount
                    })
                    .sum::<f32>()
                    / way.hauls
            };
            // A new depot needs vehicles that are on sale, or more of what is already run. A first fleet is taken as
            // given: it was bought before the campaign began.
            let to_be_had = |way: &Way| {
                first
                    || depots.iter().any(|depot| depot.1 == way.subtype)
                    || country.market.input_quote(way.uses[0].0).supply > 0.0
            };
            // The better hauler for the money, with the bigger the better when prices say nothing.
            let best = ways.iter().filter(|way| to_be_had(way)).max_by(|a, b| {
                (hauled(a) / (1.0 + cost(a))).total_cmp(&(hauled(b) / (1.0 + cost(b))))
            });
            let (opening, closing) = if first {
                (need - capacity, 0.0)
            } else if capacity < need && room < need * MOST_ROOM {
                ((need - capacity) * OPENING, 0.0)
            } else if capacity > need * IDLE {
                (0.0, (capacity - need * IDLE) * CLOSING)
            } else {
                (0.0, 0.0)
            };
            if opening <= 0.0 && closing <= 0.0 {
                continue;
            }
            // The country's states, each with its largest province.
            let mut homes: BTreeMap<u16, Home> = BTreeMap::new();
            for (province, people) in population.iter() {
                let state = map.state_of(province);
                let home = homes.entry(state).or_insert(Home {
                    plot: Plot {
                        state,
                        province,
                        owner: tag,
                    },
                    people: 0,
                    largest: 0,
                    depots: 0,
                });
                home.people += people;
                if people > home.largest {
                    home.largest = people;
                    home.plot.province = province;
                }
            }
            if opening > 0.0 {
                let Some(way) = best else {
                    continue;
                };
                for &(plot, _, count) in depots {
                    if let Some(home) = homes.get_mut(&plot.state) {
                        home.depots += count;
                    }
                }
                let count = (opening / way.hauls).ceil() as u32;
                // Each new depot goes to the state with the fewest for its people.
                let mut queue: std::collections::BinaryHeap<_> = homes
                    .iter()
                    .filter(|(_, home)| home.people > 0)
                    .map(|(&state, home)| (share(home), state))
                    .collect();
                let mut opened: BTreeMap<u16, u32> = BTreeMap::new();
                for _ in 0..count {
                    let Some((_, state)) = queue.pop() else {
                        break;
                    };
                    let home = homes.get_mut(&state).expect("queued from the same map");
                    home.depots += 1;
                    *opened.entry(state).or_default() += 1;
                    queue.push((share(home), state));
                }
                for (state, count) in opened {
                    let plot = homes[&state].plot;
                    self.industry.place(plot, Building::FreightDepot, count);
                    self.industry
                        .assign(plot, Building::FreightDepot, way.subtype, count);
                }
                if !first {
                    let vehicle = way.uses[0].0;
                    *bought.entry(tag).or_default().entry(vehicle).or_default() +=
                        count as f32 * FLEET_PER_DEPOT;
                }
                self.freight_fleets.insert(tag);
            } else {
                // The dearest to run close first.
                let mut running: Vec<(Plot, GoodId, u32)> = depots.clone();
                running.sort_by(|a, b| {
                    let dear = |subtype: GoodId| {
                        ways.iter()
                            .find(|way| way.subtype == subtype)
                            .map_or(f32::MAX, cost)
                    };
                    dear(b.1).total_cmp(&dear(a.1)).then(b.2.cmp(&a.2))
                });
                let mut left = closing;
                for (plot, subtype, count) in running {
                    let hauls = hauls_of(subtype).max(0.1);
                    let close = ((left / hauls).floor() as u32).min(count);
                    if close == 0 {
                        continue;
                    }
                    self.industry
                        .unassign(plot, Building::FreightDepot, subtype, close);
                    self.industry.demolish(plot, Building::FreightDepot, close);
                    left -= close as f32 * hauls;
                }
            }
        }
        bought
    }
}

/// How poorly a state is served, as a number that is bigger the more it wants the next depot.
fn share(home: &Home) -> u64 {
    home.people / u64::from(home.depots + 1)
}
