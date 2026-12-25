//! The catalogue of goods, and which buildings extract them.
//!
//! Two files, both in `assets/economy`:
//!
//! ```text
//! goods.csv       key,name,category,description,from_year,until_year
//! extraction.csv  good,building,yield,requires
//! buildings.csv   building,cost,upkeep,requires
//! ```
//!
//! Extraction is the bottom of the economy: everything here comes out of the
//! ground, the water or a herd, and nothing here is made from anything else.
//! Production recipes turning these into finished goods are a separate concern
//! and a later file.
//!
//! The two halves work differently, and that difference is the whole shape of
//! this module. Fields, pastures and fisheries compete for a **pool of space** —
//! a state's productive land, a province's marine space — so what limits them
//! is how much room there is, not what is present. Mines and quarries draw on
//! **deposits**, so what limits them is whether the ground holds the thing at
//! all. [`Building::draws_on`] is where that split is written down, and it is
//! what decides whether a building can be specialised to a good freely or only
//! where the map says so.
//!
//! Two things narrow that further, and both are optional columns. A `requires`
//! technology means a building or a method does not exist until someone has
//! invented it — nobody drills for oil in 1836, and the oil well should not be
//! offered. The gate sits on the building when the whole industry is missing
//! and on the method when only one use of an existing building is: a bore well
//! has been pumping brine since the Han dynasty, and what it may reach *later*
//! is gated a method at a time rather than handed over with the derrick.
//! A good's year window means the thing itself is not in the world: the dodo
//! is not waiting on research, it is simply gone.

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::tr;
use serde::{Deserialize, Serialize};

/// Where the economy files live inside the assets directory.
pub const ECONOMY_DIRECTORY: &str = "economy";
pub const GOODS_FILE: &str = "goods.csv";
pub const EXTRACTION_FILE: &str = "extraction.csv";
pub const BUILDINGS_FILE: &str = "buildings.csv";
pub const OUTPUTS_FILE: &str = "outputs.csv";
pub const RECIPES_FILE: &str = "recipes.csv";
pub const NEEDS_FILE: &str = "needs.csv";
/// What each eaten good delivers. Optional: a catalogue without it has no diet.
pub const NUTRITION_FILE: &str = "nutrition.csv";
/// How people are paid. Optional: a catalogue without it has no income, and
/// everybody can afford everything.
pub const INCOME_FILE: &str = "income.csv";
/// The income tiers. Needed whenever `income.csv` is present.
pub const TIERS_FILE: &str = "income_tiers.csv";
/// What a body asks of the sum of what it eats. Optional, with the file above.
pub const DIET_FILE: &str = "diet.csv";
/// How people move up the levels of schooling. Optional: a catalogue without it
/// has no education.
pub const EDUCATION_FILE: &str = "education.csv";
/// What education each building's ordinary jobs ask for.
pub const JOBS_FILE: &str = "jobs.csv";
/// How fast people move between provinces. Optional: without it nobody moves.
pub const MIGRATION_FILE: &str = "migration.csv";
pub const PRODUCTIVITY_FILE: &str = "productivity_2016.csv";
/// The first year the figures in [`PRODUCTIVITY_FILE`] stand for: a campaign begun before it has every country
/// working alike.
pub const PRODUCTIVITY_FROM: i32 = 2016;
pub const START_INDUSTRY_FILE: &str = "start_industry_2016.csv";
/// What each country charged on imports in 2016, as the primary and the manufactured general rates.
pub const TARIFFS_FILE: &str = "tariffs_2016.csv";
/// Goods a country charges more on than its general rate.
pub const TARIFF_SPECIALS_FILE: &str = "tariff_specials.csv";
/// The customs unions and free-trade areas whose members charge each other nothing.
pub const TRADE_BLOCS_FILE: &str = "trade_blocs.csv";
/// Self-sufficient people and how a population grows. Optional: without it
/// everyone is reliant and populations hold still.
pub const SELF_SUFFICIENCY_FILE: &str = "self_sufficiency.csv";
/// What a homestead sells.
pub const HOMESTEAD_GOODS_FILE: &str = "homestead_goods.csv";
/// Ways of working a building. Optional: without it every building is worked the
/// plain way.
pub const MODES_FILE: &str = "modes.csv";
/// What a unit of each fuel is worth next to a unit of coal, for the buildings that can burn one of several.
pub const FUELS_FILE: &str = "fuels.csv";
/// What each good made of several things becomes when goods are expanded.
pub const EXPANDED_GOODS_FILE: &str = "expanded_goods.csv";
pub const EXPANDED_RECIPES_FILE: &str = "expanded_recipes.csv";
/// The categories of goods that are wanted only once something makes them (`Catalogue::is_made_to_order`).
const MADE_TO_ORDER: &[&str] = &[
    "flour",
    "bread",
    "textile",
    "material",
    "sweetener",
    "household",
    "equipment",
    "preserved",
    "dairy",
    "vehicle",
];

/// What each building subtype costs and how long it takes, where that is not its building's figure. Optional.
pub const SUBTYPES_FILE: &str = "subtypes.csv";
pub const MATERIALS_FILE: &str = "materials.csv";
pub const PROTECTED_FILE: &str = "protected.csv";
/// What each country's car industry made in 2016. Optional.
pub const VEHICLE_PLANTS_FILE: &str = "vehicle_plants_2016.csv";
/// The companies with names of their own. Optional.
pub const COMPANIES_FILE: &str = "companies.csv";
pub const EXCHANGES_FILE: &str = "exchanges.csv";

/// The kinds of one good that are one good until goods are expanded (the oils of cooking oil). Optional.
pub const KINDS_FILE: &str = "kinds.csv";
/// How fast each stock that can be used up grows back.
pub const STOCKS_FILE: &str = "stocks.csv";
/// How much electricity a substation can move. Optional: without it no grid
/// carries anything, and every province lives on its own power.
pub const POWER_GRID_FILE: &str = "power_grid.csv";
/// What each pipeline carries. Optional: without it there are no pipelines.
pub const PIPELINES_FILE: &str = "pipelines.csv";

/// A dense index into the catalogue's goods table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct GoodId(pub u16);

impl GoodId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

impl fmt::Display for GoodId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "good #{}", self.0)
    }
}

/// What a building draws on to operate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resource {
    /// A shared pool of productive land, held per state. Every field and
    /// pasture in the state competes for the same acreage.
    ProductiveLand,
    /// A shared pool of fishable water, held per province because coastal
    /// access is a property of the individual province rather than the state —
    /// which is what makes a state split between two countries divide sensibly.
    MarineSpace,
    /// A deposit of one specific good. There is no shared mining pool: a
    /// province either holds iron or it does not.
    Deposit,
    /// Nothing on the map at all. A processing building is limited by what
    /// arrives at its door and by the money to build it, which is a supply
    /// problem rather than a geographic one: an oil press cares that olives
    /// exist somewhere, not that this province has room for them.
    Inputs,
    /// Wild country, held per state like farmland. Hunting takes far less
    /// ground than farming for the same output, but it takes *wilderness* —
    /// and clearing land for fields is what takes it away, which is why it is
    /// a separate pool rather than a share of the arable one.
    Wilderness,
    /// What bees can fly to: wild country and farmland both. Hives take no ground, so nothing else is crowded out
    /// and hunting is not the worse for them.
    Forage,
    /// Standing forest, per province: the trees a lumber camp can fell, which the
    /// camps themselves can use up, and which grow back at a rate of their own.
    Forest,
    /// A coast to put a quay on, per province: a port needs a province on the water, and only so many
    /// can be built along the shore.
    Harbour,
}

/// Two [`Building`]s that are one building to the player. A mine is dug as an open pit or a shaft, following how its
/// ore can be reached (its building subtypes are iron mine, cobalt mine and so on). A bakery's building subtypes are
/// neighbourhood and industrial. Each has its own cost, and turning one into the other is a construction job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    Mine,
    Bakery,
    Creamery,
}

impl Family {
    pub fn members(self) -> &'static [Building] {
        match self {
            Family::Mine => &[Building::SurfaceMine, Building::Mineshaft],
            Family::Bakery => &[Building::Bakery, Building::IndustrialBakery],
            Family::Creamery => &[Building::Creamery, Building::FactoryCreamery],
        }
    }

    pub fn name(self) -> String {
        match self {
            Family::Mine => tr!("building_family.mine"),
            Family::Bakery => tr!("building_family.bakery"),
            Family::Creamery => tr!("building_family.creamery"),
        }
    }
}

/// A cheese that can only be made in one place: from the marked milk that herds of one animal give there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Protected {
    pub good: GoodId,
    pub mark: GoodId,
    pub herd: GoodId,
    /// State or region keys of the map.
    pub areas: Vec<String>,
}

/// One line of a country's car industry in 2016 (`vehicle_plants_2016.csv`).
#[derive(Debug, Clone, PartialEq)]
pub struct CarMaker {
    /// The country's tag.
    pub country: String,
    /// The vehicle.
    pub good: GoodId,
    /// Thousands of it made that year.
    pub thousands: f32,
    /// The assembly method it was made with, a key of `modes.csv`.
    pub method: String,
    /// State or region keys of the map where it was made; empty where the file does not say.
    pub areas: Vec<String>,
}

/// How much of a new building's price switching building subtype costs, unless `subtypes.csv` says less.
pub const CONVERSION_SHARE: f32 = 0.5;

/// What `subtypes.csv` says about one building subtype.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct SubtypeRow {
    cost: Option<crate::money::Money>,
    work: Option<f32>,
}

/// A generic extraction building, before it is specialised to a good.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Building {
    Field,
    Pasture,
    Fishery,
    /// Worked from the surface: an outcrop, an open cast, a placer.
    SurfaceMine,
    /// Sunk underground, following the ore down.
    Mineshaft,
    /// A hole bored and something pumped back up it. The oldest of the three
    /// mining methods on this list in one sense — the Chinese were sinking
    /// brine wells two thousand years ago — and it stays shallow and modest
    /// until the petroleum industry teaches it how to go deep.
    BoreWell,
    /// A derrick over a petroleum field. A bore well by mechanism and a
    /// different industry by everything else: the capital, the depth, the
    /// pressure and the entire technology tree hanging off it.
    OilWell,
    /// Bulk stone, worked from the surface. A quarry that follows stone
    /// underground has become a mine.
    Quarry,
    /// Takes what is already there rather than raising it. Cheap, needs no
    /// improved land, and — unlike every other building here — can exhaust
    /// what it lives on.
    HuntingPost,
    /// Fells trees where there is forest and sells the wood. Like a hunting post it
    /// lives on a stock that it can use up, so how it is worked (what is cut, and what
    /// is planted back) decides whether the forest is still there in a generation.
    LumberCamp,
    /// Masons, carts, scaffolding and the men who know where to put them.
    /// Produces construction labour, which unlike every other good in the game
    /// pools per state rather than nationally — a works yard in Indiana builds
    /// nothing in Ohio.
    PublicWorks,
    /// Crushes a crop and runs the oil off. The first building in the game that
    /// makes something rather than gathering it, and so the first limited by
    /// its supply rather than by the ground it stands on.
    OilPress,
    /// Teaches. Set to one of the three upper levels of schooling the way a
    /// field is set to a crop, and moves people up a level a week at a time.
    School,
    /// Reduces an ore to its metal. Nothing is gathered here: the ore comes in,
    /// a great deal of fuel is burned against it, and the metal goes out. The
    /// first specialisation is aluminium, which no furnace could make until
    /// electricity was cheap enough to put through a bath of molten cryolite.
    Smelter,
    /// Burns something to turn a turbine: coal, oil, gas, or wood if there is
    /// nothing else. What it burns is what it is set to, and each fuel gives a
    /// different amount of electricity for a unit of it.
    FossilPowerPlant,
    /// Makes electricity from the ground, the water, the sun or the wind, and
    /// consumes nothing but labour. Geothermal is the exception that needs
    /// somewhere to be: it works a heat source under the province, the way a mine
    /// works an orebody.
    RenewablePowerPlant,
    /// Splits atoms for heat. A very little fuel makes a very great deal of
    /// electricity, and what it is fuelled with is what it is set to.
    NuclearPowerPlant,
    /// Joins a province to its neighbours in a grid. It makes nothing and sells
    /// nothing: what it has is a number of units of electricity a week that can pass
    /// through its province, going out or coming in, and a few people to run it.
    Substation,
    /// One section of a pipeline; its building subtype is which pipeline (`crate::pipeline`).
    Pipeline,
    /// A stretch of one of the real canals, and the people who run it; its building subtype is ship or barge canal
    /// (`crate::canal`). It stands where the canal was dug and cannot be put up.
    Canal,
    /// Where ships are built: of wood, until iron and steam make hulls of metal. It sells ships to whoever
    /// wants one, which is chiefly the fishing fleets, the ports and, at the top of the scale, the very rich.
    DryDock,
    /// A quay on a coast, and the ships that keep it working. It sells nothing: what it makes is trade
    /// capacity, a number kept for the state it stands in (see `docs/trade-and-ports.md`).
    Port,
    /// Spins and weaves a fibre into cloth: wool, cotton, flax, silk or hemp, each a cloth of its own that the mill is
    /// set to, the way an oil press is set to an oil. Hand looms in a cottage and a power loom in a mill make the same
    /// cloth, and how it is made is the mill's way of working.
    TextileMill,
    /// Spins a fibre into the yarn, thread or twine that is woven or used as it is: the cotton, wool, flax, silk and
    /// hemp each have a yarn of their own that the mill is set to, as an oil press is set to an oil.
    SpinningMill,
    /// Grinds a grain or a root into flour: wheat flour, cornmeal, rice flour and the rest, each the mill's own
    /// specialisation. A quern in a kitchen and a roller mill in a city make the same flour, and how it is made is the
    /// mill's way of working.
    FlourMill,
    /// Bakes bread for the province it stands in, and the ones beside it: a brick oven, a baker and a few journeymen.
    /// Set to one kind of bread, leavened with yeast or with a sourdough starter, each its own good.
    Bakery,
    /// A bread factory: ovens a hundred feet long and wrapped loaves on lorries to every shop in the country. It needs
    /// a great deal of capital and the assembly line, and makes several times what a bakery does with the people.
    IndustrialBakery,
    /// Keeps the living things that make dough rise. Its building subtype says which: yeast, grown from barley in
    /// vats, or a sourdough starter, fed on flour and water. It was two buildings once, whose names a save may
    /// still hold.
    #[serde(alias = "YeastPlant", alias = "CultureHouse")]
    LeavenWorks,
    /// Saws the logs a lumber camp fells into lumber: boards and beams.
    Sawmill,
    /// Heavy industry on a great scale: a works whose building subtype says what it turns out, the first being a
    /// steel mill.
    IndustrialMill,
    /// Hives of bees, giving honey and beeswax. They take no ground from anything.
    Apiary,
    /// Makes candles: its building subtype says which wax.
    CandleMaker,
    /// Separates crude oil: its building subtype says which of its products it turns out.
    Refinery,
    /// Seals food in cans: its building subtype says what goes in them.
    Cannery,
    /// A farmhouse dairy: butter or a cheese, whichever it is set to.
    Creamery,
    /// The same on a factory's scale: the other building subtype of the creamery.
    FactoryCreamery,
    /// Turns crops into food: its building subtype says what it takes in, the first being the sugar mills.
    FoodWorks,
    /// Bakes and melts earth: its building subtype says what comes out of the fire, the first being a glass kiln.
    Kiln,
    /// Homes. Its building subtype is the kind of home (mobile homes to skyscrapers), and what it makes is
    /// *housing*, which stays in the province it stands in.
    Housing,
    /// Makes the parts vehicles are put together from: engines, tyres and batteries, one of them at a time.
    PartsWorks,
    /// Puts vehicles together from their parts: a motorcycle, a car, a lorry or one of their electric forms.
    VehiclePlant,
    /// Hauls goods over land from where they are made to where they are wanted. Its building subtype is what it
    /// hauls with, a semi-truck or a horse and cart. Nobody builds or demolishes one by hand: depots open and close
    /// as there is hauling to do (see `docs/logistics.md`).
    FreightDepot,
}

impl Building {
    /// The family this building is one way of being built in, if any.
    pub fn family(self) -> Option<Family> {
        match self {
            Building::SurfaceMine | Building::Mineshaft => Some(Family::Mine),
            Building::Bakery | Building::IndustrialBakery => Some(Family::Bakery),
            Building::Creamery | Building::FactoryCreamery => Some(Family::Creamery),
            _ => None,
        }
    }

    /// Which of its family's forms this is ("Open pit", "Industrial"), if it is in one.
    pub fn form_name(self) -> Option<String> {
        match self {
            Building::SurfaceMine => Some(tr!("building_form.open_pit")),
            Building::Mineshaft => Some(tr!("building_form.underground")),
            Building::Bakery => Some(tr!("building_form.neighbourhood")),
            Building::IndustrialBakery => Some(tr!("building_form.industrial")),
            Building::Creamery => Some(tr!("building_form.farmhouse")),
            Building::FactoryCreamery => Some(tr!("building_form.factory")),
            _ => None,
        }
    }

    /// Whether this building can be switched into another: itself (to another building subtype or product), or the
    /// other form of its family.
    pub fn can_become(self, other: Building) -> bool {
        self == other || (self.family().is_some() && self.family() == other.family())
    }

