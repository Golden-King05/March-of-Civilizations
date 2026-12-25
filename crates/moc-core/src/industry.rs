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
    /// Room for ports along the province's coast: none if it is not on the water.
    #[serde(default)]
    pub harbour: u32,
}

impl Pools {
    /// The pool a building of this kind draws on.
    pub fn for_building(&self, building: Building) -> u32 {
        match building {
            Building::Field | Building::Pasture => self.productive_land,
            Building::Fishery => self.marine_space,
            Building::Port => self.harbour,
            Building::HuntingPost => self.wilderness,
            Building::Apiary => self.wilderness.saturating_add(self.productive_land),
            Building::LumberCamp => self.forest,
            // A press is limited by what arrives at its door, and the map has
            // no way to say how much that is. Nothing here constrains it; the
            // ceiling comes from `IndustryLedger::capacity`.
            Building::OilPress
            | Building::TextileMill
            | Building::SpinningMill
            | Building::FlourMill
            | Building::FoodWorks
            | Building::Cannery
            | Building::Creamery
            | Building::FactoryCreamery
            | Building::CandleMaker
            | Building::Refinery
            | Building::Bakery
            | Building::IndustrialBakery
            | Building::LeavenWorks
            | Building::Sawmill
            | Building::IndustrialMill
            | Building::Kiln
            | Building::PartsWorks
            | Building::VehiclePlant
            | Building::FreightDepot
            | Building::Housing
            | Building::PublicWorks
            | Building::School
            | Building::Smelter
            | Building::FossilPowerPlant
            | Building::RenewablePowerPlant
            | Building::NuclearPowerPlant
            | Building::Substation
            | Building::Pipeline
            | Building::Canal
            | Building::DryDock => 0,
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
    /// Set to a product, and how many of each, however they are worked.
    pub assigned: BTreeMap<GoodId, u32>,
    /// How the first group of each product is worked, by mode key (several, comma
    /// separated), for the ones that are not worked the plain way. A product with no entry
    /// here is worked the plain way.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub modes: BTreeMap<GoodId, String>,
    /// The other groups of a product that are worked differently from its first: three
    /// logging camps on coal and one on oil are two groups of wood. What is in `assigned`
    /// is the whole of them; the first group is what is left once these are taken out.
    /// A game saved before groups could be worked differently has none.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variants: BTreeMap<GoodId, Vec<Variant>>,
}

/// A group of buildings set to the same product and worked the same way, other than the
/// first such group of the product.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Variant {
    /// The ways of working, as [`normalize_modes`] writes them: mode keys, sorted, comma
    /// separated. Empty is the plain way.
    pub modes: String,
    pub count: u32,
}

/// Mode keys in one canonical form (sorted, no blanks, comma separated), so that the same
/// ways of working are the same text however they were chosen.
pub fn normalize_modes(modes: &str) -> String {
    let mut keys: Vec<&str> = modes
        .split(',')
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .collect();
    keys.sort_unstable();
    keys.dedup();
    keys.join(",")
}

/// Whether the ways `modes` include every one of `wanted`.
fn has_all(modes: &str, wanted: &str) -> bool {
    wanted
        .split(',')
        .filter(|key| !key.is_empty())
        .all(|key| modes.split(',').any(|have| have == key))
}

/// Where buildings are: the group set to a product and worked a particular way, or the
/// idle ones (`good: None`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Slot {
    pub good: Option<GoodId>,
    /// The ways of working, as [`normalize_modes`] writes them. Ignored for the idle ones.
    pub modes: String,
}

impl Slot {
    pub fn idle() -> Self {
        Self::default()
    }

    pub fn new(good: GoodId, modes: &str) -> Self {
        Self {
            good: Some(good),
            modes: normalize_modes(modes),
        }
    }
}

