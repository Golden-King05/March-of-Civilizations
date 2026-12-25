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
fn a_pasture_yields_products_rather_than_animals() {
    // The reframing: a sheep pasture is not a pile of sheep, and what makes it
    // worth keeping sheep rather than cattle is that wool comes first.
    let catalogue = catalogue();
    let sheep = catalogue.id_of("sheep").unwrap();
    let outputs = catalogue.outputs_of(sheep, Building::Pasture);
    let named: Vec<&str> = outputs
        .iter()
        .map(|output| catalogue.get(output.good).unwrap().key.as_str())
        .collect();
    assert!(named.contains(&"wool"), "got {named:?}");
    assert!(named.contains(&"meat"), "got {named:?}");
    let wool = outputs
        .iter()
        .find(|o| catalogue.get(o.good).unwrap().key == "wool")
        .unwrap();
    let meat = outputs
        .iter()
        .find(|o| catalogue.get(o.good).unwrap().key == "meat")
        .unwrap();
    assert!(wool.amount > meat.amount, "wool first, mutton second");
}

#[test]
fn a_crop_with_no_outputs_row_simply_produces_itself() {
    // Which is why the file is short. Four hundred identity rows would say
    // nothing at all.
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    let outputs = catalogue.outputs_of(wheat, Building::Field);
    assert_eq!(outputs.len(), 1);
    assert_eq!(outputs[0].good, wheat);
    assert_eq!(outputs[0].amount, 1.0);
}

#[test]
fn a_kept_elephant_and_a_hunted_one_yield_different_things() {
    // The one case the per-building column exists for. A working herd gives up
    // a little ivory over the years; a hunted one is the trade that emptied a
    // continent.
    let catalogue = catalogue();
    let elephants = catalogue.id_of("elephants").unwrap();
    let ivory = catalogue.id_of("ivory").unwrap();
    let kept = catalogue.outputs_of(elephants, Building::Pasture);
    let hunted = catalogue.outputs_of(elephants, Building::HuntingPost);
    let ivory_from = |outputs: &[moc_core::Output]| {
        outputs
            .iter()
            .find(|output| output.good == ivory)
            .map(|output| output.amount)
            .unwrap()
    };
    assert!(
        ivory_from(&hunted) > ivory_from(&kept),
        "hunting is what the ivory trade was"
    );
}

#[test]
fn the_oil_press_makes_oil_out_of_crops() {
    // The first building in the game that consumes a good to make another.
    let catalogue = catalogue();
    for (crop, oil) in [
        ("olives", "olive_oil"),
        ("coconuts", "coconut_oil"),
        ("oil_palm", "palm_oil"),
        ("sunflowers", "sunflower_oil"),
        ("flax", "linseed_oil"),
        ("soybeans", "soybean_oil"),
    ] {
        let output = catalogue
            .id_of(oil)
            .unwrap_or_else(|| panic!("`{oil}` missing"));
        let recipe = catalogue
            .recipe_for(Building::OilPress, output)
            .unwrap_or_else(|| panic!("no press recipe for `{oil}`"));
        assert_eq!(recipe.input, catalogue.id_of(crop).unwrap());
        assert!(recipe.per_unit > 0.0);
        // And the press is a real specialisation, so it lists like anything else.
        assert_eq!(
            catalogue
                .get(output)
                .unwrap()
                .yield_from(Building::OilPress),
            Some(1.0)
        );
    }
    // Copra is most of the way to being oil already and an olive is mostly
    // water, which is why one was worth shipping across an ocean and the other
    // was pressed where it grew.
    let coconut = catalogue
        .recipe_for(Building::OilPress, catalogue.id_of("coconut_oil").unwrap())
        .unwrap();
    let olive = catalogue
        .recipe_for(Building::OilPress, catalogue.id_of("olive_oil").unwrap())
        .unwrap();
    assert!(coconut.per_unit > olive.per_unit);
}