    pub fn key(self) -> &'static str {
        match self {
            Building::Field => "field",
            Building::Pasture => "pasture",
            Building::Fishery => "fishery",
            Building::SurfaceMine => "surface_mine",
            Building::Mineshaft => "mineshaft",
            Building::BoreWell => "bore_well",
            Building::OilWell => "oil_well",
            Building::Quarry => "quarry",
            Building::HuntingPost => "hunting_post",
            Building::LumberCamp => "lumber_camp",
            Building::OilPress => "oil_press",
            Building::PublicWorks => "public_works",
            Building::School => "school",
            Building::Smelter => "smelter",
            Building::FossilPowerPlant => "fossil_power_plant",
            Building::RenewablePowerPlant => "renewable_power_plant",
            Building::NuclearPowerPlant => "nuclear_power_plant",
            Building::Substation => "substation",
            Building::Pipeline => "pipeline",
            Building::Canal => "canal",
            Building::DryDock => "dry_dock",
            Building::Port => "port",
            Building::TextileMill => "textile_mill",
            Building::SpinningMill => "spinning_mill",
            Building::FlourMill => "flour_mill",
            Building::FoodWorks => "food_works",
            Building::Cannery => "cannery",
            Building::Creamery => "creamery",
            Building::FactoryCreamery => "factory_creamery",
            Building::Apiary => "apiary",
            Building::CandleMaker => "candle_maker",
            Building::Refinery => "refinery",
            Building::Bakery => "bakery",
            Building::IndustrialBakery => "industrial_bakery",
            Building::LeavenWorks => "leaven_works",
            Building::Sawmill => "sawmill",
            Building::IndustrialMill => "industrial_mill",
            Building::Kiln => "kiln",
            Building::Housing => "housing",
            Building::PartsWorks => "parts_works",
            Building::VehiclePlant => "vehicle_plant",
            Building::FreightDepot => "freight_depot",
        }
    }

    pub fn name(self) -> String {
        match self {
            Building::Field => tr!("building.field"),
            Building::Pasture => tr!("building.pasture"),
            Building::Fishery => tr!("building.fishery"),
            Building::SurfaceMine => tr!("building.surface_mine"),
            Building::Mineshaft => tr!("building.mineshaft"),
            Building::BoreWell => tr!("building.bore_well"),
            Building::OilWell => tr!("building.oil_well"),
            Building::Quarry => tr!("building.quarry"),
            Building::HuntingPost => tr!("building.hunting_post"),
            Building::LumberCamp => tr!("building.lumber_camp"),
            Building::OilPress => tr!("building.oil_press"),
            Building::PublicWorks => tr!("building.public_works"),
            Building::School => tr!("building.school"),
            Building::Smelter => tr!("building.smelter"),
            Building::FossilPowerPlant => tr!("building.fossil_power_plant"),
            Building::RenewablePowerPlant => tr!("building.renewable_power_plant"),
            Building::NuclearPowerPlant => tr!("building.nuclear_power_plant"),
            Building::Substation => tr!("building.substation"),
            Building::Pipeline => tr!("building.pipeline"),
            Building::Canal => tr!("building.canal"),
            Building::DryDock => tr!("building.dry_dock"),
            Building::Port => tr!("building.port"),
            Building::TextileMill => tr!("building.textile_mill"),
            Building::SpinningMill => tr!("building.spinning_mill"),
            Building::FlourMill => tr!("building.flour_mill"),
            Building::FoodWorks => tr!("building.food_works"),
            Building::Cannery => tr!("building.cannery"),
            Building::Creamery => tr!("building.creamery"),
            Building::FactoryCreamery => tr!("building.factory_creamery"),
            Building::Apiary => tr!("building.apiary"),
            Building::CandleMaker => tr!("building.candle_maker"),
            Building::Refinery => tr!("building.refinery"),
            Building::Bakery => tr!("building.bakery"),
            Building::IndustrialBakery => tr!("building.industrial_bakery"),
            Building::LeavenWorks => tr!("building.leaven_works"),
            Building::Sawmill => tr!("building.sawmill"),
            Building::IndustrialMill => tr!("building.industrial_mill"),
            Building::Kiln => tr!("building.kiln"),
            Building::Housing => tr!("building.housing"),
            Building::PartsWorks => tr!("building.parts_works"),
            Building::VehiclePlant => tr!("building.vehicle_plant"),
            Building::FreightDepot => tr!("building.freight_depot"),
        }
    }

    /// The building a key in the economy tables names.
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text.trim() {
            "field" => Building::Field,
            "pasture" => Building::Pasture,
            "fishery" => Building::Fishery,
            "surface_mine" => Building::SurfaceMine,
            "mineshaft" => Building::Mineshaft,
            "bore_well" => Building::BoreWell,
            "oil_well" => Building::OilWell,
            "quarry" => Building::Quarry,
            "hunting_post" => Building::HuntingPost,
            "lumber_camp" => Building::LumberCamp,
            "oil_press" => Building::OilPress,
            "public_works" => Building::PublicWorks,
            "school" => Building::School,
            "smelter" => Building::Smelter,
            "fossil_power_plant" => Building::FossilPowerPlant,
            "renewable_power_plant" => Building::RenewablePowerPlant,
            "nuclear_power_plant" => Building::NuclearPowerPlant,
            "substation" => Building::Substation,
            "pipeline" => Building::Pipeline,
            "canal" => Building::Canal,
            "dry_dock" => Building::DryDock,
            "port" => Building::Port,
            "textile_mill" => Building::TextileMill,
            "spinning_mill" => Building::SpinningMill,
            "flour_mill" => Building::FlourMill,
            "food_works" => Building::FoodWorks,
            "cannery" => Building::Cannery,
            "creamery" => Building::Creamery,
            "factory_creamery" => Building::FactoryCreamery,
            "apiary" => Building::Apiary,
            "candle_maker" => Building::CandleMaker,
            "refinery" => Building::Refinery,
            "bakery" => Building::Bakery,
            "industrial_bakery" => Building::IndustrialBakery,
            "leaven_works" => Building::LeavenWorks,
            "sawmill" => Building::Sawmill,
            "industrial_mill" => Building::IndustrialMill,
            "kiln" => Building::Kiln,
            "housing" => Building::Housing,
            "parts_works" => Building::PartsWorks,
            "vehicle_plant" => Building::VehiclePlant,
            "freight_depot" => Building::FreightDepot,
            _ => return None,
        })
    }

    /// What this building competes for.
    ///
    /// The whole difference between the two halves of the economy: a field is
    /// limited by how much land the state has, a mine by whether the ground
    /// holds anything worth digging.
    pub fn draws_on(self) -> Resource {
        match self {
            Building::Field | Building::Pasture => Resource::ProductiveLand,
            Building::Fishery => Resource::MarineSpace,
            Building::Port => Resource::Harbour,
            Building::HuntingPost => Resource::Wilderness,
            Building::Apiary => Resource::Forage,
            Building::LumberCamp => Resource::Forest,
            Building::OilPress
            | Building::PublicWorks
            | Building::School
            | Building::Smelter
            | Building::FossilPowerPlant
            | Building::RenewablePowerPlant
            | Building::NuclearPowerPlant
            | Building::Substation
            | Building::Pipeline
            | Building::Canal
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
            | Building::Housing
            | Building::PartsWorks
            | Building::VehiclePlant
            | Building::FreightDepot
            | Building::DryDock => Resource::Inputs,
            Building::SurfaceMine
            | Building::Mineshaft
            | Building::BoreWell
            | Building::OilWell
            | Building::Quarry => Resource::Deposit,
        }
    }

    /// Every building, for iteration and for validating a file.
    pub const ALL: [Building; 42] = [
        Building::Field,
        Building::Pasture,
        Building::Fishery,
        Building::SurfaceMine,
        Building::Mineshaft,
        Building::BoreWell,
        Building::OilWell,
        Building::Quarry,
        Building::HuntingPost,
        Building::LumberCamp,
        Building::OilPress,
        Building::PublicWorks,
        Building::School,
        Building::Smelter,
        Building::FossilPowerPlant,
        Building::RenewablePowerPlant,
        Building::NuclearPowerPlant,
        Building::Substation,
        Building::Pipeline,
        Building::Canal,
        Building::DryDock,
        Building::Port,
        Building::TextileMill,
        Building::SpinningMill,
        Building::FlourMill,
        Building::FoodWorks,
        Building::Cannery,
        Building::Creamery,
        Building::FactoryCreamery,
        Building::Apiary,
        Building::CandleMaker,
        Building::Refinery,
        Building::Bakery,
        Building::IndustrialBakery,
        Building::LeavenWorks,
        Building::Sawmill,
        Building::IndustrialMill,
        Building::Kiln,
        Building::Housing,
        Building::PartsWorks,
        Building::VehiclePlant,
        Building::FreightDepot,
    ];

    /// How much of a whole building this one is: the buildings that stand on a slot of farmland, game or forest
    /// are a quarter of what they were, because the slots are a quarter the size. They employ and make a quarter
    /// as much (`buildings.csv` has the jobs), and a province has four times as many of them.
    pub fn slot_share(self) -> f32 {
        match self {
            Building::Field
            | Building::Pasture
            | Building::HuntingPost
            | Building::LumberCamp
            | Building::Apiary => 0.25,
            _ => 1.0,
        }
    }

    /// How much a building makes, and uses to make it, against [`OUTPUT_PER_BUILDING`]. A field or a pasture takes
    /// a quarter of the land a pool once held ([`Building::slot_share`]) but makes what a whole one did: at a quarter
    /// the world grew a fifth of the food it needed.
    pub fn output_share(self) -> f32 {
        match self {
            Building::Field | Building::Pasture => 1.0,
            other => other.slot_share(),
        }
    }

    /// Whether this building lives on a stock that can be used up and grows back: the
    /// game a hunting post takes, the trees a lumber camp fells.
    pub fn renews(self) -> bool {
        matches!(self, Building::HuntingPost | Building::LumberCamp)
    }

    /// Whether this building can get at a deposit that lies this way. Only the two
    /// mines mind: a surface mine cannot follow a seam down and a shaft is not how
    /// anyone works an outcrop. Wells and quarries work what they work.
    pub fn reaches(self, access: Access) -> bool {
        match self {
            Building::SurfaceMine => access != Access::Underground,
            Building::Mineshaft => access != Access::Surface,
            _ => true,
        }
    }

    /// Whether this building works something fixed under the province: an
    /// orebody, a seam, or a heat source. Most of the kinds that do draw on
    /// deposits; a renewable power plant does so only when it is set to
    /// geothermal, which is why the question is asked of the building and the
    /// good together by [`Good::is_deposit`].
    pub fn works_deposits(self) -> bool {
        self.draws_on() == Resource::Deposit || self == Building::RenewablePowerPlant
    }
}

/// How a deposit can be got at: from the surface, from underground, or either.
///
/// An orebody is not a quantity of ore alone. Rossing is an open pit and
/// Shinkolobwe is a shaft, and nothing about the ore says which: it is where the
/// ore lies. A deposit that can be reached only one way can only be worked by the
/// building that works it that way.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Access {
    /// Either, which is what every deposit was before this was written down.
    #[default]
    Either,
    /// Lies at or near the surface: an open pit, a placer, a bog.
    Surface,
    /// Lies deep: a seam or a vein to be followed down.
    Underground,
}

impl Access {
    /// Reads the word a data file uses. Blank, or anything unrecognised, is either.
    pub fn parse(text: &str) -> Self {
        match text.trim() {
            "surface" => Access::Surface,
            "underground" => Access::Underground,
            _ => Access::Either,
        }
    }

    /// The word a data file uses, blank for either.
    pub fn key(self) -> &'static str {
        match self {
            Access::Either => "",
            Access::Surface => "surface",
            Access::Underground => "underground",
        }
    }
}

/// The category of a good that is a heat source in the ground rather than a thing
/// to be carried away: a geothermal field. It is placed on the map like an
/// orebody and worked by a power plant like a mine, which is what makes it the
/// one resource that a building which draws on its inputs still cannot build
/// anywhere it likes.
pub const HEAT_CATEGORY: &str = "heat";

/// The one good that does not go into the national market. It is made and used
/// where it is, and may only be moved along a grid of substations.
pub const ELECTRICITY: &str = "electricity";
/// The good homes make. Like electricity it is made and used in one province.
pub const HOUSING: &str = "housing";
/// Goods that only name what a house is built as (mobile homes, skyscrapers).
const DWELLING_CATEGORY: &str = "dwelling";
/// Marked milk from the home of a protected cheese: made by the herds there, taken only by its creameries, and
/// neither eaten nor sold abroad.
const MARK_CATEGORY: &str = "mark";
/// Goods that only name a building subtype by what it takes in (a cane sugar mill, soy candles).
const WORKS_CATEGORY: &str = "works";

/// What a substation is set to: the one thing it does.
pub const TRANSMISSION: &str = "power_transmission";

/// What a port makes. Not a good anyone buys: a number kept for each state, the way money is kept for a country.
pub const TRADE_CAPACITY: &str = "trade_capacity";

/// The axis of ways of working that says which ships a fishery or a port uses.
pub const VESSEL_AXIS: &str = "vessel";

/// The category of goods that are only a number kept somewhere (trade capacity).
/// How much trade capacity a port makes in a week when it is worked the plain way: the goods that twenty ordinary
/// buildings turn out in a week. The ways of working multiply it (a motor ship six times).
pub const TRADE_CAPACITY_PER_PORT: f32 = 20.0;
pub const TRADE_CATEGORY: &str = "trade";
/// The category of hauling over land and of what a freight depot hauls with: never carried between countries.
pub const FREIGHT_CATEGORY: &str = "transport";
/// The key of the hauling a country's freight depots do.
pub const FREIGHT: &str = "freight";

/// One extractable good.
#[derive(Debug, Clone, PartialEq)]
pub struct Good {
    pub id: GoodId,
    pub key: String,
    pub name: String,
    pub category: String,
    pub description: String,
    /// First year this good exists in the world at all, or `None` for one that
    /// has always been there.
    pub from_year: Option<i32>,
    /// Last year this good exists in the world at all, or `None` for one that
    /// still does.
    ///
    /// This is for species the world lost *before* anyone could play them out:
    /// the moa was gone by about 1440 and the dodo by 1662, so a start date in
    /// 1836 must not offer either, while a start date in 1400 should. It is
    /// deliberately *not* set for a species whose extinction falls inside the
    /// playable era — the great auk in 1852, the passenger pigeon in 1914 —
    /// because those are exactly the ones the hunting post is meant to be able
    /// to cause, or to prevent.
    pub until_year: Option<i32>,
    /// Every way this good can be extracted, and how well each one does.
    pub methods: Vec<Method>,
    /// What eating a unit of it delivers, for a good that is eaten at all.
    pub food: Option<Food>,
}

/// One of the four things energy comes packaged in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Nutrient {
    Carbs,
    Protein,
    Fats,
    Fibre,
}

impl Nutrient {
    /// In the order a diet is built: the bulk of it first, so that what the bulk
    /// brings along counts towards what is still needed.
    pub const ALL: [Nutrient; 4] = [
        Nutrient::Carbs,
        Nutrient::Protein,
        Nutrient::Fats,
        Nutrient::Fibre,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn key(self) -> &'static str {
        match self {
            Nutrient::Carbs => "carbs",
            Nutrient::Protein => "protein",
            Nutrient::Fats => "fats",
            Nutrient::Fibre => "fibre",
        }
    }

    pub fn name(self) -> String {
        match self {
            Nutrient::Carbs => tr!("nutrient.carbs"),
            Nutrient::Protein => tr!("nutrient.protein"),
            Nutrient::Fats => tr!("nutrient.fats"),
            Nutrient::Fibre => tr!("nutrient.fibre"),
        }
    }
}

/// What a unit of a good delivers when it is eaten.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Food {
    /// Food points per unit: energy on a plain scale, wheat being 10.
    pub calories: f32,
    /// What those points are made of, as fractions that add to one, indexed by
    /// [`Nutrient::index`].
    pub share: [f32; 4],
}

impl Food {
    /// Food points of one nutrient in one unit of the good.
    pub fn points(&self, nutrient: Nutrient) -> f32 {
        self.calories * self.share[nutrient.index()]
    }
}

/// What a population asks of what it eats.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Diet {
    /// Food points each person needs per week.
    pub calories_per_capita: f32,
    /// The share of that energy a population tries to buy as each nutrient.
    pub target: [f32; 4],
    /// The share of what was eaten each nutrient must be, below which the diet is
    /// deficient.
    pub minimum: [f32; 4],
}

impl Good {
    /// Whether this good is in the world in the given year.
    pub fn exists_in(&self, year: i32) -> bool {
        self.from_year.is_none_or(|first| year >= first)
            && self.until_year.is_none_or(|last| year <= last)
    }

    /// The yield this building gets, or `None` if it cannot extract this good.
    pub fn yield_from(&self, building: Building) -> Option<f32> {
        self.methods
            .iter()
            .find(|method| method.building == building)
            .map(|method| method.yield_fraction)
    }

    /// Whether this good is ever bought and sold. Some goods only name what a
    /// building is set to: a school is set to a level of education and a power
    /// plant to a fuel or a force of nature, and nothing is carried to market.
    pub fn is_traded(&self) -> bool {
        !matches!(
            self.category.as_str(),
            "education"
                | "power"
                | "renewable"
                | DWELLING_CATEGORY
                | WORKS_CATEGORY
                | MARK_CATEGORY
                | HEAT_CATEGORY
                | TRADE_CATEGORY
                | FREIGHT_CATEGORY
        )
    }

    /// The technology this building needs before it may be set to this good, if
    /// it needs one.
    pub fn method_requires(&self, building: Building) -> Option<&str> {
        self.methods
            .iter()
            .find(|method| method.building == building)
            .and_then(|method| method.requires.as_deref())
    }

    /// Whether this good comes from a deposit rather than from open space.
    pub fn is_deposit(&self) -> bool {
        self.category == HEAT_CATEGORY
            || self
                .methods
                .iter()
                .any(|method| method.building.draws_on() == Resource::Deposit)
    }
}

/// How far through school a person is. Four levels in order; everyone is at one.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub enum Level {
    #[default]
    Uneducated,
    HighSchool,
    College,
    University,
}

impl Level {
    pub const ALL: [Level; 4] = [
        Level::Uneducated,
        Level::HighSchool,
        Level::College,
        Level::University,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn key(self) -> &'static str {
        match self {
            Level::Uneducated => "uneducated",
            Level::HighSchool => "high_school",
            Level::College => "college",
            Level::University => "university",
        }
    }

    pub fn name(self) -> String {
        match self {
            Level::Uneducated => tr!("education.uneducated"),
            Level::HighSchool => tr!("education.high_school"),
            Level::College => tr!("education.college"),
            Level::University => tr!("education.university"),
        }
    }

    /// The level a person must be at to be taught this one.
    pub fn below(self) -> Option<Level> {
        match self {
            Level::Uneducated => None,
            Level::HighSchool => Some(Level::Uneducated),
            Level::College => Some(Level::HighSchool),
            Level::University => Some(Level::College),
        }
    }
}

/// How one level above uneducated is taught.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Schooling {
    /// The good a school is set to to teach it. A school's specification is a
    /// good, the way a mine's is; nothing is ever sold, but the good is what
    /// names the variant.
    pub good: GoodId,
    /// Years a student spends in it. A twelfth of a twelve-year school's students
    /// graduate each year.
    pub years: f32,
    /// Students one school of this kind has places for.
    pub seats: f32,
    /// Teachers one school of this kind needs to teach every one of its seats.
    pub teachers: f32,
    /// The share of the people at the level below who always try for this one.
    pub seeking: f32,
    /// The share of a province's people that must be at the level below before a
    /// province with no graduates of this level may open a school for it.
    pub prerequisite: f32,
}

/// The ladder of schooling.
#[derive(Debug, Clone, PartialEq)]
pub struct Education {
    /// Indexed by [`Level::index`]; `None` for uneducated, which is taught by
    /// nothing.
    pub levels: [Option<Schooling>; 4],
    /// Share of the population at each level when a campaign starts.
    pub start_share: [f32; 4],
}

impl Education {
    /// The level a school set to this good teaches.
    pub fn level_of(&self, good: GoodId) -> Option<Level> {
        Level::ALL
            .into_iter()
            .find(|level| self.levels[level.index()].is_some_and(|school| school.good == good))
    }
}

/// Units one building produces in a week before its yield and outputs are applied.
/// A building specialised to a good makes this times the good's yield.
pub const OUTPUT_PER_BUILDING: f32 = 1.0;

/// What has to be true of a province for a homestead there to sell a good.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Local {
    /// One of these crops is farmable there.
    Crop(Vec<String>),
    /// One of these animals is kept there.
    Animal(Vec<String>),
    /// One of these wild animals is in range there.
    Game(Vec<String>),
    /// There is water to fish.
    Marine,
}

/// A good a jobless self-sufficient person sells, and where.
#[derive(Debug, Clone, PartialEq)]
pub struct HomesteadGood {
    pub good: GoodId,
    /// This good's share of a homestead's surplus among the goods local where it
    /// stands.
    pub weight: f32,
    /// What one person working the building that makes it makes of it in a week:
    /// the building's output divided by everyone who works and manages it.
    pub per_worker: f32,
    pub local: Local,
}

/// Self-sufficient people, and the births and deaths that keep a province going.
#[derive(Debug, Clone, PartialEq)]
pub struct Homestead {
    /// The share of a province who are self-sufficient at the start, in good times.
    pub start_share: f32,
    /// The share of children born to parents with jobs who are self-sufficient.
    pub child_share: f32,
    /// What a homestead brings in besides its food, as a multiple of subsistence.
    pub cash: f32,
    /// How readily a jobless self-sufficient person leaves, against a reliant one.
    pub leave_factor: f32,
    /// Births a year as a share of the people who have jobs or are self-sufficient.
    pub birth_rate: f32,
    /// What share of that a reliant person with no job has.
    pub reliant_idle_birth: f32,
    /// The share of reliant people with no job who leave each year for work abroad.
    pub reliant_exit: f32,
    /// Deaths a year as a share of everybody.
    pub death_rate: f32,
    /// How far above its first population a province's may grow, as a multiple.
    pub growth_ceiling: f32,
    /// How much a person on a homestead sells in a week, as a share of what one
    /// person in a building makes.
    pub productivity: f32,
    /// What a jobless self-sufficient person may sell.
    pub goods: Vec<HomesteadGood>,
}

/// How fast people move between provinces.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Migration {
    /// The share of the stranded jobless who set out each week.
    pub jobs: f32,
    /// The share of those with no school for what they want who set out each week.
    pub schools: f32,
    /// The most of a province's people who may leave it in a week, for any reason.
    pub max_departure: f32,
}

/// What schooling one kind of job asks of its workers.
#[derive(Debug, Clone, PartialEq)]
pub struct JobLevel {
    pub building: Building,
    /// The good the building is set to, or any.
    pub good: Option<GoodId>,
    /// A technology the country must have, or none.
    pub tech: Option<String>,
    pub level: Level,
}

impl Level {
    /// The level a workplace's managers should be: one above its workers, and
    /// university's own for university.
    pub fn managed_by(self) -> Level {
        match self {
            Level::Uneducated => Level::HighSchool,
            Level::HighSchool => Level::College,
            Level::College | Level::University => Level::University,
        }
    }
}

/// One rung of the income ladder.
#[derive(Debug, Clone, PartialEq)]
pub struct IncomeTier {
    pub name: String,
    /// Income divided by the median at which this tier begins.
    pub min_ratio: f32,
    /// The share of income set aside before anything is spent.
    pub savings: f32,
}

