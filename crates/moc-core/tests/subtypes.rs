//! Building subtypes: each has its own price and build time, and switching one takes construction.

use moc_core::{Building, CONVERSION_SHARE, Catalogue, Family, Money};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn id(catalogue: &Catalogue, key: &str) -> moc_core::GoodId {
    catalogue
        .id_of(key)
        .unwrap_or_else(|| panic!("no good `{key}`"))
}

#[test]
fn a_subtype_has_its_own_price_and_build_time_or_else_its_buildings() {
    let catalogue = catalogue();
    let price = |building, good| catalogue.subtype_cost(building, Some(id(&catalogue, good)));
    assert!(price(Building::SurfaceMine, "uranium") > price(Building::SurfaceMine, "iron"));
    assert!(price(Building::Mineshaft, "uranium") > price(Building::SurfaceMine, "uranium"));
    assert_eq!(
        price(Building::Field, "wheat"),
        catalogue.cost(Building::Field),
        "no row of its own"
    );
    assert!(price(Building::Field, "rice") > price(Building::Field, "wheat"));
    // A dearer subtype takes longer.
    let work = |good| catalogue.subtype_work(Building::Mineshaft, Some(id(&catalogue, good)));
    assert!(work("uranium") > work("iron"));
}

#[test]
fn switching_costs_a_share_of_the_new_subtype_and_a_bakery_changes_bread_quickly() {
    let catalogue = catalogue();
    let iron = id(&catalogue, "iron");
    assert_eq!(
        catalogue.conversion_cost(Building::SurfaceMine, Building::SurfaceMine, iron),
        Money(catalogue.subtype_cost(Building::SurfaceMine, Some(iron)).0 / 2)
    );
    let bread = id(&catalogue, "baguette");
    let quick = catalogue.conversion_share(Building::Bakery, Building::Bakery);
    assert!(quick < CONVERSION_SHARE);
    assert_eq!(
        catalogue.conversion_share(Building::Bakery, Building::IndustrialBakery),
        CONVERSION_SHARE,
        "a change of building subtype is not a change of bread"
    );
    assert!(
        catalogue.conversion_work(Building::Bakery, Building::Bakery, bread)
            < catalogue.conversion_work(Building::Bakery, Building::IndustrialBakery, bread)
    );
}

#[test]
fn a_mine_and_a_bakery_are_each_one_building_in_two_forms() {
    assert_eq!(Building::SurfaceMine.family(), Some(Family::Mine));
    assert_eq!(Building::Mineshaft.family(), Some(Family::Mine));
    assert!(Building::SurfaceMine.can_become(Building::Mineshaft));
    assert!(Building::Bakery.can_become(Building::IndustrialBakery));
    assert!(!Building::SurfaceMine.can_become(Building::Bakery));
    assert!(Building::Field.can_become(Building::Field));
    assert!(!Building::Field.can_become(Building::Pasture));
    for building in Building::ALL {
        assert_eq!(building.family().is_some(), building.form_name().is_some());
    }
}

#[test]
fn a_method_with_something_to_build_has_a_price_and_a_pit_asks_less_than_a_shaft() {
    let catalogue = catalogue();
    let iron = id(&catalogue, "iron");
    let cost = |building, from: &str, to: &str| catalogue.install_cost(building, iron, from, to).0;
    // You start digging with what you have.
    assert_eq!(cost(Building::SurfaceMine, "", "hand_digging"), 0);
    assert_eq!(cost(Building::Mineshaft, "", "hand_carrying"), 0);
    let carts = cost(Building::Mineshaft, "", "mine_carts");
    let teams = cost(Building::SurfaceMine, "", "horse_teams");
    assert!(teams > 0 && carts > teams);
    // What is in already is not paid for again.
    assert_eq!(cost(Building::Mineshaft, "mine_carts", "mine_carts"), 0);
    // Rules cost nothing to adopt.
    let deer = id(&catalogue, "deer");
    assert_eq!(
        catalogue
            .install_cost(Building::HuntingPost, deer, "", "hunting_seasons")
            .0,
        0
    );
}