impl Industry {
    /// Every building of this kind, whether or not it has a product.
    pub fn total(&self) -> u32 {
        self.unassigned + self.assigned.values().sum::<u32>()
    }

    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }

    /// How many buildings are set to a product, however each is worked.
    pub fn count_of(&self, good: GoodId) -> u32 {
        self.assigned.get(&good).copied().unwrap_or(0)
    }

    /// How many buildings, set to anything, are worked a particular way: `only` narrows it to one product.
    pub fn count_with_mode(&self, only: Option<GoodId>, key: &str) -> u32 {
        self.assigned
            .keys()
            .filter(|good| only.is_none_or(|only| only == **good))
            .flat_map(|good| self.groups_of(*good))
            .filter(|(modes, _)| modes.split(',').any(|mode| mode == key))
            .map(|(_, count)| count)
            .sum()
    }

    /// The groups set to a product: how each is worked and how many, the first group first.
    pub fn groups_of(&self, good: GoodId) -> Vec<(String, u32)> {
        let Some(&total) = self.assigned.get(&good) else {
            return Vec::new();
        };
        let variants = self.variants.get(&good).map(Vec::as_slice).unwrap_or(&[]);
        let others: u32 = variants.iter().map(|variant| variant.count).sum();
        let mut groups = Vec::new();
        let first = total.saturating_sub(others);
        if first > 0 {
            groups.push((
                normalize_modes(self.modes.get(&good).map_or("", String::as_str)),
                first,
            ));
        }
        groups.extend(
            variants
                .iter()
                .filter(|variant| variant.count > 0)
                .map(|variant| (variant.modes.clone(), variant.count)),
        );
        groups
    }

    /// Writes the groups of a product back: equal ways are joined, empty groups dropped, and
    /// a product with none left is not set to at all.
    fn set_groups(&mut self, good: GoodId, groups: Vec<(String, u32)>) {
        let mut joined: Vec<(String, u32)> = Vec::new();
        for (modes, count) in groups {
            if count == 0 {
                continue;
            }
            match joined.iter_mut().find(|(have, _)| *have == modes) {
                Some((_, there)) => *there += count,
                None => joined.push((modes, count)),
            }
        }
        let Some((first, rest)) = joined.split_first() else {
            self.assigned.remove(&good);
            self.modes.remove(&good);
            self.variants.remove(&good);
            return;
        };
        self.assigned
            .insert(good, joined.iter().map(|(_, count)| count).sum());
        if first.0.is_empty() {
            self.modes.remove(&good);
        } else {
            self.modes.insert(good, first.0.clone());
        }
        if rest.is_empty() {
            self.variants.remove(&good);
        } else {
            self.variants.insert(
                good,
                rest.iter()
                    .map(|(modes, count)| Variant {
                        modes: modes.clone(),
                        count: *count,
                    })
                    .collect(),
            );
        }
    }

    /// How many buildings are in a slot.
    pub fn count_in(&self, slot: &Slot) -> u32 {
        match slot.good {
            None => self.unassigned,
            Some(good) => self
                .groups_of(good)
                .into_iter()
                .find(|(modes, _)| *modes == slot.modes)
                .map_or(0, |(_, count)| count),
        }
    }

    /// Takes up to `count` buildings out of a slot and returns how many came out. They are
    /// in no slot until they are put somewhere.
    fn take(&mut self, slot: &Slot, count: u32) -> u32 {
        match slot.good {
            None => {
                let moved = count.min(self.unassigned);
                self.unassigned -= moved;
                moved
            }
            Some(good) => {
                let mut groups = self.groups_of(good);
                let Some((_, have)) = groups.iter_mut().find(|(modes, _)| *modes == slot.modes)
                else {
                    return 0;
                };
                let moved = count.min(*have);
                *have -= moved;
                self.set_groups(good, groups);
                moved
            }
        }
    }

    /// Puts `count` buildings into a slot, making the group if there was none. A product
    /// that had no buildings is started with them, however they are worked.
    fn put(&mut self, slot: &Slot, count: u32) {
        match slot.good {
            None => self.unassigned += count,
            Some(good) => {
                let mut groups = self.groups_of(good);
                match groups.iter_mut().find(|(modes, _)| *modes == slot.modes) {
                    Some((_, have)) => *have += count,
                    None => groups.push((slot.modes.clone(), count)),
                }
                self.set_groups(good, groups);
            }
        }
    }

    /// Takes up to `count` buildings out of a product, first group first, whatever way they
    /// are worked.
    fn take_from_product(&mut self, good: GoodId, count: u32) -> u32 {
        let mut groups = self.groups_of(good);
        let mut left = count;
        for (_, have) in &mut groups {
            let taken = left.min(*have);
            *have -= taken;
            left -= taken;
        }
        self.set_groups(good, groups);
        count - left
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
    /// The marked milks each province's herds give (`protected.csv`). It is the map's to say, so it is put back
    /// whenever a game is begun or loaded and not saved.
    #[serde(skip)]
    marks: BTreeMap<u32, Vec<GoodId>>,
    /// The holdings whose buildings have changed since building work was last checked against them. Everything
    /// that changes `built` in a way that could take a building from a subtype or a way of working says so here.
    #[serde(skip)]
    touched: crate::touched::Touched<Holding>,
}

