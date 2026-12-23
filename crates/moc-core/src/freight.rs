//! Freight depots: the buildings that haul goods over land, which open and close on their own.
//!
//! Every week a country's market says how much there was to haul (`freight` wanted) and its depots haul what they
//! can. Where that is too little, depots open, hauling with whatever costs least of what the country has; where there
//! is far too much, the least efficient close. A country's first depots arrive as a whole fleet, already staffed, and
//! a campaign opens with them in place. As better ways of hauling come on sale, the old ones are given up a few depots
//! at a time: this is how horse and cart gives way to motor vehicles. See `docs/logistics.md`.

use std::collections::BTreeMap;

use crate::country::CountryTag;
use crate::economy::{Building, Catalogue, GoodId, Recipe};
use crate::industry::Plot;
use crate::market::Population;
use crate::state::GameState;
use crate::tech::TechTree;

/// Capacity wanted against hauling done, so there is a little to spare.
const SPARE: f32 = 1.05;
/// A campaign's industry is still taking people on in its first week, so it soon has this much more to haul.
const STARTING: f32 = 1.4;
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
/// How much better for the money another way must be before a depot gives up the one it has.
const BETTER: f32 = 1.25;
/// The share of the outdated depots that change over in a week: half in under three years.
const SWITCHING: f32 = 0.005;
/// The fewest that change over in a week, so that a handful of depots does not take for ever: one in twenty weeks.
const SLOWEST_SWITCHING: f32 = 0.05;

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
    /// Opens the depots a campaign starts with, staffed. How much there is to haul is only known once a week has been
    /// traded, so one is tried out on a copy of the world first.
    pub fn open_starting_depots(&mut self, catalogue: &Catalogue, tech: &TechTree) {
        if catalogue.freight().is_none() {
            return;
        }
        let mut rehearsal = self.clone();
        rehearsal.tick_market(catalogue, tech);
        let mut wanted = rehearsal.freight_wanted(catalogue);
        for amount in wanted.values_mut() {
            *amount *= STARTING;
        }
        let populations = self.country_populations();
        self.run_freight_depots(catalogue, tech, &populations, &wanted);
    }

    /// How much there was to haul in each country last week.
    pub(crate) fn freight_wanted(&self, catalogue: &Catalogue) -> BTreeMap<CountryTag, f32> {
        let Some(freight) = catalogue.freight() else {
            return BTreeMap::new();
        };
        self.countries
            .iter()
            .map(|(&tag, country)| (tag, country.market.quote(freight).demand))
            .collect()
    }

    /// Opens, closes and changes over freight depots for the week, and says what vehicles were ordered for them.
    pub(crate) fn run_freight_depots(
        &mut self,
        catalogue: &Catalogue,
        tech: &TechTree,
        populations: &BTreeMap<CountryTag, Population>,
        wanted: &BTreeMap<CountryTag, f32>,
    ) -> BTreeMap<CountryTag, BTreeMap<GoodId, f32>> {
        let mut bought: BTreeMap<CountryTag, BTreeMap<GoodId, f32>> = BTreeMap::new();
        let Some(map) = self.freight_map.clone() else {
            return bought;
        };
        // First fleets, to be staffed once every country has been looked at.
        let mut to_staff: Vec<(CountryTag, u32, GoodId, u32)> = Vec::new();
        let week = self.days_elapsed / 7;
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
            let need = wanted.get(&tag).copied().unwrap_or(0.0) * SPARE;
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
            let worth = |way: &Way| hauled(way) / (1.0 + cost(way));
            let best = ways
                .iter()
                .filter(|way| to_be_had(way))
                .max_by(|a, b| worth(a).total_cmp(&worth(b)));
            // Depots that a way clearly better than theirs has left behind, the worst first.
            let outdated = |better: &Way| {
                let mut behind: Vec<(f32, Plot, GoodId, u32)> = depots
                    .iter()
                    .filter_map(|&(plot, subtype, count)| {
                        let now = worth(ways.iter().find(|way| way.subtype == subtype)?);
                        (worth(better) > now * BETTER).then_some((now, plot, subtype, count))
                    })
                    .collect();
                behind.sort_by(|a, b| a.0.total_cmp(&b.0));
                behind
            };
            // Vehicles nobody sells yet are still ordered, as many as would be worn out each week, so that somebody
            // has a reason to make them.
            if !first
                && let Some(known) = ways.iter().max_by(|a, b| worth(a).total_cmp(&worth(b)))
                && country.market.input_quote(known.uses[0].0).supply <= 0.0
            {
                let behind: u32 = outdated(known).iter().map(|depot| depot.3).sum();
                if behind > 0 {
                    let (vehicle, wear) = known.uses[0];
                    *bought.entry(tag).or_default().entry(vehicle).or_default() +=
                        behind as f32 * wear;
                }
            }
            // Some change over each week to the best way whose vehicles are on sale.
            if !first
                && let Some(better) = ways
                    .iter()
                    .filter(|way| country.market.input_quote(way.uses[0].0).supply > 0.0)
                    .max_by(|a, b| worth(a).total_cmp(&worth(b)))
            {
                let behind = outdated(better);
                let total: u32 = behind.iter().map(|depot| depot.3).sum();
                let mut left = due(total, week);
                for (_, plot, subtype, count) in behind {
                    let change = left.min(count);
                    if change == 0 {
                        break;
                    }
                    self.industry
                        .unassign(plot, Building::FreightDepot, subtype, change);
                    self.industry
                        .assign(plot, Building::FreightDepot, better.subtype, change);
                    *bought
                        .entry(tag)
                        .or_default()
                        .entry(better.uses[0].0)
                        .or_default() += change as f32 * FLEET_PER_DEPOT;
                    left -= change;
                }
            }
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
                    if first {
                        to_staff.push((tag, plot.province, way.subtype, count));
                    }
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
        for (tag, province, subtype, count) in to_staff {
            let Some(country) = self.countries.get_mut(&tag) else {
                continue;
            };
            let researched = &country.technologies;
            let knows = |key: &str| tech.by_key(key).is_some_and(|id| researched.contains(id));
            country.market.staff_fully(
                province,
                Building::FreightDepot,
                subtype,
                count,
                catalogue,
                &knows,
            );
        }
        bought
    }
}

