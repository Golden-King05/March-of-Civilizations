//! Building materials: a sawmill cuts wood into lumber, and an industrial mill set to steel makes it from iron.

use moc_core::{Building, Catalogue, Resource};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn id(catalogue: &Catalogue, key: &str) -> moc_core::GoodId {
    catalogue
        .id_of(key)
        .unwrap_or_else(|| panic!("no good `{key}`"))
}

#[test]
fn a_sawmill_saws_wood_and_a_steel_mill_makes_steel_from_iron_and_coal() {
    let catalogue = catalogue();
    let recipe = |building, good: &str| {
        catalogue
            .recipe_for(building, id(&catalogue, good))
            .unwrap_or_else(|| panic!("{building:?} does not make {good}"))
    };
    let lumber = recipe(Building::Sawmill, "lumber");
    assert_eq!(lumber.input, id(&catalogue, "wood"));
    assert!(lumber.per_unit < 1.0, "a log is not all board");
    let steel = recipe(Building::IndustrialMill, "steel");
    assert_eq!(steel.input, id(&catalogue, "iron"));
    assert_eq!(
        steel.energy.map(|(fuel, _)| fuel),
        Some(id(&catalogue, "coal"))
    );
    // Neither draws on the map: they are limited by what is brought to them.
    for building in [Building::Sawmill, Building::IndustrialMill] {
        assert_eq!(building.draws_on(), Resource::Inputs);
    }
}

#[test]
fn each_has_a_ladder_of_machinery_and_a_second_choice() {
    let catalogue = catalogue();
    for (building, good) in [
        (Building::Sawmill, "lumber"),
        (Building::IndustrialMill, "steel"),
    ] {
        let axes = catalogue.axes(building, id(&catalogue, good));
        assert_eq!(axes.len(), 2, "{building:?}");
        for (_, ways) in axes {
            assert!(ways.len() > 3, "{building:?}");
            assert_eq!(ways[0].build.0, 0, "the plain way has nothing to build");
            assert!(ways.iter().skip(1).all(|way| way.build.0 > 0));
        }
    }
}

#[test]
fn the_new_goods_are_made_to_order_and_have_buyers() {
    let catalogue = catalogue();
    for key in ["lumber", "steel"] {
        assert!(
            catalogue.is_made_to_order(id(&catalogue, key)),
            "{key} is wanted only once made"
        );
    }
    // Households buy metalware, so steel. They no longer buy lumber on its own:
    // what a home is built of goes into building it.
    let steel = id(&catalogue, "steel");
    assert!(
        catalogue
            .needs()
            .iter()
            .any(|need| need.goods.contains(&steel)),
        "no household wants steel"
    );
    // And the dry docks can use both.
    for (ship, way, material) in [
        ("wooden_ship", "sawn_frames", "lumber"),
        ("metal_ship", "steel_hulls", "steel"),
    ] {
        let mode = catalogue
            .mode(Building::DryDock, id(&catalogue, ship), way)
            .unwrap_or_else(|| panic!("no `{way}`"));
        assert!(
            mode.inputs
                .iter()
                .any(|&(good, _)| good == id(&catalogue, material))
        );
    }
}

#[test]
fn the_alloys_give_the_idle_metals_a_use() {
    let catalogue = catalogue();
    let steel = id(&catalogue, "steel");
    let used: Vec<moc_core::GoodId> = catalogue
        .modes_for(Building::IndustrialMill, steel)
        .iter()
        .flat_map(|mode| mode.inputs.iter().map(|&(good, _)| good))
        .collect();
    for metal in ["manganese", "nickel", "chromium", "tungsten"] {
        assert!(used.contains(&id(&catalogue, metal)), "{metal}");
    }
}

#[test]
fn a_glass_kiln_melts_sand_and_has_furnaces_and_finishes_to_choose() {
    let catalogue = catalogue();
    let glass = id(&catalogue, "glass");
    let recipe = catalogue
        .recipe_for(Building::Kiln, glass)
        .expect("a kiln makes glass");
    assert_eq!(recipe.input, id(&catalogue, "sand"));
    let axes = catalogue.axes(Building::Kiln, glass);
    assert_eq!(axes.len(), 2);
    for (_, ways) in axes {
        assert!(ways.len() > 3);
        assert_eq!(ways[0].build.0, 0);
    }
}
