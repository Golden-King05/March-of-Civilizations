//! Pools, and the extraction buildings that compete for them.
//!
//! A pool belongs to a **state and an owner together**, never to a state alone.
//! That is the whole design, and it is what makes a divided state behave: the
//! map's endowment sits on provinces, and a country's share of it is whatever
//! its own provinces contribute. A country holding the inland half of a state
//! gets its share of the farmland and no marine space whatever; take one
//! coastal province and the fishing starts, in proportion to the coast that
//! came with it.
//!
//! Nothing about that is a special case. [`Pools::of`] simply sums the
//! provinces one country owns, and a state that is wholly owned is the
//! ordinary case of the same sum.
//!
//! The three pools differ in what limits them:
//!
//! - **Productive land** is shared. Every field and pasture in the state draws
//!   on one pool of acreage, so fifty wheat fields and ten of corn is not a
//!   rule anywhere — it is sixty allocations of one pool, split as the player
//!   likes.
//! - **Marine space** is shared the same way, but summed only from coastal
//!   provinces.
//! - **Deposits** are not shared at all. There is no generic mining pool: a
//!   mine can only ever be specialised to something the ground actually holds,
//!   and how much it holds is the limit.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::country::CountryTag;
use crate::economy::{Building, GoodId};

/// How much of each pool a country has in one state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pools {
    /// Slots for fields and pastures together.
    pub productive_land: u32,
    /// Slots for fisheries, from coastal provinces only.
    pub marine_space: u32,
}

impl Pools {
    /// The pool a building of this kind draws on.
    pub fn for_building(&self, building: Building) -> u32 {
        match building {
            Building::Field | Building::Pasture => self.productive_land,
            Building::Fishery => self.marine_space,
            // Mines and quarries are limited by the deposit they work, not by
            // a shared pool, so they have no capacity here.
            _ => 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.productive_land == 0 && self.marine_space == 0
    }
}

/// Buildings of one kind, in one state, belonging to one country.
///
/// A building is put up generic and specialised afterwards, which is why the
/// two are counted separately: `unassigned` is built but not yet pointed at a
/// product, and `assigned` is producing. Both occupy the pool, because the
/// ground is taken either way.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Industry {
    /// Built, but not yet set to produce anything.
    pub unassigned: u32,
    /// Set to a product, and how many of each.
    pub assigned: BTreeMap<GoodId, u32>,
}

impl Industry {
    /// Every building of this kind, whether or not it has a product.
    pub fn total(&self) -> u32 {
        self.unassigned + self.assigned.values().sum::<u32>()
    }

    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }
}

/// A state, and the country whose buildings these are.
///
/// Keyed on both because a divided state has a separate account per owner:
/// what Prussia has built in a state says nothing about what Austria has built
/// in the same one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Holding {
    /// Index of the state, matching the map hierarchy's `StateId`.
    pub state: u16,
    pub owner: CountryTag,
}

/// Why a build was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildError {
    /// The pool is full, or was never big enough.
    NoRoom { free: u32, wanted: u32 },
    /// Nothing here to dig. Mines and quarries only.
    NoDeposit,
}

impl std::fmt::Display for BuildError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BuildError::NoRoom { free, wanted } => {
                write!(f, "room for {free} more, not {wanted}")
            }
            BuildError::NoDeposit => write!(f, "nothing here to extract"),
        }
    }
}

/// Every country's extraction buildings, everywhere.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct IndustryLedger {
    built: BTreeMap<(Holding, Building), Industry>,
}

impl IndustryLedger {
    pub fn is_empty(&self) -> bool {
        self.built.is_empty()
    }

    /// What one country has built of one kind in one state.
    pub fn get(&self, holding: Holding, building: Building) -> Option<&Industry> {
        self.built.get(&(holding, building))
    }

    /// How much of a holding's pool is already taken.
    ///
    /// Fields and pastures share their pool, so the answer counts both — which
    /// is exactly the point of a shared pool, and the reason this cannot be a
    /// simple per-building count.
    pub fn used(&self, holding: Holding, pool_of: Building) -> u32 {
        self.built
            .iter()
            .filter(|((held, kind), _)| {
                *held == holding
                    && kind.draws_on() == pool_of.draws_on()
                    // Deposit-limited buildings do not share anything, so only
                    // the same kind counts against the same kind.
                    && (kind.draws_on() != crate::economy::Resource::Deposit || kind == &pool_of)
            })
            .map(|(_, industry)| industry.total())
            .sum()
    }

    /// Room left for more of this kind.
    pub fn free(&self, holding: Holding, building: Building, pools: Pools) -> u32 {
        pools
            .for_building(building)
            .saturating_sub(self.used(holding, building))
    }

