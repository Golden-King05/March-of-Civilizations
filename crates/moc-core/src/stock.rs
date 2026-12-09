//! Stocks that grow back: the forest a lumber camp fells and the game a hunting post
//! takes.
//!
//! Most of what the ground gives is there for good. A coal seam is a fixed size and
//! a field is the same field every year. A forest and a herd are different: they are
//! living stocks, and a province has only so much of either, which grows back at a
//! rate of its own and which the buildings working it can use up.
//!
//! Each province keeps, for every good it has such a stock of, how much is left as a
//! fraction of what it started with. It grows back in the usual way for a living thing
//! (slowly when there is little and slowly when it is nearly full, fastest in between),
//! and is cut into by whatever is working it:
//!
//! ```text
//! level  +=  regrowth * level * (1 - level)  -  effort * level
//! ```
//!
//! `effort` is how hard the buildings are working it, and it is what the *ways of
//! working* a building decide (see `modes.csv`): how much each building takes
//! (its output, and a faster tool is a bigger bite), and how much of that it puts back
//! (its `renewal`). Where `effort` is below `regrowth`, the stock settles at a level it
//! can keep up for ever: `1 - effort / regrowth`. Where it is above, the stock only ever
//! falls, and when too little is left it is gone, for good.
//!
//! What is left is what a building can get at, so output drops as the stock does, and
//! stops when it is gone.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::economy::{Building, Catalogue, GoodId};
use crate::industry::IndustryLedger;

/// How much of a stock a full province of buildings takes in a week the plain way,
/// taking everything and putting nothing back. A good deal more than any stock grows
/// back by, which is why the plain way of taking it empties it.
pub const FULL_EFFORT: f32 = 0.05;

/// The level of a stock above which it yields all that it can. A forest does not give
/// less wood to a camp because a third of it has gone: the camp only runs short when the
/// stock gets thin.
pub const FULL_YIELD_LEVEL: f32 = 0.4;

/// Below this a stock is gone for good: too few left to find each other, or to seed.
pub const EXTIRPATED: f32 = 0.005;

/// Above this a stock is counted as whole again, and is no longer kept track of.
const WHOLE: f32 = 0.999;

/// How much of each stock is left, in each province that has used any up.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StockLedger {
    /// Level of each stock below the whole, by province and good. A stock that is not
    /// here is untouched.
    #[serde(default, with = "crate::serde_pairs")]
    levels: BTreeMap<(u32, GoodId), f32>,
    /// What each province has room for: lumber camps, hunting posts.
    ///
    /// Worked out from the map, which does not change, so it is not saved: a game that
    /// is loaded works it out again, as a new one does. Until it has been, the
    /// buildings are taken to fill the room there is.
    #[serde(skip)]
    room: BTreeMap<u32, [u32; 2]>,
}

impl StockLedger {
    /// How much of a good's stock is left in a province, from 0 to 1.
    pub fn level(&self, province: u32, good: GoodId) -> f32 {
        self.levels.get(&(province, good)).copied().unwrap_or(1.0)
    }

    /// How much of what a building could take it can: all of it while the stock is
    /// healthy, less as it thins, nothing when it is gone.
    pub fn yield_factor(&self, province: u32, good: GoodId) -> f32 {
        (self.level(province, good) / FULL_YIELD_LEVEL).clamp(0.0, 1.0)
    }

    /// Every stock in a province that has been used below the whole.
    pub fn depleted_in(&self, province: u32) -> Vec<(GoodId, f32)> {
        self.levels
            .range((province, GoodId(0))..=(province, GoodId(u16::MAX)))
            .map(|(&(_, good), &level)| (good, level))
            .collect()
    }

    /// Sets what a province has room for, in lumber camps and in hunting posts.
    pub fn set_room(&mut self, province: u32, forest: u32, wilderness: u32) {
        if forest == 0 && wilderness == 0 {
            self.room.remove(&province);
        } else {
            self.room.insert(province, [forest, wilderness]);
        }
    }

    /// Room for buildings of one kind in a province, if the map has been consulted.
    fn room_for(&self, province: u32, building: Building) -> Option<u32> {
        let room = self.room.get(&province)?;
        match building {
            Building::LumberCamp => Some(room[0]),
            Building::HuntingPost => Some(room[1]),
            _ => None,
        }
    }

    /// Gives a new province the same level of every stock the old one has used: a forest cut to half is half
    /// cut wherever in the province the new part is.
    pub fn copy_levels(&mut self, from: u32, to: u32) {
        for (good, level) in self.depleted_in(from) {
            self.set_level(to, good, level);
        }
    }

    /// Puts a stock at a level. For a scenario that starts with a forest already cut, and
    /// for tests.
    pub fn set_level(&mut self, province: u32, good: GoodId, level: f32) {
        let level = level.clamp(0.0, 1.0);
        if level >= WHOLE {
            self.levels.remove(&(province, good));
        } else {
            self.levels.insert((province, good), level);
        }
    }

