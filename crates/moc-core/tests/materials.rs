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

#[test]
fn the_materials_are_a_pyramid_that_can_be_climbed_from_nothing() {
    let catalogue = catalogue();
    // Start with nothing built. A building can be raised once everything in its bill can be made, and what it
    // makes can be made once it is raised and everything it is made from can be. Go round until nothing is new.
    let mut made: std::collections::BTreeSet<moc_core::GoodId> = Default::default();
    let every: Vec<(Building, Option<moc_core::GoodId>)> = Building::ALL
        .iter()
        .flat_map(|&building| {
            let subtypes: Vec<_> = catalogue
                .extractable_by(building)
                .map(|good| Some(good.id))
                .collect();
            if subtypes.is_empty() {
                vec![(building, None)]
            } else {
                subtypes.into_iter().map(|good| (building, good)).collect()
            }
        })
        .collect();
    let raisable = |made: &std::collections::BTreeSet<moc_core::GoodId>,
                    building: Building,
                    good: Option<moc_core::GoodId>| {
        catalogue
            .materials(building, good)
            .iter()
            .all(|(material, _)| made.contains(material))
    };
    loop {
        let before = made.len();
        for &(building, good) in &every {
            let Some(good) = good else {
                continue;
            };
            if !raisable(&made, building, Some(good)) {
                continue;
            }
            if let Some(recipe) = catalogue.recipe_for(building, good)
                && building.draws_on() == Resource::Inputs
                && !made.contains(&recipe.input)
            {
                continue;
            }
            made.insert(good);
            made.extend(
                catalogue
                    .outputs_of(good, building)
                    .iter()
                    .map(|output| output.good),
            );
        }
        if made.len() == before {
            break;
        }
    }
    for material in [
        "wood", "stone", "lumber", "iron", "steel", "glass", "brick", "cement",
    ] {
        assert!(made.contains(&id(&catalogue, material)), "no {material}");
    }
    for (building, good) in every {
        assert!(
            raisable(&made, building, good),
            "{building:?} {good:?} can never be raised"
        );
    }
    // The ground everything stands on takes nothing.
    for building in [
        Building::Field,
        Building::Pasture,
        Building::LumberCamp,
        Building::Quarry,
        Building::PublicWorks,
    ] {
        assert!(
            catalogue.materials(building, None).is_empty(),
            "{building:?}"
        );
    }
}

#[test]
fn a_skyscraper_takes_steel_glass_and_cement_and_a_house_lumber_and_brick() {
    let catalogue = catalogue();
    let takes = |kind: &str| -> Vec<moc_core::GoodId> {
        catalogue
            .materials(Building::Housing, Some(id(&catalogue, kind)))
            .iter()
            .map(|(good, _)| *good)
            .collect()
    };
    assert!(takes("skyscraper").contains(&id(&catalogue, "steel")));
    assert!(takes("skyscraper").contains(&id(&catalogue, "glass")));
    assert!(takes("skyscraper").contains(&id(&catalogue, "cement")));
    assert_eq!(
        takes("single_family"),
        [id(&catalogue, "lumber"), id(&catalogue, "brick")]
    );
}

#[test]
fn a_standing_building_wants_a_little_of_its_materials_every_week() {
    let catalogue = catalogue();
    let owner = moc_core::CountryTag::new("USA").unwrap();
    let mut ledger = moc_core::IndustryLedger::default();
    let plot = moc_core::Plot {
        state: 1,
        province: 1,
        owner,
    };
    ledger.place(plot, Building::Housing, 100);
    ledger.assign(plot, Building::Housing, id(&catalogue, "skyscraper"), 100);
    let operations = moc_core::market::operations(&ledger, owner, &catalogue);
    let wanted = moc_core::construction::upkeep_demand(&operations, &catalogue);
    // A hundred towers at eighteen steel to build: under two a week to keep up.
    let steel = wanted[&id(&catalogue, "steel")];
    assert!((steel - 1.8).abs() < 1e-4, "{steel}");
    assert!(wanted.contains_key(&id(&catalogue, "glass")));
}

#[test]
fn an_industrial_mill_also_makes_tools_from_iron_and_machinery_from_steel() {
    let catalogue = catalogue();
    for (product, input) in [("tools", "iron"), ("machinery", "steel")] {
        let good = id(&catalogue, product);
        let recipe = catalogue
            .recipe_for(Building::IndustrialMill, good)
            .unwrap_or_else(|| panic!("no recipe for {product}"));
        assert_eq!(recipe.input, id(&catalogue, input));
        assert!(catalogue.is_made_to_order(good), "{product}");
        // Its own ways of working, and none of the steel furnaces.
        let keys: Vec<&str> = catalogue
            .modes_for(Building::IndustrialMill, good)
            .iter()
            .map(|mode| mode.key.as_str())
            .collect();
        assert!(keys.len() > 8, "{keys:?}");
        assert!(!keys.contains(&"bessemer_converters"), "{product}");
    }
    let tools = id(&catalogue, "tools");
    assert!(
        catalogue
            .needs()
            .iter()
            .any(|need| need.goods.contains(&tools)),
        "no household wants tools"
    );
    let built_with = |building, key: &str| {
        catalogue
            .materials(building, None)
            .iter()
            .any(|&(good, _)| good == id(&catalogue, key))
    };
    assert!(built_with(Building::FossilPowerPlant, "machinery"));
    assert!(built_with(Building::DryDock, "tools"));
    // Nothing on the way to making them takes them, or nobody could start.
    for building in [
        Building::Sawmill,
        Building::Kiln,
        Building::Smelter,
        Building::IndustrialMill,
        Building::Mineshaft,
    ] {
        assert!(!built_with(building, "tools"), "{building:?}");
        assert!(!built_with(building, "machinery"), "{building:?}");
    }
}