#[test]
fn a_press_is_limited_by_supply_rather_than_by_the_map() {
    let catalogue = catalogue();
    assert_eq!(Building::OilPress.draws_on(), Resource::Inputs);
    // And it still costs money, which is the only limit that applies.
    assert!(catalogue.cost(Building::OilPress) > moc_core::Money::ZERO);
    // A press is old. Nothing gates it, so it is offered from the first day of
    // any campaign — which is what puts its card in the Building panel in 1836
    // beside the field and the hunting post.
    assert_eq!(catalogue.requires(Building::OilPress), None);
    // The panel hides a building only when its technology is missing, so an
    // ungated one is always listed. Pinning the list keeps a later gate from
    // quietly removing a building from the game.
    let gated: Vec<&str> = Building::ALL
        .into_iter()
        .filter(|&building| catalogue.requires(building).is_some())
        .map(Building::key)
        .collect();
    assert_eq!(
        gated,
        [
            "oil_well",
            "fossil_power_plant",
            "renewable_power_plant",
            "nuclear_power_plant",
            "substation",
            "pipeline",
            "factory_creamery",
            "refinery",
            "industrial_bakery",
            "parts_works",
            "vehicle_plant"
        ],
        "only the oil well, the refinery, the power plants, the substation, the pipeline and the factories are \
         gated behind a technology"
    );
}

#[test]
fn a_recipe_that_loses_money_is_no_longer_a_content_error() {
    // This used to be an invariant: an output priced below its input could
    // never run, so the loader had to reject it. Prices are discovered now, so
    // the question has no answer at load time — a press is worth running or not
    // depending on what the country it stands in wants, and that changes week
    // to week. What the catalogue still owes is a real input and a real output.
    let catalogue = catalogue();
    for recipe in catalogue.recipes() {
        assert_ne!(
            recipe.input, recipe.output,
            "a recipe must change something"
        );
        assert!(recipe.per_unit > 0.0);
        assert!(catalogue.get(recipe.input).is_some());
        assert!(catalogue.get(recipe.output).is_some());
    }
}

#[test]
fn every_need_can_be_met_and_has_a_substitute() {
    let catalogue = catalogue();
    assert!(!catalogue.needs().is_empty(), "people must want something");
    for need in catalogue.needs() {
        assert!(
            need.per_capita > 0.0,
            "`{}` is wanted in no quantity at all",
            need.key
        );
        // Salt is the exception: nothing else does what it does.
        if need.key == "salt" {
            continue;
        }
        assert!(
            need.goods.len() > 1,
            "`{}` has one good and so no substitute; a shortage in it would have \
             nowhere to go",
            need.key
        );
    }
    // Eating is not a need with a list of goods; it is a diet, worked out from
    // what the goods are made of. The catalogue must have one, and it must be
    // answerable from each nutrient by more than one good, or a single failed
    // harvest could leave a country short of that nutrient with nowhere to turn.
    let diet = catalogue.diet().expect("people eat");
    assert!(diet.calories_per_capita > 0.0);
    // Fibre is never most of anything, so what counts as a source differs: a
    // tenth of a food is plenty to count, a half of it is what carbohydrate needs.
    let source_share = [0.5, 0.3, 0.4, 0.10];
    for nutrient in moc_core::economy::Nutrient::ALL {
        let sources = catalogue
            .goods()
            .iter()
            .filter(|good| {
                good.food.is_some_and(|food| {
                    food.share[nutrient.index()] >= source_share[nutrient.index()]
                })
            })
            .count();
        assert!(sources > 1, "{nutrient:?} has {sources} source(s)");
        assert!(diet.minimum[nutrient.index()] <= diet.target[nutrient.index()]);
    }
    for key in ["wheat", "rice", "potatoes", "meat", "fish", "cooking_oil"] {
        let id = catalogue.id_of(key).unwrap();
        assert!(catalogue.get(id).unwrap().food.is_some(), "`{key}` is food");
    }
}

#[test]
fn the_products_the_design_calls_for_are_present() {
    let catalogue = catalogue();
    for key in [
        "meat",
        "milk",
        "wool",
        "leather",
        "furs",
        "eggs",
        "honey",
        "wax",
        "silk",
        "ivory",
        "tallow",
        "feathers",
        "whale_oil",
        "musk",
        "horn",
        "olive_oil",
        "palm_oil",
        "coconut_oil",
        "avocados",
    ] {
        assert!(catalogue.by_key(key).is_some(), "`{key}` is missing");
    }
    // The field grows the fruit and the press makes the oil, so these are two
    // different goods with two different jobs.
    let oil_palm = catalogue.by_key("oil_palm").unwrap();
    assert_eq!(oil_palm.yield_from(Building::Field), Some(1.0));
    assert_eq!(oil_palm.yield_from(Building::OilPress), None);
    let palm_oil = catalogue.by_key("palm_oil").unwrap();
    assert_eq!(palm_oil.yield_from(Building::Field), None);
    assert_eq!(palm_oil.yield_from(Building::OilPress), Some(1.0));
}