impl IndustryLedger {
    /// The holdings whose buildings have changed since this was last asked, or `None` if any may have.
    pub(crate) fn take_touched(&mut self) -> Option<std::collections::BTreeSet<Holding>> {
        self.touched.take()
    }

    /// Says which marked milks each province's herds give.
    pub fn set_marks(&mut self, marks: BTreeMap<u32, Vec<GoodId>>) {
        self.marks = marks;
    }

    /// The marked milks a province's herds give.
    pub fn marks_in(&self, province: u32) -> &[GoodId] {
        self.marks.get(&province).map_or(&[], Vec::as_slice)
    }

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

    /// The way the first group of buildings of one kind on a plot set to this good is
    /// worked, if somebody chose a way other than the plain one.
    pub fn mode(&self, plot: Plot, building: Building, good: GoodId) -> Option<&str> {
        self.built
            .get(&(plot, building))?
            .modes
            .get(&good)
            .map(String::as_str)
    }

    /// Every group of buildings set to a product on a plot, as how each is worked (mode
    /// keys, sorted, comma separated; empty is the plain way) and how many.
    /// How many buildings of one kind on a plot are worked a particular way, whatever they are set to.
    pub fn count_with_mode(&self, plot: Plot, building: Building, key: &str) -> u32 {
        self.built
            .get(&(plot, building))
            .map_or(0, |industry| industry.count_with_mode(None, key))
    }

    pub fn groups(&self, plot: Plot, building: Building, good: GoodId) -> Vec<(String, u32)> {
        self.built
            .get(&(plot, building))
            .map(|industry| industry.groups_of(good))
            .unwrap_or_default()
    }

