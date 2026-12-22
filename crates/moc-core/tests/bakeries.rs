//! Bread: a bakery and an industrial bakery make each bread from a flour and a leaven, each bread has a sourdough
//! counterpart, and what feeds people feeds more the further it is from the field.

use moc_core::{Building, Catalogue};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn id(catalogue: &Catalogue, key: &str) -> moc_core::GoodId {
    catalogue
        .id_of(key)
        .unwrap_or_else(|| panic!("no good `{key}`"))
}

/// Each bread, the flour it is baked from and the grain that flour is ground from.
const BREADS: [(&str, &str, &str); 9] = [
    ("loaf_bread", "wheat_flour", "wheat"),
    ("baguette", "wheat_flour", "wheat"),
    ("croissant", "wheat_flour", "wheat"),
    ("flatbread", "wheat_flour", "wheat"),
    ("rye_bread", "rye_flour", "rye"),
    ("cornbread", "corn_flour", "corn"),
    ("barley_bread", "barley_flour", "barley"),
    ("oat_bread", "oatmeal", "oats"),
    ("millet_flatbread", "millet_flour", "millet"),
];

const BAKERIES: [Building; 2] = [Building::Bakery, Building::IndustrialBakery];

#[test]
fn both_bakeries_make_every_bread_and_its_sourdough_from_its_flour_and_a_leaven() {
    let catalogue = catalogue();
    let (yeast, starter) = (id(&catalogue, "yeast"), id(&catalogue, "sourdough_starter"));
    for (bread, flour, _) in BREADS {
        let sourdough = format!("sourdough_{bread}");
        for (key, leaven) in [(bread.to_owned(), yeast), (sourdough, starter)] {
            for bakery in BAKERIES {
                let recipe = catalogue
                    .recipe_for(bakery, id(&catalogue, &key))
                    .unwrap_or_else(|| panic!("{bakery:?} does not bake {key}"));
                assert_eq!(recipe.input, id(&catalogue, flour), "{key}");
                // An industrial bakery's row is for a building that makes five times as much in its week.
                let scale = if bakery == Building::IndustrialBakery {
                    5.0
                } else {
                    1.0
                };
                assert!(recipe.per_unit * scale > 1.0, "{key}: dough takes up water");
                let (used, amount) = recipe.energy.expect("a leaven");
                assert_eq!(used, leaven, "{key} is raised with {leaven:?}");
                assert!(amount > 0.0 && amount < 0.5, "{key}");
            }
        }
    }
}

#[test]
fn bread_feeds_more_than_the_flour_and_the_flour_more_than_the_grain() {
    let catalogue = catalogue();
    let calories = |key: &str| {
        catalogue
            .get(id(&catalogue, key))
            .unwrap()
            .food
            .unwrap_or_else(|| panic!("{key} is eaten"))
            .calories
    };
    for (bread, flour, grain) in BREADS {
        assert!(calories(bread) > calories(flour), "{bread} against {flour}");
        assert!(
            calories(flour) >= calories(grain),
            "{flour} against {grain}"
        );
        // The sourdough counterpart carries as much energy, and its makeup moves a little.
        let sourdough = format!("sourdough_{bread}");
        assert_eq!(calories(&sourdough), calories(bread), "{sourdough}");
        let share = |key: &str, nutrient: moc_core::economy::Nutrient| {
            catalogue
                .get(id(&catalogue, key))
                .unwrap()
                .food
                .unwrap()
                .share[nutrient.index()]
        };
        use moc_core::economy::Nutrient::{Carbs, Fibre, Protein};
        assert!(
            share(&sourdough, Protein) > share(bread, Protein),
            "{bread}"
        );
        assert!(share(&sourdough, Fibre) > share(bread, Fibre), "{bread}");
        assert!(share(&sourdough, Carbs) < share(bread, Carbs), "{bread}");
        assert!(
            share(&sourdough, Protein) - share(bread, Protein) < 0.05,
            "a slight adjustment"
        );
    }
}

#[test]
fn an_industrial_bakery_makes_several_times_what_a_bakery_does_with_the_people_and_wants_the_assembly_line()
 {
    let catalogue = catalogue();
    assert_eq!(catalogue.requires(Building::Bakery), None);
    assert_eq!(
        catalogue.requires(Building::IndustrialBakery),
        Some("assembly_line")
    );
    assert!(catalogue.cost(Building::IndustrialBakery) > catalogue.cost(Building::Bakery));
    let loaf = id(&catalogue, "loaf_bread");
    let small = catalogue.outputs_of(loaf, Building::Bakery)[0].amount;
    let big = catalogue.outputs_of(loaf, Building::IndustrialBakery)[0].amount;
    assert!(big >= 4.0 * small, "{big} against {small}");
    // Per person it is far more productive.
    let per_person = |bakery: Building, amount: f32| amount / catalogue.jobs(bakery) as f32;
    assert!(
        per_person(Building::IndustrialBakery, big) > 2.0 * per_person(Building::Bakery, small)
    );
}

#[test]
fn every_bread_has_a_ladder_of_power_and_ways_of_its_own_in_both_bakeries() {
    let catalogue = catalogue();
    for (bread, _, _) in BREADS {
        for key in [bread.to_owned(), format!("sourdough_{bread}")] {
            let good = id(&catalogue, &key);
            for bakery in BAKERIES {
                let modes = catalogue.modes_for(bakery, good);
                let own = modes.iter().filter(|mode| mode.good == Some(good)).count();
                let ladder = modes
                    .iter()
                    .filter(|mode| mode.good.is_none() && mode.axis.is_empty())
                    .count();
                assert!(own >= 2, "{bakery:?} {key}: {own} ways of its own");
                assert_eq!(
                    ladder,
                    6 - usize::from(bakery == Building::IndustrialBakery),
                    "{bakery:?} {key}"
                );
            }
        }
    }
}

