//! Food Works: each sugar mill is a building subtype, and all of them make sugar.

use moc_core::{Building, Catalogue, GoodId, Resource};

const MILLS: [(&str, &str); 5] = [
    ("cane_sugar", "sugarcane"),
    ("beet_sugar", "sugar_beets"),
    ("corn_syrup", "corn"),
    ("palm_sugar", "coconuts"),
    ("agave_syrup", "agave"),
];

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn id(catalogue: &Catalogue, key: &str) -> GoodId {
    catalogue
        .id_of(key)
        .unwrap_or_else(|| panic!("no good `{key}`"))
}

#[test]
fn every_sugar_mill_takes_its_own_crop_and_makes_sugar() {
    let catalogue = catalogue();
    let sugar = id(&catalogue, "sugar");
    for (mill, crop) in MILLS {
        let mill = id(&catalogue, mill);
        let recipe = catalogue
            .recipe_for(Building::FoodWorks, mill)
            .unwrap_or_else(|| panic!("no recipe for {crop}"));
        assert_eq!(recipe.input, id(&catalogue, crop));
        let made = catalogue.outputs_of(mill, Building::FoodWorks);
        assert_eq!(made.len(), 1);
        assert_eq!(made[0].good, sugar, "{crop}");
        // The mill itself is only a name: what is sold is sugar.
        assert!(
            !catalogue
                .by_key(&catalogue.get(mill).unwrap().key)
                .unwrap()
                .is_traded()
        );
        for (_, ways) in catalogue.axes(Building::FoodWorks, mill) {
            assert!(ways.len() > 3);
            assert_eq!(ways[0].build.0, 0, "the plain way has nothing to build");
        }
    }
    assert_eq!(Building::FoodWorks.draws_on(), Resource::Inputs);
}

#[test]
fn sugar_is_food_and_wanted_only_once_made() {
    let catalogue = catalogue();
    let sugar = id(&catalogue, "sugar");
    assert!(catalogue.is_made_to_order(sugar));
    let good = catalogue.get(sugar).unwrap();
    assert!(good.is_traded());
    assert!(good.food.is_some(), "sugar is eaten");
}

#[test]
fn a_kiln_also_fires_bricks_from_clay_and_cement_from_limestone() {
    let catalogue = catalogue();
    for (product, input) in [("brick", "clay"), ("cement", "limestone")] {
        let good = id(&catalogue, product);
        let recipe = catalogue
            .recipe_for(Building::Kiln, good)
            .unwrap_or_else(|| panic!("no recipe for {product}"));
        assert_eq!(recipe.input, id(&catalogue, input));
        let axes = catalogue.axes(Building::Kiln, good);
        assert_eq!(axes.len(), 2, "{product}");
        assert!(axes.iter().all(|(_, ways)| ways.len() > 2));
    }
    // Clay and gravel had no buyer before.
    let used = |key: &str| {
        Building::ALL.iter().any(|&building| {
            catalogue
                .materials(building, None)
                .iter()
                .any(|&(good, _)| good == id(&catalogue, key))
        })
    };
    assert!(used("gravel"));
    assert!(used("brick"));
    assert!(used("cement"));
}
