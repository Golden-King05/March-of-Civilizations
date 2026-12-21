//! Bananas, guano, sand and lithium: each is a good with a way of getting it, and the ones that feed or smelt are wired up.

use moc_core::{Building, Catalogue};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn good<'a>(catalogue: &'a Catalogue, key: &str) -> &'a moc_core::Good {
    let id = catalogue
        .id_of(key)
        .unwrap_or_else(|| panic!("no good `{key}`"));
    catalogue.get(id).unwrap()
}

#[test]
fn bananas_are_a_field_crop_that_feeds_people_a_little_less_than_potatoes_do_not() {
    let catalogue = catalogue();
    let bananas = good(&catalogue, "bananas");
    assert_eq!(bananas.category, "produce");
    assert_eq!(bananas.yield_from(Building::Field), Some(1.0));
    let food = bananas.food.expect("bananas are eaten");
    // Mostly starch and sugar, with a little of everything else, and light for their size, like the other fruit.
    assert!(
        food.calories >= 2.0 && food.calories <= 5.0,
        "{}",
        food.calories
    );
    assert!(food.share[moc_core::economy::Nutrient::Carbs.index()] > 0.8);
    let potatoes = good(&catalogue, "potatoes").food.unwrap();
    assert!((food.calories - potatoes.calories).abs() <= 1.0);
}

#[test]
fn guano_is_scraped_from_the_surface_and_sand_is_quarried() {
    let catalogue = catalogue();
    let guano = good(&catalogue, "guano");
    assert_eq!(guano.category, "mineral");
    assert!(guano.yield_from(Building::SurfaceMine).is_some());
    assert!(
        guano.yield_from(Building::Mineshaft).is_none(),
        "nobody tunnels for guano"
    );
    let sand = good(&catalogue, "sand");
    assert_eq!(sand.category, "stone");
    assert!(sand.yield_from(Building::Quarry).is_some());
    assert!(sand.yield_from(Building::Field).is_none());
}

#[test]
fn lithium_waits_for_the_grid_to_be_dug_or_smelted() {
    let catalogue = catalogue();
    let lithium = good(&catalogue, "lithium");
    assert_eq!(lithium.category, "metal");
    assert_eq!(good(&catalogue, "lithium_ore").category, "ore");
    for building in [
        Building::SurfaceMine,
        Building::Mineshaft,
        Building::BoreWell,
    ] {
        let method = lithium
            .methods
            .iter()
            .find(|method| method.building == building)
            .unwrap_or_else(|| panic!("{building:?} cannot reach lithium"));
        assert!(
            method.requires.is_some(),
            "{building:?} should wait on the grid"
        );
    }
}