#[test]
fn yeast_and_starter_are_made_from_a_barley_and_a_flour_and_have_ways_of_working() {
    let catalogue = catalogue();
    let yeast = id(&catalogue, "yeast");
    let starter = id(&catalogue, "sourdough_starter");
    assert_eq!(
        catalogue
            .recipe_for(Building::LeavenWorks, yeast)
            .unwrap()
            .input,
        id(&catalogue, "barley")
    );
    assert_eq!(
        catalogue
            .recipe_for(Building::LeavenWorks, starter)
            .unwrap()
            .input,
        id(&catalogue, "wheat_flour")
    );
    for (building, good) in [
        (Building::LeavenWorks, yeast),
        (Building::LeavenWorks, starter),
    ] {
        let modes = catalogue.modes_for(building, good);
        assert!(
            modes.iter().filter(|mode| mode.good == Some(good)).count() >= 2,
            "{building:?}"
        );
        assert!(modes.len() >= 7, "{building:?}: {}", modes.len());
    }
}

#[test]
fn a_working_bakery_uses_flour_and_leaven_and_an_industrial_one_makes_five_times_as_much() {
    use moc_core::{CountryTag, IndustryLedger, Plot, Pools};
    let catalogue = catalogue();
    let owner = CountryTag::new("USA").unwrap();
    let mut ledger = IndustryLedger::default();
    let plot = Plot {
        state: 1,
        province: 0,
        owner,
    };
    for (building, count) in [(Building::Bakery, 3), (Building::IndustrialBakery, 3)] {
        ledger
            .build(plot, building, count, Pools::default())
            .unwrap();
        ledger.assign(plot, building, id(&catalogue, "sourdough_baguette"), count);
    }
    let operations = moc_core::market::operations(&ledger, owner, &catalogue);
    let find = |building: Building| {
        operations
            .iter()
            .find(|operation| operation.building == building)
            .unwrap_or_else(|| panic!("no operation for {building:?}"))
    };
    let (small, big) = (find(Building::Bakery), find(Building::IndustrialBakery));
    let baguette = id(&catalogue, "sourdough_baguette");
    let made = |operation: &moc_core::market::Operation| {
        operation
            .outputs
            .iter()
            .find(|(good, _)| *good == baguette)
            .map(|(_, units)| *units)
            .expect("it bakes baguettes")
    };
    assert!(
        made(big) >= 4.0 * made(small),
        "{} against {}",
        made(big),
        made(small)
    );
    // Flour goes in, and the starter that raises it.
    for operation in [small, big] {
        let wanted = |key: &str| {
            operation
                .inputs
                .iter()
                .find(|(good, _)| *good == id(&catalogue, key))
                .map(|(_, units)| *units)
        };
        let flour = wanted("wheat_flour").unwrap();
        assert!(
            flour > 0.5 * made(operation) && flour < made(operation),
            "dough takes up water"
        );
        assert!(wanted("sourdough_starter").unwrap() > 0.0);
        assert_eq!(wanted("yeast"), None, "sourdough is not raised with yeast");
    }
}

#[test]
fn nobody_wants_bread_that_nobody_bakes_but_wants_it_once_somebody_does() {
    use moc_core::market::NATIONAL;
    use moc_core::{CountryTag, IndustryLedger, Market, Plot, Pools};
    let catalogue = catalogue();
    let owner = CountryTag::new("USA").unwrap();
    let plot = Plot {
        state: 1,
        province: 0,
        owner,
    };
    let pools = Pools {
        productive_land: 50,
        ..Pools::default()
    };
    let (wheat, flour, loaf) = (
        id(&catalogue, "wheat"),
        id(&catalogue, "wheat_flour"),
        id(&catalogue, "loaf_bread"),
    );
    // A country with wheat fields and nothing else.
    let mut ledger = IndustryLedger::default();
    ledger.build(plot, Building::Field, 10, pools).unwrap();
    ledger.assign(plot, Building::Field, wheat, 10);
    let operations = moc_core::market::operations(&ledger, owner, &catalogue);
    let mut market = Market::default();
    market.set_education(NATIONAL, [0.7, 0.3, 0.0, 0.0], &catalogue);
    for _ in 0..30 {
        market.resolve(&operations, 2_000_000u64, &catalogue, &|_| false, None);
    }
    assert!(market.quote(wheat).demand > 0.0, "wheat is eaten");
    for good in [flour, loaf] {
        let quote = market.quote(good);
        assert_eq!(
            quote.demand, 0.0,
            "{good:?} is not wanted where nobody makes it"
        );
        assert!(!quote.traded());
    }
    // Put a flour mill in, and flour is on the table.
    ledger
        .build(plot, Building::FlourMill, 2, Pools::default())
        .unwrap();
    ledger.assign(plot, Building::FlourMill, flour, 2);
    let operations = moc_core::market::operations(&ledger, owner, &catalogue);
    for _ in 0..30 {
        market.resolve(&operations, 2_000_000u64, &catalogue, &|_| false, None);
    }
    assert!(market.quote(flour).supply > 0.0, "the mill runs");
    assert!(market.quote(flour).demand > 0.0, "and flour is wanted");
    assert_eq!(
        market.quote(loaf).demand,
        0.0,
        "though there is still no bread"
    );
}

#[test]
fn a_save_that_names_either_old_building_reads_as_the_leaven_works() {
    for old in ["\"YeastPlant\"", "\"CultureHouse\""] {
        let building: Building = serde_json::from_str(old).unwrap();
        assert_eq!(building, Building::LeavenWorks);
    }
}
