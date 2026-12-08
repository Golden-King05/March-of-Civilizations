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
use crate::economy::{Building, Catalogue, GoodId, Resource};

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
    /// Slots for lumber camps: forest that is still standing. Counted in the same units
    /// as wilderness, a camp to a slot, and like hunting it is a stock that the camps can
    /// use up and that grows back (see [`crate::stock`]).
    #[serde(default)]
    pub forest: u32,
    /// Room for each building that works a deposit: the combined size of every
    /// deposit in the province that this kind of building can get at.
    ///
    /// Kept per building rather than as one number because the same ground
    /// offers different things to different buildings — a quarry can work
    /// limestone and not iron, a mineshaft iron and not limestone — so a
    /// province with a size-4 iron deposit has room for four mineshafts and
    /// no quarry at all.
    pub surface_mine: u32,
    pub mineshaft: u32,
    pub bore_well: u32,
    pub oil_well: u32,
    pub quarry: u32,
}

impl Pools {
    /// The pool a building of this kind draws on.
    pub fn for_building(&self, building: Building) -> u32 {
        match building {
            Building::Field | Building::Pasture => self.productive_land,
            Building::Fishery => self.marine_space,
            Building::HuntingPost => self.wilderness,
            Building::LumberCamp => self.forest,
            // A press is limited by what arrives at its door, and the map has
            // no way to say how much that is. Nothing here constrains it; the
            // ceiling comes from `IndustryLedger::capacity`.
            Building::OilPress
            | Building::PublicWorks
            | Building::School
            | Building::Smelter
            | Building::FossilPowerPlant
            | Building::RenewablePowerPlant
            | Building::NuclearPowerPlant
            | Building::Substation => 0,
            // Mines and quarries are limited by the deposits they can work.
            Building::SurfaceMine => self.surface_mine,
            Building::Mineshaft => self.mineshaft,
            Building::BoreWell => self.bore_well,
            Building::OilWell => self.oil_well,
            Building::Quarry => self.quarry,
        }
    }

    /// Adds the room a province's deposits give, given what each building can
    /// work.
    ///
    /// A deposit counts towards every building kind that can extract its good,
    /// at full size for each — iron is room for mineshafts and surface mines
    /// alike, since either can be built to work it. Which of them ends up
    /// doing so is the player's choice, and how much of the deposit is actually
    /// being worked is [`IndustryLedger::worked`]'s question, not this one's.
    pub fn with_deposits<'a>(
        self,
        catalogue: &Catalogue,
        deposits: impl IntoIterator<Item = (&'a str, u32)>,
    ) -> Self {
        self.with_deposits_by_access(
            catalogue,
            deposits
                .into_iter()
                .map(|(key, size)| (key, size, crate::economy::Access::Either)),
        )
    }

    /// The same, for deposits that say how they can be got at: a deposit counts
    /// only towards the buildings that can reach it that way.
    pub fn with_deposits_by_access<'a>(
        mut self,
        catalogue: &Catalogue,
        deposits: impl IntoIterator<Item = (&'a str, u32, crate::economy::Access)>,
    ) -> Self {
        for (key, size, access) in deposits {
            let Some(good) = catalogue.by_key(key) else {
                continue;
            };
            for building in Building::ALL {
                if building.draws_on() == Resource::Deposit
                    && building.reaches(access)
                    && good.yield_from(building).is_some()
                    && let Some(slot) = self.deposit_slot_mut(building)
                {
                    *slot += size;
                }
            }
        }
        self
    }

