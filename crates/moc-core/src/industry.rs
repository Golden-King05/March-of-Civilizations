//! Pools, and the extraction buildings that compete for them.
//!
//! A pool belongs to **a province and an owner together**. The map's endowment
//! sits on provinces, and the province is the unit the economy is built on:
//! a field goes up in a particular province and draws on that province's own
//! acreage, a fishery on that province's own coast, a hunting post on that
//! province's own wild country. Nothing is pooled across a state — a state is
//! only a label over its provinces — so a province redrawn across a state
//! line, or one half of a state taken by another country, needs no special
//! handling at all.
//!
//! The one thing that is still grouped by state is construction labour, which
//! pools per [`Holding`]: see [`crate::construction`].
//!
//! The three pools differ in what limits them:
//!
//! - **Productive land** is shared. Every field and pasture in the province
//!   draws on one pool of acreage, so fifty wheat fields and ten of corn is not
//!   a rule anywhere — it is sixty allocations of one pool, split as the player
//!   likes.
//! - **Marine space** is shared the same way, and is only there at all in a
//!   coastal province.
//! - **Wilderness** is shared like farmland, but it is the one pool that is a
//!   *threshold* rather than a wall. Every other pool is the amount of a thing
//!   that exists: there is no fifty-first field's worth of acreage. Wild
//!   country is different, because the limit is not how much ground there is
//!   but how fast the animals breed. A country can put up more hunting posts
//!   than the land will bear — that is what over-hunting is — and it will take
//!   more game for as long as there is game to take. See
//!   [`IndustryLedger::over_hunting`].
//! - **Deposits** are not shared at all. There is no generic mining pool: a
//!   mine can only ever be specialised to something the ground actually holds,
//!   and how much it holds is the limit.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::country::CountryTag;
use crate::economy::{Building, GoodId};

/// How much of each pool a country has in one province.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pools {
    /// Slots for fields and pastures together.
    pub productive_land: u32,
    /// Slots for fisheries, from coastal provinces only.
    pub marine_space: u32,
    /// Slots for hunting posts: wild country that has not been put under the
    /// plough. Separate from farmland rather than a share of it, because
    /// clearing land for fields is precisely what destroys it.
    pub wilderness: u32,
}

impl Pools {
    /// The pool a building of this kind draws on.
    pub fn for_building(&self, building: Building) -> u32 {
        match building {
            Building::Field | Building::Pasture => self.productive_land,
            Building::Fishery => self.marine_space,
            Building::HuntingPost => self.wilderness,
            // A press is limited by what arrives at its door, and the map has
            // no way to say how much that is. Nothing here constrains it; the
            // ceiling comes from `IndustryLedger::capacity`.
            Building::OilPress => 0,
            // Mines and quarries are limited by the deposit they work, not by
            // a shared pool, so they have no capacity here.
            _ => 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.productive_land == 0 && self.marine_space == 0 && self.wilderness == 0
    }
}

/// How far past the sustainable level hunting can be pushed before there is
/// simply nowhere left to put a post.
///
/// The sustainable figure is not a physical limit — it is the rate at which the
/// animals replace themselves — so exceeding it has to be possible or
/// over-hunting could not happen at all. It is not unbounded either: a hundred
/// posts on one valley is not a hundred posts' worth of hunting, it is the same
/// valley emptied faster. Twice the sustainable level is the point where the
/// country runs out, and the interval between the two is where a player is
/// spending next decade's game on this decade's yield.
pub const OVERHUNT_CEILING: u32 = 2;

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

/// One country's share of one state: the grain construction labour pools at.
///
/// Labour does not travel — a works yard in Indiana builds nothing in Ohio —
/// so every site laid out anywhere in a holding draws on the same labour, and
/// every Public Works anywhere in it adds to that labour. Capitals are seated
/// per holding too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Holding {
    /// Index of the state, matching the map hierarchy's `StateId`.
    pub state: u16,
    pub owner: CountryTag,
}