    /// Every group of buildings anywhere that is set to a product, as
    /// `(plot, kind, product, how it is worked, count)`. This is what the market and the
    /// stocks walk: two groups of one product, worked differently, are two lines here.
    pub fn working_groups(
        &self,
    ) -> impl Iterator<Item = (Plot, Building, GoodId, String, u32)> + '_ {
        self.built.iter().flat_map(|((plot, building), industry)| {
            industry.assigned.keys().flat_map(move |&good| {
                industry
                    .groups_of(good)
                    .into_iter()
                    .map(move |(modes, count)| (*plot, *building, good, modes, count))
            })
        })
    }

    /// Sets the way every building of one kind on a plot set to this good is worked, as
    /// one group; `None` goes back to the plain way. Returns whether there were any
    /// buildings set to that good to change.
    pub fn set_mode(
        &mut self,
        plot: Plot,
        building: Building,
        good: GoodId,
        mode: Option<&str>,
    ) -> bool {
        self.touched.add(plot.holding());
        let Some(industry) = self.built.get_mut(&(plot, building)) else {
            return false;
        };
        let Some(&total) = industry.assigned.get(&good) else {
            return false;
        };
        industry.set_groups(good, vec![(normalize_modes(mode.unwrap_or("")), total)]);
        true
    }

    /// The ways the first group of buildings of one kind on a plot set to this good is
    /// worked, one key for each choice somebody has made. A choice that was never made is
    /// not here and is the plain way of its axis.
    pub fn modes_chosen(&self, plot: Plot, building: Building, good: GoodId) -> Vec<&str> {
        self.mode(plot, building, good)
            .map(|keys| keys.split(',').map(str::trim).collect())
            .unwrap_or_default()
    }

    /// Picks one way of working on one axis for every group set to this good, leaving
    /// their other choices as they were. `axis_keys` are the keys of every way on that axis,
    /// so the way that was chosen before it is dropped; `plain` is whether the new choice is
    /// that axis' plain way, which is the same as no choice at all. Groups that come to be
    /// worked alike are one group. Returns whether there were any buildings set to that
    /// good to change.
    pub fn choose_mode(
        &mut self,
        plot: Plot,
        building: Building,
        good: GoodId,
        key: &str,
        axis_keys: &[&str],
        plain: bool,
    ) -> bool {
        self.touched.add(plot.holding());
        let Some(industry) = self.built.get_mut(&(plot, building)) else {
            return false;
        };
        let groups = industry.groups_of(good);
        if groups.is_empty() {
            return false;
        }
        let changed = groups
            .into_iter()
            .map(|(modes, count)| (replace_axis(&modes, key, axis_keys, plain), count))
            .collect();
        industry.set_groups(good, changed);
        true
    }

    /// Moves up to `count` buildings of one kind on a plot from one slot to another: a group
    /// set to a product and worked a particular way, or the idle ones. This is how a group is
    /// split (two of five presses go to another oil, three of four logging camps stay on
    /// coal and one goes to oil), how groups are merged back, and how one building at a time
    /// is let go or taken on. Nothing is bought or sold. Returns how many moved.
    ///
    /// It does not look at whether the ground or the technology allows the move: that is the
    /// caller's to settle first, with [`IndustryLedger::snapshot`] to go back to if it
    /// does not.
    pub fn move_between(
        &mut self,
        plot: Plot,
        building: Building,
        from: &Slot,
        to: &Slot,
        count: u32,
    ) -> u32 {
        self.touched.add(plot.holding());
        let from_slot = Slot {
            modes: if from.good.is_some() {
                normalize_modes(&from.modes)
            } else {
                String::new()
            },
            ..from.clone()
        };
        let to_slot = Slot {
            modes: if to.good.is_some() {
                normalize_modes(&to.modes)
            } else {
                String::new()
            },
            ..to.clone()
        };
        if from_slot == to_slot {
            return 0;
        }
        let Some(industry) = self.built.get_mut(&(plot, building)) else {
            return 0;
        };
        let moved = industry.take(&from_slot, count);
        if moved > 0 {
            industry.put(&to_slot, moved);
        }
        moved
    }

    /// How many buildings set to `good` on a plot do not yet have every way in `add` (mode keys, comma
    /// separated).
    pub fn lacking(&self, plot: Plot, building: Building, good: GoodId, add: &str) -> u32 {
        self.groups(plot, building, good)
            .iter()
            .filter(|(modes, _)| !has_all(modes, add))
            .map(|(_, count)| *count)
            .sum()
    }

    /// Puts the ways in `add` into one building set to `good` that lacks them, in place of those in
    /// `replaces`: preferably one of those worked as `from`. False if every one has them, or none is left.
    pub fn install(
        &mut self,
        plot: Plot,
        building: Building,
        good: GoodId,
        from: &str,
        add: &str,
        replaces: &str,
    ) -> bool {
        let groups = self.groups(plot, building, good);
        let Some((modes, _)) = groups
            .iter()
            .filter(|(modes, _)| !has_all(modes, add))
            .find(|(modes, _)| modes == from)
            .or_else(|| groups.iter().find(|(modes, _)| !has_all(modes, add)))
        else {
            return false;
        };
        let kept: Vec<&str> = modes
            .split(',')
            .filter(|key| !replaces.split(',').any(|gone| gone == *key))
            .chain(add.split(','))
            .collect();
        let to = Slot::new(good, &kept.join(","));
        self.move_between(plot, building, &Slot::new(good, modes), &to, 1) > 0
    }

    /// What one kind of building on a plot looks like now, to put back with
    /// [`IndustryLedger::restore`] if a change to it has to be undone.
    pub fn snapshot(&self, plot: Plot, building: Building) -> Option<Industry> {
        self.built.get(&(plot, building)).cloned()
    }

    /// Puts back what [`IndustryLedger::snapshot`] took.
    pub fn restore(&mut self, plot: Plot, building: Building, industry: Option<Industry>) {
        self.touched.add(plot.holding());
        match industry {
            Some(industry) => {
                self.built.insert((plot, building), industry);
            }
            None => {
                self.built.remove(&(plot, building));
            }
        }
    }

    /// What one country has built of one kind on one plot.
    pub fn get(&self, plot: Plot, building: Building) -> Option<&Industry> {
        self.built.get(&(plot, building))
    }

    /// How many public works each holding has.
    pub fn works_by_holding(&self) -> BTreeMap<Holding, u32> {
        let mut works: BTreeMap<Holding, u32> = BTreeMap::new();
        for ((plot, building), industry) in &self.built {
            if *building == Building::PublicWorks {
                *works.entry(plot.holding()).or_default() += industry.total();
            }
        }
        works
    }

    /// How many Public Works a holding has, across every province in it.
    ///
    /// This is the one place buildings are summed over more than a plot,
    /// because it is the one thing that is still pooled by state: a Public
    /// Works adds to the labour of the whole holding, wherever in it it stands.
    pub fn works(&self, holding: Holding) -> u32 {
        // Every plot in the state, and then only the holding's: the ledger is ordered by state first.
        let (low, high) = (
            Plot {
                state: holding.state,
                province: 0,
                owner: holding.owner,
            },
            Plot {
                state: holding.state,
                province: u32::MAX,
                owner: holding.owner,
            },
        );
        let (first, last) = (Self::first_building(), Self::last_building());
        self.built
            .range((low, first)..=(high, last))
            .filter(|((plot, building), _)| {
                *building == Building::PublicWorks && plot.holding() == holding
            })
            .map(|(_, industry)| industry.total())
            .sum()
    }

    fn first_building() -> Building {
        *Building::ALL.iter().min().expect("there are buildings")
    }

    fn last_building() -> Building {
        *Building::ALL.iter().max().expect("there are buildings")
    }

    /// What stands on one plot, without walking everything that stands anywhere: the ledger is ordered by plot.
    fn on_plot(&self, plot: Plot) -> impl Iterator<Item = (&(Plot, Building), &Industry)> + '_ {
        self.built
            .range((plot, Self::first_building())..=(plot, Self::last_building()))
    }

    /// How much of a province's pool is already taken.
    ///
    /// Fields and pastures share their pool, so the answer counts both — which
    /// is exactly the point of a shared pool, and the reason this cannot be a
    /// simple per-building count.
    pub fn used(&self, plot: Plot, pool_of: Building) -> u32 {
        self.on_plot(plot)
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
        self.on_plot(plot)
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
        self.touched.add(plot.holding());
        let Some(industry) = self.built.get_mut(&(plot, building)) else {
            return 0;
        };
        let moved = count.min(industry.unassigned);
        if moved > 0 {
            industry.unassigned -= moved;
            // New buildings join the first group of the product, however it is worked.
            let mut groups = industry.groups_of(good);
            match groups.first_mut() {
                Some((_, have)) => *have += moved,
                None => groups.push((String::new(), moved)),
            }
            industry.set_groups(good, groups);
        }
        moved
    }

    /// Returns `count` buildings from a product to the idle pile, first group first.
    pub fn unassign(&mut self, plot: Plot, building: Building, good: GoodId, count: u32) -> u32 {
        self.touched.add(plot.holding());
        let Some(industry) = self.built.get_mut(&(plot, building)) else {
            return 0;
        };
        let moved = industry.take_from_product(good, count);
        industry.unassigned += moved;
        moved
    }

    /// Gives a new province its share of the buildings of an old one, which is what happens when a
    /// sub-province is split off a province of `subs` (see [`crate::subdivision`]).
    ///
    /// Every kind of building on the province, whoever owns it, gives up a `subs`th of what it has: of the idle
    /// ones and of each group worked a way, so the new province's buildings are set to what they were and
    /// worked as they were. They stand on `child`, which says which state and which country they now belong
    /// to. What is shared out is counted building by building with a carry, so the parts add up to what there
    /// was. Returns how many buildings changed province.
    pub fn split_off(&mut self, parent: u32, child: Plot, subs: usize) -> u32 {
        self.touched.add_everything();
        if let Some(marks) = self.marks.get(&parent).cloned() {
            self.marks.insert(child.province, marks);
        }
        let mut share = crate::subdivision::Share::new(subs);
        let keys: Vec<(Plot, Building)> = self
            .built
            .keys()
            .filter(|(plot, _)| plot.province == parent)
            .copied()
            .collect();
        let mut moved = 0;
        for (plot, building) in keys {
            let Some(industry) = self.built.get_mut(&(plot, building)) else {
                continue;
            };
            let mut taken = Industry {
                unassigned: share.of(industry.unassigned),
                ..Industry::default()
            };
            industry.unassigned -= taken.unassigned;
            let goods: Vec<GoodId> = industry.assigned.keys().copied().collect();
            for good in goods {
                let mut mine = Vec::new();
                let mut theirs = Vec::new();
                for (modes, count) in industry.groups_of(good) {
                    let part = share.of(count);
                    mine.push((modes.clone(), count - part));
                    theirs.push((modes, part));
                }
                industry.set_groups(good, mine);
                taken.set_groups(good, theirs);
            }
            moved += taken.total();
            if industry.is_empty() {
                self.built.remove(&(plot, building));
            }
            if taken.is_empty() {
                continue;
            }
            let there = Plot {
                state: child.state,
                province: child.province,
                owner: child.owner,
            };
            let entry = self.built.entry((there, building)).or_default();
            entry.unassigned += taken.unassigned;
            for good in taken.assigned.keys().copied().collect::<Vec<_>>() {
                let mut groups = entry.groups_of(good);
                groups.extend(taken.groups_of(good));
                entry.set_groups(good, groups);
            }
        }
        moved
    }

    /// Tears down `count` buildings, idle ones first.
    ///
    /// Idle first because a player demolishing to make room means to give up
    /// the least: taking a producing building while an empty one stands is
    /// never what was wanted.
    pub fn demolish(&mut self, plot: Plot, building: Building, count: u32) -> u32 {
        self.touched.add(plot.holding());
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
            let taken = industry.take_from_product(good, left.min(have));
            if taken == 0 {
                break;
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
        self.touched.add_everything();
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
            // Each product's groups are joined to the new owner's own, which keep the way
            // they were worked, and the ones that come in keep theirs.
            let goods: Vec<GoodId> = industry.assigned.keys().copied().collect();
            for good in goods {
                let mut groups = destination.groups_of(good);
                groups.extend(industry.groups_of(good));
                destination.set_groups(good, groups);
            }
        }
    }
}