    fn deposit_slot_mut(&mut self, building: Building) -> Option<&mut u32> {
        match building {
            Building::SurfaceMine => Some(&mut self.surface_mine),
            Building::Mineshaft => Some(&mut self.mineshaft),
            Building::BoreWell => Some(&mut self.bore_well),
            Building::OilWell => Some(&mut self.oil_well),
            Building::Quarry => Some(&mut self.quarry),
            _ => None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.productive_land == 0
            && self.marine_space == 0
            && self.wilderness == 0
            && self.forest == 0
            && self.surface_mine == 0
            && self.mineshaft == 0
            && self.bore_well == 0
            && self.oil_well == 0
            && self.quarry == 0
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
    /// How each product is worked, by mode key, for the ones that are not worked the
    /// plain way. A product with no entry here is worked the plain way.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub modes: BTreeMap<GoodId, String>,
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
}

impl std::fmt::Display for BuildError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BuildError::NoRoom { free, wanted } => {
                write!(f, "room for {free} more, not {wanted}")
            }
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

    /// Buildings that stand built but have not been set to anything, by plot and
    /// kind. A school among them counts as a high school: see
    /// [`crate::market::operations`].
    pub fn idle(&self) -> impl Iterator<Item = (Plot, Building, u32)> + '_ {
        self.built
            .iter()
            .filter(|(_, industry)| industry.unassigned > 0)
            .map(|((plot, building), industry)| (*plot, *building, industry.unassigned))
    }

    /// The way the buildings of one kind on a plot are worked when they are set to
    /// this good, if somebody chose a way other than the plain one. Every one of
    /// them works the same way, because they are one workplace.
    pub fn mode(&self, plot: Plot, building: Building, good: GoodId) -> Option<&str> {
        self.built
            .get(&(plot, building))?
            .modes
            .get(&good)
            .map(String::as_str)
    }

    /// Sets the way the buildings of one kind on a plot are worked when set to this
    /// good; `None` goes back to the plain way. Returns whether there were any
    /// buildings set to that good to change.
    pub fn set_mode(
        &mut self,
        plot: Plot,
        building: Building,
        good: GoodId,
        mode: Option<&str>,
    ) -> bool {
        let Some(industry) = self.built.get_mut(&(plot, building)) else {
            return false;
        };
        if !industry.assigned.contains_key(&good) {
            return false;
        }
        match mode {
            Some(key) => {
                industry.modes.insert(good, key.to_owned());
            }
            None => {
                industry.modes.remove(&good);
            }
        }
        true
    }

    /// The ways the buildings of one kind on a plot are worked when set to this good, one
    /// key for each choice somebody has made. A choice that was never made is not here
    /// and is the plain way of its axis.
    pub fn modes_chosen(&self, plot: Plot, building: Building, good: GoodId) -> Vec<&str> {
        self.mode(plot, building, good)
            .map(|keys| keys.split(',').map(str::trim).collect())
            .unwrap_or_default()
    }