    /// Puts up `count` generic buildings, or refuses and changes nothing.
    ///
    /// All or nothing: a request for ten with room for four is an error rather
    /// than four buildings, because silently building fewer than asked is the
    /// kind of thing a player notices only after it has cost them something.
    pub fn build(
        &mut self,
        holding: Holding,
        building: Building,
        count: u32,
        pools: Pools,
    ) -> Result<(), BuildError> {
        let free = self.free(holding, building, pools);
        if count > free {
            return Err(BuildError::NoRoom {
                free,
                wanted: count,
            });
        }
        self.built
            .entry((holding, building))
            .or_default()
            .unassigned += count;
        Ok(())
    }

    /// Puts up `count` buildings against a named deposit, up to its size.
    ///
    /// Mines and quarries take this path instead: what limits them is the
    /// deposit they are working, so the capacity comes from the ground rather
    /// than from a shared pool.
    pub fn build_on_deposit(
        &mut self,
        holding: Holding,
        building: Building,
        count: u32,
        deposit_size: u32,
    ) -> Result<(), BuildError> {
        if deposit_size == 0 {
            return Err(BuildError::NoDeposit);
        }
        let free = deposit_size.saturating_sub(self.used(holding, building));
        if count > free {
            return Err(BuildError::NoRoom {
                free,
                wanted: count,
            });
        }
        self.built
            .entry((holding, building))
            .or_default()
            .unassigned += count;
        Ok(())
    }

    /// Points `count` already-built buildings at a product.
    ///
    /// Returns how many were actually assigned, which is capped by how many are
    /// standing idle. Unlike building, this is deliberately forgiving: nothing
    /// is lost by assigning fewer than asked, and a player dragging a slider is
    /// better served by it stopping than by it refusing.
    pub fn assign(
        &mut self,
        holding: Holding,
        building: Building,
        good: GoodId,
        count: u32,
    ) -> u32 {
        let Some(industry) = self.built.get_mut(&(holding, building)) else {
            return 0;
        };
        let moved = count.min(industry.unassigned);
        if moved > 0 {
            industry.unassigned -= moved;
            *industry.assigned.entry(good).or_insert(0) += moved;
        }
        moved
    }

    /// Returns `count` buildings from a product to the idle pile.
    pub fn unassign(
        &mut self,
        holding: Holding,
        building: Building,
        good: GoodId,
        count: u32,
    ) -> u32 {
        let Some(industry) = self.built.get_mut(&(holding, building)) else {
            return 0;
        };
        let Some(assigned) = industry.assigned.get_mut(&good) else {
            return 0;
        };
        let moved = count.min(*assigned);
        *assigned -= moved;
        if *assigned == 0 {
            industry.assigned.remove(&good);
        }
        industry.unassigned += moved;
        moved
    }

    /// Tears down `count` buildings, idle ones first.
    ///
    /// Idle first because a player demolishing to make room means to give up
    /// the least: taking a producing building while an empty one stands is
    /// never what was wanted.
    pub fn demolish(&mut self, holding: Holding, building: Building, count: u32) -> u32 {
        let Some(industry) = self.built.get_mut(&(holding, building)) else {
            return 0;
        };
        let mut left = count;
        let idle = left.min(industry.unassigned);
        industry.unassigned -= idle;
        left -= idle;

        // Then producing ones, smallest allocation first, so the biggest
        // operation survives longest.
        while left > 0 {
            let Some((&good, &have)) = industry.assigned.iter().min_by_key(|(_, n)| **n) else {
                break;
            };
            let taken = left.min(have);
            if have == taken {
                industry.assigned.remove(&good);
            } else {
                industry.assigned.insert(good, have - taken);
            }
            left -= taken;
        }

        if industry.is_empty() {
            self.built.remove(&(holding, building));
        }
        count - left
    }

