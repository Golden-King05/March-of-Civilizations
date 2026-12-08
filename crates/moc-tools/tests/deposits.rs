//! The deposits that were placed by coordinate are really in the table the game reads.
//!
//! `province_deposits.csv` is the truth, and a redrawn map can leave a row pointing at a
//! province that is gone. This is what notices, instead of a uranium mine quietly
//! disappearing from the world.

use std::path::Path;

use moc_map::ProvinceRaster;
use moc_tools::deposits;

fn assets() -> &'static Path {
    Path::new("../../assets")
}

#[test]
fn every_deposit_in_point_deposits_is_in_the_table_where_its_coordinates_put_it() {
    let map = assets().join(moc_map::MAP_DIRECTORY);
    let catalogue = moc_core::Catalogue::load(assets()).expect("the catalogue must load");
    let hierarchy = moc_map::load_hierarchy(&map).expect("the map hierarchy must load");
    let raster = ProvinceRaster::load(&map.join("provinces.png"), &hierarchy)
        .expect("the province raster must load");

    let points = deposits::read_points(&assets().join("economy/point_deposits.csv"), &catalogue)
        .expect("point_deposits.csv must read");
    assert!(points.len() >= 80, "{} deposits", points.len());
    let wanted = deposits::resolve(&points, &hierarchy, &raster)
        .expect("every deposit must be near some land");
    let table = deposits::read_table(&map.join("province_deposits.csv")).unwrap();

    let mut missing = Vec::new();
    for (point, row) in points.iter().zip(&wanted) {
        let there = table.iter().any(|have| {
            have.hex == row.hex
                && have.good == row.good
                && have.size == row.size
                && have.access == row.access
        });
        if !there {
            missing.push(format!(
                "line {}: {} {} at {}, {} (province {})",
                point.line, point.size, point.good, point.lat, point.lon, row.hex
            ));
        }
    }
    assert!(
        missing.is_empty(),
        "not in province_deposits.csv; run place-deposits:\n{}",
        missing.join("\n")
    );

    // And every province they name is a province the game has, so the loader will
    // not skip the row.
    let known: std::collections::HashSet<String> = hierarchy
        .provinces()
        .iter()
        .map(|province| province.color.to_hex())
        .collect();
    for row in &wanted {
        assert!(known.contains(&row.hex), "{}: no such province", row.hex);
    }
}

#[test]
fn the_game_reads_placed_deposits_with_the_way_they_lie() {
    let map = assets().join(moc_map::MAP_DIRECTORY);
    let hierarchy = moc_map::load_hierarchy(&map).expect("the map hierarchy must load");
    let table = moc_map::ResourceTable::load(&map, &hierarchy);
    let mut uranium = Vec::new();
    for province in hierarchy.provinces() {
        for deposit in table.deposits(province.id) {
            if deposit.good == "uranium" {
                uranium.push((deposit.size, deposit.access.clone()));
            }
        }
    }
    assert_eq!(uranium.len(), 54, "uranium deposits the game can see");
    assert!(
        uranium
            .iter()
            .all(|(_, access)| access == "surface" || access == "underground")
    );
    assert!(
        uranium
            .iter()
            .any(|(size, access)| *size == 10 && access == "underground")
    );
}