#[test]
fn the_goods_added_for_early_oil_are_present() {
    // Whale, walrus and sea-cow oil lit lamps before petroleum did.
    let catalogue = catalogue();
    for key in ["whales", "walruses", "stellers_sea_cow", "cassava", "gold"] {
        assert!(catalogue.by_key(key).is_some(), "`{key}` is missing");
    }
}

#[test]
fn a_deposit_gives_room_only_to_the_mine_that_can_reach_it() {
    use moc_core::Access;
    let catalogue = catalogue();
    // Iron can be mined either way; where it lies decides which.
    let deep = moc_core::Pools::default().with_deposits_by_access(
        &catalogue,
        [
            ("iron", 4, Access::Underground),
            ("coal", 2, Access::Either),
        ],
    );
    assert_eq!(
        deep.mineshaft, 6,
        "a shaft follows the seam and takes the coal too"
    );
    assert_eq!(deep.surface_mine, 2, "a surface mine reaches only the coal");
    let shallow = moc_core::Pools::default()
        .with_deposits_by_access(&catalogue, [("iron", 4, Access::Surface)]);
    assert_eq!(shallow.surface_mine, 4);
    assert_eq!(shallow.mineshaft, 0, "no shaft is sunk into an outcrop");
    // Wells and quarries do not mind.
    let wells = moc_core::Pools::default().with_deposits_by_access(
        &catalogue,
        [
            ("oil", 2, Access::Underground),
            ("limestone", 3, Access::Surface),
        ],
    );
    assert_eq!((wells.oil_well, wells.quarry), (2, 3));
}

#[test]
fn deposits_give_room_to_exactly_the_buildings_that_can_work_them() {
    // Against the shipped extraction table: iron can be mined at the surface
    // and underground but never quarried, limestone only quarried, and oil
    // only drilled — so a province with all three has room for each building
    // in proportion to what it can actually reach.
    let catalogue = catalogue();
    let pools = moc_core::Pools::default().with_deposits(
        &catalogue,
        [("iron", 4), ("limestone", 3), ("oil", 2), ("not_a_good", 9)],
    );
    assert_eq!(pools.mineshaft, 4, "iron by mineshaft");
    assert_eq!(pools.surface_mine, 4, "iron by surface mine");
    assert_eq!(pools.quarry, 3, "limestone by quarry, and nothing else");
    assert_eq!(pools.oil_well, 2, "oil by well");
    assert_eq!(pools.bore_well, 0, "nothing here a bore well can reach");
    assert_eq!(
        pools.productive_land, 0,
        "deposits are not farmland, and an unknown good adds nothing"
    );
}

#[test]
fn the_income_ladder_has_nine_tiers_with_the_median_in_the_middle() {
    let catalogue = catalogue();
    let income = catalogue.income().expect("people are paid");
    assert_eq!(income.tiers.len(), 9);
    assert_eq!(income.middle(), 5);
    // An income exactly at the median is the middle tier, and the ends are ends.
    assert_eq!(income.tier_of(1.0, 1.0), 5);
    assert_eq!(income.tier_of(0.0, 1.0), 1);
    assert_eq!(income.tier_of(100.0, 1.0), 9);
    // The better off save more.
    for pair in income.tiers.windows(2) {
        assert!(pair[1].savings >= pair[0].savings);
    }
}

#[test]
fn every_building_employs_people() {
    let catalogue = catalogue();
    for building in moc_core::Building::ALL {
        // Housing is the one building nobody works in: a home stands on its own.
        if building == moc_core::Building::Housing {
            continue;
        }
        assert!(
            catalogue.jobs(building) > 0,
            "{} employs nobody",
            building.key()
        );
    }
}

#[test]
fn subsistence_just_covers_what_people_need_at_ordinary_prices() {
    // The line the whole income design leans on: a person with no job can
    // afford to live at the going price, and not much better. A country with
    // no industry is one price rise from hunger; it does not start hungry.
    let catalogue = catalogue();
    let income = catalogue.income().unwrap();
    let diet = catalogue.diet().unwrap();
    let price = moc_core::market::EQUILIBRIUM_PRICE;
    let wheat = catalogue
        .get(catalogue.id_of("wheat").unwrap())
        .unwrap()
        .food
        .unwrap();
    let food = diet.calories_per_capita / wheat.calories * price;
    let basics: f32 = catalogue
        .needs()
        .iter()
        .filter(|need| need.key != "luxuries" && need.key != "food")
        .map(|need| need.per_capita * price)
        .sum();
    let needs = food + basics;
    assert!(
        income.subsistence >= needs,
        "{} < {needs}",
        income.subsistence
    );
    assert!(
        income.subsistence <= needs * 2.0,
        "{} > 2x {needs}",
        income.subsistence
    );
}