    /// Picks one way of working on one axis, leaving the other axes as they were.
    /// `axis_keys` are the keys of every way on that axis, so the way that was chosen
    /// before it is dropped; `plain` is whether the new choice is that axis' plain way,
    /// which is the same as no choice at all. Returns whether there were any buildings
    /// set to that good to change.
    pub fn choose_mode(
        &mut self,
        plot: Plot,
        building: Building,
        good: GoodId,
        key: &str,
        axis_keys: &[&str],
        plain: bool,
    ) -> bool {
        let Some(industry) = self.built.get_mut(&(plot, building)) else {
            return false;
        };
        if !industry.assigned.contains_key(&good) {
            return false;
        }
        let mut kept: Vec<String> = industry
            .modes
            .get(&good)
            .map(|keys| {
                keys.split(',')
                    .map(|key| key.trim().to_owned())
                    .filter(|chosen| !chosen.is_empty() && !axis_keys.contains(&chosen.as_str()))
                    .collect()
            })
            .unwrap_or_default();
        if !plain {
            kept.push(key.to_owned());
        }
        if kept.is_empty() {
            industry.modes.remove(&good);
        } else {
            industry.modes.insert(good, kept.join(","));
        }
        true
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

    /// How many more of this kind can physically go up on a plot.
    ///
    /// The rule [`Self::build`] enforces, and the one a caller should check
    /// before asking. It is the *ceiling* rather than [`Self::free`]'s
    /// sustainable level, so it is what lets hunting be pushed past what the
    /// land will bear; and it is effectively unlimited for a building that
    /// draws on its inputs rather than on the map.
    pub fn buildable(&self, plot: Plot, building: Building, pools: Pools) -> u32 {
        Self::capacity(building, pools).saturating_sub(self.used(plot, building))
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

    /// How many buildings on a plot are already working one good, across every
    /// kind that digs.
    ///
    /// A deposit is one fixed quantity of one good, and a surface mine and a
    /// mineshaft working the same iron are drawing on the same seam, so this
    /// sums across building kinds. It is what a deposit's size is checked
    /// against when a building is set to work it.
    pub fn worked(&self, plot: Plot, good: GoodId) -> u32 {
        self.built
            .iter()
            .filter(|((held, building), _)| *held == plot && building.works_deposits())
            .filter_map(|(_, industry)| industry.assigned.get(&good))
            .sum()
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
        let free = self.buildable(plot, building, pools);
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

    /// Moves up to `count` buildings of one kind on a plot between groups: out of the group
    /// set to `from` (or out of the idle pile, for `None`) and into the group set to `to`
    /// (or into the idle pile). This is how one group is split in two, and how two are
    /// merged back into one: nothing is bought or sold, the buildings only change what
    /// they are set to. Returns how many moved.
    ///
    /// A group that is emptied loses how it was worked (they were one workplace), and a
    /// group that is joined keeps its own way of working. It does not look at whether the
    /// ground allows the move: that is the caller's to settle first, with
    /// [`IndustryLedger::snapshot`] to go back to if it does not.
    pub fn move_buildings(
        &mut self,
        plot: Plot,
        building: Building,
        from: Option<GoodId>,
        to: Option<GoodId>,
        count: u32,
    ) -> u32 {
        if from == to {
            return 0;
        }
        let moved = match from {
            Some(good) => self.unassign(plot, building, good, count),
            None => self
                .built
                .get(&(plot, building))
                .map_or(0, |industry| industry.unassigned.min(count)),
        };
        match to {
            Some(good) => self.assign(plot, building, good, moved),
            None => moved,
        }
    }

    /// What one kind of building on a plot looks like now, to put back with
    /// [`IndustryLedger::restore`] if a change to it has to be undone.
    pub fn snapshot(&self, plot: Plot, building: Building) -> Option<Industry> {
        self.built.get(&(plot, building)).cloned()
    }

    /// Puts back what [`IndustryLedger::snapshot`] took.
    pub fn restore(&mut self, plot: Plot, building: Building, industry: Option<Industry>) {
        match industry {
            Some(industry) => {
                self.built.insert((plot, building), industry);
            }
            None => {
                self.built.remove(&(plot, building));
            }
        }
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
            industry.modes.remove(&good);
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
                industry.modes.remove(&good);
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
            // The new owner's own way of working, if it has one, is kept.
            for (good, mode) in industry.modes {
                destination.modes.entry(good).or_insert(mode);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_is_split_in_two_and_merged_back() {
        let owner = CountryTag::new("USA").unwrap();
        let plot = Plot {
            state: 1,
            province: 2,
            owner,
        };
        let (olive, sunflower) = (GoodId(3), GoodId(4));
        let mut ledger = IndustryLedger::default();
        ledger.place(plot, Building::OilPress, 5);
        ledger.assign(plot, Building::OilPress, olive, 5);
        assert!(ledger.set_mode(plot, Building::OilPress, olive, Some("steam")));

        // Two of the five go to something else: three stay as they were, still worked the
        // way they were.
        let moved =
            ledger.move_buildings(plot, Building::OilPress, Some(olive), Some(sunflower), 2);
        assert_eq!(moved, 2);
        let press = ledger.get(plot, Building::OilPress).unwrap();
        assert_eq!(press.assigned.get(&olive), Some(&3));
        assert_eq!(press.assigned.get(&sunflower), Some(&2));
        assert_eq!(press.unassigned, 0);
        assert_eq!(press.total(), 5, "nothing is bought or lost");
        assert_eq!(ledger.mode(plot, Building::OilPress, olive), Some("steam"));
        assert_eq!(ledger.mode(plot, Building::OilPress, sunflower), None);

        // Merged back: everything is olive again, and the group that went keeps nothing.
        let moved =
            ledger.move_buildings(plot, Building::OilPress, Some(sunflower), Some(olive), 9);
        assert_eq!(moved, 2, "only what was there");
        let press = ledger.get(plot, Building::OilPress).unwrap();
        assert_eq!(press.assigned.get(&olive), Some(&5));
        assert!(!press.assigned.contains_key(&sunflower));
        assert_eq!(ledger.mode(plot, Building::OilPress, olive), Some("steam"));
    }

    #[test]
    fn buildings_move_to_and_from_the_idle_pile() {
        let owner = CountryTag::new("USA").unwrap();
        let plot = Plot {
            state: 1,
            province: 2,
            owner,
        };
        let mut ledger = IndustryLedger::default();
        ledger.place(plot, Building::Field, 4);
        // From idle into a group, then back out.
        assert_eq!(
            ledger.move_buildings(plot, Building::Field, None, Some(GoodId(1)), 3),
            3
        );
        assert_eq!(ledger.get(plot, Building::Field).unwrap().unassigned, 1);
        assert_eq!(
            ledger.move_buildings(plot, Building::Field, Some(GoodId(1)), None, 2),
            2
        );
        let field = ledger.get(plot, Building::Field).unwrap();
        assert_eq!(
            (field.unassigned, field.assigned.get(&GoodId(1)).copied()),
            (3, Some(1))
        );
        // Moving to where it already is, or from nothing, moves nothing.
        assert_eq!(
            ledger.move_buildings(plot, Building::Field, Some(GoodId(1)), Some(GoodId(1)), 1),
            0
        );
        assert_eq!(
            ledger.move_buildings(plot, Building::Field, Some(GoodId(9)), Some(GoodId(1)), 1),
            0
        );
        assert_eq!(ledger.get(plot, Building::Field).unwrap().total(), 4);
    }

    #[test]
    fn a_change_can_be_undone_from_a_snapshot() {
        let owner = CountryTag::new("USA").unwrap();
        let plot = Plot {
            state: 1,
            province: 2,
            owner,
        };
        let mut ledger = IndustryLedger::default();
        ledger.place(plot, Building::Mineshaft, 3);
        ledger.assign(plot, Building::Mineshaft, GoodId(7), 3);
        ledger.set_mode(plot, Building::Mineshaft, GoodId(7), Some("mine_carts"));
        let before = ledger.snapshot(plot, Building::Mineshaft);
        ledger.move_buildings(plot, Building::Mineshaft, Some(GoodId(7)), None, 3);
        assert_eq!(ledger.mode(plot, Building::Mineshaft, GoodId(7)), None);
        ledger.restore(plot, Building::Mineshaft, before.clone());
        assert_eq!(ledger.snapshot(plot, Building::Mineshaft), before);
        assert_eq!(
            ledger.mode(plot, Building::Mineshaft, GoodId(7)),
            Some("mine_carts")
        );
    }

    #[test]
    fn how_a_group_of_buildings_is_worked_survives_a_save_and_old_saves_have_none() {
        let owner = CountryTag::new("USA").unwrap();
        let plot = Plot {
            state: 1,
            province: 2,
            owner,
        };
        let mut ledger = IndustryLedger::default();
        ledger.place(plot, Building::Mineshaft, 3);
        ledger.assign(plot, Building::Mineshaft, GoodId(7), 3);
        // Nothing chosen: nothing written.
        let plain = serde_json::to_string(&ledger).unwrap();
        assert!(!plain.contains("modes"), "{plain}");
        assert!(ledger.set_mode(plot, Building::Mineshaft, GoodId(7), Some("mine_carts")));
        let json = serde_json::to_string(&ledger).unwrap();
        let restored: IndustryLedger = serde_json::from_str(&json).unwrap();
        assert_eq!(
            restored.mode(plot, Building::Mineshaft, GoodId(7)),
            Some("mine_carts")
        );
        // A save from before there were modes loads, worked the plain way.
        let old: IndustryLedger = serde_json::from_str(&plain).unwrap();
        assert_eq!(old.mode(plot, Building::Mineshaft, GoodId(7)), None);
        // Going back to the plain way takes the entry out.
        let mut ledger = restored;
        assert!(ledger.set_mode(plot, Building::Mineshaft, GoodId(7), None));
        assert_eq!(ledger.mode(plot, Building::Mineshaft, GoodId(7)), None);
    }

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
            ..Pools::default()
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
            ..Pools::default()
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
    fn a_mine_is_limited_by_its_deposits_rather_than_a_shared_pool() {
        let mut ledger = IndustryLedger::default();
        let plot = plot("DEU");
        // The Ruhr: coal and iron worth nine mineshafts between them.
        let ruhr = Pools {
            mineshaft: 9,
            ..Pools::default()
        };
        ledger.build(plot, Building::Mineshaft, 9, ruhr).unwrap();
        assert!(matches!(
            ledger.build(plot, Building::Mineshaft, 1, ruhr),
            Err(BuildError::NoRoom { free: 0, .. })
        ));
        // And the land pool is untouched by any of it.
        assert_eq!(ledger.free(plot, Building::Field, pools()), 40);
    }

    #[test]
    fn a_deposit_only_gives_room_to_the_buildings_that_can_work_it() {
        // Size-4 iron: room for mineshafts, and none at all for a quarry.
        let mut ledger = IndustryLedger::default();
        let plot = plot("DEU");
        let iron = Pools {
            mineshaft: 4,
            ..Pools::default()
        };
        assert_eq!(ledger.buildable(plot, Building::Mineshaft, iron), 4);
        assert_eq!(ledger.buildable(plot, Building::Quarry, iron), 0);
        assert!(matches!(
            ledger.build(plot, Building::Quarry, 1, iron),
            Err(BuildError::NoRoom { free: 0, .. })
        ));
    }

    #[test]
    fn buildings_that_run_on_inputs_are_not_limited_by_the_map() {
        // A Public Works draws on nothing the map has, so there is no ceiling
        // to hit: what stops a thousandth is money, not geography.
        let mut ledger = IndustryLedger::default();
        let plot = plot("USA");
        assert!(ledger.buildable(plot, Building::PublicWorks, Pools::default()) >= 1_000);
        ledger
            .build(plot, Building::PublicWorks, 50, Pools::default())
            .unwrap();
        ledger
            .build(plot, Building::OilPress, 5, Pools::default())
            .unwrap();
    }

    #[test]
    fn buildable_is_the_ceiling_where_free_is_the_sustainable_level() {
        // Hunting is the one place the two differ, and the whole point of it.
        let mut ledger = IndustryLedger::default();
        let plot = plot("USA");
        ledger
            .build(plot, Building::HuntingPost, 4, pools())
            .unwrap();
        assert_eq!(ledger.free(plot, Building::HuntingPost, pools()), 0);
        assert_eq!(
            ledger.buildable(plot, Building::HuntingPost, pools()),
            4,
            "four more can still go up, against the herd"
        );
    }

    #[test]
    fn a_seam_is_shared_by_every_kind_of_building_that_works_it() {
        // A surface mine and a mineshaft on the same iron draw on one seam, so
        // what is being worked is the sum, not a count per kind.
        let mut ledger = IndustryLedger::default();
        let plot = plot("DEU");
        let iron = GoodId(5);
        let both = Pools {
            surface_mine: 4,
            mineshaft: 4,
            ..Pools::default()
        };
        ledger.build(plot, Building::SurfaceMine, 2, both).unwrap();
        ledger.build(plot, Building::Mineshaft, 3, both).unwrap();
        ledger.assign(plot, Building::SurfaceMine, iron, 2);
        ledger.assign(plot, Building::Mineshaft, iron, 3);
        assert_eq!(ledger.worked(plot, iron), 5);
        assert_eq!(ledger.worked(plot, GoodId(6)), 0);
        // A field set to something with the same id does not count: only
        // buildings that dig work a deposit.
        ledger.build(plot, Building::Field, 1, pools()).unwrap();
        ledger.assign(plot, Building::Field, iron, 1);
        assert_eq!(ledger.worked(plot, iron), 5);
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