    /// Runs one week: every stock grows back, and every stock being worked is cut into by
    /// what is working it.
    ///
    /// `workers` is how many people actually work each workplace, as the market staffed it
    /// this week, by province, kind and product: a camp with nobody to fell the trees fells
    /// none. `None` takes every building to be fully staffed.
    pub fn tick(
        &mut self,
        industry: &IndustryLedger,
        catalogue: &Catalogue,
        workers: Option<&BTreeMap<(u32, Building, GoodId), f64>>,
    ) {
        // A workplace can have several groups worked different ways; the people there are
        // spread across them alike, so how well it is staffed is found for the whole.
        type Workplace = (crate::industry::Plot, Building, GoodId);
        let mut workplaces: BTreeMap<(u32, Building, GoodId), (Workplace, Vec<(String, u32)>)> =
            BTreeMap::new();
        for (plot, building, good, modes, count) in industry.working_groups() {
            if !building.renews() || count == 0 || catalogue.regrowth(good).is_none() {
                continue;
            }
            workplaces
                .entry((plot.province, building, good))
                .or_insert_with(|| ((plot, building, good), Vec::new()))
                .1
                .push((modes, count));
        }
        let mut effort: BTreeMap<(u32, GoodId), f32> = BTreeMap::new();
        for ((plot, building, good), groups) in workplaces.into_values() {
            let working_of =
                |modes: &String| catalogue.working_modes(building, good, Some(modes.as_str()));
            let people_needed: f32 = groups
                .iter()
                .map(|(modes, count)| {
                    catalogue.jobs(building) as f32
                        * *count as f32
                        * working_of(modes)
                            .iter()
                            .map(|mode| mode.jobs)
                            .product::<f32>()
                })
                .sum();
            // Only the people there are can fell, so a half-staffed workplace is a half
            // of the effort.
            let staffed = match workers {
                Some(workers) if people_needed > 0.0 => {
                    let there = workers
                        .get(&(plot.province, building, good))
                        .copied()
                        .unwrap_or(0.0) as f32;
                    (there / people_needed).clamp(0.0, 1.0)
                }
                _ => 1.0,
            };
            // A full province of buildings is `FULL_EFFORT`; a part of one, that part.
            let room = self
                .room_for(plot.province, building)
                .unwrap_or_else(|| groups.iter().map(|(_, count)| count).sum())
                .max(1);
            for (modes, count) in &groups {
                let working = working_of(modes);
                let taken: f32 = working.iter().map(|mode| mode.output).product();
                let kept: f32 = working.iter().map(|mode| 1.0 - mode.renewal).product();
                let share = *count as f32 / room as f32;
                *effort.entry((plot.province, good)).or_insert(0.0) +=
                    FULL_EFFORT * share * taken * kept * staffed;
            }
        }

        let mut keys: Vec<(u32, GoodId)> = self.levels.keys().copied().collect();
        keys.extend(effort.keys().copied());
        keys.sort_unstable();
        keys.dedup();
        for key in keys {
            let Some(regrowth) = catalogue.regrowth(key.1) else {
                continue;
            };
            let level = self.level(key.0, key.1);
            let after = step(level, regrowth, effort.get(&key).copied().unwrap_or(0.0));
            self.set_level(key.0, key.1, after);
        }
    }
}

/// One week of a stock: what it grows back by, less what is taken from it.
pub fn step(level: f32, regrowth: f32, effort: f32) -> f32 {
    let after = level + regrowth * level * (1.0 - level) - effort * level;
    if after < EXTIRPATED {
        0.0
    } else {
        after.clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stock worked at one steady effort for a number of weeks.
    fn run(mut level: f32, regrowth: f32, effort: f32, weeks: u32) -> f32 {
        for _ in 0..weeks {
            level = step(level, regrowth, effort);
        }
        level
    }

    #[test]
    fn an_untouched_stock_stays_whole() {
        assert_eq!(run(1.0, 0.01, 0.0, 5_000), 1.0);
    }

    #[test]
    fn working_it_harder_than_it_grows_back_empties_it_for_good() {
        // Taking everything: gone within a few years, and it does not come back.
        let after = run(1.0, 0.01, FULL_EFFORT, 520);
        assert_eq!(after, 0.0);
        assert_eq!(run(after, 0.01, 0.0, 5_000), 0.0);
    }

    #[test]
    fn working_it_less_than_it_grows_back_settles_at_a_level_it_can_keep() {
        // Effort a fifth of the regrowth: it settles at four fifths and stays.
        let level = run(1.0, 0.01, 0.002, 20_000);
        assert!((level - 0.8).abs() < 0.01, "{level}");
    }

    #[test]
    fn a_thinned_stock_grows_back_when_left_alone() {
        let level = run(0.3, 0.01, 0.0, 2_000);
        assert!(level > 0.95, "{level}");
    }

    #[test]
    fn output_falls_as_the_stock_thins_and_stops_when_it_is_gone() {
        let mut ledger = StockLedger::default();
        let wood = GoodId(3);
        assert_eq!(ledger.yield_factor(7, wood), 1.0);
        ledger.set_level(7, wood, 0.6);
        assert_eq!(ledger.yield_factor(7, wood), 1.0);
        ledger.set_level(7, wood, 0.2);
        assert!((ledger.yield_factor(7, wood) - 0.5).abs() < 1e-6);
        ledger.set_level(7, wood, 0.0);
        assert_eq!(ledger.yield_factor(7, wood), 0.0);
    }

    #[test]
    fn a_whole_stock_is_not_kept_on_the_books() {
        let mut ledger = StockLedger::default();
        ledger.set_level(1, GoodId(1), 0.5);
        assert_eq!(ledger.depleted_in(1).len(), 1);
        ledger.set_level(1, GoodId(1), 1.0);
        assert!(ledger.depleted_in(1).is_empty());
        assert!(ledger.depleted_in(2).is_empty());
    }

    #[test]
    fn a_stock_that_has_been_used_survives_a_save() {
        let mut ledger = StockLedger::default();
        ledger.set_level(4, GoodId(9), 0.25);
        let text = serde_json::to_string(&ledger).expect("a ledger must be savable");
        let back: StockLedger = serde_json::from_str(&text).expect("and loadable");
        assert_eq!(back, ledger);
    }
}