/// How people are paid, and how that places them.
#[derive(Debug, Clone, PartialEq)]
pub struct Income {
    /// The fraction of a building's value added that goes to its workers.
    pub wage_share: f32,
    /// What a week of one job adds to the price of what it makes, GSC.
    pub job_value: f32,
    /// What a week of a building adds to the price of what it makes, as a share of what it cost to build.
    pub capital_return: f32,
    /// What a person with no job lives on, GSC per week.
    pub subsistence: f32,
    /// Units of housing each person needs a week. Homesteaders build their own.
    pub housing_per_capita: f32,
    /// The most of its jobs a profitable building fills in a week, as a fraction
    /// of them. Hiring is not instant: a works that has been shut for a year
    /// takes a few weeks to be back at full strength.
    pub hiring_rate: f32,
    /// The most of its jobs an unprofitable building lets go in a week.
    pub firing_rate: f32,
    /// How readily workers leave for a better-paid job: the share of a
    /// workplace's workers who move each week for every 100% the better job
    /// pays more. One per cent more is a trickle; a job that pays double is a
    /// stampede, up to `max_quit`.
    pub mobility: f32,
    /// The most of a workplace's workers who leave it for better jobs in a week.
    pub max_quit: f32,
    /// What a teacher is paid, as a multiple of subsistence. Schools are public:
    /// they are not paid out of what they sell.
    pub teacher_pay: f32,
    /// How much a teacher who is not of the level above counts for, against one
    /// who is: 0.5 means two of them teach as well as one.
    pub unqualified_teaching: f32,
    /// What a manager is paid, as a multiple of subsistence.
    pub manager_pay: f32,
    /// How much a manager from the workers' own level counts for, against one a
    /// level above.
    pub unqualified_managing: f32,
    /// The share of its output a building still makes with no manager at all.
    pub unmanaged_output: f32,
    /// Lowest first. The middle one is the tier at the median.
    pub tiers: Vec<IncomeTier>,
}

impl Income {
    /// The tier, counting from one, that an income reaches against a median.
    pub fn tier_of(&self, income: f32, median: f32) -> u8 {
        if median <= 0.0 {
            return self.middle();
        }
        let ratio = income / median;
        let mut tier = 1;
        for (index, step) in self.tiers.iter().enumerate() {
            if ratio >= step.min_ratio {
                tier = index as u8 + 1;
            }
        }
        tier
    }

    /// The share of a workplace's workers who leave it in a week for a job that
    /// pays `gap` better, as a fraction of what they are paid now: 0.01 for one
    /// per cent, 1.0 for double.
    pub fn quit_rate(&self, gap: f32) -> f32 {
        (self.mobility * gap).clamp(0.0, self.max_quit)
    }

    /// The tier at the median.
    pub fn middle(&self) -> u8 {
        (self.tiers.len() / 2) as u8 + 1
    }

    /// A tier by its number, counting from one.
    pub fn tier(&self, tier: u8) -> &IncomeTier {
        let index = usize::from(tier.max(1) - 1).min(self.tiers.len() - 1);
        &self.tiers[index]
    }
}

/// One thing a population wants, and everything that will satisfy it.
#[derive(Debug, Clone, PartialEq)]
pub struct Need {
    pub key: String,
    /// Units consumed per person per week.
    pub per_capita: f32,
    /// Everything that answers this need. Demand splits across them in inverse
    /// proportion to price, which is the whole substitution mechanic: when
    /// venison doubles, the demand moves rather than paying double.
    pub goods: Vec<GoodId>,
    /// Goods that stop answering this need once a country has the technology
    /// named: the lamp goes out when the electric light comes in.
    pub obsolete: Vec<(GoodId, String)>,
    /// Electricity per person per week that meets this need instead of all of its
    /// goods, wherever electricity is supplied to the people. A province that is
    /// lit buys no lamp oil.
    pub electric: Option<f32>,
    /// The lowest income tier (1 to 9) whose people want this at all: the very rich buy yachts, and nobody else does.
    /// Zero for everybody.
    pub min_tier: u8,
    /// The technology a country needs before its people want this: nobody wants a steel yacht before there is one.
    pub requires: Option<String>,
}

/// One thing a specialised building produces.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Output {
    pub good: GoodId,
    /// Per unit of the building's own yield.
    pub amount: f32,
}

/// One good made from another.
#[derive(Debug, Clone, PartialEq)]
pub struct Recipe {
    /// Marked milk taken beside the input, in the same amount: a protected cheese's (`protected.csv`).
    pub mark: Option<GoodId>,
    pub building: Building,
    pub output: GoodId,
    pub input: GoodId,
    /// Output per unit of input.
    pub per_unit: f32,
    pub requires: Option<String>,
    /// Fuel burned to make it, on top of the input: how much of the good there
    /// is for each unit of output. Aluminium eats more energy than it does ore,
    /// which is why it is made where power is cheap and not where bauxite is.
    pub energy: Option<(GoodId, f32)>,
    /// The other fuels it may be burned with, besides the one above: a way of working the building (a mode
    /// with a `fuel`) that swaps one for another, burning as much of it as gives the same heat.
    pub fuels: Vec<GoodId>,
    /// The other materials it is put together from, each with its output per unit: a car is its engine above and
    /// its tyres, battery, steel and glass here. Every further row of `recipes.csv` for the same thing made.
    pub also: Vec<(GoodId, f32)>,
}

/// One way of extracting one good.
#[derive(Debug, Clone, PartialEq)]
pub struct Method {
    pub building: Building,
    /// Output relative to this good's best method, which is 1.0 by definition.
    pub yield_fraction: f32,
    /// Key of the technology this method waits on, if any.
    ///
    /// Held as a key rather than a resolved id because the catalogue is loaded
    /// without the tech tree and has no way to look one up. Whoever asks the
    /// question has both.
    pub requires: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum EconomyError {
    #[error("could not read `{path}`: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("could not parse `{path}`: {source}")]
    Csv {
        path: PathBuf,
        #[source]
        source: csv::Error,
    },
    #[error("`{path}` line {line}: {problem}")]
    Malformed {
        path: PathBuf,
        line: u64,
        problem: String,
    },
}

type Result<T> = std::result::Result<T, EconomyError>;

/// Every good, and how each is extracted.
#[derive(Debug, Clone, Default)]
pub struct Catalogue {
    goods: Vec<Good>,
    by_key: HashMap<String, GoodId>,
    /// The two goods that stay in their province, looked up once: they are asked after for every price.
    electricity: Option<GoodId>,
    housing: Option<GoodId>,
    /// What each building costs to put up, and to keep running for a year.
    costs: HashMap<Building, (crate::money::Money, crate::money::Money)>,
    /// Technology each building waits on, for those that wait on one.
    requires: HashMap<Building, String>,
    /// What `subtypes.csv` says of the building subtypes that cost or take something other than their building.
    subtypes: HashMap<(Building, GoodId), SubtypeRow>,
    /// The share of a subtype's price that a change of what a building makes costs, for the buildings where it is not
    /// [`CONVERSION_SHARE`] (a bakery changes its bread quickly).
    product_switch: HashMap<Building, f32>,
    /// What putting up a building takes besides money and labour, for the building or one subtype.
    materials: HashMap<(Building, Option<GoodId>), Vec<(GoodId, f32)>>,
    /// The cheeses that can only be made in one place, from its milk.
    protected: Vec<Protected>,
    car_makers: Vec<CarMaker>,
    /// The companies with names of their own (`companies.csv`).
    companies: Vec<crate::company::NamedCompany>,
    exchanges: Vec<crate::exchange::NamedExchange>,
    /// What each specialisation yields. Keyed on the source and, where a source
    /// yields different things from different buildings, on the building too.
    /// A source absent from this map yields itself.
    outputs: HashMap<(GoodId, Option<Building>), Vec<Output>>,
    /// Everything made from something else, in file order.
    recipes: Vec<Recipe>,
    /// What people consume, in file order.
    needs: Vec<Need>,
    /// What a body needs of what it eats, if the catalogue says. Without it the
    /// population eats from its `food` need, if it has one, like any other need.
    diet: Option<Diet>,
    /// How people are paid, if the catalogue says. Without it nobody has a
    /// budget and everybody buys everything they want.
    income: Option<Income>,
    /// How people move up the levels of schooling, if the catalogue says.
    education: Option<Education>,
    /// People one building of each kind employs.
    jobs: HashMap<Building, u32>,
    /// Managers one building of each kind needs.
    managers: HashMap<Building, u32>,
    /// What schooling each kind of job asks of its workers, in file order.
    job_levels: Vec<JobLevel>,
    /// How fast people move between provinces, if the catalogue says.
    migration: Option<Migration>,
    /// Births and deaths by age, if the catalogue says. See [`crate::vitals`].
    vitals: Option<crate::vitals::Vitals>,
    /// How people move between countries, if the catalogue says. See [`crate::immigration`].
    immigration: Option<crate::immigration::Settings>,
    /// The buildings a 2016 campaign begins with, province by province.
    start_industry: Vec<StartBuilding>,
    /// The world's tariff laws at the start of a 2016 game.
    statutes: crate::tariff::Statutes,
    /// Self-sufficient people and how a population grows, if the catalogue says.
    homestead: Option<Homestead>,
    /// What a substation can move, if this catalogue has power grids.
    grid: Option<PowerGrid>,
    /// What each pipeline subtype carries.
    pipelines: Vec<(GoodId, Vec<GoodId>)>,
    /// Ways of working buildings, in file order.
    modes: Vec<Mode>,
    /// What a unit of each fuel is worth, in units of coal.
    fuel_values: HashMap<GoodId, f32>,
    /// How fast a stock grows back each week, for a good or for a whole category of goods.
    regrowth: HashMap<String, f32>,
    /// Whether this is the expanded catalogue, where what a good is made from is a good of its own. See
    /// [`Catalogue::expanded`].
    expanded: bool,
    /// For each good that was split, what it became (the meat that became beef and pork).
    splits: std::collections::BTreeMap<GoodId, Vec<GoodId>>,
    /// What a good made from a source became: (meat, pigs) is pork.
    expansions: HashMap<(GoodId, GoodId), GoodId>,
    /// How much more or less than usual each country's workers and fields make ([`Catalogue::productivity`]), by
    /// country tag and, for a crop, the crop.
    productivity: HashMap<(String, Option<GoodId>), f32>,
    /// What a unit of each good is worth when as much is offered as wanted, by [`GoodId`]: see
    /// [`Catalogue::price_goods`].
    values: Vec<f32>,
    /// The goods that were split and have nothing left to be: they are in the catalogue so that every
    /// good keeps its place, but are not sold or wanted.
    hidden: std::collections::BTreeSet<GoodId>,
    /// Goods that are one good until goods are expanded: (olive oil, cooking oil). Until then the kind is
    /// only what a press is set to and is hidden; expanded, it is a good of its own and the product is hidden.
    kinds: Vec<(GoodId, GoodId)>,
}

/// A row of the table of buildings a 2016 campaign begins with: this many of this building, set to this
/// good and worked these ways, in the province with this colour on the map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartBuilding {
    /// The province, by its colour in `provinces.csv`.
    pub hex: String,
    pub building: Building,
    pub good: GoodId,
    pub count: u32,
    /// The ways of working, as mode keys, comma separated: blank is the plain way.
    pub modes: String,
}

/// A way of working a building.
///
/// A mode is not a specialisation. A mineshaft set to coal is a coal mine whichever
/// way it is worked; the mode says how: coal carried out in baskets, hauled in carts
/// on rails, wound up by steam, brought out by electric trains. Every kind of
/// building has a plain way of working it, which is the first listed and costs
/// nothing and is no better or worse than the building ever was, and a ladder of
/// better ways, each of which waits on a technology and does at least one of three
/// things: **more** (output goes up), **new** (something else comes out alongside) or
/// **fewer** (the same work takes fewer people). Most cost something to run, a good
/// the building has to be fed with as long as it works that way.
///
/// A mode belongs to a building and applies to every specialisation of it, or only to
/// one: gas drainage is a way of working a *coal* mineshaft, and in-situ leaching a way
/// of working a *uranium* surface mine.
#[derive(Debug, Clone, PartialEq)]
pub struct Mode {
    pub building: Building,
    /// The one good this mode is a way of working, or `None` for all of them.
    pub good: Option<GoodId>,
    pub key: String,
    pub name: String,
    /// Key of the technology a country needs to work a building this way.
    pub requires: Option<String>,
    /// What the building makes, as a multiple of what it makes the plain way. A
    /// processing building that makes more eats proportionally more of what it is
    /// made from.
    pub output: f32,
    /// How many people it takes, as a multiple of the plain way: both its workers
    /// and its managers.
    pub jobs: f32,
    /// Goods the building uses a week, for each building, however much it makes.
    pub inputs: Vec<(GoodId, f32)>,
    /// Goods it makes a week besides what it normally does, for each building.
    pub outputs: Vec<(GoodId, f32)>,
    pub description: String,
    /// Which choice this is a way of making. A building can have several independent
    /// ones (a lumber camp is worked with some kind of tool, and by some method of
    /// harvest), each with a plain way of its own and a ladder above it, and a mode is a
    /// choice on its axis alone. Blank for the building's one ordinary choice.
    pub axis: String,
    /// For a building on a stock that grows back: the share of what it takes that is
    /// put back, from none (take it all) to nearly all (take only what regrows).
    pub renewal: f32,
    /// For a smelter's fuel: the good it burns instead of the one its recipe names. How much it burns is
    /// worked out from how much heat the metal takes and what a unit of the fuel is worth (`fuels.csv`).
    pub fuel: Option<GoodId>,
    /// The most buildings in one province that may be worked this way, if there is a limit.
    pub limit: Option<u32>,
    /// What putting this way into one building costs, to be done as construction work before it is worked
    /// that way. Zero where there is nothing to build.
    pub build: crate::money::Money,
    /// What the building usually makes that it does not make worked this way: a stud kept for meat sells no horses.
    pub drops: Vec<GoodId>,
}

impl Mode {
    /// What this mode does, in a line: the part of it that is a change.
    pub fn summary(&self, catalogue: &Catalogue) -> String {
        let name = |good: GoodId| {
            catalogue
                .get(good)
                .map_or_else(|| "?".to_owned(), |good| good.name.to_lowercase())
        };
        let mut parts = Vec::new();
        if (self.output - 1.0).abs() > 0.005 {
            parts.push(format!("{:+.0}% output", (self.output - 1.0) * 100.0));
        }
        if (self.jobs - 1.0).abs() > 0.005 {
            parts.push(format!("{:+.0}% workers", (self.jobs - 1.0) * 100.0));
        }
        if self.renewal > 0.0 {
            parts.push(format!(
                "puts back {:.0}% of what it takes",
                self.renewal * 100.0
            ));
        }
        for &good in &self.drops {
            parts.push(format!("no {}", name(good)));
        }
        for &(good, amount) in &self.outputs {
            parts.push(format!("also makes {amount} {}", name(good)));
        }
        for &(good, amount) in &self.inputs {
            parts.push(format!("uses {amount} {}", name(good)));
        }
        if let Some(fuel) = self.fuel {
            parts.push(format!("burns {} for its heat", name(fuel)));
        }
        if parts.is_empty() {
            "the plain way".to_owned()
        } else {
            parts.join(", ")
        }
    }
}

/// How much a power grid can carry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PowerGrid {
    /// Units of electricity a week that one level of substation lets through its
    /// province, counting what comes in and what goes out together. A province with
    /// three levels can move three times as much, and a province that sends a unit
    /// on to the next sends it out and took it in, which is two units of this.
    pub per_level: f32,
}

impl Catalogue {
    pub fn goods(&self) -> &[Good] {
        &self.goods
    }

    pub fn len(&self) -> usize {
        self.goods.len()
    }

    pub fn is_empty(&self) -> bool {
        self.goods.is_empty()
    }

    pub fn get(&self, id: GoodId) -> Option<&Good> {
        self.goods.get(id.index())
    }

    pub fn by_key(&self, key: &str) -> Option<&Good> {
        self.by_key.get(key).and_then(|&id| self.get(id))
    }

    pub fn id_of(&self, key: &str) -> Option<GoodId> {
        self.by_key.get(key).copied()
    }

    /// Every good a building can be specialised to, in catalogue order.
    pub fn extractable_by(&self, building: Building) -> impl Iterator<Item = &Good> {
        self.goods
            .iter()
            .filter(move |good| good.yield_from(building).is_some())
    }

    /// What a building specialised to this source actually produces.
    ///
    /// Falls back to the source itself, which is the common case and the reason
    /// `outputs.csv` is short: a wheat field produces wheat, and writing four
    /// hundred identity rows would say nothing. Rows naming a building win over
    /// rows that name none, so a hunted elephant yields the ivory trade where a
    /// kept one yields almost none.
    /// Whether anything made of `source` is `good`: whether the sheep in a pasture, say, ever come out
    /// as meat, in any building.
    pub fn yields(&self, source: GoodId, good: GoodId) -> bool {
        self.expansion_of(good, source).is_some()
            || self.outputs.iter().any(|((from, _), outputs)| {
                *from == source && outputs.iter().any(|out| out.good == good)
            })
            // Or only when worked a certain way: a herd of horses gives meat where it is kept for it.
            || self.modes.iter().any(|mode| {
                mode.good == Some(source) && mode.outputs.iter().any(|&(made, _)| made == good)
            })
    }

    pub fn outputs_of(&self, source: GoodId, building: Building) -> Vec<Output> {
        if let Some(specific) = self.outputs.get(&(source, Some(building))) {
            return specific.clone();
        }
        if let Some(general) = self.outputs.get(&(source, None)) {
            return general.clone();
        }
        vec![Output {
            good: source,
            amount: 1.0,
        }]
    }

    /// What a population consumes each week.
    pub fn needs(&self) -> &[Need] {
        &self.needs
    }

    /// What a body asks of what it eats, if this catalogue has a diet.
    pub fn diet(&self) -> Option<&Diet> {
        self.diet.as_ref()
    }

    /// How people are paid and placed, if this catalogue has an income.
    pub fn income(&self) -> Option<&Income> {
        self.income.as_ref()
    }

    /// How people move up the levels of schooling, if this catalogue has any.
    pub fn education(&self) -> Option<&Education> {
        self.education.as_ref()
    }

    /// Self-sufficient people and how a population grows, if this catalogue has
    /// them.
    pub fn homestead(&self) -> Option<&Homestead> {
        self.homestead.as_ref()
    }

    /// Every way of working every building.
    pub fn modes(&self) -> &[Mode] {
        &self.modes
    }

    /// What a unit of a good is worth when as much of it is offered as is wanted: the price it settles at, which
    /// scarcity moves it from. [`EQUILIBRIUM_PRICE`](crate::market::EQUILIBRIUM_PRICE) for what nothing makes.
    pub fn base_value(&self, good: GoodId) -> f32 {
        self.values
            .get(good.index())
            .copied()
            .unwrap_or(crate::market::EQUILIBRIUM_PRICE)
    }