/// A province, and the country whose buildings these are.
///
/// Keyed on the owner as well as the province because buildings belong to a
/// country, not to the ground: what Prussia has built in a province says
/// nothing about what Austria might build there after a war.
///
/// The state rides along so that this crate, which knows nothing of the map,
/// can still answer which holding a building adds labour to. It is a fact
/// about the province that never changes during a campaign.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Plot {
    /// Index of the state the province is filed under.
    pub state: u16,
    /// Index of the province, matching the map hierarchy's `ProvinceId`.
    pub province: u32,
    pub owner: CountryTag,
}

impl Plot {
    /// The holding whose labour a building on this plot belongs to.
    pub fn holding(self) -> Holding {
        Holding {
            state: self.state,
            owner: self.owner,
        }
    }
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
    #[serde(with = "crate::serde_pairs")]
    built: BTreeMap<(Plot, Building), Industry>,
}

impl IndustryLedger {
    pub fn is_empty(&self) -> bool {
        self.built.is_empty()
    }

    /// Every specialised group of buildings, anywhere, as
    /// `(plot, kind, product, count)`.
    ///
    /// Idle buildings are skipped: one that has not been set to anything is a
    /// shed, and a shed produces nothing. This is what the weekly market pulse
    /// walks.
    pub fn specialised(&self) -> impl Iterator<Item = (Plot, Building, GoodId, u32)> + '_ {
        self.built.iter().flat_map(|((plot, building), industry)| {
            industry
                .assigned
                .iter()
                .map(move |(good, count)| (*plot, *building, *good, *count))
        })
    }

    /// What one country has built of one kind on one plot.
    pub fn get(&self, plot: Plot, building: Building) -> Option<&Industry> {
        self.built.get(&(plot, building))
    }

    /// How many Public Works a holding has, across every province in it.
    ///
    /// This is the one place buildings are summed over more than a plot,
    /// because it is the one thing that is still pooled by state: a Public
    /// Works adds to the labour of the whole holding, wherever in it it stands.
    pub fn works(&self, holding: Holding) -> u32 {
        self.built
            .iter()
            .filter(|((plot, building), _)| {
                *building == Building::PublicWorks && plot.holding() == holding
            })
            .map(|(_, industry)| industry.total())
            .sum()
    }

    /// How much of a province's pool is already taken.
    ///
    /// Fields and pastures share their pool, so the answer counts both — which
    /// is exactly the point of a shared pool, and the reason this cannot be a
    /// simple per-building count.
    pub fn used(&self, plot: Plot, pool_of: Building) -> u32 {
        self.built
            .iter()
            .filter(|((held, kind), _)| {
                *held == plot
                    && kind.draws_on() == pool_of.draws_on()
                    // Deposit-limited buildings do not share anything, so only
                    // the same kind counts against the same kind.
                    && (kind.draws_on() != crate::economy::Resource::Deposit || kind == &pool_of)
            })
            .map(|(_, industry)| industry.total())
            .sum()
    }

    /// Room left for more of this kind without doing any harm.
    ///
    /// For hunting this is the *sustainable* figure rather than the most that
    /// can be built: see [`Self::capacity`]. Everywhere else the two are the
    /// same number, because everywhere else the pool is a wall.
    pub fn free(&self, plot: Plot, building: Building, pools: Pools) -> u32 {
        pools
            .for_building(building)
            .saturating_sub(self.used(plot, building))
    }

    /// The most of this kind that can physically be built.
    ///
    /// Identical to the pool for everything but hunting, where the pool is the
    /// level the game replaces itself at and the ceiling is where the country
    /// runs out.
    pub fn capacity(building: Building, pools: Pools) -> u32 {
        let pool = pools.for_building(building);
        match building {
            Building::HuntingPost => pool.saturating_mul(OVERHUNT_CEILING),
            // A processing building has no geographic limit at all. What stops
            // a country building a thousand oil presses is that it has no
            // olives for them and no money for the thousandth — both real
            // limits, and neither one the map's to enforce.
            _ if building.draws_on() == crate::economy::Resource::Inputs => u32::MAX,
            _ => pool,
        }
    }

    /// How many hunting posts this province has beyond what the land will bear.
    ///
    /// Zero while hunting is sustainable. Above zero the game is being taken
    /// faster than it breeds, and the province is on its way to having none —
    /// which is a matter for the production tick rather than for the ledger:
    /// this only reports the pressure, it does not yet apply it.
    pub fn over_hunting(&self, plot: Plot, pools: Pools) -> u32 {
        self.used(plot, Building::HuntingPost)
            .saturating_sub(pools.wilderness)
    }

    /// Puts buildings straight onto the books, with no check of any kind.
    ///
    /// The seam construction finishes through. Whether there was room, whether
    /// anyone could afford it and whether the technology existed were all
    /// settled when the site was laid out, possibly years earlier; refusing to
    /// hand over a building that has already been paid for and built would lose
    /// it entirely.
    pub fn place(&mut self, plot: Plot, building: Building, count: u32) {
        self.built.entry((plot, building)).or_default().unassigned += count;
    }

    /// Puts up `count` generic buildings, or refuses and changes nothing.
    ///
    /// All or nothing: a request for ten with room for four is an error rather
    /// than four buildings, because silently building fewer than asked is the
    /// kind of thing a player notices only after it has cost them something.
    pub fn build(
        &mut self,
        plot: Plot,
        building: Building,
        count: u32,
        pools: Pools,
    ) -> Result<(), BuildError> {
        // Checked against the ceiling rather than against the sustainable
        // level, which is what makes over-hunting a decision the player can
        // take instead of one the rules forbid.
        let free = Self::capacity(building, pools).saturating_sub(self.used(plot, building));
        if count > free {
            return Err(BuildError::NoRoom {
                free,
                wanted: count,
            });
        }
        self.built.entry((plot, building)).or_default().unassigned += count;
        Ok(())
    }

    /// Puts up `count` buildings against a named deposit, up to its size.
    ///
    /// Mines and quarries take this path instead: what limits them is the
    /// deposit they are working, so the capacity comes from the ground rather
    /// than from a shared pool.
    pub fn build_on_deposit(
        &mut self,
        plot: Plot,
        building: Building,
        count: u32,
        deposit_size: u32,
    ) -> Result<(), BuildError> {
        if deposit_size == 0 {
            return Err(BuildError::NoDeposit);
        }
        let free = deposit_size.saturating_sub(self.used(plot, building));
        if count > free {
            return Err(BuildError::NoRoom {
                free,
                wanted: count,
            });
        }
        self.built.entry((plot, building)).or_default().unassigned += count;
        Ok(())
    }

    /// Points `count` already-built buildings at a product.
    ///
    /// Returns how many were actually assigned, which is capped by how many are
    /// standing idle. Unlike building, this is deliberately forgiving: nothing
    /// is lost by assigning fewer than asked, and a player dragging a slider is
    /// better served by it stopping than by it refusing.
    pub fn assign(&mut self, plot: Plot, building: Building, good: GoodId, count: u32) -> u32 {
        let Some(industry) = self.built.get_mut(&(plot, building)) else {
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
    pub fn unassign(&mut self, plot: Plot, building: Building, good: GoodId, count: u32) -> u32 {
        let Some(industry) = self.built.get_mut(&(plot, building)) else {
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
    pub fn demolish(&mut self, plot: Plot, building: Building, count: u32) -> u32 {
        let Some(industry) = self.built.get_mut(&(plot, building)) else {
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
            self.built.remove(&(plot, building));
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
            .filter(|(plot, _)| plot.owner == from)
            .copied()
            .collect();
        for key in moving {
            let Some(industry) = self.built.remove(&key) else {
                continue;
            };
            let (plot, building) = key;
            let destination = self
                .built
                .entry((
                    Plot {
                        state: plot.state,
                        province: plot.province,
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

    fn plot(owner: &str) -> Plot {
        Plot {
            state: 7,
            province: 70,
            owner: tag(owner),
        }
    }

    fn pools() -> Pools {
        Pools {
            productive_land: 40,
            marine_space: 6,
            wilderness: 4,
        }
    }

    #[test]
    fn fields_and_pastures_compete_for_one_pool() {
        // The design's own case: not a cap per building type, one pool split
        // however the player likes.
        let mut ledger = IndustryLedger::default();
        let holding = plot("USA");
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
        let holding = plot("USA");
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
        let holding = plot("USA");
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
    fn two_owners_of_one_province_keep_separate_books() {
        // A province that changes hands: the old owner's buildings stay on the
        // old owner's books, and neither one's fills the other's pool.
        let mut ledger = IndustryLedger::default();
        let prussia = plot("PRU");
        let austria = plot("AUT");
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
    fn an_inland_province_has_no_marine_space_at_all() {
        // An inland province farms and cannot fish, however much of the coast
        // lies in the next one along.
        let mut ledger = IndustryLedger::default();
        let inland = plot("CHE");
        let inland_pools = Pools {
            productive_land: 25,
            marine_space: 0,
            wilderness: 5,
        };
        assert_eq!(ledger.free(inland, Building::Fishery, inland_pools), 0);
        assert!(matches!(
            ledger.build(inland, Building::Fishery, 1, inland_pools),
            Err(BuildError::NoRoom { free: 0, .. })
        ));
        // The same plot with a stretch of coast gives fishing, in proportion.
        let with_coast = Pools {
            marine_space: 3,
            ..inland_pools
        };
        ledger
            .build(inland, Building::Fishery, 3, with_coast)
            .unwrap();
    }

    #[test]
    fn hunting_can_be_pushed_past_what_the_land_will_bear() {
        // The whole point of the wilderness pool. Every other pool is a wall;
        // this one is a rate, and a country is allowed to outrun it.
        let mut ledger = IndustryLedger::default();
        let holding = plot("USA");
        // Four is the sustainable level, so the first four are free of harm.
        ledger
            .build(holding, Building::HuntingPost, 4, pools())
            .unwrap();
        assert_eq!(ledger.free(holding, Building::HuntingPost, pools()), 0);
        assert_eq!(ledger.over_hunting(holding, pools()), 0);

        // And the fifth is still allowed — it is simply over-hunting.
        ledger
            .build(holding, Building::HuntingPost, 3, pools())
            .unwrap();
        assert_eq!(ledger.over_hunting(holding, pools()), 3);

        // But not without end: past the ceiling there is no country left.
        let error = ledger
            .build(holding, Building::HuntingPost, 2, pools())
            .unwrap_err();
        assert_eq!(error, BuildError::NoRoom { free: 1, wanted: 2 });
    }

    #[test]
    fn every_other_pool_is_a_wall_rather_than_a_threshold() {
        // The contrast that makes the hunting rule mean something: there is no
        // fifty-first field's worth of acreage, so asking for one is an error.
        let mut ledger = IndustryLedger::default();
        let holding = plot("USA");
        assert_eq!(
            IndustryLedger::capacity(Building::Field, pools()),
            pools().productive_land
        );
        assert_eq!(
            IndustryLedger::capacity(Building::Fishery, pools()),
            pools().marine_space
        );
        ledger.build(holding, Building::Field, 40, pools()).unwrap();
        assert!(ledger.build(holding, Building::Field, 1, pools()).is_err());
    }

    #[test]
    fn hunting_and_farming_do_not_take_from_each_other() {
        // A field is built on cleared ground and a hunting post on wild
        // country. Filling one pool must leave the other untouched — the
        // interaction between them is a later mechanic, not an accident of
        // sharing a counter.
        let mut ledger = IndustryLedger::default();
        let holding = plot("USA");
        ledger.build(holding, Building::Field, 40, pools()).unwrap();
        assert_eq!(ledger.free(holding, Building::HuntingPost, pools()), 4);
        ledger
            .build(holding, Building::HuntingPost, 4, pools())
            .unwrap();
        assert_eq!(ledger.used(holding, Building::Field), 40);
    }

    #[test]
    fn a_mine_is_limited_by_its_deposit_rather_than_a_pool() {
        let mut ledger = IndustryLedger::default();
        let holding = plot("DEU");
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
            ledger.build_on_deposit(plot("DEU"), Building::Mineshaft, 1, 0),
            Err(BuildError::NoDeposit)
        );
    }

    #[test]
    fn a_building_is_specialised_after_it_is_built() {
        let mut ledger = IndustryLedger::default();
        let holding = plot("USA");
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
        let holding = plot("USA");
        ledger.build(holding, Building::Field, 5, pools()).unwrap();
        assert_eq!(ledger.assign(holding, Building::Field, GoodId(1), 99), 5);
        assert_eq!(ledger.assign(holding, Building::Field, GoodId(1), 1), 0);
    }

    #[test]
    fn unassigning_returns_buildings_to_the_idle_pile() {
        let mut ledger = IndustryLedger::default();
        let holding = plot("USA");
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
        let holding = plot("USA");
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
        let holding = plot("USA");
        let corn = GoodId(3);
        ledger.build(holding, Building::Field, 10, pools()).unwrap();
        ledger.assign(holding, Building::Field, corn, 6);
        assert_eq!(ledger.demolish(holding, Building::Field, 7), 7);
        assert_eq!(ledger.get(holding, Building::Field).unwrap().total(), 3);
    }

    #[test]
    fn demolishing_everything_leaves_no_trace() {
        let mut ledger = IndustryLedger::default();
        let holding = plot("USA");
        ledger.build(holding, Building::Field, 5, pools()).unwrap();
        assert_eq!(ledger.demolish(holding, Building::Field, 99), 5);
        assert!(ledger.get(holding, Building::Field).is_none());
        assert!(ledger.is_empty());
    }

    #[test]
    fn annexing_hands_industry_over_rather_than_destroying_it() {
        let mut ledger = IndustryLedger::default();
        let corn = GoodId(3);
        let ethiopia = plot("ETH");
        ledger
            .build(ethiopia, Building::Field, 10, pools())
            .unwrap();
        ledger.assign(ethiopia, Building::Field, corn, 4);

        ledger.transfer(tag("ETH"), tag("SOM"));

        assert!(ledger.get(ethiopia, Building::Field).is_none());
        let somalia = plot("SOM");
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
            .build(plot("ETH"), Building::Field, 6, pools())
            .unwrap();
        ledger.assign(plot("ETH"), Building::Field, corn, 6);
        ledger
            .build(plot("SOM"), Building::Field, 4, pools())
            .unwrap();
        ledger.assign(plot("SOM"), Building::Field, corn, 1);

        ledger.transfer(tag("ETH"), tag("SOM"));

        let industry = ledger.get(plot("SOM"), Building::Field).unwrap();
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

    #[test]
    fn two_provinces_of_one_state_keep_separate_pools() {
        // The point of the change: a state is only a label. A field raised in
        // one province uses that province's acreage and leaves its neighbour's
        // alone, even when both are filed under the same state.
        let mut ledger = IndustryLedger::default();
        let north = Plot {
            province: 1,
            ..plot("USA")
        };
        let south = Plot {
            province: 2,
            ..plot("USA")
        };
        ledger.build(north, Building::Field, 40, pools()).unwrap();
        assert_eq!(ledger.free(north, Building::Field, pools()), 0);
        assert_eq!(
            ledger.free(south, Building::Field, pools()),
            40,
            "filling one province must not fill the next"
        );
    }

    #[test]
    fn public_works_add_up_across_a_holding_but_stop_at_its_edge() {
        // Labour is the one thing still pooled by state: works anywhere in the
        // holding count towards it, works in another state or held by another
        // country do not.
        let mut ledger = IndustryLedger::default();
        let here = |province| Plot {
            province,
            ..plot("USA")
        };
        ledger.place(here(1), Building::PublicWorks, 2);
        ledger.place(here(2), Building::PublicWorks, 3);
        ledger.place(here(2), Building::Field, 9);
        ledger.place(
            Plot {
                state: 8,
                ..here(3)
            },
            Building::PublicWorks,
            4,
        );
        ledger.place(
            Plot {
                owner: tag("CAN"),
                ..here(4)
            },
            Building::PublicWorks,
            5,
        );
        assert_eq!(ledger.works(here(1).holding()), 5);
    }
}
