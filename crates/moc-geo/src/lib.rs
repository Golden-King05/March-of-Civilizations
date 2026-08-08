//! Map geometry pipeline for March of Civilizations.
//!
//! Geometry is loaded from real-world GIS data rather than hand-authored art,
//! and turned into GPU meshes in three explicit stages:
//!
//! 1. [`source`] reads features in unprojected WGS84 degrees.
//! 2. [`projection`] maps them onto the flat world plane.
//! 3. [`tessellate`] ear-clips them into one shared triangle mesh, plus the
//!    border segments drawn on top of it.
//!
//! Each stage is independent, so the source can change (Natural Earth today,
//! an OpenStreetMap extract for a region that needs more detail tomorrow)
//! without the later stages knowing.

pub mod geometry;
pub mod projection;
pub mod source;
pub mod tessellate;

use std::path::Path;

pub use geometry::{Bounds, Feature, FeatureAttributes, Polygon, Polyline};
pub use projection::{Equirectangular, Projection, WebMercator};
pub use source::{FeatureSource, GeoJsonSource, SourceError};
pub use tessellate::{BorderSegment, MapFeature, MapGeometry, MapVertex};

/// Default path, relative to the assets directory, of the base world map.
pub const DEFAULT_MAP_ASSET: &str = "map/ne_10m_admin_0_countries.geojson";

/// Loads a source and tessellates it into renderable geometry.
///
/// Convenience over the three stages for the common case of building the world
/// map at startup.
pub fn load_map(
    source: &dyn FeatureSource,
    projection: &dyn Projection,
) -> Result<MapGeometry, SourceError> {
    let started = std::time::Instant::now();
    let features = source.load()?;
    let loaded = started.elapsed();

    let geometry = tessellate::build(&features, projection);
    log::info!(
        "loaded {} features from {} in {:.0} ms, tessellated {} triangles in {:.0} ms ({})",
        geometry.features.len(),
        source.describe(),
        loaded.as_secs_f64() * 1000.0,
        geometry.triangle_count(),
        (started.elapsed() - loaded).as_secs_f64() * 1000.0,
        projection.name(),
    );
    Ok(geometry)
}

/// Loads the base world map from an assets directory.
pub fn load_world_map(
    assets: &Path,
    projection: &dyn Projection,
) -> Result<MapGeometry, SourceError> {
    let source = GeoJsonSource::natural_earth_countries(assets.join(DEFAULT_MAP_ASSET));
    load_map(&source, projection)
}