    /// Works out every good's base value. What is grown, dug, herded or fished is worth
    /// [`EQUILIBRIUM_PRICE`](crate::market::EQUILIBRIUM_PRICE), a building's week. What is made from other goods is
    /// worth what it takes to make, worked the plain way: what goes into the building, the pay of the people in it
    /// and a return on what it cost, over what comes out. A car is therefore worth more than its engine, tyres and
    /// steel, and iron more than its ore and coal, and making either pays when it is wanted as much as it is
    /// offered. A good made several ways takes the cheapest, and none is worth less than a raw one.
    pub(crate) fn price_goods(&mut self) {
        let count = self.goods.len();
        let usual = crate::market::EQUILIBRIUM_PRICE;
        self.values = vec![usual; count];
        let Some(income) = &self.income else {
            return;
        };
        let (job_value, capital_return) = (income.job_value, income.capital_return);

        // Whatever some building takes from the land, the water, a herd or the sky is raw: electricity is, since
        // a dam makes it from nothing that is bought.
        let mut raw = vec![false; count];
        // Every way of making something out of something: what a building pays besides its inputs, what goes in
        // and what comes out.
        struct Way {
            fixed: f32,
            inputs: Vec<(GoodId, f32)>,
            outputs: Vec<(GoodId, f32)>,
        }
        let mut ways = Vec::new();
        for good in &self.goods {
            for method in &good.methods {
                let building = method.building;
                if matches!(building, Building::School | Building::Substation) {
                    continue;
                }
                let working = self.working_modes(building, good.id, Some(""));
                let scale = OUTPUT_PER_BUILDING * building.output_share() * method.yield_fraction;
                let made = scale * working.iter().map(|mode| mode.output).product::<f32>();
                let mut outputs: Vec<(GoodId, f32)> = self
                    .outputs_of(good.id, building)
                    .iter()
                    .filter(|output| !working.iter().any(|mode| mode.drops.contains(&output.good)))
                    .map(|output| (output.good, output.amount * made))
                    .collect();
                let recipe = self.recipe_for(building, good.id);
                let mut inputs: Vec<(GoodId, f32)> = Vec::new();
                if let Some(recipe) = recipe {
                    inputs.push((recipe.input, made / recipe.per_unit.max(0.001)));
                    for &(input, per_unit) in &recipe.also {
                        inputs.push((input, made / per_unit.max(0.001)));
                    }
                    if let Some((fuel, per_unit)) = self.fuel_for(recipe, &working) {
                        inputs.push((fuel, made * per_unit));
                    }
                }
                for mode in &working {
                    for &(input, amount) in &mode.inputs {
                        inputs.push((input, amount * building.output_share()));
                    }
                    for &(output, amount) in &mode.outputs {
                        outputs.push((output, amount * building.output_share()));
                    }
                }
                if recipe.is_none() {
                    for &(output, _) in &outputs {
                        raw[output.index()] = true;
                    }
                    continue;
                }
                let jobs = self.jobs(building) as f32
                    * working.iter().map(|mode| mode.jobs).product::<f32>();
                let cost = self.subtype_cost(building, Some(good.id)).0 as f32;
                ways.push(Way {
                    fixed: jobs * job_value + cost * capital_return,
                    inputs,
                    outputs,
                });
            }
        }

        // What is made goes into other things made, so the sums are done over until they stop moving. Each starts
        // at a raw good's value, and a chain is only so long.
        for _ in 0..32 {
            let mut next: Vec<Option<f32>> = vec![None; count];
            for way in &ways {
                let cost = way.fixed
                    + way
                        .inputs
                        .iter()
                        .map(|&(input, amount)| self.values[input.index()] * amount)
                        .sum::<f32>();
                let made: f32 = way.outputs.iter().map(|(_, amount)| amount).sum();
                for &(good, amount) in &way.outputs {
                    if amount > 0.0 && made > 0.0 {
                        let slot = &mut next[good.index()];
                        let value = cost / made;
                        *slot = Some(slot.map_or(value, |best| best.min(value)));
                    }
                }
            }
            for (index, value) in next.into_iter().enumerate() {
                if let Some(value) = value.filter(|_| !raw[index]) {
                    self.values[index] = value.max(usual);
                }
            }
        }
        // A marked milk is worth what milk is.
        let marks: Vec<GoodId> = self.protected().iter().map(|row| row.mark).collect();
        if let Some(milk) = self.id_of("milk") {
            for mark in marks {
                self.values[mark.index()] = self.values[milk.index()];
            }
        }
        // What a way of working uses up is written as so much of a good worth the usual: a saw's iron is the same
        // money's worth whatever iron itself costs, so less of a dear good is got through. A port's ships are not
        // used up in that way: they are what it carries with.
        for mode in self
            .modes
            .iter_mut()
            .filter(|mode| mode.building != Building::Port)
        {
            for (good, amount) in &mut mode.inputs {
                *amount *= usual / self.values[good.index()];
            }
        }
    }

    /// The ways a building set to this good can be worked, plain way first: those
    /// that are for every good, and those that are for this one alone.
    pub fn modes_for(&self, building: Building, good: GoodId) -> Vec<&Mode> {
        self.modes
            .iter()
            .filter(|mode| mode.building == building && mode.good.is_none_or(|only| only == good))
            .filter(|mode| {
                // A fuel is a way of working only for what can burn it, and only where it is not what is
                // burned anyway.
                mode.fuel.is_none_or(|fuel| {
                    self.recipe_for(building, good).is_some_and(|recipe| {
                        recipe.fuels.contains(&fuel)
                            && recipe.energy.is_some_and(|(usual, _)| usual != fuel)
                    })
                })
            })
            .collect()
    }

    /// What a unit of a fuel is worth next to a unit of coal, if it is one that can be swapped for another.
    pub fn fuel_value(&self, fuel: GoodId) -> Option<f32> {
        self.fuel_values.get(&fuel).copied()
    }

    /// What a recipe burns when worked with these ways of working: the fuel, and how much of it for each unit
    /// made. A way that swaps the fuel burns as much of the other as gives the heat the usual fuel does.
    pub fn fuel_for(&self, recipe: &Recipe, working: &[&Mode]) -> Option<(GoodId, f32)> {
        let (usual, amount) = recipe.energy?;
        let Some(fuel) = working.iter().find_map(|mode| mode.fuel) else {
            return Some((usual, amount));
        };
        match (self.fuel_value(usual), self.fuel_value(fuel)) {
            (Some(was), Some(now)) if fuel != usual && now > 0.0 => {
                Some((fuel, amount * was / now))
            }
            _ => Some((usual, amount)),
        }
    }

    /// The ways a building set to this good can be worked, one list for each choice the
    /// building has (its axes), each plain way first.
    pub fn axes(&self, building: Building, good: GoodId) -> Vec<(String, Vec<&Mode>)> {
        let mut axes: Vec<(String, Vec<&Mode>)> = Vec::new();
        for mode in self.modes_for(building, good) {
            match axes.iter_mut().find(|(axis, _)| *axis == mode.axis) {
                Some((_, list)) => list.push(mode),
                None => axes.push((mode.axis.clone(), vec![mode])),
            }
        }
        axes
    }

    /// The ways a building set to this good is worked now: on each of its axes the one
    /// chosen, or the plain way of the axis where none was. `chosen` is the ledger's
    /// record, the keys of the ways picked, comma separated.
    pub fn working_modes(
        &self,
        building: Building,
        good: GoodId,
        chosen: Option<&str>,
    ) -> Vec<&Mode> {
        let picked: Vec<&str> = chosen
            .map(|keys| keys.split(',').map(str::trim).collect())
            .unwrap_or_default();
        self.axes(building, good)
            .into_iter()
            .filter_map(|(_, list)| {
                list.iter()
                    .copied()
                    .find(|mode| picked.contains(&mode.key.as_str()))
                    .or_else(|| list.first().copied())
            })
            .collect()
    }

    /// How fast the stock a good lives on grows back each week, if it grows back at all:
    /// the good's own figure, or its category's.
    pub fn regrowth(&self, good: GoodId) -> Option<f32> {
        let good = self.get(good)?;
        self.regrowth
            .get(&good.key)
            .or_else(|| self.regrowth.get(&good.category))
            .copied()
    }

    /// The plain way of working a building set to this good, if the building has
    /// any ways of working listed at all.
    pub fn default_mode(&self, building: Building, good: GoodId) -> Option<&Mode> {
        self.modes_for(building, good).into_iter().next()
    }

    /// What it costs one building set to `good` to put in the ways of `to` that it does not have in `from`.
    /// Both are mode keys, comma separated.
    pub fn install_cost(
        &self,
        building: Building,
        good: GoodId,
        from: &str,
        to: &str,
    ) -> crate::money::Money {
        let cost = to
            .split(',')
            .filter(|key| !key.is_empty() && !from.split(',').any(|have| have == *key))
            .filter_map(|key| self.mode(building, good, key))
            .map(|mode| mode.build.0)
            .sum();
        crate::money::Money(cost)
    }

    /// One way of working a building set to this good, by key.
    pub fn mode(&self, building: Building, good: GoodId, key: &str) -> Option<&Mode> {
        self.modes_for(building, good)
            .into_iter()
            .find(|mode| mode.key == key)
    }

    /// What a pipeline of this building subtype carries, or nothing for a good that is not one.
    pub fn pipeline_carries(&self, kind: GoodId) -> &[GoodId] {
        self.pipelines
            .iter()
            .find(|(pipeline, _)| *pipeline == kind)
            .map_or(&[], |(_, carries)| carries)
    }

    /// What a substation can move, if this catalogue has power grids.
    pub fn power_grid(&self) -> Option<PowerGrid> {
        self.grid
    }

    /// How fast people move between provinces, if this catalogue lets them.
    /// How people are born, grow old and die, if the catalogue says.
    pub fn vitals(&self) -> Option<&crate::vitals::Vitals> {
        self.vitals.as_ref()
    }

    /// The buildings a 2016 campaign begins with, province by province.
    pub fn start_industry(&self) -> &[StartBuilding] {
        &self.start_industry
    }

    /// The tariff laws a 2016 campaign begins with: each country's schedule, its sector rules, and the blocs.
    pub fn tariff_statutes(&self) -> &crate::tariff::Statutes {
        &self.statutes
    }

    /// How people move between countries, if the catalogue says.
    pub fn immigration(&self) -> Option<&crate::immigration::Settings> {
        self.immigration.as_ref()
    }

    pub fn migration(&self) -> Option<&Migration> {
        self.migration.as_ref()
    }

    /// Managers one of this building needs.
    pub fn managers(&self, building: Building) -> u32 {
        self.managers.get(&building).copied().unwrap_or(0)
    }

    /// The schooling a building's ordinary jobs ask of their workers, given what
    /// it is set to and what the country knows. Uneducated where nothing says.
    pub fn job_level(
        &self,
        building: Building,
        product: GoodId,
        has_technology: &dyn Fn(&str) -> bool,
    ) -> Level {
        self.job_levels
            .iter()
            .rev()
            .find(|row| {
                row.building == building
                    && row.good.is_none_or(|good| good == product)
                    && row.tech.as_deref().is_none_or(has_technology)
            })
            .map_or(Level::Uneducated, |row| row.level)
    }

    /// People one of this building employs.
    pub fn jobs(&self, building: Building) -> u32 {
        self.jobs.get(&building).copied().unwrap_or(0)
    }

    /// The electricity good, if the catalogue has one.
    pub fn electricity(&self) -> Option<GoodId> {
        self.electricity
    }

    /// The housing good, if the catalogue has one.
    pub fn housing(&self) -> Option<GoodId> {
        self.housing
    }

    /// Whether a good is made and used within one province and never carried or traded: electricity, which can
    /// only be wired, and housing, which stays where it stands.
    pub fn is_local(&self, good: GoodId) -> bool {
        self.electricity() == Some(good) || self.housing() == Some(good)
    }

    /// The number a port makes, if this catalogue has ports.
    pub fn trade_capacity(&self) -> Option<GoodId> {
        self.by_key.get(TRADE_CAPACITY).copied()
    }

    /// The hauling freight depots do, where the catalogue has any.
    pub fn freight(&self) -> Option<GoodId> {
        self.by_key.get(FREIGHT).copied()
    }

    /// Everything made from something else.
    pub fn recipes(&self) -> &[Recipe] {
        &self.recipes
    }

    /// What a building specialised to this output consumes, if anything.
    pub fn recipe_for(&self, building: Building, output: GoodId) -> Option<&Recipe> {
        self.recipes
            .iter()
            .find(|recipe| recipe.building == building && recipe.output == output)
    }

    /// Whether a good is one that households want only once somebody makes it: the flours, breads and cloths of the
    /// mills and bakeries. Nobody wants "bread" in a country with no bakery in the way they want grain, because
    /// there is none to want; if every one of these were counted as an option the moment the game began, the
    /// dozens of them nobody makes would take most of what a household spends and leave the grain unsold.
    pub fn is_made_to_order(&self, good: GoodId) -> bool {
        self.get(good)
            .is_some_and(|good| MADE_TO_ORDER.contains(&good.category.as_str()))
    }

    /// The technology a building waits on, if any. A country without it cannot
    /// build one and is not shown one.
    pub fn requires(&self, building: Building) -> Option<&str> {
        self.requires.get(&building).map(String::as_str)
    }

    /// What one of this building costs to put up.
    ///
    /// Zero for a building the price list omits, which lets a map with no
    /// costs file still be played rather than making every building
    /// unbuildable.
    pub fn cost(&self, building: Building) -> crate::money::Money {
        self.costs
            .get(&building)
            .map_or(crate::money::Money::ZERO, |(cost, _)| *cost)
    }

    /// What it costs to put up one building of this subtype (`good`), or the building's price if the subtype has
    /// none of its own.
    pub fn subtype_cost(&self, building: Building, good: Option<GoodId>) -> crate::money::Money {
        good.and_then(|good| self.subtypes.get(&(building, good)))
            .and_then(|row| row.cost)
            .unwrap_or_else(|| self.cost(building))
    }

    /// The construction labour it takes to put up one building of this subtype. By default it follows the price
    /// ([`crate::construction::WORK_PER_GSC`]).
    pub fn subtype_work(&self, building: Building, good: Option<GoodId>) -> f32 {
        good.and_then(|good| self.subtypes.get(&(building, good)))
            .and_then(|row| row.work)
            .unwrap_or_else(|| {
                self.subtype_cost(building, good).0 as f32 * crate::construction::WORK_PER_GSC
            })
    }

    /// The share of the new subtype's price and work that switching a `from` into a `to` takes.
    pub fn conversion_share(&self, from: Building, to: Building) -> f32 {
        if from == to {
            if let Some(share) = self.product_switch.get(&from) {
                return *share;
            }
        }
        CONVERSION_SHARE
    }

    /// The price of switching one `from` into one `to` of subtype `good`.
    pub fn conversion_cost(
        &self,
        from: Building,
        to: Building,
        good: GoodId,
    ) -> crate::money::Money {
        let full = self.subtype_cost(to, Some(good)).0 as f32;
        crate::money::Money((full * self.conversion_share(from, to)).round() as i64)
    }

    /// The construction labour it takes to switch one `from` into one `to` of subtype `good`.
    pub fn conversion_work(&self, from: Building, to: Building, good: GoodId) -> f32 {
        (self.subtype_work(to, Some(good)) * self.conversion_share(from, to)).max(1.0)
    }

    /// The materials putting up one building of this subtype takes, besides money and labour. A subtype with no
    /// bill of its own takes its building's; most ground-level buildings take none.
    pub fn materials(&self, building: Building, good: Option<GoodId>) -> &[(GoodId, f32)] {
        good.and_then(|good| self.materials.get(&(building, Some(good))))
            .or_else(|| self.materials.get(&(building, None)))
            .map_or(&[], Vec::as_slice)
    }

    /// The materials switching one `from` into one `to` of subtype `good` takes: the same share of the new
    /// subtype's bill as of its price.
    pub fn conversion_materials(
        &self,
        from: Building,
        to: Building,
        good: GoodId,
    ) -> Vec<(GoodId, f32)> {
        let share = self.conversion_share(from, to);
        self.materials(to, Some(good))
            .iter()
            .map(|&(material, amount)| (material, amount * share))
            .collect()
    }

    /// The cheeses that can only be made in one place.
    pub fn car_makers(&self) -> &[CarMaker] {
        &self.car_makers
    }

