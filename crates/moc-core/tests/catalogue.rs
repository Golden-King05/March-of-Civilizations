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
    assert_eq!(iron.yield_from(Building::BoreWell), None);
    assert_eq!(iron.yield_from(Building::OilWell), None);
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
        assert_eq!(good.yield_from(Building::OilWell), Some(1.0));
        // And specifically not out of the ancient one. A brine well is a hole
        // in the ground the same way a derrick is, and that is the whole of
        // what they have in common.
        assert_eq!(good.yield_from(Building::BoreWell), None);
    }
}

#[test]
fn a_brine_well_needs_no_technology_and_an_oil_well_needs_the_century() {
    // The split. Boring a hole and pumping brine back up it is Han dynasty
    // work, so a country in 1836 can already do it; boring a hole and finding
    // petroleum at the bottom is an entire industry that does not exist yet.
    let catalogue = catalogue();
    assert_eq!(catalogue.requires(Building::BoreWell), None);
    assert_eq!(
        catalogue.requires(Building::OilWell),
        Some("petroleum_drilling")
    );

    // The bore well has to be worth building on day one, or ungating it means
    // nothing: brine is the row that makes it real.
    let salt = catalogue.by_key("salt").unwrap();
    let brine = salt
        .methods
        .iter()
        .find(|method| method.building == Building::BoreWell)
        .expect("salt comes out of a brine well");
    assert_eq!(brine.requires, None, "brine has always been pumped");
    // And it is the worst of the three ways to get salt, which is why having
    // it early is not the same as having deep extraction early.
    assert!(brine.yield_fraction < salt.yield_from(Building::Mineshaft).unwrap());

    // What the well can reach *later* is gated one method at a time rather
    // than handed over with the building.
    for (good, method) in [("sulphur", "frasch_process"), ("potash", "solution_mining")] {
        let gated = catalogue
            .by_key(good)
            .unwrap()
            .methods
            .iter()
            .find(|m| m.building == Building::BoreWell)
            .unwrap_or_else(|| panic!("`{good}` should have a bore well row"))
            .requires
            .clone();
        assert_eq!(gated.as_deref(), Some(method), "`{good}` is gated late");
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
    // A hunting post improves nothing — it is a hut and a track next to game
    // that was already there — so nothing undercuts it.
    assert!(cost(Building::HuntingPost) < cost(Building::Pasture));
    assert!(cost(Building::Pasture) < cost(Building::Field));
    assert!(cost(Building::Field) < cost(Building::Fishery));
    assert!(cost(Building::Fishery) < cost(Building::Quarry));
    assert!(cost(Building::Quarry) < cost(Building::SurfaceMine));
    assert!(cost(Building::SurfaceMine) < cost(Building::Mineshaft));
    // A bored hole with a pump on it sits between an open cast and a sunk
    // shaft, and the derrick is still the most capital anything here asks for.
    assert!(cost(Building::SurfaceMine) < cost(Building::BoreWell));
    assert!(cost(Building::BoreWell) < cost(Building::Mineshaft));
    assert!(cost(Building::Mineshaft) < cost(Building::OilWell));
}

#[test]
fn every_technology_a_building_or_method_waits_on_is_real() {
    // The catalogue cannot check these itself: it is loaded without the tech
    // tree and has no way to look a key up. A typo here would gate a building
    // behind a technology that can never be researched, which is indistinguish-
    // able from removing it from the game.
    let catalogue = catalogue();
    let tree = moc_core::TechTree::load(std::path::Path::new("../../assets"))
        .expect("the shipped tech tree must load");
    for building in Building::ALL {
        if let Some(key) = catalogue.requires(building) {
            assert!(
                tree.by_key(key).is_some(),
                "{} waits on `{key}`, which is not a technology",
                building.name()
            );
        }
    }
    for good in catalogue.goods() {
        for method in &good.methods {
            if let Some(key) = &method.requires {
                assert!(
                    tree.by_key(key).is_some(),
                    "`{}` by {} waits on `{key}`, which is not a technology",
                    good.key,
                    method.building.key()
                );
            }
        }
    }
}

#[test]
fn an_oil_well_is_not_available_before_anyone_invents_one() {
    // The design's own case: a Victorian player must not be offered an oil
    // well in 1836, and must be able to see one coming in the tech tree.
    let catalogue = catalogue();
    assert_eq!(
        catalogue.requires(Building::OilWell),
        Some("petroleum_drilling")
    );
    assert_eq!(catalogue.requires(Building::Field), None);
    assert_eq!(catalogue.requires(Building::HuntingPost), None);
}

#[test]
fn the_oil_well_gate_opens_when_the_technology_lands() {
    // The other half of the gate, and the half a screenshot cannot show: the
    // drill has to *arrive*. A country at the 1836 frontier has not invented
    // petroleum drilling and one at the 2016 frontier plainly has, so the same
    // check that hides the building in the Grand Campaign reveals it in the
    // modern start.
    let catalogue = catalogue();
    let tree = moc_core::TechTree::load(std::path::Path::new("../../assets"))
        .expect("the shipped tech tree must load");
    let gate = tree
        .by_key(catalogue.requires(Building::OilWell).unwrap())
        .expect("the drill's technology exists");

    assert!(
        !tree.researched_by(1836).contains(gate),
        "nobody drills for oil in 1836"
    );
    assert!(
        tree.researched_by(1859).contains(gate),
        "Drake's well is 1859, so the gate opens that year"
    );
    assert!(
        tree.researched_by(2016).contains(gate),
        "the modern start begins with it"
    );
}

#[test]
fn the_species_the_world_had_already_lost_are_dated() {
    // A start date decides whether these are in the game at all. The ones whose
    // extinction falls inside the playable era are deliberately undated, since
    // causing or preventing them is the point of the hunting post.
    let catalogue = catalogue();
    for (key, gone) in [("dodo", 1662), ("moa", 1440), ("stellers_sea_cow", 1768)] {
        let good = catalogue.by_key(key).unwrap();
        assert_eq!(good.until_year, Some(gone), "`{key}` should end in {gone}");
        assert!(
            !good.exists_in(1836),
            "`{key}` is not in the Grand Campaign"
        );
        assert!(
            good.exists_in(gone - 100),
            "`{key}` should exist before then"
        );
    }
    for key in ["great_auk", "passenger_pigeon", "bison_game", "whales"] {
        let good = catalogue.by_key(key).unwrap();
        assert_eq!(good.until_year, None, "`{key}` is the player's to lose");
        assert!(good.exists_in(1836));
    }
}

#[test]
fn a_hunting_post_takes_what_is_already_there() {
    let catalogue = catalogue();
    assert_eq!(
        Building::HuntingPost.draws_on(),
        Resource::Wilderness,
        "hunting draws on wild country, not on farmland"
    );
    // Where an animal can be both hunted and herded, the herd is better: a
    // farmed animal is bred for the purpose and does not have to be found.
    for key in ["elephants", "ducks", "geese"] {
        let good = catalogue.by_key(key).unwrap();
        let hunted = good.yield_from(Building::HuntingPost).unwrap();
        let herded = good.yield_from(Building::Pasture).unwrap();
        assert!(
            hunted < herded,
            "`{key}` should be better herded than hunted"
        );
    }
    // And most game cannot be herded at all.
    for key in ["deer", "bison_game", "great_auk", "passenger_pigeon"] {
        let good = catalogue.by_key(key).unwrap();
        assert_eq!(good.yield_from(Building::Pasture), None, "`{key}` is wild");
        assert_eq!(good.yield_from(Building::HuntingPost), Some(1.0));
    }
}

#[test]
fn the_dodo_is_kept_rather_than_hunted() {
    // The user's own case: a dodo is penned like a chicken, not stalked.
    let catalogue = catalogue();
    let dodo = catalogue.by_key("dodo").unwrap();
    assert_eq!(dodo.yield_from(Building::Pasture), Some(1.0));
    assert_eq!(dodo.yield_from(Building::HuntingPost), None);
}

#[test]
fn the_goods_added_for_early_oil_are_present() {
    // Whale, walrus and sea-cow oil lit lamps before petroleum did.
    let catalogue = catalogue();
    for key in ["whales", "walruses", "stellers_sea_cow", "cassava", "gold"] {
        assert!(catalogue.by_key(key).is_some(), "`{key}` is missing");
    }
}
