//! Slots of land are a quarter of a thousand square kilometres, and the buildings on them a quarter of a building.

use moc_core::{Building, Catalogue, CountryTag, IndustryLedger, Plot, Pools};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn made_by(catalogue: &Catalogue, count: u32) -> (f32, f32) {
    let owner = CountryTag::new("USA").unwrap();
    let mut ledger = IndustryLedger::default();
    let plot = Plot {
        state: 1,
        province: 0,
        owner,
    };
    let pools = Pools {
        productive_land: 100,
        ..Pools::default()
    };
    let wheat = catalogue.id_of("wheat").unwrap();
    ledger.build(plot, Building::Field, count, pools).unwrap();
    ledger.assign(plot, Building::Field, wheat, count);
    let operations = moc_core::market::operations(&ledger, owner, catalogue);
    let made: f32 = operations[0].outputs.iter().map(|(_, amount)| amount).sum();
    (made, operations[0].jobs_scale * count as f32)
}

#[test]
fn the_buildings_on_a_slot_of_land_are_a_quarter_of_a_building() {
    for building in [
        Building::Field,
        Building::Pasture,
        Building::HuntingPost,
        Building::LumberCamp,
    ] {
        assert_eq!(building.slot_share(), 0.25, "{building:?}");
    }
    for building in [Building::Fishery, Building::OilPress, Building::Quarry] {
        assert_eq!(building.slot_share(), 1.0, "{building:?}");
    }
}

#[test]
fn a_field_grows_what_a_whole_building_did_with_a_quarter_of_the_people() {
    let catalogue = catalogue();
    let (one, people_one) = made_by(&catalogue, 1);
    let (four, people_four) = made_by(&catalogue, 4);
    assert!((four / one - 4.0).abs() < 1e-4, "{one} {four}");
    // A field makes as much as a whole building does, with a quarter of the people.
    let wheat = catalogue.get(catalogue.id_of("wheat").unwrap()).unwrap();
    let yield_fraction = wheat.yield_from(Building::Field).unwrap();
    assert!(
        (one - yield_fraction).abs() < 1e-4,
        "{four} {yield_fraction}"
    );
    assert_eq!(catalogue.jobs(Building::Field) * 4, 5000);
    assert_eq!(people_one * 4.0, people_four);
}

#[test]
fn a_province_has_slots_to_build_and_not_a_handful() {
    // Traverse City and Fort Wayne, by the colours of their provinces.
    let text = std::fs::read_to_string("../../assets/map/province_resources.csv").unwrap();
    let row = |hex: &str| -> Vec<u32> {
        text.lines()
            .find(|line| line.starts_with(hex))
            .unwrap()
            .split(',')
            .skip(1)
            .map(|cell| cell.parse().unwrap())
            .collect()
    };
    let traverse = row("735356,");
    assert!(traverse[0] >= 12, "farmland {traverse:?}");
    assert!(traverse[4] >= 4, "forest {traverse:?}");
    assert!(traverse[3] >= 2, "wilderness {traverse:?}");
}