    /// Reads what each country's car industry made.
    fn read_companies(&mut self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let bad = |line: u64, problem: String| EconomyError::Malformed {
            path: path.to_owned(),
            line,
            problem,
        };
        let mut reader = csv_reader(path)?;
        for (index, record) in reader.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let key = field(&record, 0);
            if key.is_empty() {
                continue;
            }
            let english = field(&record, 1);
            if english.is_empty() || self.companies.iter().any(|company| company.key == key) {
                return Err(bad(
                    line,
                    format!("`{key}` needs a name, and a key of its own"),
                ));
            }
            let country = crate::country::CountryTag::new(field(&record, 2))
                .map_err(|_| bad(line, "that is not a country tag".to_owned()))?;
            let year = |column: usize| -> Result<Option<i32>> {
                let text = field(&record, column);
                if text.is_empty() {
                    return Ok(None);
                }
                text.parse()
                    .map(Some)
                    .map_err(|_| bad(line, format!("`{text}` is not a year")))
            };
            let sectors = field(&record, 5)
                .split_whitespace()
                .map(|key| {
                    crate::company::Sector::from_key(key)
                        .ok_or_else(|| bad(line, format!("`{key}` is not a line of business")))
                })
                .collect::<Result<Vec<_>>>()?;
            if sectors.is_empty() {
                return Err(bad(line, "a company needs a line of business".to_owned()));
            }
            self.companies.push(crate::company::NamedCompany {
                key: key.to_owned(),
                english: english.to_owned(),
                country,
                from: year(3)?,
                until: year(4)?,
                sectors,
            });
        }
        Ok(())
    }

    fn read_exchanges(&mut self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let bad = |line: u64, problem: String| EconomyError::Malformed {
            path: path.to_owned(),
            line,
            problem,
        };
        let mut reader = csv_reader(path)?;
        for (index, record) in reader.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let key = field(&record, 0);
            if key.is_empty() {
                continue;
            }
            let english = field(&record, 1);
            let state = field(&record, 2);
            if english.is_empty()
                || state.is_empty()
                || self.exchanges.iter().any(|exchange| exchange.key == key)
            {
                return Err(bad(
                    line,
                    format!("`{key}` needs a name, a state, and a key of its own"),
                ));
            }
            let from = field(&record, 3);
            let from = if from.is_empty() {
                None
            } else {
                Some(
                    from.parse()
                        .map_err(|_| bad(line, format!("`{from}` is not a year")))?,
                )
            };
            self.exchanges.push(crate::exchange::NamedExchange {
                key: key.to_owned(),
                english: english.to_owned(),
                state: state.to_owned(),
                from,
            });
        }
        Ok(())
    }

    /// The stock exchanges a campaign begins with, in the order of the file.
    pub fn named_exchanges(&self) -> &[crate::exchange::NamedExchange] {
        &self.exchanges
    }

    pub fn named_exchange(&self, key: &str) -> Option<&crate::exchange::NamedExchange> {
        self.exchanges.iter().find(|exchange| exchange.key == key)
    }

    /// The companies with names of their own, in the order of the file.
    pub fn named_companies(&self) -> &[crate::company::NamedCompany] {
        &self.companies
    }

    pub fn named_company(&self, key: &str) -> Option<&crate::company::NamedCompany> {
        self.companies.iter().find(|company| company.key == key)
    }

    fn read_car_makers(&mut self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let bad = |line: u64, problem: String| EconomyError::Malformed {
            path: path.to_owned(),
            line,
            problem,
        };
        let mut reader = csv_reader(path)?;
        for (index, record) in reader.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let country = field(&record, 0);
            if country.is_empty() {
                continue;
            }
            let key = field(&record, 1);
            let good = self
                .id_of(key)
                .filter(|&good| self.recipe_for(Building::VehiclePlant, good).is_some())
                .ok_or_else(|| bad(line, format!("`{key}` is not a vehicle a plant makes")))?;
            let raw = field(&record, 2);
            let thousands: f32 = raw
                .parse()
                .ok()
                .filter(|thousands| *thousands > 0.0)
                .ok_or_else(|| bad(line, format!("`{raw}` is not a number of vehicles")))?;
            let method = field(&record, 3);
            if self.mode(Building::VehiclePlant, good, method).is_none() {
                return Err(bad(line, format!("`{method}` is not a way of assembly")));
            }
            self.car_makers.push(CarMaker {
                country: country.to_owned(),
                good,
                thousands,
                method: method.to_owned(),
                areas: field(&record, 4)
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect(),
            });
        }
        Ok(())
    }

    pub fn protected(&self) -> &[Protected] {
        &self.protected
    }

    /// Where a good can only be made, if it is protected.
    pub fn protection(&self, good: GoodId) -> Option<&Protected> {
        self.protected.iter().find(|row| row.good == good)
    }

    /// Reads the protected cheeses, and has their recipes take the marked milk as well.
    fn read_protected(&mut self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let bad = |line: u64, problem: String| EconomyError::Malformed {
            path: path.to_owned(),
            line,
            problem,
        };
        for (index, record) in csv_reader(path)?.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            if field(&record, 0).is_empty() {
                continue;
            }
            let good = |column: usize| {
                let key = field(&record, column);
                self.by_key
                    .get(key)
                    .copied()
                    .ok_or_else(|| bad(line, format!("`{key}` is not a good")))
            };
            let row = Protected {
                good: good(0)?,
                mark: good(1)?,
                herd: good(2)?,
                areas: field(&record, 3)
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect(),
            };
            for recipe in self.recipes.iter_mut().filter(|r| r.output == row.good) {
                recipe.mark = Some(row.mark);
            }
            self.protected.push(row);
        }
        Ok(())
    }

    /// Reads the bills of materials.
    fn read_materials(&mut self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let bad = |line: u64, problem: String| EconomyError::Malformed {
            path: path.to_owned(),
            line,
            problem,
        };
        for (index, record) in csv_reader(path)?.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let key = field(&record, 0);
            if key.is_empty() {
                continue;
            }
            let Some(building) = Building::parse(key) else {
                return Err(bad(line, format!("`{key}` is not a building")));
            };
            let good = match field(&record, 1) {
                "" => None,
                key => Some(
                    *self
                        .by_key
                        .get(key)
                        .ok_or_else(|| bad(line, format!("`{key}` is not a good")))?,
                ),
            };
            let mut bill = Vec::new();
            for part in field(&record, 2).split_whitespace() {
                let (key, amount) = part
                    .split_once(':')
                    .ok_or_else(|| bad(line, format!("`{part}` is not `good:amount`")))?;
                let &material = self
                    .by_key
                    .get(key)
                    .ok_or_else(|| bad(line, format!("`{key}` is not a good")))?;
                let amount = amount
                    .parse::<f32>()
                    .ok()
                    .filter(|amount| amount.is_finite() && *amount > 0.0)
                    .ok_or_else(|| bad(line, format!("`{amount}` is not an amount above zero")))?;
                bill.push((material, amount));
            }
            self.materials.insert((building, good), bill);
        }
        Ok(())
    }

    /// What one of this building costs to run for a year. Not charged yet.
    pub fn upkeep(&self, building: Building) -> crate::money::Money {
        self.costs
            .get(&building)
            .map_or(crate::money::Money::ZERO, |(_, upkeep)| *upkeep)
    }

    /// Loads the catalogue from an assets directory.
    pub fn load(assets: &Path) -> Result<Self> {
        let directory = assets.join(ECONOMY_DIRECTORY);
        let mut catalogue = Self::read(
            &directory.join(GOODS_FILE),
            &directory.join(EXTRACTION_FILE),
        )?;
        catalogue.read_costs(&directory.join(BUILDINGS_FILE))?;
        catalogue.read_fuels(&directory.join(FUELS_FILE))?;
        catalogue.read_recipes(&directory.join(RECIPES_FILE))?;
        catalogue.read_protected(&directory.join(PROTECTED_FILE))?;
        catalogue.read_outputs(&directory.join(OUTPUTS_FILE))?;
        catalogue.read_needs(&directory.join(NEEDS_FILE))?;
        catalogue.read_nutrition(&directory.join(NUTRITION_FILE))?;
        catalogue.read_kinds(&directory.join(KINDS_FILE))?;
        catalogue.read_subtypes(&directory.join(SUBTYPES_FILE))?;
        catalogue.read_materials(&directory.join(MATERIALS_FILE))?;
        catalogue.read_diet(&directory.join(DIET_FILE))?;
        catalogue.read_education(&directory.join(EDUCATION_FILE))?;
        catalogue.read_jobs(&directory.join(JOBS_FILE))?;
        catalogue.read_migration(&directory.join(MIGRATION_FILE))?;
        catalogue.vitals = crate::vitals::Vitals::load(&directory)?;
        catalogue.immigration = crate::immigration::Settings::load(&directory)?;
        catalogue.read_homestead(
            &directory.join(SELF_SUFFICIENCY_FILE),
            &directory.join(HOMESTEAD_GOODS_FILE),
        )?;
        catalogue.read_income(&directory.join(INCOME_FILE), &directory.join(TIERS_FILE))?;
        catalogue.read_power_grid(&directory.join(POWER_GRID_FILE))?;
        catalogue.read_pipelines(&directory.join(PIPELINES_FILE))?;
        catalogue.read_modes(&directory.join(MODES_FILE))?;
        catalogue.read_car_makers(&directory.join(VEHICLE_PLANTS_FILE))?;
        catalogue.read_companies(&directory.join(COMPANIES_FILE))?;
        catalogue.read_exchanges(&directory.join(EXCHANGES_FILE))?;
        catalogue.read_stocks(&directory.join(STOCKS_FILE))?;
        catalogue.read_start_industry(&directory.join(START_INDUSTRY_FILE))?;
        catalogue.read_productivity(&directory.join(PRODUCTIVITY_FILE))?;
        catalogue.read_statutes(
            &directory.join(TARIFFS_FILE),
            &directory.join(TARIFF_SPECIALS_FILE),
            &directory.join(TRADE_BLOCS_FILE),
        )?;
        catalogue.check_everything_is_reachable(&directory.join(GOODS_FILE))?;
        catalogue.price_goods();
        Ok(catalogue)
    }

    /// Reads the world's tariff laws: every country's general rates, its rules for single goods, and the blocs. A
    /// row that names a good that does not exist, or a rate that is not a share of the price, is an error.
    fn read_statutes(&mut self, schedules: &Path, specials: &Path, blocs: &Path) -> Result<()> {
        use crate::country::CountryTag;
        use crate::tariff::{MANUFACTURED, Schedule, Special};
        let mut statutes = crate::tariff::Statutes::default();
        let tag_of = |path: &Path, line: u64, text: &str| -> Result<CountryTag> {
            CountryTag::new(text).map_err(|_| EconomyError::Malformed {
                path: path.to_owned(),
                line,
                problem: format!("`{text}` is not a country tag"),
            })
        };
        let percent = |path: &Path, line: u64, text: &str| -> Result<f32> {
            text.parse::<f32>()
                .ok()
                .filter(|value| value.is_finite() && (0.0..=1000.0).contains(value))
                .map(|value| value / 100.0)
                .ok_or_else(|| EconomyError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!("`{text}` is not a tariff in percent"),
                })
        };
        if schedules.exists() {
            let mut reader = csv_reader(schedules)?;
            for (index, record) in reader.records().enumerate() {
                let line = index as u64 + 2;
                let record = record.map_err(|source| EconomyError::Csv {
                    path: schedules.to_owned(),
                    source,
                })?;
                if field(&record, 0).is_empty() {
                    continue;
                }
                statutes.schedules.insert(
                    tag_of(schedules, line, field(&record, 0))?,
                    Schedule {
                        primary: percent(schedules, line, field(&record, 1))?,
                        manufactured: percent(schedules, line, field(&record, 2))?,
                    },
                );
            }
        }
        if specials.exists() {
            let mut reader = csv_reader(specials)?;
            for (index, record) in reader.records().enumerate() {
                let line = index as u64 + 2;
                let record = record.map_err(|source| EconomyError::Csv {
                    path: specials.to_owned(),
                    source,
                })?;
                if field(&record, 0).is_empty() {
                    continue;
                }
                let good =
                    self.id_of(field(&record, 1))
                        .ok_or_else(|| EconomyError::Malformed {
                            path: specials.to_owned(),
                            line,
                            problem: format!("`{}` is not a good", field(&record, 1)),
                        })?;
                statutes.specials.push(Special {
                    country: tag_of(specials, line, field(&record, 0))?,
                    good,
                    rate: percent(specials, line, field(&record, 2))?,
                });
            }
        }
        if blocs.exists() {
            let mut reader = csv_reader(blocs)?;
            for (index, record) in reader.records().enumerate() {
                let line = index as u64 + 2;
                let record = record.map_err(|source| EconomyError::Csv {
                    path: blocs.to_owned(),
                    source,
                })?;
                if field(&record, 0).is_empty() {
                    continue;
                }
                let mut members = Vec::new();
                for text in field(&record, 1).split_whitespace() {
                    members.push(tag_of(blocs, line, text)?);
                }
                statutes.blocs.push((field(&record, 0).to_owned(), members));
            }
        }
        // Every good is primary but the few manufactured ones (a small catalogue may have none of them).
        statutes.primary = self
            .goods
            .iter()
            .filter(|good| !MANUFACTURED.contains(&good.key.as_str()))
            .map(|good| good.id)
            .collect();
        statutes.primary.sort();
        self.statutes = statutes;
        Ok(())
    }

    /// Reads how much more or less than usual each country works. A row naming a good the game does not have
    /// is passed over: the file is built from the whole world's figures.
    fn read_productivity(&mut self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        for (index, record) in csv_reader(path)?.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let tag = field(&record, 0);
            if tag.is_empty() {
                continue;
            }
            let good = match field(&record, 1) {
                "" => None,
                key => match self.id_of(key) {
                    Some(good) => Some(good),
                    None => continue,
                },
            };
            let factor = field(&record, 2)
                .parse::<f32>()
                .ok()
                .filter(|factor| factor.is_finite() && *factor > 0.0)
                .ok_or_else(|| EconomyError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: "the factor is a number above zero".to_owned(),
                })?;
            self.productivity.insert((tag.to_owned(), good), factor);
        }
        Ok(())
    }

    /// What a week of a building of `country`'s makes, and takes in, against the usual: by the country's harvest
    /// per hectare for a crop in its fields, and by what its people make in a day's work for the rest. Works that
    /// make what nature and the machine decide (power plants, ports, canals, freight depots) and schools are the
    /// same everywhere. 1 for a country or crop with no figure.
    pub fn productivity(&self, country: &str, building: Building, good: GoodId) -> f32 {
        let good = match building {
            Building::Field => Some(good),
            Building::FossilPowerPlant
            | Building::RenewablePowerPlant
            | Building::NuclearPowerPlant
            | Building::Substation
            | Building::Pipeline
            | Building::School
            | Building::Port
            | Building::Canal
            | Building::FreightDepot => return 1.0,
            _ => None,
        };
        self.productivity
            .get(&(country.to_owned(), good))
            .copied()
            .unwrap_or(1.0)
    }

    /// Reads the buildings a 2016 campaign begins with, checking each against the goods and the ways
    /// of working: a row that names something that does not exist is an error, not a building nobody gets.
    fn read_start_industry(&mut self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let bad = |line: u64, problem: String| EconomyError::Malformed {
            path: path.to_owned(),
            line,
            problem,
        };
        let mut reader = csv_reader(path)?;
        for (index, record) in reader.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let hex = field(&record, 0);
            if hex.is_empty() {
                continue;
            }
            let building = Building::parse(field(&record, 1))
                .ok_or_else(|| bad(line, format!("`{}` is not a building", field(&record, 1))))?;
            let good = self
                .id_of(field(&record, 2))
                .ok_or_else(|| bad(line, format!("`{}` is not a good", field(&record, 2))))?;
            if self
                .get(good)
                .and_then(|good| good.yield_from(building))
                .is_none()
            {
                return Err(bad(
                    line,
                    format!("a {} cannot make {}", building.key(), field(&record, 2)),
                ));
            }
            let count: u32 = field(&record, 3)
                .parse()
                .ok()
                .filter(|count| *count > 0)
                .ok_or_else(|| bad(line, "the count is a whole number above zero".to_owned()))?;
            let modes = field(&record, 4);
            let mut keys: Vec<&str> = Vec::new();
            for key in modes
                .split(',')
                .map(str::trim)
                .filter(|key| !key.is_empty())
            {
                if self.mode(building, good, key).is_none() {
                    return Err(bad(
                        line,
                        format!("`{key}` is not a way of working a {}", building.key()),
                    ));
                }
                keys.push(key);
            }
            self.start_industry.push(StartBuilding {
                hex: hex.to_owned(),
                building,
                good,
                count,
                modes: keys.join(","),
            });
        }
        Ok(())
    }

    /// Reads the ways of working buildings.
    fn read_modes(&mut self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let bad = |line: u64, problem: String| EconomyError::Malformed {
            path: path.to_owned(),
            line,
            problem,
        };
        let mut reader = csv_reader(path)?;
        let mut seen: std::collections::HashSet<(Building, String)> = Default::default();
        let mut with_plain_way: std::collections::HashSet<(Building, String)> = Default::default();
        for (index, record) in reader.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let building_key = field(&record, 0);
            if building_key.is_empty() {
                continue;
            }
            let building = Building::parse(building_key)
                .ok_or_else(|| bad(line, format!("`{building_key}` is not a building")))?;
            let good = match field(&record, 1) {
                "" => None,
                key => {
                    let id = self
                        .by_key
                        .get(key)
                        .copied()
                        .ok_or_else(|| bad(line, format!("`{key}` is not a good")))?;
                    if self.goods[id.index()].yield_from(building).is_none() {
                        return Err(bad(
                            line,
                            format!("a {building_key} cannot be set to `{key}`"),
                        ));
                    }
                    Some(id)
                }
            };
            let key = field(&record, 2).to_owned();
            if key.is_empty() {
                return Err(bad(line, "a mode needs a key".to_owned()));
            }
            if !seen.insert((building, key.clone())) {
                return Err(bad(
                    line,
                    format!("`{key}` is already a way of working a {building_key}"),
                ));
            }
            let mode_id = format!(
                "mode.{}.{}.{}",
                crate::i18n::slug(field(&record, 0)),
                if field(&record, 1).is_empty() {
                    "all".to_owned()
                } else {
                    crate::i18n::slug(field(&record, 1))
                },
                crate::i18n::slug(field(&record, 2))
            );
            let name = crate::i18n::data(&format!("{mode_id}.name"), field(&record, 3));
            let requires = field(&record, 4);
            let requires = (!requires.is_empty()).then(|| requires.to_owned());
            let number = |column: usize, what: &str| -> Result<f32> {
                let raw = field(&record, column);
                let value: f32 = raw
                    .parse()
                    .map_err(|_| bad(line, format!("`{raw}` is not a number for {what}")))?;
                if value <= 0.0 {
                    return Err(bad(line, format!("{what} has to be above zero")));
                }
                Ok(value)
            };
            let output = number(5, "output")?;
            let jobs = number(6, "jobs")?;
            let axis = field(&record, 10).to_owned();
            let fuel = match field(&record, 12) {
                "" => None,
                key => {
                    let id = self
                        .by_key
                        .get(key)
                        .copied()
                        .filter(|id| self.fuel_values.contains_key(id))
                        .ok_or_else(|| bad(line, format!("`{key}` is not a fuel (`fuels.csv`)")))?;
                    Some(id)
                }
            };
            let renewal = match field(&record, 11) {
                "" => 0.0,
                raw => raw
                    .parse::<f32>()
                    .ok()
                    .filter(|share| (0.0..1.0).contains(share))
                    .ok_or_else(|| {
                        bad(line, format!("`{raw}` is not a share of what is put back"))
                    })?,
            };
            let amounts = |column: usize| -> Result<Vec<(GoodId, f32)>> {
                let mut list = Vec::new();
                for pair in field(&record, column).split_whitespace() {
                    let Some((name, amount)) = pair.split_once(':') else {
                        return Err(bad(line, format!("`{pair}` should be `good:amount`")));
                    };
                    let id = self
                        .by_key
                        .get(name)
                        .copied()
                        .ok_or_else(|| bad(line, format!("`{name}` is not a good")))?;
                    let amount: f32 = amount
                        .parse()
                        .ok()
                        .filter(|amount| *amount > 0.0)
                        .ok_or_else(|| bad(line, format!("`{pair}` has no sensible amount")))?;
                    list.push((id, amount));
                }
                Ok(list)
            };
            let build = match field(&record, 14) {
                "" => crate::money::Money::ZERO,
                raw => raw
                    .parse::<i64>()
                    .ok()
                    .filter(|price| *price > 0)
                    .map(crate::money::Money)
                    .ok_or_else(|| bad(line, format!("`{raw}` is not a price to build")))?,
            };
            let inputs = amounts(7)?;
            let outputs = amounts(8)?;
            let mut drops = Vec::new();
            for name in field(&record, 15).split_whitespace() {
                let id = self
                    .by_key
                    .get(name)
                    .copied()
                    .ok_or_else(|| bad(line, format!("`{name}` is not a good")))?;
                drops.push(id);
            }
            // The plain way comes first and is what a building was before there were ways of
            // working: it needs nothing, costs nothing and changes nothing. It is for every
            // good, unless the whole choice is one good's (what a herd of horses is kept for).
            if let Some(only) = self
                .modes
                .iter()
                .find(|mode| mode.building == building && mode.axis == axis)
                .and_then(|first| first.good)
                && good != Some(only)
            {
                return Err(bad(
                    line,
                    format!("the `{axis}` choice of a {building_key} is one good's alone"),
                ));
            }
            if with_plain_way.insert((building, axis.clone())) {
                let plain = requires.is_none()
                    && drops.is_empty()
                    && renewal == 0.0
                    && (output - 1.0).abs() < f32::EPSILON
                    && (jobs - 1.0).abs() < f32::EPSILON
                    // A way of working may use goods the building cannot work without (a fishery's boats).
                    && (inputs.is_empty() || axis == VESSEL_AXIS)
                    && outputs.is_empty()
                    && fuel.is_none()
                    && build == crate::money::Money::ZERO;
                if !plain {
                    return Err(bad(
                        line,
                        format!(
                            "the first way of working a {building_key} is the plain way: for \
                             every good, needing no technology, and changing nothing"
                        ),
                    ));
                }
            }
            self.modes.push(Mode {
                building,
                good,
                key,
                name,
                requires,
                output,
                jobs,
                inputs,
                outputs,
                description: crate::i18n::data(
                    &format!("{mode_id}.description"),
                    field(&record, 9),
                ),
                axis,
                renewal,
                fuel,
                limit: field(&record, 13).parse().ok().filter(|limit| *limit > 0),
                build,
                drops,
            });
        }
        Ok(())
    }

    /// Reads what a unit of each fuel is worth next to a unit of coal.
    fn read_fuels(&mut self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        for (index, record) in csv_reader(path)?.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let key = field(&record, 0);
            if key.is_empty() {
                continue;
            }
            let bad = |problem: String| EconomyError::Malformed {
                path: path.to_owned(),
                line,
                problem,
            };
            let good = self
                .by_key
                .get(key)
                .copied()
                .ok_or_else(|| bad(format!("`{key}` is not a good")))?;
            let raw = field(&record, 1);
            let value: f32 = raw
                .parse()
                .ok()
                .filter(|value| *value > 0.0)
                .ok_or_else(|| bad(format!("`{raw}` is not a value above zero")))?;
            self.fuel_values.insert(good, value);
        }
        Ok(())
    }

    /// Reads how fast each stock grows back.
    fn read_stocks(&mut self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let mut reader = csv_reader(path)?;
        for (index, record) in reader.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let key = field(&record, 0);
            if key.is_empty() {
                continue;
            }
            let raw = field(&record, 1);
            let rate: f32 = raw
                .parse()
                .ok()
                .filter(|rate| *rate > 0.0 && *rate < 1.0)
                .ok_or_else(|| EconomyError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!("`{raw}` is not a weekly rate of regrowth"),
                })?;
            let known =
                self.by_key.contains_key(key) || self.goods.iter().any(|good| good.category == key);
            if !known {
                return Err(EconomyError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!("`{key}` is neither a good nor a category of goods"),
                });
            }
            self.regrowth.insert(key.to_owned(), rate);
        }
        Ok(())
    }

    /// Reads what each pipeline carries.
    fn read_pipelines(&mut self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let mut reader = csv_reader(path)?;
        for (index, record) in reader.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let key = field(&record, 0);
            if key.is_empty() {
                continue;
            }
            let good = |key: &str| {
                self.id_of(key).ok_or_else(|| EconomyError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!("`{key}` is not a good"),
                })
            };
            let kind = good(key)?;
            let carries = field(&record, 1)
                .split_whitespace()
                .map(good)
                .collect::<Result<Vec<_>>>()?;
            self.pipelines.push((kind, carries));
        }
        Ok(())
    }

    /// Reads how much a substation can move.
    fn read_power_grid(&mut self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let mut reader = csv_reader(path)?;
        let mut per_level = None;
        for (index, record) in reader.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let key = field(&record, 0);
            if key.is_empty() {
                continue;
            }
            let raw = field(&record, 1);
            let value: f32 = raw.parse().map_err(|_| EconomyError::Malformed {
                path: path.to_owned(),
                line,
                problem: format!("`{raw}` is not a number"),
            })?;
            match key {
                "substation_capacity" if value > 0.0 => per_level = Some(value),
                "substation_capacity" => {
                    return Err(EconomyError::Malformed {
                        path: path.to_owned(),
                        line,
                        problem: "a substation that moves nothing is not a substation".to_owned(),
                    });
                }
                other => {
                    return Err(EconomyError::Malformed {
                        path: path.to_owned(),
                        line,
                        problem: format!("`{other}` is not a setting this file has"),
                    });
                }
            }
        }
        self.grid = per_level.map(|per_level| PowerGrid { per_level });
        Ok(())
    }

    /// Reads the price list.
    fn read_costs(&mut self, path: &Path) -> Result<()> {
        let mut reader = csv_reader(path)?;
        for (index, record) in reader.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let key = field(&record, 0);
            if key.is_empty() {
                continue;
            }
            let building = Building::parse(key).ok_or_else(|| EconomyError::Malformed {
                path: path.to_owned(),
                line,
                problem: format!("`{key}` is not a building"),
            })?;
            let money = |column: usize, what: &str| -> Result<crate::money::Money> {
                field(&record, column)
                    .parse()
                    .map(crate::money::Money)
                    .map_err(|_| EconomyError::Malformed {
                        path: path.to_owned(),
                        line,
                        problem: format!(
                            "{what} is not a whole number of {}",
                            crate::money::Money::CODE
                        ),
                    })
            };
            self.costs
                .insert(building, (money(1, "cost")?, money(2, "upkeep")?));
            let requires = field(&record, 3);
            if !requires.is_empty() {
                self.requires.insert(building, requires.to_owned());
            }
            let managers = field(&record, 5);
            if !managers.is_empty() {
                let managers = managers.parse().map_err(|_| EconomyError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!("`{managers}` is not a whole number of managers"),
                })?;
                self.managers.insert(building, managers);
            }
            let jobs = field(&record, 4);
            if !jobs.is_empty() {
                let jobs = jobs.parse().map_err(|_| EconomyError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!("`{jobs}` is not a whole number of jobs"),
                })?;
                self.jobs.insert(building, jobs);
            }
        }

        // A building with no price would be free, which is worse than an error:
        // it is the sort of thing that is only noticed once someone has built a
        // thousand of them.
        for building in Building::ALL {
            if !self.costs.contains_key(&building) {
                return Err(EconomyError::Malformed {
                    path: path.to_owned(),
                    line: 0,
                    problem: format!("`{}` has no price", building.key()),
                });
            }
        }
        Ok(())
    }

    /// Reads the recipes, and gives each output building a method for it.
    ///
    /// A recipe is a specialisation as much as a conversion: an Oil Press set to
    /// olive oil *is* an olive press. Registering the method here is what makes
    /// the press appear in the Building panel alongside everything else, rather
    /// than needing a second parallel path through the whole interface.
    fn read_recipes(&mut self, path: &Path) -> Result<()> {
        let mut reader = csv_reader(path)?;
        for (index, record) in reader.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let building_key = field(&record, 0);
            if building_key.is_empty() {
                continue;
            }
            let building =
                Building::parse(building_key).ok_or_else(|| EconomyError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!("`{building_key}` is not a building"),
                })?;
            let good = |column: usize| -> Result<GoodId> {
                let key = field(&record, column);
                self.by_key
                    .get(key)
                    .copied()
                    .ok_or_else(|| EconomyError::Malformed {
                        path: path.to_owned(),
                        line,
                        problem: format!("`{key}` is not a good"),
                    })
            };
            let output = good(1)?;
            let input = good(2)?;
            if output == input {
                return Err(EconomyError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: "a recipe that makes its own input is a perpetual motion machine"
                        .to_owned(),
                });
            }
            let raw = field(&record, 3);
            let per_unit: f32 = raw.parse().map_err(|_| EconomyError::Malformed {
                path: path.to_owned(),
                line,
                problem: format!("`{raw}` is not a number"),
            })?;
            if per_unit <= 0.0 {
                return Err(EconomyError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!(
                        "{per_unit} out per unit in; a recipe that makes nothing should be \
                         left out instead"
                    ),
                });
            }
            let requires = field(&record, 4);
            let requires = (!requires.is_empty()).then(|| requires.to_owned());
            let energy = match field(&record, 5) {
                "" => None,
                _ => {
                    let fuel = good(5)?;
                    if fuel == output || fuel == input {
                        return Err(EconomyError::Malformed {
                            path: path.to_owned(),
                            line,
                            problem: "the energy a recipe burns must be a third good".to_owned(),
                        });
                    }
                    let raw = field(&record, 6);
                    let amount: f32 = raw.parse().map_err(|_| EconomyError::Malformed {
                        path: path.to_owned(),
                        line,
                        problem: format!("`{raw}` is not a number of energy per unit"),
                    })?;
                    if amount <= 0.0 {
                        return Err(EconomyError::Malformed {
                            path: path.to_owned(),
                            line,
                            problem: "energy per unit must be above zero; leave the column \
                                      blank for a recipe that burns nothing"
                                .to_owned(),
                        });
                    }
                    Some((fuel, amount))
                }
            };

            let mut fuels = Vec::new();
            for key in field(&record, 7).split_whitespace() {
                let fuel =
                    self.by_key
                        .get(key)
                        .copied()
                        .ok_or_else(|| EconomyError::Malformed {
                            path: path.to_owned(),
                            line,
                            problem: format!("`{key}` is not a good"),
                        })?;
                if !self.fuel_values.contains_key(&fuel) || energy.is_none() {
                    return Err(EconomyError::Malformed {
                        path: path.to_owned(),
                        line,
                        problem: format!(
                            "`{key}` cannot stand in for the fuel: it needs a row in `fuels.csv`, \
                             and the recipe has to burn something"
                        ),
                    });
                }
                fuels.push(fuel);
            }

            // The specialisation, so a press lists like any other building.
            let methods = &mut self.goods[output.index()].methods;
            if !methods.iter().any(|method| method.building == building) {
                methods.push(Method {
                    building,
                    yield_fraction: 1.0,
                    requires: requires.clone(),
                });
            }
            if let Some(first) = self
                .recipes
                .iter_mut()
                .find(|recipe| recipe.building == building && recipe.output == output)
            {
                // Another of the materials the same thing is made from.
                if energy.is_some() || first.input == input || first.requires != requires {
                    return Err(EconomyError::Malformed {
                        path: path.to_owned(),
                        line,
                        problem:
                            "a further material of a recipe names a new good, the same technology \
                                  as the first row and no energy"
                                .to_owned(),
                    });
                }
                first.also.push((input, per_unit));
                continue;
            }
            self.recipes.push(Recipe {
                mark: None,
                also: Vec::new(),
                building,
                output,
                input,
                per_unit,
                requires,
                energy,
                fuels,
            });
        }
        Ok(())
    }

    /// Reads the goods that are kinds of another until goods are expanded. A kind is hidden in the
    /// ordinary catalogue: it names what a building is set to, and what it makes is the product.
    fn read_kinds(&mut self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let bad = |line: u64, problem: String| EconomyError::Malformed {
            path: path.to_owned(),
            line,
            problem,
        };
        for (index, record) in csv_reader(path)?.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let kind_key = field(&record, 0);
            if kind_key.is_empty() {
                continue;
            }
            let Some(&kind) = self.by_key.get(kind_key) else {
                return Err(bad(line, format!("`{kind_key}` is not a good")));
            };
            let product_key = field(&record, 1);
            let Some(&product) = self.by_key.get(product_key) else {
                return Err(bad(line, format!("`{product_key}` is not a good")));
            };
            if !self.yields(kind, product) {
                return Err(bad(
                    line,
                    format!("`{kind_key}` is not made into `{product_key}` in {OUTPUTS_FILE}"),
                ));
            }
            self.kinds.push((kind, product));
            self.hidden.insert(kind);
        }
        Ok(())
    }

    /// Reads `subtypes.csv`: what a building subtype costs and takes to build, and how cheaply a building changes
    /// what it makes.
    fn read_subtypes(&mut self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let bad = |line: u64, problem: String| EconomyError::Malformed {
            path: path.to_owned(),
            line,
            problem,
        };
        for (index, record) in csv_reader(path)?.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let key = field(&record, 0);
            if key.is_empty() {
                continue;
            }
            let Some(building) = Building::parse(key) else {
                return Err(bad(line, format!("`{key}` is not a building")));
            };
            let number = |raw: &str, what: &str| -> Result<Option<f32>> {
                if raw.is_empty() {
                    return Ok(None);
                }
                match raw.parse::<f32>() {
                    Ok(value) if value > 0.0 => Ok(Some(value)),
                    _ => Err(bad(line, format!("`{raw}` is not a {what} above zero"))),
                }
            };
            if let Some(share) = number(field(&record, 4), "share")? {
                self.product_switch.insert(building, share);
            }
            let good_key = field(&record, 1);
            if good_key.is_empty() {
                continue;
            }
            let Some(&good) = self.by_key.get(good_key) else {
                return Err(bad(line, format!("`{good_key}` is not a good")));
            };
            if self.goods[good.index()].yield_from(building).is_none() {
                return Err(bad(
                    line,
                    format!("a {key} does not make `{good_key}`, so it is not a subtype of it"),
                ));
            }
            let row = SubtypeRow {
                cost: number(field(&record, 2), "cost")?
                    .map(|cost| crate::money::Money(cost.round() as i64)),
                work: number(field(&record, 3), "work")?,
            };
            self.subtypes.insert((building, good), row);
        }
        Ok(())
    }

    /// Reads what each specialisation yields.
    fn read_outputs(&mut self, path: &Path) -> Result<()> {
        let mut reader = csv_reader(path)?;
        for (index, record) in reader.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let source_key = field(&record, 0).to_owned();
            if source_key.is_empty() {
                continue;
            }
            let lookup = |key: &str| -> Result<GoodId> {
                self.by_key
                    .get(key)
                    .copied()
                    .ok_or_else(|| EconomyError::Malformed {
                        path: path.to_owned(),
                        line,
                        problem: format!("`{key}` is not a good"),
                    })
            };
            let source = lookup(&source_key)?;
            let building_key = field(&record, 1);
            let building = if building_key.is_empty() {
                None
            } else {
                Some(
                    Building::parse(building_key).ok_or_else(|| EconomyError::Malformed {
                        path: path.to_owned(),
                        line,
                        problem: format!("`{building_key}` is not a building"),
                    })?,
                )
            };
            let good = lookup(field(&record, 2))?;
            let raw = field(&record, 3);
            let amount: f32 = raw.parse().map_err(|_| EconomyError::Malformed {
                path: path.to_owned(),
                line,
                problem: format!("`{raw}` is not a number"),
            })?;
            if amount <= 0.0 {
                return Err(EconomyError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!(
                        "`{source_key}` yields {amount}; an output of nothing should be \
                         left out instead"
                    ),
                });
            }
            self.outputs
                .entry((source, building))
                .or_default()
                .push(Output { good, amount });
        }
        Ok(())
    }

    /// Reads what a population consumes.
    fn read_needs(&mut self, path: &Path) -> Result<()> {
        let mut reader = csv_reader(path)?;
        for (index, record) in reader.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let key = field(&record, 0).to_owned();
            if key.is_empty() {
                continue;
            }
            let raw = field(&record, 1);
            let per_capita: f32 = raw.parse().map_err(|_| EconomyError::Malformed {
                path: path.to_owned(),
                line,
                problem: format!("`{raw}` is not a number"),
            })?;
            let mut goods = Vec::new();
            for name in field(&record, 2).split_whitespace() {
                let id = self
                    .by_key
                    .get(name)
                    .copied()
                    .ok_or_else(|| EconomyError::Malformed {
                        path: path.to_owned(),
                        line,
                        problem: format!("`{name}` is not a good"),
                    })?;
                goods.push(id);
            }
            if goods.is_empty() {
                return Err(EconomyError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!(
                        "`{key}` lists nothing that satisfies it, so it could never be met"
                    ),
                });
            }
            let mut obsolete = Vec::new();
            for pair in field(&record, 3).split_whitespace() {
                let Some((name, technology)) = pair.split_once('=') else {
                    return Err(EconomyError::Malformed {
                        path: path.to_owned(),
                        line,
                        problem: format!("`{pair}` should be `good=technology`"),
                    });
                };
                let id = self
                    .by_key
                    .get(name)
                    .copied()
                    .filter(|id| goods.contains(id))
                    .ok_or_else(|| EconomyError::Malformed {
                        path: path.to_owned(),
                        line,
                        problem: format!("`{name}` is not on this need, so it cannot leave it"),
                    })?;
                obsolete.push((id, technology.to_owned()));
            }
            let electric = match field(&record, 4) {
                "" => None,
                raw => {
                    let amount: f32 = raw.parse().map_err(|_| EconomyError::Malformed {
                        path: path.to_owned(),
                        line,
                        problem: format!("`{raw}` is not a number of electricity per person"),
                    })?;
                    if amount <= 0.0 || self.id_of(ELECTRICITY).is_none() {
                        return Err(EconomyError::Malformed {
                            path: path.to_owned(),
                            line,
                            problem: "electricity per person needs an amount above zero and an \
                                      `electricity` good"
                                .to_owned(),
                        });
                    }
                    Some(amount)
                }
            };
            let min_tier = match field(&record, 5) {
                "" => 0,
                raw => raw
                    .parse::<u8>()
                    .ok()
                    .filter(|tier| (1..=9).contains(tier))
                    .ok_or_else(|| EconomyError::Malformed {
                        path: path.to_owned(),
                        line,
                        problem: format!("`{raw}` is not an income tier from 1 to 9"),
                    })?,
            };
            let requires = Some(field(&record, 6))
                .filter(|key| !key.is_empty())
                .map(str::to_owned);
            self.needs.push(Need {
                key,
                per_capita,
                goods,
                obsolete,
                electric,
                min_tier,
                requires,
            });
        }
        Ok(())
    }

    /// Reads what each eaten good delivers. A missing file is a catalogue with no
    /// diet, which is what the older files and the small test catalogues are.
    fn read_nutrition(&mut self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let mut reader = csv_reader(path)?;
        for (index, record) in reader.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let key = field(&record, 0);
            if key.is_empty() {
                continue;
            }
            let id = self
                .by_key
                .get(key)
                .copied()
                .ok_or_else(|| EconomyError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!("`{key}` is not a good"),
                })?;
            let mut numbers = [0.0_f32; 5];
            for (slot, column) in numbers.iter_mut().zip(1..) {
                let raw = field(&record, column);
                *slot = raw.parse().map_err(|_| EconomyError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!("`{raw}` is not a number"),
                })?;
            }
            let [calories, protein, carbs, fats, fibre] = numbers;
            if calories <= 0.0 {
                return Err(EconomyError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!("`{key}` feeds nobody: it has no calories"),
                });
            }
            let total = protein + carbs + fats + fibre;
            if (total - 100.0).abs() > 1.0 {
                return Err(EconomyError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!("`{key}`'s nutrients add to {total}, not 100"),
                });
            }
            // Stored in the order of `Nutrient::ALL`.
            let share = [carbs / total, protein / total, fats / total, fibre / total];
            self.goods[id.index()].food = Some(Food { calories, share });
        }
        Ok(())
    }

    /// Reads what a body asks of what it eats.
    /// Reads self-sufficiency, growth, and what a homestead sells.
    fn read_homestead(&mut self, path: &Path, goods_path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let bad = |path: &Path, line: u64, problem: String| EconomyError::Malformed {
            path: path.to_owned(),
            line,
            problem,
        };
        let mut values: HashMap<String, f32> = HashMap::new();
        let mut reader = csv_reader(path)?;
        for (index, record) in reader.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let key = field(&record, 0);
            if key.is_empty() {
                continue;
            }
            let raw = field(&record, 1);
            let value: f32 = raw
                .parse()
                .map_err(|_| bad(path, line, format!("`{raw}` is not a number")))?;
            values.insert(key.to_owned(), value);
        }
        let mut get = |key: &str, share: bool| -> Result<f32> {
            let value = values
                .remove(key)
                .ok_or_else(|| bad(path, 0, format!("`{key}` is needed")))?;
            if value < 0.0 || (share && value > 1.0) {
                return Err(bad(path, 0, format!("`{key}` is out of range")));
            }
            Ok(value)
        };
        let start_share = get("start_share", true)?;
        let child_share = get("child_share", true)?;
        let cash = get("cash", false)?;
        let productivity = get("homestead_productivity", true)?;
        let leave_factor = get("leave_factor", true)?;
        let birth_rate = get("birth_rate", true)?;
        let reliant_idle_birth = get("reliant_idle_birth", true)?;
        let reliant_exit = get("reliant_exit", true)?;
        let death_rate = get("death_rate", true)?;
        let growth_ceiling = get("growth_ceiling", false)?;
        if let Some(extra) = values.keys().next() {
            return Err(bad(path, 0, format!("`{extra}` is not a setting")));
        }
        if growth_ceiling < 1.0 {
            return Err(bad(path, 0, "growth_ceiling is at least 1".to_owned()));
        }

        let mut goods = Vec::new();
        if goods_path.exists() {
            let mut reader = csv_reader(goods_path)?;
            for (index, record) in reader.records().enumerate() {
                let line = index as u64 + 2;
                let record = record.map_err(|source| EconomyError::Csv {
                    path: goods_path.to_owned(),
                    source,
                })?;
                let key = field(&record, 0);
                if key.is_empty() {
                    continue;
                }
                let good = self
                    .id_of(key)
                    .ok_or_else(|| bad(goods_path, line, format!("`{key}` is not a good")))?;
                let raw = field(&record, 1);
                let weight: f32 = raw
                    .parse()
                    .map_err(|_| bad(goods_path, line, format!("`{raw}` is not a number")))?;
                if weight <= 0.0 {
                    return Err(bad(goods_path, line, "a weight is above zero".to_owned()));
                }
                // A homestead sells what comes off the land it stands on, and
                // nothing else: never a luxury, never anything made or dug or
                // grown for trade.
                let entry = &self.goods[good.index()];
                const FORBIDDEN: &[&str] = &[
                    "metal",
                    "ore",
                    "mineral",
                    "stone",
                    "oil",
                    "oil_crop",
                    "ship",
                    "stimulant",
                    "flower",
                    "industrial",
                    "fuel",
                    "education",
                    "construction",
                    "material",
                    "dwelling",
                    "shelter",
                    "sweetener",
                    "works",
                    "mark",
                    "household",
                    "equipment",
                    "preserved",
                    "dairy",
                    "vehicle_part",
                    "vehicle",
                ];
                if FORBIDDEN.contains(&entry.category.as_str()) {
                    return Err(bad(
                        goods_path,
                        line,
                        format!(
                            "`{key}` is {} and advanced: a homestead sells only what grows or \
                             lives where it stands",
                            entry.category
                        ),
                    ));
                }
                if self
                    .needs
                    .iter()
                    .any(|need| need.key == "luxuries" && need.goods.contains(&good))
                {
                    return Err(bad(
                        goods_path,
                        line,
                        format!("`{key}` is a luxury, and a homestead sells none"),
                    ));
                }
                let from: Vec<String> = match field(&record, 3) {
                    "" => vec![key.to_owned()],
                    list => list.split_whitespace().map(str::to_owned).collect(),
                };
                let local = match field(&record, 2) {
                    "crop" => Local::Crop(from),
                    "animal" => Local::Animal(from),
                    "game" => Local::Game(from),
                    "marine" => Local::Marine,
                    other => {
                        return Err(bad(
                            goods_path,
                            line,
                            format!("`{other}` is not crop, animal, game or marine"),
                        ));
                    }
                };
                let per_worker = self.output_per_worker(good, &local).ok_or_else(|| {
                    bad(
                        goods_path,
                        line,
                        format!("no building here makes `{key}` the way `where` says"),
                    )
                })?;
                goods.push(HomesteadGood {
                    good,
                    weight,
                    per_worker,
                    local,
                });
            }
        }
        self.homestead = Some(Homestead {
            start_share,
            child_share,
            cash,
            leave_factor,
            birth_rate,
            reliant_idle_birth,
            reliant_exit,
            death_rate,
            growth_ceiling,
            productivity,
            goods,
        });
        Ok(())
    }

    /// What one person working the building that makes `good` makes of it in a
    /// week: the building's weekly output of it, divided by everyone who works in
    /// the building and manages it. `None` if the building cannot make it.
    fn output_per_worker(&self, good: GoodId, local: &Local) -> Option<f32> {
        let (building, amount) = match local {
            Local::Crop(_) => (
                Building::Field,
                self.goods[good.index()].yield_from(Building::Field)?,
            ),
            Local::Marine => (
                Building::Fishery,
                self.goods[good.index()].yield_from(Building::Fishery)?,
            ),
            Local::Game(_) => (
                Building::HuntingPost,
                self.goods[good.index()].yield_from(Building::HuntingPost)?,
            ),
            Local::Animal(sources) => {
                // The best a district's animals can do: the yield of the animal and
                // how much of this good it gives. Bees are kept in hives, not on a pasture.
                let mut best: Option<(Building, f32)> = None;
                for source in sources {
                    let Some(animal) = self.id_of(source) else {
                        continue;
                    };
                    let Some((building, yield_fraction)) = [Building::Pasture, Building::Apiary]
                        .into_iter()
                        .find_map(|building| {
                            let entry = &self.goods[animal.index()];
                            Some((building, entry.yield_from(building)?))
                        })
                    else {
                        continue;
                    };
                    let gives: f32 = self
                        .outputs_of(animal, building)
                        .into_iter()
                        .filter(|output| output.good == good)
                        .map(|output| output.amount)
                        .sum();
                    let amount = yield_fraction * gives;
                    if amount > 0.0 {
                        best = Some(match best {
                            Some((have, most)) if most >= amount => (have, most),
                            _ => (building, amount),
                        });
                    }
                }
                best?
            }
        };
        let people = self.jobs(building) + self.managers(building);
        if people == 0 {
            return None;
        }
        Some(OUTPUT_PER_BUILDING * building.slot_share() * amount / people as f32)
    }

    /// Reads how fast people move between provinces.
    fn read_migration(&mut self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let bad = |line: u64, problem: String| EconomyError::Malformed {
            path: path.to_owned(),
            line,
            problem,
        };
        let (mut jobs, mut schools, mut max_departure) = (None, None, None);
        let mut reader = csv_reader(path)?;
        for (index, record) in reader.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let key = field(&record, 0);
            if key.is_empty() {
                continue;
            }
            let raw = field(&record, 1);
            let value: f32 = raw
                .parse()
                .map_err(|_| bad(line, format!("`{raw}` is not a number")))?;
            if !(0.0..=1.0).contains(&value) {
                return Err(bad(line, format!("{key} is a share between 0 and 1")));
            }
            match key {
                "job_migration" => jobs = Some(value),
                "school_migration" => schools = Some(value),
                "max_departure" => max_departure = Some(value),
                other => return Err(bad(line, format!("`{other}` is not a setting"))),
            }
        }
        let (Some(jobs), Some(schools), Some(max_departure)) = (jobs, schools, max_departure)
        else {
            return Err(bad(
                0,
                "`job_migration`, `school_migration` and `max_departure` are all needed".to_owned(),
            ));
        };
        self.migration = Some(Migration {
            jobs,
            schools,
            max_departure,
        });
        Ok(())
    }

    /// Reads what education each kind of job asks for.
    fn read_jobs(&mut self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let bad = |line: u64, problem: String| EconomyError::Malformed {
            path: path.to_owned(),
            line,
            problem,
        };
        let mut reader = csv_reader(path)?;
        for (index, record) in reader.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let key = field(&record, 0);
            if key.is_empty() {
                continue;
            }
            let building = Building::parse(key)
                .ok_or_else(|| bad(line, format!("`{key}` is not a building")))?;
            let good = match field(&record, 1) {
                "" => None,
                good_key => Some(
                    self.id_of(good_key)
                        .ok_or_else(|| bad(line, format!("`{good_key}` is not a good")))?,
                ),
            };
            let tech = match field(&record, 2) {
                "" => None,
                tech => Some(tech.to_owned()),
            };
            let level_key = field(&record, 3);
            let level = Level::ALL
                .into_iter()
                .find(|level| level.key() == level_key)
                .ok_or_else(|| bad(line, format!("`{level_key}` is not a level of schooling")))?;
            self.job_levels.push(JobLevel {
                building,
                good,
                tech,
                level,
            });
        }
        Ok(())
    }

    /// Reads the ladder of schooling.
    fn read_education(&mut self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let bad = |line: u64, problem: String| EconomyError::Malformed {
            path: path.to_owned(),
            line,
            problem,
        };
        let mut levels: [Option<Schooling>; 4] = [None; 4];
        let mut start_share = [0.0_f32; 4];
        let mut seen = [false; 4];
        let mut reader = csv_reader(path)?;
        for (index, record) in reader.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let key = field(&record, 0);
            if key.is_empty() {
                continue;
            }
            let level = Level::ALL
                .into_iter()
                .find(|level| level.key() == key)
                .ok_or_else(|| bad(line, format!("`{key}` is not a level of schooling")))?;
            let number = |column: usize| -> Result<f32> {
                let raw = field(&record, column);
                raw.parse()
                    .map_err(|_| bad(line, format!("`{raw}` is not a number")))
            };
            start_share[level.index()] = number(8)?;
            seen[level.index()] = true;
            if level == Level::Uneducated {
                continue;
            }
            let good_key = field(&record, 2);
            let good = self
                .id_of(good_key)
                .ok_or_else(|| bad(line, format!("`{good_key}` is not a good")))?;
            let (years, seats, teachers) = (number(3)?, number(4)?, number(5)?);
            let (seeking, prerequisite) = (number(6)?, number(7)?);
            if years <= 0.0 || seats <= 0.0 || teachers <= 0.0 {
                return Err(bad(
                    line,
                    "years, seats and teachers must all be above 0".to_owned(),
                ));
            }
            if !(0.0..=1.0).contains(&seeking) || !(0.0..=1.0).contains(&prerequisite) {
                return Err(bad(
                    line,
                    "seeking and prerequisite are shares between 0 and 1".to_owned(),
                ));
            }
            levels[level.index()] = Some(Schooling {
                good,
                years,
                seats,
                teachers,
                seeking,
                prerequisite,
            });
        }
        if seen.iter().any(|seen| !seen) || (start_share.iter().sum::<f32>() - 1.0).abs() > 0.001 {
            return Err(bad(
                0,
                "all four levels are needed, and the start shares add to one".to_owned(),
            ));
        }
        self.education = Some(Education {
            levels,
            start_share,
        });
        Ok(())
    }

    /// Reads how people are paid and the tiers that places them in.
    fn read_income(&mut self, path: &Path, tiers_path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let bad = |path: &Path, line: u64, problem: String| EconomyError::Malformed {
            path: path.to_owned(),
            line,
            problem,
        };
        let mut wage_share = None;
        let mut job_value = 0.008;
        let mut capital_return = 0.01;
        let mut subsistence = None;
        let mut hiring_rate = 0.25;
        let mut firing_rate = 0.25;
        let mut mobility = 0.5;
        let mut max_quit = 0.5;
        let mut teacher_pay = 2.0;
        let mut unqualified_teaching = 0.5;
        let mut manager_pay = 3.0;
        let mut unqualified_managing = 0.5;
        let mut unmanaged_output = 0.25;
        let mut housing_per_capita = 0.0;
        let mut reader = csv_reader(path)?;
        for (index, record) in reader.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let key = field(&record, 0);
            if key.is_empty() {
                continue;
            }
            let raw = field(&record, 1);
            let value: f32 = raw
                .parse()
                .map_err(|_| bad(path, line, format!("`{raw}` is not a number")))?;
            match key {
                "wage_share" if (0.0..=1.0).contains(&value) => wage_share = Some(value),
                "wage_share" => return Err(bad(path, line, "wage_share is a fraction".to_owned())),
                "job_value" if value > 0.0 => job_value = value,
                "capital_return" if value >= 0.0 => capital_return = value,
                "subsistence" if value > 0.0 => subsistence = Some(value),
                "subsistence" => {
                    return Err(bad(path, line, "subsistence must be above zero".to_owned()));
                }
                "hiring_rate" if value > 0.0 && value <= 1.0 => hiring_rate = value,
                "firing_rate" if value > 0.0 && value <= 1.0 => firing_rate = value,
                "mobility" if value > 0.0 => mobility = value,
                "max_quit" if value > 0.0 && value <= 1.0 => max_quit = value,
                "teacher_pay" if value > 0.0 => teacher_pay = value,
                "unqualified_teaching" if value > 0.0 && value <= 1.0 => {
                    unqualified_teaching = value;
                }
                "manager_pay" if value > 0.0 => manager_pay = value,
                "unqualified_managing" if value > 0.0 && value <= 1.0 => {
                    unqualified_managing = value;
                }
                "unmanaged_output" if (0.0..1.0).contains(&value) => unmanaged_output = value,
                "housing_per_capita" if value >= 0.0 => housing_per_capita = value,
                "hiring_rate"
                | "firing_rate"
                | "mobility"
                | "max_quit"
                | "teacher_pay"
                | "unqualified_teaching"
                | "manager_pay"
                | "unqualified_managing"
                | "unmanaged_output"
                | "housing_per_capita" => {
                    return Err(bad(path, line, format!("{key} must be above 0")));
                }
                other => return Err(bad(path, line, format!("`{other}` is not a setting"))),
            }
        }
        let (Some(wage_share), Some(subsistence)) = (wage_share, subsistence) else {
            return Err(bad(
                path,
                0,
                "both `wage_share` and `subsistence` are needed".to_owned(),
            ));
        };

        let mut tiers: Vec<IncomeTier> = Vec::new();
        let mut reader = csv_reader(tiers_path)?;
        for (index, record) in reader.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: tiers_path.to_owned(),
                source,
            })?;
            if field(&record, 0).is_empty() {
                continue;
            }
            let number = |column: usize| -> Result<f32> {
                let raw = field(&record, column);
                raw.parse()
                    .map_err(|_| bad(tiers_path, line, format!("`{raw}` is not a number")))
            };
            let tier = IncomeTier {
                name: crate::i18n::data(
                    &format!("income_tier.{}.name", crate::i18n::slug(field(&record, 0))),
                    field(&record, 1),
                ),
                min_ratio: number(2)?,
                savings: number(3)?,
            };
            if field(&record, 0) != (tiers.len() + 1).to_string() {
                return Err(bad(
                    tiers_path,
                    line,
                    "tiers must be numbered 1, 2, 3…".to_owned(),
                ));
            }
            if let Some(last) = tiers.last()
                && tier.min_ratio <= last.min_ratio
            {
                return Err(bad(
                    tiers_path,
                    line,
                    "min_ratio must rise with the tier".to_owned(),
                ));
            }
            if !(0.0..=1.0).contains(&tier.savings) {
                return Err(bad(
                    tiers_path,
                    line,
                    "savings is a share between 0 and 1".to_owned(),
                ));
            }
            tiers.push(tier);
        }
        if tiers.len() % 2 == 0 || tiers.first().is_none_or(|first| first.min_ratio != 0.0) {
            return Err(bad(
                tiers_path,
                0,
                "an odd number of tiers is needed, the first starting at 0, so there is a middle"
                    .to_owned(),
            ));
        }
        self.income = Some(Income {
            wage_share,
            job_value,
            capital_return,
            subsistence,
            housing_per_capita,
            hiring_rate,
            firing_rate,
            mobility,
            max_quit,
            teacher_pay,
            unqualified_teaching,
            manager_pay,
            unqualified_managing,
            unmanaged_output,
            tiers,
        });
        Ok(())
    }

    fn read_diet(&mut self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let mut reader = csv_reader(path)?;
        let mut calories = None;
        let mut target = [0.0_f32; 4];
        let mut minimum = [0.0_f32; 4];
        let mut seen = [false; 4];
        for (index, record) in reader.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let key = field(&record, 0);
            if key.is_empty() {
                continue;
            }
            let number = |column: usize| -> Result<f32> {
                let raw = field(&record, column);
                raw.parse().map_err(|_| EconomyError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!("`{raw}` is not a number"),
                })
            };
            if key == "energy" {
                calories = Some(number(3)?);
                continue;
            }
            let Some(nutrient) = Nutrient::ALL.iter().find(|n| n.key() == key) else {
                return Err(EconomyError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!("`{key}` is neither `energy` nor a nutrient"),
                });
            };
            target[nutrient.index()] = number(1)?;
            minimum[nutrient.index()] = number(2)?;
            seen[nutrient.index()] = true;
            if minimum[nutrient.index()] > target[nutrient.index()] {
                return Err(EconomyError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!("`{key}` needs more than it aims for"),
                });
            }
        }
        let calories_per_capita =
            calories
                .filter(|c| *c > 0.0)
                .ok_or_else(|| EconomyError::Malformed {
                    path: path.to_owned(),
                    line: 0,
                    problem: "there is no `energy` row with a per_capita".to_owned(),
                })?;
        if seen.iter().any(|seen| !seen) || (target.iter().sum::<f32>() - 1.0).abs() > 0.01 {
            return Err(EconomyError::Malformed {
                path: path.to_owned(),
                line: 0,
                problem: "every nutrient needs a row, and the targets must add to 1".to_owned(),
            });
        }
        self.diet = Some(Diet {
            calories_per_capita,
            target,
            minimum,
        });
        Ok(())
    }

    /// Nothing in the catalogue may be unreachable.
    ///
    /// Before products existed, a good was reachable only by being extracted and
    /// the loader could simply demand a method. Now a good can also arrive as
    /// the output of something else — wool is never dug up — so the question is
    /// whether *any* path leads to it. A good with no path at all is content
    /// that can be read in the files and never seen in the game.
    fn check_everything_is_reachable(&self, path: &Path) -> Result<()> {
        let mut reachable: std::collections::HashSet<GoodId> = std::collections::HashSet::new();
        for good in &self.goods {
            if good.methods.is_empty() {
                continue;
            }
            // A good a building can be specialised to is reachable by that
            // alone, whatever it yields. Sheep are real even though a pasture
            // set to sheep hands you wool rather than sheep.
            reachable.insert(good.id);
            for building in good.methods.iter().map(|method| method.building) {
                for output in self.outputs_of(good.id, building) {
                    reachable.insert(output.good);
                }
            }
        }
        // A marked milk comes off the herds in the home of its cheese.
        reachable.extend(self.protected.iter().map(|row| row.mark));
        for recipe in &self.recipes {
            reachable.insert(recipe.output);
            // What a press set to olive oil makes is cooking oil, and that is reachable too.
            for output in self.outputs_of(recipe.output, recipe.building) {
                reachable.insert(output.good);
            }
        }

        let orphans: Vec<&str> = self
            .goods
            .iter()
            .filter(|good| !reachable.contains(&good.id))
            .map(|good| good.key.as_str())
            .collect();
        if !orphans.is_empty() {
            return Err(EconomyError::Malformed {
                path: path.to_owned(),
                line: 0,
                problem: format!(
                    "nothing produces these, so they could never appear in a game: {}",
                    orphans.join(", ")
                ),
            });
        }
        Ok(())
    }

    /// Reads and validates both files.
    pub fn read(goods_path: &Path, extraction_path: &Path) -> Result<Self> {
        let mut goods = read_goods(goods_path)?;
        let mut by_key = HashMap::with_capacity(goods.len());
        for good in &goods {
            by_key.insert(good.key.clone(), good.id);
        }

        for (line, good_key, building, yield_fraction, requires) in
            read_extraction(extraction_path)?
        {
            let Some(&id) = by_key.get(&good_key) else {
                return Err(EconomyError::Malformed {
                    path: extraction_path.to_owned(),
                    line,
                    problem: format!("`{good_key}` is not a good in {}", goods_path.display()),
                });
            };
            let methods = &mut goods[id.index()].methods;
            if methods.iter().any(|method| method.building == building) {
                return Err(EconomyError::Malformed {
                    path: extraction_path.to_owned(),
                    line,
                    problem: format!(
                        "`{good_key}` already has a {} row; one yield per method",
                        building.key()
                    ),
                });
            }
            methods.push(Method {
                building,
                yield_fraction,
                requires,
            });
        }

        validate(&goods, extraction_path)?;
        Ok(Self {
            goods,
            electricity: by_key.get(ELECTRICITY).copied(),
            housing: by_key.get(HOUSING).copied(),
            by_key,
            costs: HashMap::new(),
            requires: HashMap::new(),
            subtypes: HashMap::new(),
            product_switch: HashMap::new(),
            materials: HashMap::new(),
            protected: Vec::new(),
            car_makers: Vec::new(),
            companies: Vec::new(),
            exchanges: Vec::new(),
            outputs: HashMap::new(),
            recipes: Vec::new(),
            needs: Vec::new(),
            diet: None,
            income: None,
            education: None,
            jobs: HashMap::new(),
            managers: HashMap::new(),
            job_levels: Vec::new(),
            migration: None,
            vitals: None,
            immigration: None,
            start_industry: Vec::new(),
            statutes: crate::tariff::Statutes::default(),
            homestead: None,
            grid: None,
            pipelines: Vec::new(),
            modes: Vec::new(),
            regrowth: HashMap::new(),
            fuel_values: HashMap::new(),
            expanded: false,
            splits: std::collections::BTreeMap::new(),
            expansions: HashMap::new(),
            productivity: HashMap::new(),
            values: Vec::new(),
            hidden: std::collections::BTreeSet::new(),
            kinds: Vec::new(),
        })
    }
}