    /// Hands every one of a country's buildings to another country.
    ///
    /// Used when a country is annexed: its industry does not vanish, it
    /// changes hands, merging into whatever the new owner already had there.
    pub fn transfer(&mut self, from: CountryTag, to: CountryTag) {
        let moving: Vec<_> = self
            .built
            .keys()
            .filter(|(holding, _)| holding.owner == from)
            .copied()
            .collect();
        for key in moving {
            let Some(industry) = self.built.remove(&key) else {
                continue;
            };
            let (holding, building) = key;
            let destination = self
                .built
                .entry((
                    Holding {
                        state: holding.state,
                        owner: to,
                    },
                    building,
                ))
                .or_default();
            destination.unassigned += industry.unassigned;
            for (good, count) in industry.assigned {
                *destination.assigned.entry(good).or_insert(0) += count;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(text: &str) -> CountryTag {
        CountryTag::new(text).unwrap()
    }

    fn holding(owner: &str) -> Holding {
        Holding {
            state: 7,
            owner: tag(owner),
        }
    }

    fn pools() -> Pools {
        Pools {
            productive_land: 40,
            marine_space: 6,
        }
    }

    #[test]
    fn fields_and_pastures_compete_for_one_pool() {
        // The design's own case: not a cap per building type, one pool split
        // however the player likes.
        let mut ledger = IndustryLedger::default();
        let holding = holding("USA");
        ledger.build(holding, Building::Field, 30, pools()).unwrap();
        assert_eq!(ledger.free(holding, Building::Pasture, pools()), 10);
        ledger
            .build(holding, Building::Pasture, 10, pools())
            .unwrap();
        assert_eq!(ledger.free(holding, Building::Field, pools()), 0);
    }

    #[test]
    fn a_fishery_does_not_touch_the_land_pool() {
        let mut ledger = IndustryLedger::default();
        let holding = holding("USA");
        ledger.build(holding, Building::Field, 40, pools()).unwrap();
        // Land is full, but the sea is untouched.
        assert_eq!(ledger.free(holding, Building::Fishery, pools()), 6);
        ledger
            .build(holding, Building::Fishery, 6, pools())
            .unwrap();
    }

    #[test]
    fn building_more_than_there_is_room_for_builds_nothing() {
        let mut ledger = IndustryLedger::default();
        let holding = holding("USA");
        let error = ledger
            .build(holding, Building::Field, 41, pools())
            .unwrap_err();
        assert_eq!(
            error,
            BuildError::NoRoom {
                free: 40,
                wanted: 41
            }
        );
        // And nothing was built, rather than the forty that would have fitted.
        assert!(ledger.get(holding, Building::Field).is_none());
    }

    #[test]
    fn two_owners_of_one_state_keep_separate_books() {
        // The case the whole design exists for. Both hold part of state 7, and
        // neither one's building fills the other's pool.
        let mut ledger = IndustryLedger::default();
        let prussia = holding("PRU");
        let austria = holding("AUT");
        ledger.build(prussia, Building::Field, 40, pools()).unwrap();
        assert_eq!(ledger.free(prussia, Building::Field, pools()), 0);
        assert_eq!(
            ledger.free(austria, Building::Field, pools()),
            40,
            "one owner filling its own share must not fill the other's"
        );
        ledger.build(austria, Building::Field, 40, pools()).unwrap();
    }

    #[test]
    fn an_inland_owner_has_no_marine_space_at_all() {
        // A state split coast from interior: the inland half farms and cannot
        // fish, however much of the state it holds.
        let mut ledger = IndustryLedger::default();
        let inland = holding("CHE");
        let inland_pools = Pools {
            productive_land: 25,
            marine_space: 0,
        };
        assert_eq!(ledger.free(inland, Building::Fishery, inland_pools), 0);
        assert!(matches!(
            ledger.build(inland, Building::Fishery, 1, inland_pools),
            Err(BuildError::NoRoom { free: 0, .. })
        ));
        // Taking one coastal province starts the fishing, in proportion.
        let with_coast = Pools {
            marine_space: 3,
            ..inland_pools
        };
        ledger
            .build(inland, Building::Fishery, 3, with_coast)
            .unwrap();
    }

    #[test]
    fn a_mine_is_limited_by_its_deposit_rather_than_a_pool() {
        let mut ledger = IndustryLedger::default();
        let holding = holding("DEU");
        // The Ruhr, at size 9.
        ledger
            .build_on_deposit(holding, Building::Mineshaft, 9, 9)
            .unwrap();
        assert!(matches!(
            ledger.build_on_deposit(holding, Building::Mineshaft, 1, 9),
            Err(BuildError::NoRoom { free: 0, .. })
        ));
        // And the land pool is untouched by any of it.
        assert_eq!(ledger.free(holding, Building::Field, pools()), 40);
    }

    #[test]
    fn building_where_there_is_no_deposit_is_refused() {
        let mut ledger = IndustryLedger::default();
        assert_eq!(
            ledger.build_on_deposit(holding("DEU"), Building::Mineshaft, 1, 0),
            Err(BuildError::NoDeposit)
        );
    }

    #[test]
    fn a_building_is_specialised_after_it_is_built() {
        let mut ledger = IndustryLedger::default();
        let holding = holding("USA");
        ledger.build(holding, Building::Field, 10, pools()).unwrap();

        let corn = GoodId(3);
        assert_eq!(ledger.assign(holding, Building::Field, corn, 6), 6);
        let industry = ledger.get(holding, Building::Field).unwrap();
        assert_eq!(industry.unassigned, 4);
        assert_eq!(industry.assigned[&corn], 6);
        // Specialising does not change how much of the pool is taken: the
        // ground is occupied either way.
        assert_eq!(ledger.used(holding, Building::Field), 10);
    }

    #[test]
    fn assigning_more_than_stand_idle_assigns_what_there_is() {
        let mut ledger = IndustryLedger::default();
        let holding = holding("USA");
        ledger.build(holding, Building::Field, 5, pools()).unwrap();
        assert_eq!(ledger.assign(holding, Building::Field, GoodId(1), 99), 5);
        assert_eq!(ledger.assign(holding, Building::Field, GoodId(1), 1), 0);
    }

    #[test]
    fn unassigning_returns_buildings_to_the_idle_pile() {
        let mut ledger = IndustryLedger::default();
        let holding = holding("USA");
        let wheat = GoodId(2);
        ledger.build(holding, Building::Field, 8, pools()).unwrap();
        ledger.assign(holding, Building::Field, wheat, 8);
        assert_eq!(ledger.unassign(holding, Building::Field, wheat, 3), 3);

        let industry = ledger.get(holding, Building::Field).unwrap();
        assert_eq!(industry.unassigned, 3);
        assert_eq!(industry.assigned[&wheat], 5);
    }

    #[test]
    fn demolishing_takes_idle_buildings_first() {
        // A player clearing room means to give up the least, so a producing
        // field should never go while an empty one is standing.
        let mut ledger = IndustryLedger::default();
        let holding = holding("USA");
        let corn = GoodId(3);
        ledger.build(holding, Building::Field, 10, pools()).unwrap();
        ledger.assign(holding, Building::Field, corn, 6);

        assert_eq!(ledger.demolish(holding, Building::Field, 4), 4);
        let industry = ledger.get(holding, Building::Field).unwrap();
        assert_eq!(industry.unassigned, 0);
        assert_eq!(industry.assigned[&corn], 6, "producing fields survived");
    }

    #[test]
    fn demolishing_past_the_idle_ones_eats_into_production() {
        let mut ledger = IndustryLedger::default();
        let holding = holding("USA");
        let corn = GoodId(3);
        ledger.build(holding, Building::Field, 10, pools()).unwrap();
        ledger.assign(holding, Building::Field, corn, 6);
        assert_eq!(ledger.demolish(holding, Building::Field, 7), 7);
        assert_eq!(ledger.get(holding, Building::Field).unwrap().total(), 3);
    }

    #[test]
    fn demolishing_everything_leaves_no_trace() {
        let mut ledger = IndustryLedger::default();
        let holding = holding("USA");
        ledger.build(holding, Building::Field, 5, pools()).unwrap();
        assert_eq!(ledger.demolish(holding, Building::Field, 99), 5);
        assert!(ledger.get(holding, Building::Field).is_none());
        assert!(ledger.is_empty());
    }

    #[test]
    fn annexing_hands_industry_over_rather_than_destroying_it() {
        let mut ledger = IndustryLedger::default();
        let corn = GoodId(3);
        let ethiopia = holding("ETH");
        ledger
            .build(ethiopia, Building::Field, 10, pools())
            .unwrap();
        ledger.assign(ethiopia, Building::Field, corn, 4);

        ledger.transfer(tag("ETH"), tag("SOM"));

        assert!(ledger.get(ethiopia, Building::Field).is_none());
        let somalia = holding("SOM");
        let industry = ledger.get(somalia, Building::Field).unwrap();
        assert_eq!(industry.unassigned, 6);
        assert_eq!(industry.assigned[&corn], 4);
    }

    #[test]
    fn transferred_industry_merges_with_what_is_already_there() {
        // Both held part of the same state, and now one holds all of it.
        let mut ledger = IndustryLedger::default();
        let corn = GoodId(3);
        ledger
            .build(holding("ETH"), Building::Field, 6, pools())
            .unwrap();
        ledger.assign(holding("ETH"), Building::Field, corn, 6);
        ledger
            .build(holding("SOM"), Building::Field, 4, pools())
            .unwrap();
        ledger.assign(holding("SOM"), Building::Field, corn, 1);

        ledger.transfer(tag("ETH"), tag("SOM"));

        let industry = ledger.get(holding("SOM"), Building::Field).unwrap();
        assert_eq!(industry.assigned[&corn], 7);
        assert_eq!(industry.unassigned, 3);
    }

    #[test]
    fn pools_route_each_building_to_its_own_kind_of_room() {
        let pools = pools();
        assert_eq!(pools.for_building(Building::Field), 40);
        assert_eq!(pools.for_building(Building::Pasture), 40);
        assert_eq!(pools.for_building(Building::Fishery), 6);
        // Deposit-limited buildings have no shared pool to draw on.
        assert_eq!(pools.for_building(Building::Mineshaft), 0);
        assert_eq!(pools.for_building(Building::Quarry), 0);
    }
}