#[test]
fn a_smelter_makes_aluminium_from_bauxite_and_a_great_deal_of_electricity() {
    let catalogue = catalogue();
    let aluminium = catalogue.id_of("aluminium").unwrap();
    let bauxite = catalogue.id_of("bauxite").unwrap();
    let electricity = catalogue.electricity().unwrap();
    let recipe = catalogue
        .recipe_for(Building::Smelter, aluminium)
        .expect("the smelter's first specialisation is aluminium");
    assert_eq!(recipe.input, bauxite);
    // Real bauxite needed per tonne of metal is four or five.
    let ore = 1.0 / recipe.per_unit;
    assert!((4.0..6.0).contains(&ore), "{ore} bauxite per aluminium");
    // And the power is more than the ore: that is the point of the metal. It is
    // electricity, and not coal, because that is what the process actually uses.
    let (fuel, amount) = recipe.energy.expect("smelting aluminium takes power");
    assert_eq!(fuel, electricity);
    assert!(amount > ore, "{amount} electricity against {ore} bauxite");
    // The specialisation waits on a technology that is in the tree, while the
    // building itself waits on nothing.
    assert_eq!(recipe.requires.as_deref(), Some("hall_heroult_process"));
    assert_eq!(catalogue.requires(Building::Smelter), None);
    assert_eq!(
        catalogue
            .get(aluminium)
            .unwrap()
            .method_requires(Building::Smelter),
        Some("hall_heroult_process")
    );
    let tree = moc_core::TechTree::load(std::path::Path::new("../../assets")).unwrap();
    assert!(tree.by_key("hall_heroult_process").is_some());
    // Smelters run on what is brought to them and so are not limited by the map.
    assert_eq!(Building::Smelter.draws_on(), moc_core::Resource::Inputs);
}

#[test]
fn a_working_smelter_asks_the_market_for_ore_and_for_electricity() {
    use moc_core::{CountryTag, Plot, Pools};
    let catalogue = catalogue();
    let owner = CountryTag::new("USA").unwrap();
    let plot = Plot {
        state: 1,
        province: 3,
        owner,
    };
    let aluminium = catalogue.id_of("aluminium").unwrap();
    let mut ledger = moc_core::IndustryLedger::default();
    ledger
        .build(plot, Building::Smelter, 2, Pools::default())
        .unwrap();
    ledger.assign(plot, Building::Smelter, aluminium, 2);
    let operations = moc_core::market::operations(&ledger, owner, &catalogue);
    assert_eq!(operations.len(), 1);
    let wants = |key: &str| {
        let good = catalogue.id_of(key).unwrap();
        operations[0]
            .inputs
            .iter()
            .find(|(input, _)| *input == good)
            .map(|(_, amount)| *amount)
    };
    let recipe = catalogue.recipe_for(Building::Smelter, aluminium).unwrap();
    // Two smelters, a unit each: that much aluminium, that much ore, that much power.
    let made = operations[0].outputs[0].1;
    assert!((made - 2.0).abs() < 1e-3);
    assert!((wants("bauxite").unwrap() - made / recipe.per_unit).abs() < 1e-3);
    assert!((wants("electricity").unwrap() - made * recipe.energy.unwrap().1).abs() < 1e-3);
}

#[test]
fn what_is_made_is_worth_more_than_what_goes_into_it() {
    let catalogue = catalogue();
    let value = |key: &str| catalogue.base_value(catalogue.id_of(key).unwrap());
    assert_eq!(
        value("wheat"),
        10.0,
        "what is grown is worth the usual price"
    );
    assert!(value("steel") > value("iron"));
    assert!(value("car") > value("car_engine"));
    assert!(
        value("car") > value("wheat") * 3.0,
        "a car is not a sack of wheat: {}",
        value("car")
    );
}

#[test]
fn the_same_field_grows_more_in_some_countries_than_others() {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    let field = |tag| catalogue.productivity(tag, Building::Field, wheat);
    assert!(field("DEU") > field("IND"));
    assert_eq!(
        field("ZZZ"),
        1.0,
        "a country with no figures is the usual one"
    );
    let power = catalogue.id_of("electricity").unwrap();
    assert_eq!(
        catalogue.productivity("USA", Building::FossilPowerPlant, power),
        1.0,
        "a power plant makes the same anywhere"
    );
    assert_eq!(Building::Field.output_share(), 1.0);
    assert!(Building::Field.slot_share() < 1.0);
}