/// Checks the invariants that make the table mean what it says.
fn validate(goods: &[Good], path: &Path) -> Result<()> {
    for good in goods {
        // A good with no method used to be an error here, because being
        // extracted was the only way anything could exist. Products broke that:
        // wool is never dug up, and demanding a method for it would be
        // demanding a wool mine. The question — is this good reachable at all?
        // — is now asked once, after outputs and recipes are loaded too, by
        // `Catalogue::check_everything_is_reachable`.
        if good.methods.is_empty() {
            continue;
        }

        // Yields are relative to the good's own best method, so exactly one of
        // them has to *be* the best. Without this a good could quietly be
        // scaled to a fraction of itself everywhere.
        let best = good
            .methods
            .iter()
            .map(|method| method.yield_fraction)
            .fold(f32::MIN, f32::max);
        if (best - 1.0).abs() > f32::EPSILON {
            return Err(EconomyError::Malformed {
                path: path.to_owned(),
                line: 0,
                problem: format!(
                    "`{}` has no method at yield 1.0; its best is {best}",
                    good.key
                ),
            });
        }

        // Space and deposits are accounted differently, so a good drawn from
        // both would have to belong to two pools at once.
        let space = good.category != HEAT_CATEGORY
            && good
                .methods
                .iter()
                .any(|method| method.building.draws_on() != Resource::Deposit);
        let deposit = good.is_deposit();
        if space && deposit {
            return Err(EconomyError::Malformed {
                path: path.to_owned(),
                line: 0,
                problem: format!(
                    "`{}` is extracted both from open space and from a deposit",
                    good.key
                ),
            });
        }
    }
    Ok(())
}

