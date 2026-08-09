//! The shipped economy content must load and satisfy every invariant.
//!
//! The unit tests in `economy` prove the loader rejects bad files; this proves
//! the file the game actually ships is not one of them.

use moc_core::{Building, Catalogue, Resource};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

#[test]
fn the_shipped_catalogue_loads() {
    let catalogue = catalogue();
    assert!(
        catalogue.len() > 60,
        "expected a full catalogue, got {}",
        catalogue.len()
    );
}

#[test]
fn every_building_has_something_to_extract() {
    // A building nothing can be specialised to would be buildable and useless.
    let catalogue = catalogue();
    for building in Building::ALL {
        let count = catalogue.extractable_by(building).count();
        assert!(count > 0, "{} extracts nothing", building.name());
    }
}

#[test]
fn the_goods_the_design_calls_for_are_present() {
    let catalogue = catalogue();
    for key in [
        // Hoosier limestone, the reason the quarry exists at all.
        "limestone",
        "marble",
        "slate",
        "clay",
        "gravel",
        "stone",
        "salt",
        // Crops named in the design.
        "barley",
        "sugarcane",
        "sugar_beets",
        "beets",
        "hemp",
        "flax",
        "tea",
        "coffee",
        "cacao",
        "indigo",
        "grapes",
        "olives",
        "millet",
        "rice",
        "wheat",
        "rye",
        "tobacco",
        "potatoes",
        "corn",
        "beans",
        "lentils",
        "poppies",
        "tulips",
        "sunflowers",
        "cotton",
        "soybeans",
        "oats",
        "agave",
        "coconuts",
        "bitter_melon",
        "pumpkin",
        "watermelon",
        "granite",
        // Pasture animals.
        "pigs",
        "silkworms",
        "camels",
        "water_buffalo",
        "yaks",
        "reindeer",
        "bees",
        "bison",
        "cattle",
        "goats",
        "sheep",
        "horses",
        "llamas",
        "alpacas",
        "chickens",
        "turkeys",
        // Marine.
        "fish",
        "crawfish",
        "lobster",
        "shrimp",
        "crabs",
        "shellfish",
        "whales",
        // Mines.
        "iron",
        "coal",
        "oil",
        "gold",
        "copper",
        "tin",
        "sulphur",
    ] {
        assert!(catalogue.by_key(key).is_some(), "`{key}` is missing");
    }
}

#[test]
fn limestone_comes_out_of_a_quarry() {
    let catalogue = catalogue();
    let limestone = catalogue.by_key("limestone").unwrap();
    assert_eq!(limestone.yield_from(Building::Quarry), Some(1.0));
    assert!(
        limestone.is_deposit(),
        "stone comes from deposits, not acreage"
    );
}

#[test]
fn coal_is_richer_underground_than_at_the_surface() {
    // The design's own worked example.
    let catalogue = catalogue();
    let coal = catalogue.by_key("coal").unwrap();
    let shaft = coal.yield_from(Building::Mineshaft).unwrap();
    let surface = coal.yield_from(Building::SurfaceMine).unwrap();
    assert!(shaft > surface, "coal should favour the shaft");
    assert!(surface > 0.0, "coal is genuinely present at the surface");
}

#[test]
fn iron_cannot_be_drilled() {
    // The other half of the example: some methods are impossible, not merely
    // poor, and the table has to be able to say so.
    let catalogue = catalogue();
    let iron = catalogue.by_key("iron").unwrap();
    assert!(iron.yield_from(Building::SurfaceMine).is_some());
    assert!(iron.yield_from(Building::Mineshaft).is_some());
    assert_eq!(iron.yield_from(Building::Drill), None);
}

#[test]
fn oil_and_gas_can_only_be_drilled() {
    let catalogue = catalogue();
    for key in ["oil", "natural_gas"] {
        let good = catalogue.by_key(key).unwrap();
        assert_eq!(
            good.methods.len(),
            1,
            "{key} should have exactly one method"
        );
        assert_eq!(good.yield_from(Building::Drill), Some(1.0));
    }
}

#[test]
fn crops_and_herds_draw_on_land_while_ores_draw_on_deposits() {
    let catalogue = catalogue();
    for key in ["wheat", "cotton", "cattle", "silkworms"] {
        let good = catalogue.by_key(key).unwrap();
        assert!(
            !good.is_deposit(),
            "{key} should compete for productive land"
        );
    }
    for key in ["iron", "coal", "marble", "diamonds"] {
        assert!(
            catalogue.by_key(key).unwrap().is_deposit(),
            "{key} is a deposit"
        );
    }
    let fish = catalogue.by_key("fish").unwrap();
    assert_eq!(
        fish.methods[0].building.draws_on(),
        Resource::MarineSpace,
        "fishing competes for water, not land"
    );
}

#[test]
fn every_building_has_a_price() {
    // A building with no price would be free, which is the sort of thing that
    // is only noticed once someone has built a thousand of them.
    let catalogue = catalogue();
    for building in Building::ALL {
        assert!(
            catalogue.cost(building) > moc_core::Money::ZERO,
            "{} is free",
            building.name()
        );
    }
}

#[test]
fn the_price_list_is_ordered_the_way_the_work_is() {
    // The ordering is the part that matters: a ploughed field is the cheapest
    // thing a country can do with its land, sinking a shaft is a serious
    // undertaking, and a drilled well is the most capital anything here asks
    // for — which is why oil belongs to whoever can afford to look for it.
    let catalogue = catalogue();
    let cost = |building| catalogue.cost(building);
    assert!(cost(Building::Pasture) < cost(Building::Field));
    assert!(cost(Building::Field) < cost(Building::Fishery));
    assert!(cost(Building::Fishery) < cost(Building::Quarry));
    assert!(cost(Building::Quarry) < cost(Building::SurfaceMine));
    assert!(cost(Building::SurfaceMine) < cost(Building::Mineshaft));
    assert!(cost(Building::Mineshaft) < cost(Building::Drill));
}

#[test]
fn the_goods_added_for_early_oil_are_present() {
    // Whale, walrus and sea-cow oil lit lamps before petroleum did.
    let catalogue = catalogue();
    for key in ["whales", "walruses", "stellers_sea_cow", "cassava", "gold"] {
        assert!(catalogue.by_key(key).is_some(), "`{key}` is missing");
    }
}
