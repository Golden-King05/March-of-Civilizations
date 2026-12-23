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

#[test]
fn hives_give_honey_and_wax_and_take_no_ground_from_anything() {
    let catalogue = catalogue();
    let bees = id(&catalogue, "bees");
    let made: Vec<GoodId> = catalogue
        .outputs_of(bees, Building::Apiary)
        .iter()
        .map(|output| output.good)
        .collect();
    assert!(made.contains(&id(&catalogue, "honey")));
    assert!(made.contains(&id(&catalogue, "wax")));
    assert_eq!(Building::Apiary.draws_on(), Resource::Forage);
    for other in [Building::Field, Building::Pasture, Building::HuntingPost] {
        assert_ne!(other.draws_on(), Resource::Forage, "{other:?}");
    }
}

#[test]
fn candles_are_made_from_beeswax_or_soy_and_wanted_for_light_and_pleasure() {
    let catalogue = catalogue();
    let candles = id(&catalogue, "candles");
    for (maker, wax) in [("beeswax_candles", "wax"), ("soy_candles", "soybeans")] {
        let maker = id(&catalogue, maker);
        let recipe = catalogue
            .recipe_for(Building::CandleMaker, maker)
            .unwrap_or_else(|| panic!("no recipe from {wax}"));
        assert_eq!(recipe.input, id(&catalogue, wax));
        let made = catalogue.outputs_of(maker, Building::CandleMaker);
        assert_eq!(made[0].good, candles);
    }
    for want in ["lighting", "luxuries"] {
        assert!(
            catalogue
                .needs()
                .iter()
                .any(|need| need.key == want && need.goods.contains(&candles)),
            "{want} does not take candles"
        );
    }
    assert!(catalogue.is_made_to_order(candles));
}

#[test]
fn a_cannery_cans_meat_fish_beans_and_milk_and_a_creamery_churns_butter() {
    let catalogue = catalogue();
    for (building, product, input) in [
        (Building::Cannery, "canned_meat", "meat"),
        (Building::Cannery, "canned_fish", "fish"),
        (Building::Cannery, "canned_beans", "beans"),
        (Building::Cannery, "condensed_milk", "milk"),
        (Building::Creamery, "butter", "milk"),
    ] {
        let good = id(&catalogue, product);
        let recipe = catalogue
            .recipe_for(building, good)
            .unwrap_or_else(|| panic!("no recipe for {product}"));
        assert_eq!(recipe.input, id(&catalogue, input));
        assert!(catalogue.is_made_to_order(good), "{product}");
        assert!(catalogue.get(good).unwrap().food.is_some(), "{product}");
    }
    // Salt, which only one cloth used before, preserves the cans and the butter.
    let salt = id(&catalogue, "salt");
    for (building, product) in [
        (Building::Cannery, "canned_fish"),
        (Building::Creamery, "butter"),
    ] {
        assert!(
            catalogue
                .modes_for(building, id(&catalogue, product))
                .iter()
                .any(|mode| mode.inputs.iter().any(|&(good, _)| good == salt))
        );
    }
}

const CHEESES: [&str; 21] = [
    "cheddar",
    "gouda",
    "swiss_cheese",
    "parmigiano_reggiano",
    "brie",
    "blue_cheese",
    "feta",
    "white_cheese",
    "mozzarella",
    "cream_cheese",
    "paneer",
    "roquefort",
    "camembert",
    "comte",
    "chevre",
    "epoisses",
    "gorgonzola",
    "pecorino_romano",
    "taleggio",
    "buffalo_mozzarella",
    "burrata",
];

#[test]
fn a_farmhouse_or_a_factory_makes_any_of_the_cheeses() {
    let catalogue = catalogue();
    assert!(Building::Creamery.can_become(Building::FactoryCreamery));
    for key in CHEESES {
        let cheese = id(&catalogue, key);
        assert!(catalogue.is_made_to_order(cheese), "{key}");
        assert!(catalogue.get(cheese).unwrap().food.is_some(), "{key}");
        let takes = |building| {
            let recipe = catalogue
                .recipe_for(building, cheese)
                .unwrap_or_else(|| panic!("no recipe for {key}"));
            assert_eq!(recipe.input, id(&catalogue, "milk"), "{key}");
            recipe.per_unit
        };
        // A factory makes five times as much out of five times the milk.
        let (farm, factory) = (takes(Building::Creamery), takes(Building::FactoryCreamery));
        assert!((farm / factory - 5.0).abs() < 0.01, "{key}");
        assert_eq!(
            catalogue.outputs_of(cheese, Building::FactoryCreamery)[0].amount,
            5.0
        );
    }
}