fn read_goods(path: &Path) -> Result<Vec<Good>> {
    let mut reader = csv_reader(path)?;
    let mut goods = Vec::new();
    let mut seen: HashMap<String, u64> = HashMap::new();

    for (index, record) in reader.records().enumerate() {
        let line = index as u64 + 2;
        let record = record.map_err(|source| EconomyError::Csv {
            path: path.to_owned(),
            source,
        })?;
        let key = field(&record, 0).to_owned();
        if key.is_empty() {
            continue;
        }
        if let Some(first) = seen.insert(key.clone(), line) {
            return Err(EconomyError::Malformed {
                path: path.to_owned(),
                line,
                problem: format!("`{key}` is already defined on line {first}"),
            });
        }
        let year = |column: usize| -> Result<Option<i32>> {
            let raw = field(&record, column);
            if raw.is_empty() {
                return Ok(None);
            }
            raw.parse().map(Some).map_err(|_| EconomyError::Malformed {
                path: path.to_owned(),
                line,
                problem: format!("`{raw}` is not a year"),
            })
        };
        let (from_year, until_year) = (year(4)?, year(5)?);
        if let (Some(first), Some(last)) = (from_year, until_year)
            && last < first
        {
            return Err(EconomyError::Malformed {
                path: path.to_owned(),
                line,
                problem: format!("`{key}` ends in {last}, before it starts in {first}"),
            });
        }
        let text_id = format!("good.{}", crate::i18n::slug(&key));
        goods.push(Good {
            id: GoodId(goods.len() as u16),
            key,
            name: crate::i18n::data(&format!("{text_id}.name"), field(&record, 1)),
            category: field(&record, 2).to_owned(),
            description: crate::i18n::data(&format!("{text_id}.description"), field(&record, 3)),
            from_year,
            until_year,
            methods: Vec::new(),
            food: None,
        });
    }
    Ok(goods)
}

