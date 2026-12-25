//! Simulation core for March of Civilizations.
//!
//! This crate holds the game's authoritative state and the rules that advance
//! it. It deliberately knows nothing about windows, GPUs, map geometry or file
//! formats beyond its own saves, which keeps the simulation testable without a
//! display and lets it be driven headlessly — by tests today, by a dedicated
//! server or AI harness later.

pub mod attainment;
pub mod canal;
pub mod clock;
pub mod company;
pub mod company_market;
pub mod competition;
pub mod construction;
pub mod country;
pub mod culture;
pub mod date;
pub mod delivery;
pub mod demography;
pub mod diplomacy;
pub mod dug;
pub mod economy;
pub mod exchange;
mod freight;
pub mod grid;
pub mod i18n;
pub mod immigration;
pub mod industry;
pub mod lands;
pub mod market;
pub mod migration;
pub mod money;
pub mod pipeline;
pub mod save;
pub mod scenario;
mod serde_pairs;
pub mod settings;
pub mod shipping;
pub mod state;
pub mod stock;
pub mod subdivision;
pub mod subsidy;
pub mod tariff;
pub mod taste;
pub mod tax;
pub mod tech;
mod touched;
pub mod trade;
pub mod vitals;

pub use clock::{Clock, Speed};
pub use company::{
    Company, CompanyBook, CompanyId, CompanyName, Event, Lot, NamedCompany, News, Sector,
};
pub use construction::{Completed, ConstructionLedger, Install, Origin, Site};
pub use country::{Color, Country, CountryTag, TagError};
pub use culture::{Culture, CultureError, CultureId, Cultures, Language, LanguageId};
pub use date::Date;
pub use demography::{Flow, PopulationChange, VitalSigns};
pub use diplomacy::{
    Campaign, Diplomacy, Embargo, Reason as EmbargoReason, Release, ReleaseReply,
    Reply as TransitReply, Transit,
};
pub use economy::{
    Access, Building, CONVERSION_SHARE, CarMaker, Catalogue, EconomyError, Education, Family, Good,
    GoodId, Level, Method, Mode, Output, Recipe, Resource, Schooling, StartBuilding,
};
pub use industry::{BuildError, Holding, Industry, IndustryLedger, Plot, Pools, Slot, Variant};
pub use market::{
    Class, Earnings, Growth, Idled, Market, Nutrition, Operation, ProvinceLabour, Quote, Staffing,
    Tier,
};
pub use money::Money;
pub use save::{SaveCompat, SaveError, SaveManager, SaveMetadata, SaveSlot, data_root};
pub use scenario::{ScenarioDef, ScenarioId};
pub use settings::Setting;
pub use state::{GameState, Split};
pub use subsidy::{Subsidy, SubsidyBook};
pub use tariff::{Tariff, TariffBook};
pub use taste::{Appetites, Group, Kind as TasteKind, Tastes, Trend};
pub use tax::{Raised, Taxes};
pub use tech::{
    Era, Research, StartingLevels, TechCategory, TechError, TechId, TechSet, TechTree, Technology,
};
pub use trade::{
    Direction as TradeDirection, Partner as TradePartner, Trade, TradeLedger, WorldMarket,
};

/// Version of the game, taken from the crate manifest.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