#[test]
fn the_fine_cheeses_are_a_pleasure_of_the_better_off() {
    let catalogue = catalogue();
    let fine = catalogue
        .needs()
        .iter()
        .find(|need| need.key == "fine_cheese")
        .expect("a need for fine cheese");
    assert!(fine.min_tier >= 6);
    for key in ["roquefort", "camembert", "parmigiano_reggiano", "burrata"] {
        assert!(fine.goods.contains(&id(&catalogue, key)), "{key}");
    }
    assert!(!fine.goods.contains(&id(&catalogue, "cheddar")));
}

#[test]
fn salt_answers_a_want_that_nothing_else_does() {
    let catalogue = catalogue();
    let salt = catalogue
        .needs()
        .iter()
        .find(|need| need.key == "salt")
        .expect("households want salt");
    assert_eq!(salt.goods, [id(&catalogue, "salt")]);
    assert_eq!(salt.min_tier, 0, "everyone wants it");
}

#[test]
fn with_expanded_goods_a_cheese_keeps_to_its_own_milk() {
    let catalogue = Catalogue::load_expanded(std::path::Path::new("../../assets"))
        .expect("the expanded catalogue must load");
    for (cheese, milk) in [
        ("feta", "sheep_milk"),
        ("chevre", "goat_milk"),
        ("buffalo_mozzarella", "buffalo_milk"),
        ("cheddar", "cows_milk"),
        ("paneer", "milk"),
    ] {
        for building in [Building::Creamery, Building::FactoryCreamery] {
            let recipe = catalogue
                .recipe_for(building, id(&catalogue, cheese))
                .unwrap();
            assert_eq!(recipe.input, id(&catalogue, milk), "{cheese}");
        }
    }
}

#[test]
fn american_cheese_and_artificial_parmesan_come_only_out_of_factories() {
    let catalogue = catalogue();
    for key in ["american_cheese", "artificial_parmesan"] {
        let good = id(&catalogue, key);
        assert!(catalogue.recipe_for(Building::Creamery, good).is_none());
        assert!(
            catalogue
                .recipe_for(Building::FactoryCreamery, good)
                .is_some()
        );
        assert!(catalogue.protection(good).is_none());
    }
}

#[test]
fn a_protected_cheese_takes_the_milk_of_its_home_and_only_herds_there_give_it() {
    let catalogue = catalogue();
    let cheese = id(&catalogue, "parmigiano_reggiano");
    let row = catalogue.protection(cheese).expect("protected");
    assert_eq!(row.herd, id(&catalogue, "cattle"));
    for building in [Building::Creamery, Building::FactoryCreamery] {
        let recipe = catalogue.recipe_for(building, cheese).unwrap();
        assert_eq!(recipe.mark, Some(row.mark));
    }
    // Marked milk is not eaten and never leaves the country.
    let mark = catalogue.get(row.mark).unwrap();
    assert!(!mark.is_traded() && mark.food.is_none());
    // A herd gives it in the home of the cheese and nowhere else.
    let owner = moc_core::CountryTag::new("ITA").unwrap();
    let mut ledger = moc_core::IndustryLedger::default();
    let plot = |province| moc_core::Plot {
        state: 1,
        province,
        owner,
    };
    for province in [1, 2] {
        ledger.place(plot(province), Building::Pasture, 4);
        ledger.assign(
            plot(province),
            Building::Pasture,
            id(&catalogue, "cattle"),
            4,
        );
    }
    ledger.set_marks([(1, vec![row.mark])].into());
    for operation in moc_core::market::operations(&ledger, owner, &catalogue) {
        let marked = operation
            .outputs
            .iter()
            .find(|(good, _)| *good == row.mark)
            .map(|(_, amount)| *amount);
        let milk = operation
            .outputs
            .iter()
            .find(|(good, _)| *good == id(&catalogue, "milk"))
            .map(|(_, amount)| *amount);
        assert_eq!(marked, milk.filter(|_| operation.province == 1));
    }
}