/// The ways of working `modes` come to when one axis is set to `key`: the one chosen on
/// that axis before (any of `axis_keys`) is dropped, and `key` is added unless it is the
/// axis' plain way.
pub fn replace_axis(modes: &str, key: &str, axis_keys: &[&str], plain: bool) -> String {
    let mut kept: Vec<&str> = modes
        .split(',')
        .map(str::trim)
        .filter(|chosen| !chosen.is_empty() && !axis_keys.contains(chosen))
        .collect();
    if !plain {
        kept.push(key);
    }
    normalize_modes(&kept.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn here() -> Plot {
        Plot {
            state: 1,
            province: 2,
            owner: CountryTag::new("USA").unwrap(),
        }
    }

    #[test]
    fn a_group_is_split_in_two_and_merged_back() {
        let plot = here();
        let (olive, sunflower) = (GoodId(3), GoodId(4));
        let mut ledger = IndustryLedger::default();
        ledger.place(plot, Building::OilPress, 5);
        ledger.assign(plot, Building::OilPress, olive, 5);
        assert!(ledger.set_mode(plot, Building::OilPress, olive, Some("steam")));

        // Two of the five go to something else: three stay as they were, still worked the
        // way they were.
        let moved = ledger.move_between(
            plot,
            Building::OilPress,
            &Slot::new(olive, "steam"),
            &Slot::new(sunflower, ""),
            2,
        );
        assert_eq!(moved, 2);
        let press = ledger.get(plot, Building::OilPress).unwrap();
        assert_eq!(press.assigned.get(&olive), Some(&3));
        assert_eq!(press.assigned.get(&sunflower), Some(&2));
        assert_eq!(press.total(), 5, "nothing is bought or lost");
        assert_eq!(ledger.mode(plot, Building::OilPress, olive), Some("steam"));
        assert_eq!(ledger.mode(plot, Building::OilPress, sunflower), None);

        // Merged back: the sunflower group joins the olive one, and takes how it is worked.
        let moved = ledger.move_between(
            plot,
            Building::OilPress,
            &Slot::new(sunflower, ""),
            &Slot::new(olive, "steam"),
            9,
        );
        assert_eq!(moved, 2, "only what was there");
        let press = ledger.get(plot, Building::OilPress).unwrap();
        assert_eq!(press.assigned.get(&olive), Some(&5));
        assert!(!press.assigned.contains_key(&sunflower));
        assert_eq!(
            ledger.groups(plot, Building::OilPress, olive),
            [("steam".to_owned(), 5)]
        );
    }

    #[test]
    fn one_product_can_be_worked_two_ways_at_once() {
        // Four logging camps: three on coal and one on oil.
        let plot = here();
        let wood = GoodId(5);
        let mut ledger = IndustryLedger::default();
        ledger.place(plot, Building::LumberCamp, 4);
        ledger.assign(plot, Building::LumberCamp, wood, 4);
        assert!(ledger.set_mode(plot, Building::LumberCamp, wood, Some("steam_donkeys")));

        let moved = ledger.move_between(
            plot,
            Building::LumberCamp,
            &Slot::new(wood, "steam_donkeys"),
            &Slot::new(wood, "chainsaws"),
            1,
        );
        assert_eq!(moved, 1);
        assert_eq!(
            ledger.groups(plot, Building::LumberCamp, wood),
            [("steam_donkeys".to_owned(), 3), ("chainsaws".to_owned(), 1)]
        );
        // They are still four camps of wood, in the pool and on the seam.
        assert_eq!(
            ledger.get(plot, Building::LumberCamp).unwrap().assigned[&wood],
            4
        );
        assert_eq!(ledger.worked(plot, wood), 0, "wood is not a deposit");
        assert_eq!(ledger.working_groups().count(), 2);

        // The first group is untouched by the second being there.
        assert_eq!(
            ledger.mode(plot, Building::LumberCamp, wood),
            Some("steam_donkeys")
        );

        // A third way, and the order of the keys makes no difference to which group it is.
        ledger.move_between(
            plot,
            Building::LumberCamp,
            &Slot::new(wood, "steam_donkeys"),
            &Slot::new(wood, "regenerative,steam_donkeys"),
            1,
        );
        assert_eq!(ledger.groups(plot, Building::LumberCamp, wood).len(), 3);
        let moved = ledger.move_between(
            plot,
            Building::LumberCamp,
            &Slot::new(wood, "steam_donkeys,regenerative"),
            &Slot::new(wood, "steam_donkeys"),
            1,
        );
        assert_eq!(
            moved, 1,
            "the same ways in another order are the same group"
        );
        assert_eq!(ledger.groups(plot, Building::LumberCamp, wood).len(), 2);

        // Emptying the first group promotes the next to first, and nothing is lost.
        ledger.move_between(
            plot,
            Building::LumberCamp,
            &Slot::new(wood, "steam_donkeys"),
            &Slot::new(wood, "chainsaws"),
            9,
        );
        assert_eq!(
            ledger.groups(plot, Building::LumberCamp, wood),
            [("chainsaws".to_owned(), 4)]
        );
        assert_eq!(
            ledger.mode(plot, Building::LumberCamp, wood),
            Some("chainsaws")
        );
        assert!(
            ledger
                .get(plot, Building::LumberCamp)
                .unwrap()
                .variants
                .is_empty()
        );
    }

    #[test]
    fn choosing_a_way_for_the_product_changes_every_group_and_joins_the_ones_that_come_out_alike() {
        let plot = here();
        let wood = GoodId(5);
        let mut ledger = IndustryLedger::default();
        ledger.place(plot, Building::LumberCamp, 4);
        ledger.assign(plot, Building::LumberCamp, wood, 4);
        ledger.set_mode(plot, Building::LumberCamp, wood, Some("steam_donkeys"));
        ledger.move_between(
            plot,
            Building::LumberCamp,
            &Slot::new(wood, "steam_donkeys"),
            &Slot::new(wood, "chainsaws"),
            1,
        );
        // Every camp to regenerative forestry, which is another choice than the tool: the
        // tools stay as they are.
        let harvest = ["total_harvesting", "semi_harvesting", "regenerative"];
        ledger.choose_mode(
            plot,
            Building::LumberCamp,
            wood,
            "regenerative",
            &harvest,
            false,
        );
        assert_eq!(
            ledger.groups(plot, Building::LumberCamp, wood),
            [
                ("regenerative,steam_donkeys".to_owned(), 3),
                ("chainsaws,regenerative".to_owned(), 1)
            ]
        );
        // Every camp to the same tool: now they are one group.
        let tools = ["hand_tools", "steam_donkeys", "chainsaws"];
        ledger.choose_mode(plot, Building::LumberCamp, wood, "chainsaws", &tools, false);
        assert_eq!(
            ledger.groups(plot, Building::LumberCamp, wood),
            [("chainsaws,regenerative".to_owned(), 4)]
        );
    }

    #[test]
    fn buildings_move_to_and_from_the_idle_pile() {
        let plot = here();
        let mut ledger = IndustryLedger::default();
        ledger.place(plot, Building::Field, 4);
        let wheat = Slot::new(GoodId(1), "");
        // From idle into a group, then back out.
        assert_eq!(
            ledger.move_between(plot, Building::Field, &Slot::idle(), &wheat, 3),
            3
        );
        assert_eq!(ledger.get(plot, Building::Field).unwrap().unassigned, 1);
        assert_eq!(
            ledger.move_between(plot, Building::Field, &wheat, &Slot::idle(), 2),
            2
        );
        let field = ledger.get(plot, Building::Field).unwrap();
        assert_eq!(
            (field.unassigned, field.assigned.get(&GoodId(1)).copied()),
            (3, Some(1))
        );
        // Moving to where it already is, or from nothing, moves nothing.
        assert_eq!(
            ledger.move_between(plot, Building::Field, &wheat, &wheat, 1),
            0
        );
        assert_eq!(
            ledger.move_between(plot, Building::Field, &Slot::new(GoodId(9), ""), &wheat, 1),
            0
        );
        assert_eq!(ledger.get(plot, Building::Field).unwrap().total(), 4);
    }

    #[test]
    fn a_change_can_be_undone_from_a_snapshot() {
        let plot = here();
        let mut ledger = IndustryLedger::default();
        ledger.place(plot, Building::Mineshaft, 3);
        ledger.assign(plot, Building::Mineshaft, GoodId(7), 3);
        ledger.set_mode(plot, Building::Mineshaft, GoodId(7), Some("mine_carts"));
        ledger.move_between(
            plot,
            Building::Mineshaft,
            &Slot::new(GoodId(7), "mine_carts"),
            &Slot::new(GoodId(7), "steam_winding"),
            1,
        );
        let before = ledger.snapshot(plot, Building::Mineshaft);
        ledger.move_between(
            plot,
            Building::Mineshaft,
            &Slot::new(GoodId(7), "mine_carts"),
            &Slot::idle(),
            2,
        );
        assert_ne!(ledger.snapshot(plot, Building::Mineshaft), before);
        ledger.restore(plot, Building::Mineshaft, before.clone());
        assert_eq!(ledger.snapshot(plot, Building::Mineshaft), before);
    }

    #[test]
    fn groups_survive_a_save_and_an_old_save_has_one_group_per_product() {
        let plot = here();
        let wood = GoodId(5);
        let mut ledger = IndustryLedger::default();
        ledger.place(plot, Building::LumberCamp, 4);
        ledger.assign(plot, Building::LumberCamp, wood, 4);
        // One way for all of them: nothing extra is written, as in every earlier save.
        let plain = serde_json::to_string(&ledger).unwrap();
        assert!(!plain.contains("variants"), "{plain}");
        ledger.move_between(
            plot,
            Building::LumberCamp,
            &Slot::new(wood, ""),
            &Slot::new(wood, "chainsaws"),
            1,
        );
        let json = serde_json::to_string(&ledger).unwrap();
        let back: IndustryLedger = serde_json::from_str(&json).unwrap();
        assert_eq!(back, ledger);
        assert_eq!(
            back.groups(plot, Building::LumberCamp, wood),
            [(String::new(), 3), ("chainsaws".to_owned(), 1)]
        );
        // A save from before groups were worked differently loads as one group.
        let old: IndustryLedger = serde_json::from_str(&plain).unwrap();
        assert_eq!(
            old.groups(plot, Building::LumberCamp, wood),
            [(String::new(), 4)]
        );
    }

    #[test]
    fn demolishing_and_annexing_keep_the_groups_straight() {
        let plot = here();
        let wood = GoodId(5);
        let mut ledger = IndustryLedger::default();
        ledger.place(plot, Building::LumberCamp, 4);
        ledger.assign(plot, Building::LumberCamp, wood, 4);
        ledger.move_between(
            plot,
            Building::LumberCamp,
            &Slot::new(wood, ""),
            &Slot::new(wood, "chainsaws"),
            1,
        );
        // Annexed into a country that already has camps of its own there.
        let other = CountryTag::new("CAN").unwrap();
        let mut theirs = IndustryLedger::default();
        let their_plot = Plot {
            owner: other,
            ..plot
        };
        theirs.place(their_plot, Building::LumberCamp, 2);
        theirs.assign(their_plot, Building::LumberCamp, wood, 2);
        theirs.move_between(
            their_plot,
            Building::LumberCamp,
            &Slot::new(wood, ""),
            &Slot::new(wood, "chainsaws"),
            1,
        );
        for ((p, b), industry) in ledger.built.clone() {
            theirs.built.insert(
                (
                    Plot {
                        owner: plot.owner,
                        ..p
                    },
                    b,
                ),
                industry,
            );
        }
        theirs.transfer(plot.owner, other);
        let joined = theirs.groups(their_plot, Building::LumberCamp, wood);
        assert_eq!(joined.iter().map(|(_, n)| n).sum::<u32>(), 6);
        assert_eq!(joined.len(), 2, "like ways are one group: {joined:?}");
        // Tearing them down takes from the groups, whichever they are.
        assert_eq!(theirs.demolish(their_plot, Building::LumberCamp, 5), 5);
        assert_eq!(
            theirs
                .groups(their_plot, Building::LumberCamp, wood)
                .iter()
                .map(|(_, n)| n)
                .sum::<u32>(),
            1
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
