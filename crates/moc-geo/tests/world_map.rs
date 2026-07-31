//! End-to-end checks against the world map the game actually ships.
//!
//! The unit tests use small hand-written polygons, which cannot catch problems
//! that only real GIS data produces: antimeridian crossings, polar polygons,
//! thousands of holes, features with no assigned country code. These tests run
//! the whole pipeline over the shipped Natural Earth file instead.

use std::path::PathBuf;

use moc_geo::{Equirectangular, GeoJsonSource, Projection};

fn assets_directory() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("assets")
}

fn load() -> moc_geo::MapGeometry {
    let path = assets_directory().join(moc_geo::DEFAULT_MAP_ASSET);
    assert!(
        path.exists(),
        "the world map asset is missing at {}",
        path.display()
    );
    moc_geo::load_map(
        &GeoJsonSource::natural_earth_countries(&path),
        &Equirectangular,
    )
    .expect("the shipped world map must load")
}

#[test]
fn the_shipped_world_map_tessellates() {
    let geometry = load();

    // Natural Earth's admin-0 layer carries every sovereign state and dependent
    // territory. A drastic change here means the asset was replaced or the
    // loader started dropping features.
    assert!(
        geometry.features.len() > 200,
        "only {} features survived tessellation",
        geometry.features.len()
    );
    assert!(
        geometry.triangle_count() > 100_000,
        "only {} triangles produced",
        geometry.triangle_count()
    );
}

#[test]
fn every_index_and_vertex_is_valid() {
    // A single bad index or non-finite coordinate is invisible on the CPU and
    // corrupts the whole draw on the GPU.
    let geometry = load();
    let vertex_count = geometry.vertices.len() as u32;

    assert_eq!(
        geometry.indices.len() % 3,
        0,
        "indices do not form triangles"
    );
    assert!(
        geometry.indices.iter().all(|&index| index < vertex_count),
        "an index points past the end of the vertex buffer"
    );

    for vertex in &geometry.vertices {
        assert!(
            vertex.position[0].is_finite() && vertex.position[1].is_finite(),
            "non-finite vertex at feature {}",
            vertex.feature
        );
        assert!(
            vertex.feature < geometry.features.len() as u32,
            "vertex references feature {} of {}",
            vertex.feature,
            geometry.features.len()
        );
    }
}

#[test]
fn geometry_stays_inside_the_projected_world() {
    // Geometry outside these bounds would be unreachable, because the camera
    // clamps itself to the projection's world bounds.
    let geometry = load();
    let world = Equirectangular.world_bounds();

    assert!(
        geometry.bounds.min[0] >= world.min[0] - 0.001
            && geometry.bounds.max[0] <= world.max[0] + 0.001
            && geometry.bounds.min[1] >= world.min[1] - 0.001
            && geometry.bounds.max[1] <= world.max[1] + 0.001,
        "map bounds {:?} escape the world {:?}",
        geometry.bounds,
        world
    );

    // And it must actually span most of the globe, not collapse to a corner.
    assert!(
        geometry.bounds.size()[0] > 350.0,
        "map is not global in longitude"
    );
    assert!(
        geometry.bounds.size()[1] > 140.0,
        "map is not global in latitude"
    );
}

#[test]
fn feature_ranges_partition_the_index_buffer() {
    // Per-feature recolouring and picking both index into these ranges; a gap
    // or an overlap would silently address the wrong country.
    let geometry = load();
    let mut cursor = 0u32;
    for feature in &geometry.features {
        assert_eq!(
            feature.index_range.start, cursor,
            "gap or overlap before `{}`",
            feature.attributes.name
        );
        assert!(
            feature.index_range.end > feature.index_range.start,
            "`{}` has an empty index range",
            feature.attributes.name
        );
        cursor = feature.index_range.end;
    }
    assert_eq!(cursor as usize, geometry.indices.len());
}

#[test]
fn well_known_countries_are_present_and_roughly_where_they_should_be() {
    let geometry = load();
    let find = |name: &str| {
        geometry
            .features
            .iter()
            .find(|feature| feature.attributes.name == name)
            .unwrap_or_else(|| panic!("`{name}` is missing from the world map"))
    };

    // Label anchors are in degrees, so they can be checked against real
    // geography. This catches a projection or a lon/lat swap immediately.
    for (name, lon, lat) in [
        ("France", 2.0, 47.0),
        ("Brazil", -52.0, -11.0),
        ("Japan", 138.0, 37.0),
        ("Australia", 134.0, -26.0),
    ] {
        let feature = find(name);
        let [x, y] = feature.label_anchor;
        assert!(
            (x - lon).abs() < 12.0 && (y - lat).abs() < 12.0,
            "`{name}` anchored at {x:.1},{y:.1}, expected near {lon:.1},{lat:.1}"
        );
    }
}

#[test]
fn antarctica_does_not_smear_across_the_map() {
    // Antarctica is the one feature whose rings span the full 360 degrees of
    // longitude. If it were ever mishandled as an antimeridian crossing, it
    // would streak a band across the world; this pins the shape down.
    let geometry = load();
    let antarctica = geometry
        .features
        .iter()
        .find(|feature| feature.attributes.name == "Antarctica")
        .expect("Antarctica is missing");

    assert!(
        antarctica.bounds.min[1] < -60.0 && antarctica.bounds.max[1] < -55.0,
        "Antarctica spans latitudes {:?}, which is not polar",
        (antarctica.bounds.min[1], antarctica.bounds.max[1])
    );
}

#[test]
fn loading_is_fast_enough_to_hide_behind_the_menu() {
    // The map loads on a worker thread while the main menu is up, so this is a
    // regression guard rather than a hard requirement: if it ever takes tens of
    // seconds, the player will reach "Begin Campaign" before the world is ready.
    let started = std::time::Instant::now();
    let geometry = load();
    let elapsed = started.elapsed();

    println!(
        "loaded and tessellated {} features, {} triangles in {:.0} ms",
        geometry.features.len(),
        geometry.triangle_count(),
        elapsed.as_secs_f64() * 1000.0
    );
    // Generous, because debug builds and loaded CI machines are both slow.
    assert!(
        elapsed < std::time::Duration::from_secs(30),
        "loading the world took {elapsed:?}"
    );
}