/// How many of `outdated` depots change over in a given week.
fn due(outdated: u32, week: u64) -> u32 {
    if outdated == 0 {
        return 0;
    }
    let rate = f64::from((outdated as f32 * SWITCHING).max(SLOWEST_SWITCHING));
    let by = |week: u64| (week as f64 * rate).floor();
    ((by(week + 1) - by(week)) as u32).min(outdated)
}

/// How poorly a state is served, as a number that is bigger the more it wants the next depot.
fn share(home: &Home) -> u64 {
    home.people / u64::from(home.depots + 1)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::country::Country;
    use crate::delivery::FreightMap;
    use crate::scenario::ScenarioId;

    fn assets() -> &'static std::path::Path {
        std::path::Path::new("../../assets")
    }

    #[test]
    fn horse_depots_change_over_a_few_at_a_time_once_trucks_are_on_sale() {
        let catalogue = Catalogue::load(assets()).expect("the shipped catalogue must load");
        let tech = TechTree::load(assets()).expect("the shipped tree must load");
        let usa = CountryTag::new("USA").unwrap();
        let good = |key: &str| catalogue.id_of(key).expect("a good");
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        let mut country = Country::new(usa, "United States".to_owned());
        country
            .technologies
            .insert(tech.by_key("diesel_engine").expect("there are diesels"));
        state.countries.insert(usa, country);
        state.freight_map = Some(Arc::new(
            FreightMap::new(1, [(0, 0, 0.0)]).with_states(vec![0]),
        ));
        let populations = BTreeMap::from([(usa, Population::new([(0, 1_000_000)]))]);
        let plot = Plot {
            state: 0,
            province: 0,
            owner: usa,
        };
        let (horse, semi) = (good("horse_haulage"), good("semi_haulage"));
        state.industry.place(plot, Building::FreightDepot, 1000);
        state
            .industry
            .assign(plot, Building::FreightDepot, horse, 1000);
        state.freight_fleets.insert(usa);
        // As much to haul as the horses manage.
        let wanted = BTreeMap::from([(usa, 570.0)]);
        let count = |state: &GameState, subtype: GoodId| -> u32 {
            state
                .industry
                .specialised()
                .filter(|(_, building, made, _)| {
                    *building == Building::FreightDepot && *made == subtype
                })
                .map(|(.., count)| count)
                .sum()
        };

        // No trucks are sold: the horses stay, and trucks are ordered.
        let ordered = state.run_freight_depots(&catalogue, &tech, &populations, &wanted);
        assert_eq!(count(&state, semi), 0);
        assert_eq!(count(&state, horse), 1000);
        assert!(ordered[&usa][&good("semi_truck")] > 0.0);

        // Trucks come on sale: a few depots change over each week, not all at once.
        state
            .countries
            .get_mut(&usa)
            .unwrap()
            .market
            .put_on_sale(good("semi_truck"), 50.0);
        for week in 0..10 {
            state.days_elapsed = week * 7;
            state.run_freight_depots(&catalogue, &tech, &populations, &wanted);
        }
        let changed = count(&state, semi);
        assert!((1..=60).contains(&changed), "{changed}");
        assert!(count(&state, horse) > 900);
    }

    #[test]
    fn a_handful_of_outdated_depots_still_changes_over() {
        let over_a_year: u32 = (0..52).map(|week| due(3, week)).sum();
        assert!((1..=3).contains(&over_a_year), "{over_a_year}");
        assert_eq!(due(0, 7), 0);
    }
}
