//! The administrative map: hierarchy, province artwork and the overlay it
//! produces.
//!
//! The world is described in four tiers — continent, region, state, province —
//! of which only provinces own anything. See [`hierarchy`].
//!
//! Province shapes are authored as artwork rather than data: `provinces.png`
//! paints every province a unique colour, and that colour is its identity.
//! [`bitmap`] turns that image into a dense index, and [`trace`] turns the
//! index into smooth vector outlines for the overlay that is drawn on top of
//! the base map.

pub mod bitmap;
pub mod capitals;
pub mod cultures;
pub mod definitions;
pub mod hierarchy;
pub mod languages;
pub mod names;
pub mod overlay;
pub mod population;
pub mod resources;
pub mod subprovinces;
pub mod trace;

pub use bitmap::{BitmapError, NO_PROVINCE, ProvinceRaster, ProvinceShape};
pub use capitals::Capitals;
pub use cultures::{CultureTable, Share};
pub use definitions::{DefinitionError, load_hierarchy, write_definitions};
pub use hierarchy::{
    Continent, Hierarchy, HierarchyError, Province, ProvinceId, ProvinceRow, Region, RegionId,
    RegionRow, Rgb, State, StateId, StateRow,
};
pub use languages::LanguageTable;
pub use names::{HistoricalNames, NamesError};
pub use overlay::{OverlaySegment, OverlayVertex, ProvinceOverlay};
pub use population::{PopulationError, PopulationTable, Totals};
pub use resources::{Deposit, Farming, ResourceError, ResourceTable};
pub use subprovinces::{Subprovince, SubprovinceTable};
pub use trace::{ProvinceOutline, TraceOptions, trace};

/// Where the map lives inside the assets directory.
pub const MAP_DIRECTORY: &str = "map";