/// Reads the extraction rows as `(line, good, building, yield, requires)`.
#[allow(clippy::type_complexity)]
fn read_extraction(path: &Path) -> Result<Vec<(u64, String, Building, f32, Option<String>)>> {
    let mut reader = csv_reader(path)?;
    let mut rows = Vec::new();

    for (index, record) in reader.records().enumerate() {
        let line = index as u64 + 2;
        let record = record.map_err(|source| EconomyError::Csv {
            path: path.to_owned(),
            source,
        })?;
        let good = field(&record, 0).to_owned();
        if good.is_empty() {
            continue;
        }
        let building_key = field(&record, 1);
        let building = Building::parse(building_key).ok_or_else(|| EconomyError::Malformed {
            path: path.to_owned(),
            line,
            problem: format!("`{building_key}` is not a building"),
        })?;
        let raw = field(&record, 2);
        let yield_fraction: f32 = raw.parse().map_err(|_| EconomyError::Malformed {
            path: path.to_owned(),
            line,
            problem: format!("`{raw}` is not a number"),
        })?;
        if !(0.0..=1.0).contains(&yield_fraction) || yield_fraction == 0.0 {
            return Err(EconomyError::Malformed {
                path: path.to_owned(),
                line,
                problem: format!(
                    "yield {yield_fraction} is outside (0.0, 1.0]; \
                     a method that produces nothing should be left out instead"
                ),
            });
        }
        let requires = field(&record, 3);
        let requires = (!requires.is_empty()).then(|| requires.to_owned());
        rows.push((line, good, building, yield_fraction, requires));
    }
    Ok(rows)
}

pub(crate) fn csv_reader(path: &Path) -> Result<csv::Reader<std::fs::File>> {
    csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .comment(Some(b'#'))
        .flexible(true)
        .from_path(path)
        .map_err(|source| EconomyError::Csv {
            path: path.to_owned(),
            source,
        })
}

pub(crate) fn field(record: &csv::StringRecord, index: usize) -> &str {
    record.get(index).unwrap_or_default().trim()
}

/// One row of `expanded_goods.csv`.
struct ExpansionRow {
    source: String,
    product: String,
    key: String,
    name: String,
    description: String,
}

impl Catalogue {
    /// Whether this is the expanded catalogue.
    pub fn is_expanded(&self) -> bool {
        self.expanded
    }

    /// Whether a good was split into others and is no longer sold or wanted.
    pub fn is_hidden(&self, good: GoodId) -> bool {
        self.hidden.contains(&good)
    }

    /// What a kind of a good is made into until goods are expanded: cooking oil for olive oil. `None` for a
    /// good that is not a kind.
    pub fn product_of_kind(&self, good: GoodId) -> Option<GoodId> {
        self.kinds
            .iter()
            .find(|(kind, _)| *kind == good)
            .map(|(_, product)| *product)
    }

    /// What a split good became: beef, pork and the rest for meat. Empty for a good that was not split.
    pub fn split_of(&self, good: GoodId) -> &[GoodId] {
        self.splits.get(&good).map_or(&[], |list| list.as_slice())
    }

    /// What a good made from a source became in the expanded catalogue: pork for meat from pigs.
    pub fn expansion_of(&self, product: GoodId, source: GoodId) -> Option<GoodId> {
        self.expansions.get(&(product, source)).copied()
    }

    /// Loads the catalogue with every good that is made of several things split into a good for each: the
    /// meat of cattle and the meat of pigs are no longer both meat, but beef and pork, with a price each.
    pub fn load_expanded(assets: &Path) -> Result<Self> {
        let catalogue = Self::load(assets)?;
        let path = assets.join(ECONOMY_DIRECTORY).join(EXPANDED_GOODS_FILE);
        catalogue.expanded(&path)
    }

    /// This catalogue with the goods in `path` split. New goods are added after the ones that were here, so
    /// every good keeps its place.
    ///
    /// What each building specialised to a source makes becomes the good of that source; what people need,
    /// eat or wear is carried over to every good the old one became; and what a homestead sells is split
    /// among them by the animals kept where it stands. A good split completely is hidden.
    pub fn expanded(&self, path: &Path) -> Result<Self> {
        let bad = |line: u64, problem: String| EconomyError::Malformed {
            path: path.to_owned(),
            line,
            problem,
        };
        let mut rows = Vec::new();
        for (index, record) in csv_reader(path)?.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let source = field(&record, 0).to_owned();
            if source.is_empty() {
                continue;
            }
            let text_id = format!("expanded_good.{}", crate::i18n::slug(field(&record, 2)));
            let row = ExpansionRow {
                source,
                product: field(&record, 1).to_owned(),
                key: field(&record, 2).to_owned(),
                name: crate::i18n::data(&format!("{text_id}.name"), field(&record, 3)),
                description: crate::i18n::data(
                    &format!("{text_id}.description"),
                    field(&record, 4),
                ),
            };
            if row.key.is_empty() || row.name.is_empty() {
                return Err(bad(line, "a good needs a key and a name".to_owned()));
            }
            if self.id_of(&row.product).is_none() {
                return Err(bad(line, format!("`{}` is not a good", row.product)));
            }
            if row.source != "*" && self.id_of(&row.source).is_none() {
                return Err(bad(line, format!("`{}` is not a good", row.source)));
            }
            rows.push((line, row));
        }

        // A kind is a good of its own once goods are expanded: the same as a row that keeps its key.
        for &(kind, product) in &self.kinds {
            let good = &self.goods[kind.index()];
            rows.insert(
                0,
                (
                    0,
                    ExpansionRow {
                        source: good.key.clone(),
                        product: self.goods[product.index()].key.clone(),
                        key: good.key.clone(),
                        name: good.name.clone(),
                        description: good.description.clone(),
                    },
                ),
            );
        }

        let mut out = self.clone();
        out.expanded = true;
        for &(kind, _) in &self.kinds {
            out.hidden.remove(&kind);
        }
        // Which products there are, in the order the file first names them.
        let mut products: Vec<String> = Vec::new();
        for (_, row) in &rows {
            if !products.contains(&row.product) {
                products.push(row.product.clone());
            }
        }
        // Every source of every product, from what the buildings make.
        let mut sources_of: HashMap<GoodId, Vec<GoodId>> = HashMap::new();
        for ((source, _), outputs) in &self.outputs {
            for output in outputs {
                let list = sources_of.entry(output.good).or_default();
                if !list.contains(source) && *source != output.good {
                    list.push(*source);
                }
            }
        }
        for mode in &self.modes {
            let Some(source) = mode.good else {
                continue;
            };
            for &(made, _) in &mode.outputs {
                // Only where the goods table says what that product from this source is called; anything else a way
                // of working gives stays as it is.
                let named = rows.iter().any(|(_, row)| {
                    row.source == self.goods[source.index()].key
                        && row.product == self.goods[made.index()].key
                });
                if !named {
                    continue;
                }
                let list = sources_of.entry(made).or_default();
                if !list.contains(&source) && source != made {
                    list.push(source);
                }
            }
        }
        for list in sources_of.values_mut() {
            list.sort();
        }

        for product_key in &products {
            let product = self.id_of(product_key).expect("checked above");
            let mut unmapped = Vec::new();
            for &source in sources_of
                .get(&product)
                .map_or(&[][..], |list| list.as_slice())
            {
                let source_key = &self.goods[source.index()].key;
                let row = rows
                    .iter()
                    .map(|(_, row)| row)
                    .find(|row| row.product == *product_key && row.source == *source_key)
                    .or_else(|| {
                        rows.iter()
                            .map(|(_, row)| row)
                            .find(|row| row.product == *product_key && row.source == "*")
                    });
                let Some(row) = row else {
                    unmapped.push(source);
                    continue;
                };
                let made = match out.by_key.get(&row.key) {
                    Some(&made) => made,
                    None => {
                        let id = GoodId(out.goods.len() as u16);
                        let template = &self.goods[product.index()];
                        out.goods.push(Good {
                            id,
                            key: row.key.clone(),
                            name: row.name.clone(),
                            category: template.category.clone(),
                            description: row.description.clone(),
                            from_year: template.from_year,
                            until_year: template.until_year,
                            methods: Vec::new(),
                            food: None,
                        });
                        out.by_key.insert(row.key.clone(), id);
                        id
                    }
                };
                out.expansions.insert((product, source), made);
                let list = out.splits.entry(product).or_default();
                if !list.contains(&made) {
                    list.push(made);
                }
            }
            if unmapped.is_empty() && out.splits.contains_key(&product) {
                out.hidden.insert(product);
            }
        }

        // What each building specialised to a source makes.
        for ((source, _), outputs) in out.outputs.iter_mut() {
            for output in outputs.iter_mut() {
                if let Some(&made) = self.expansions_for(&out.expansions, output.good, *source) {
                    output.good = made;
                }
            }
        }
        for mode in out.modes.iter_mut() {
            let Some(source) = mode.good else {
                continue;
            };
            for (good, _) in mode.outputs.iter_mut() {
                if let Some(&made) = self.expansions_for(&out.expansions, *good, source) {
                    *good = made;
                }
            }
        }
        // What people need: everything the old good became.
        for need in out.needs.iter_mut() {
            let mut goods = Vec::with_capacity(need.goods.len());
            for &good in &need.goods {
                match out.splits.get(&good) {
                    Some(split) => {
                        for &made in split {
                            if !goods.contains(&made) {
                                goods.push(made);
                            }
                        }
                        if !out.hidden.contains(&good) && !goods.contains(&good) {
                            goods.push(good);
                        }
                    }
                    None => {
                        if !goods.contains(&good) {
                            goods.push(good);
                        }
                    }
                }
            }
            need.goods = goods;
        }
        // What is eaten: each good it became is as nourishing as it was.
        for (&product, split) in &out.splits {
            let food = out.goods[product.index()].food;
            for &made in split {
                out.goods[made.index()].food = food;
            }
            if out.hidden.contains(&product) {
                out.goods[product.index()].food = None;
            }
        }
        // What a homestead sells: the animals kept where it stands decide which.
        if let Some(mut homestead) = out.homestead.take() {
            let mut goods = Vec::with_capacity(homestead.goods.len());
            for entry in homestead.goods.drain(..) {
                let (Some(split), Local::Animal(from)) =
                    (out.splits.get(&entry.good), &entry.local)
                else {
                    goods.push(entry);
                    continue;
                };
                let kept = from.len().max(1) as f32;
                let mut left: Vec<String> = from.clone();
                for &made in split {
                    let own: Vec<String> = from
                        .iter()
                        .filter(|source| {
                            out.id_of(source).and_then(|source| {
                                out.expansions.get(&(entry.good, source)).copied()
                            }) == Some(made)
                        })
                        .cloned()
                        .collect();
                    if own.is_empty() {
                        continue;
                    }
                    left.retain(|source| !own.contains(source));
                    let local = Local::Animal(own.clone());
                    let Some(per_worker) = out.output_per_worker(made, &local) else {
                        continue;
                    };
                    goods.push(HomesteadGood {
                        good: made,
                        weight: entry.weight * own.len() as f32 / kept,
                        per_worker,
                        local,
                    });
                }
                if !left.is_empty() && !out.hidden.contains(&entry.good) {
                    goods.push(HomesteadGood {
                        weight: entry.weight * left.len() as f32 / kept,
                        local: Local::Animal(left),
                        ..entry
                    });
                }
            }
            homestead.goods = goods;
            out.homestead = Some(homestead);
        }
        out.read_expanded_recipes(&path.with_file_name(EXPANDED_RECIPES_FILE))?;
        out.price_goods();
        Ok(out)
    }

    /// With goods expanded, some building subtypes take one kind of their input and no other: feta takes sheep's
    /// milk.
    fn read_expanded_recipes(&mut self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let bad = |line: u64, problem: String| EconomyError::Malformed {
            path: path.to_owned(),
            line,
            problem,
        };
        for (index, record) in csv_reader(path)?.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let key = field(&record, 0);
            if key.is_empty() {
                continue;
            }
            let Some(building) = Building::parse(key) else {
                return Err(bad(line, format!("`{key}` is not a building")));
            };
            let good = |column: usize| {
                let key = field(&record, column);
                self.by_key
                    .get(key)
                    .copied()
                    .ok_or_else(|| bad(line, format!("`{key}` is not a good")))
            };
            let (output, input) = (good(1)?, good(2)?);
            let Some(recipe) = self
                .recipes
                .iter_mut()
                .find(|recipe| recipe.building == building && recipe.output == output)
            else {
                return Err(bad(line, "there is no such recipe".to_owned()));
            };
            recipe.input = input;
        }
        Ok(())
    }

    fn expansions_for<'a>(
        &self,
        expansions: &'a HashMap<(GoodId, GoodId), GoodId>,
        product: GoodId,
        source: GoodId,
    ) -> Option<&'a GoodId> {
        expansions.get(&(product, source))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "moc-economy-{label}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn write(directory: &Path, goods: &str, extraction: &str) -> (PathBuf, PathBuf) {
        let goods_path = directory.join(GOODS_FILE);
        let extraction_path = directory.join(EXTRACTION_FILE);
        std::fs::write(&goods_path, goods).unwrap();
        std::fs::write(&extraction_path, extraction).unwrap();
        (goods_path, extraction_path)
    }

    const HEADER: &str = "key,name,category,description\n";

    #[test]
    fn a_good_carries_every_method_that_can_reach_it() {
        let directory = temp_dir("methods");
        let (goods, extraction) = write(
            &directory,
            &format!("{HEADER}coal,Coal,fuel,Steam\n"),
            "good,building,yield\ncoal,surface_mine,0.35\ncoal,mineshaft,1.0\n",
        );
        let catalogue = Catalogue::read(&goods, &extraction).unwrap();
        let coal = catalogue.by_key("coal").unwrap();
        assert_eq!(coal.yield_from(Building::Mineshaft), Some(1.0));
        assert_eq!(coal.yield_from(Building::SurfaceMine), Some(0.35));
        // Nothing brings coal up a well, and that must read as impossible
        // rather than as a poor yield.
        assert_eq!(coal.yield_from(Building::OilWell), None);
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_good_nothing_produces_is_rejected() {
        // Unreachable content: it would list in the catalogue and never appear
        // in a game. Having a method is no longer the test — wool has none and
        // is perfectly real — so the question is whether any path reaches it.
        let directory = temp_dir("orphan");
        let economy = directory.join(ECONOMY_DIRECTORY);
        std::fs::create_dir_all(&economy).unwrap();
        std::fs::write(
            economy.join(GOODS_FILE),
            format!("{HEADER}iron,Iron,metal,Ore\nunobtainium,Unobtainium,metal,Nowhere\n"),
        )
        .unwrap();
        std::fs::write(
            economy.join(EXTRACTION_FILE),
            "good,building,yield\niron,mineshaft,1.0\n",
        )
        .unwrap();
        std::fs::write(economy.join(BUILDINGS_FILE), price_list()).unwrap();
        std::fs::write(
            economy.join(RECIPES_FILE),
            "building,output,input,per_unit\n",
        )
        .unwrap();
        std::fs::write(economy.join(OUTPUTS_FILE), "source,building,good,amount\n").unwrap();
        std::fs::write(economy.join(NEEDS_FILE), "need,per_capita,goods\n").unwrap();

        let error = Catalogue::load(&directory).unwrap_err();
        assert!(
            error.to_string().contains("unobtainium"),
            "expected the orphan to be named, got {error}"
        );
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_good_reachable_only_as_a_product_is_accepted() {
        // The case that made the old rule wrong. Nobody mines wool.
        let directory = temp_dir("product");
        let economy = directory.join(ECONOMY_DIRECTORY);
        std::fs::create_dir_all(&economy).unwrap();
        std::fs::write(
            economy.join(GOODS_FILE),
            format!("{HEADER}sheep,Sheep,livestock,Woolly\nwool,Wool,product,Warm\n"),
        )
        .unwrap();
        std::fs::write(
            economy.join(EXTRACTION_FILE),
            "good,building,yield\nsheep,pasture,1.0\n",
        )
        .unwrap();
        std::fs::write(economy.join(BUILDINGS_FILE), price_list()).unwrap();
        std::fs::write(
            economy.join(RECIPES_FILE),
            "building,output,input,per_unit\n",
        )
        .unwrap();
        std::fs::write(
            economy.join(OUTPUTS_FILE),
            "source,building,good,amount\nsheep,,wool,1.0\n",
        )
        .unwrap();
        std::fs::write(economy.join(NEEDS_FILE), "need,per_capita,goods\n").unwrap();

        let catalogue = Catalogue::load(&directory).expect("a product is reachable");
        let sheep = catalogue.id_of("sheep").unwrap();
        let outputs = catalogue.outputs_of(sheep, Building::Pasture);
        assert_eq!(outputs.len(), 1);
        assert_eq!(outputs[0].good, catalogue.id_of("wool").unwrap());
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// A price for every building, since the loader insists on one.
    fn price_list() -> String {
        let mut text = String::from("building,cost,upkeep,requires\n");
        for building in Building::ALL {
            text.push_str(&format!("{},100,1,\n", building.key()));
        }
        text
    }

    #[test]
    fn a_good_whose_best_method_is_not_one_is_rejected() {
        let directory = temp_dir("scaled");
        let (goods, extraction) = write(
            &directory,
            &format!("{HEADER}iron,Iron,metal,Ore\n"),
            "good,building,yield\niron,surface_mine,0.7\niron,mineshaft,0.9\n",
        );
        let error = Catalogue::read(&goods, &extraction).unwrap_err();
        assert!(error.to_string().contains("no method at yield 1.0"));
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_good_drawn_from_both_space_and_deposits_is_rejected() {
        // The two are accounted against different pools, so a good belonging to
        // both would have to be counted twice.
        let directory = temp_dir("mixed");
        let (goods, extraction) = write(
            &directory,
            &format!("{HEADER}peat,Peat,fuel,Bog\n"),
            "good,building,yield\npeat,surface_mine,1.0\npeat,field,1.0\n",
        );
        let error = Catalogue::read(&goods, &extraction).unwrap_err();
        assert!(error.to_string().contains("both from open space"));
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn an_unknown_good_names_its_line() {
        let directory = temp_dir("unknown");
        let (goods, extraction) = write(
            &directory,
            &format!("{HEADER}iron,Iron,metal,Ore\n"),
            "good,building,yield\niron,mineshaft,1.0\nmithril,mineshaft,1.0\n",
        );
        let error = Catalogue::read(&goods, &extraction).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("mithril"), "got `{message}`");
        assert!(message.contains("line 3"), "got `{message}`");
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn the_same_method_twice_is_rejected() {
        // Two yields for one method is ambiguous, and silently keeping either
        // one would hide a content mistake.
        let directory = temp_dir("dupe");
        let (goods, extraction) = write(
            &directory,
            &format!("{HEADER}iron,Iron,metal,Ore\n"),
            "good,building,yield\niron,mineshaft,1.0\niron,mineshaft,0.5\n",
        );
        let error = Catalogue::read(&goods, &extraction).unwrap_err();
        assert!(error.to_string().contains("one yield per method"));
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_zero_yield_is_rejected() {
        let directory = temp_dir("zero");
        let (goods, extraction) = write(
            &directory,
            &format!("{HEADER}iron,Iron,metal,Ore\n"),
            "good,building,yield\niron,mineshaft,1.0\niron,bore_well,0.0\n",
        );
        let error = Catalogue::read(&goods, &extraction).unwrap_err();
        assert!(error.to_string().contains("should be left out instead"));
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_duplicate_good_names_both_lines() {
        let directory = temp_dir("twice");
        let (goods, extraction) = write(
            &directory,
            &format!("{HEADER}iron,Iron,metal,Ore\niron,Iron Again,metal,Ore\n"),
            "good,building,yield\niron,mineshaft,1.0\n",
        );
        let error = Catalogue::read(&goods, &extraction).unwrap_err();
        let message = error.to_string();
        assert!(
            message.contains("already defined on line 2"),
            "got `{message}`"
        );
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn buildings_draw_on_the_right_pools() {
        assert_eq!(Building::Field.draws_on(), Resource::ProductiveLand);
        assert_eq!(Building::Pasture.draws_on(), Resource::ProductiveLand);
        assert_eq!(Building::Fishery.draws_on(), Resource::MarineSpace);
        for mine in [
            Building::SurfaceMine,
            Building::Mineshaft,
            Building::OilWell,
        ] {
            assert_eq!(mine.draws_on(), Resource::Deposit);
        }
        assert_eq!(Building::Quarry.draws_on(), Resource::Deposit);
    }

    #[test]
    fn every_building_key_round_trips() {
        for building in Building::ALL {
            assert_eq!(Building::parse(building.key()), Some(building));
        }
    }
}
