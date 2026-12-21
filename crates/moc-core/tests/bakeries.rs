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

#[test]
fn a_bakery_makes_every_bread_and_its_sourdough_from_its_flour_and_a_leaven() {
    let catalogue = catalogue();
    let (yeast, starter) = (id(&catalogue, "yeast"), id(&catalogue, "sourdough_starter"));
    for (bread, flour, _) in BREADS {
        let sourdough = format!("sourdough_{bread}");
        for (key, leaven) in [(bread.to_owned(), yeast), (sourdough, starter)] {
            let recipe = catalogue
                .recipe_for(Building::Bakery, id(&catalogue, &key))
                .unwrap_or_else(|| panic!("a bakery does not bake {key}"));
            assert_eq!(recipe.input, id(&catalogue, flour), "{key}");
            assert!(recipe.per_unit > 1.0, "{key}: dough takes up water");
            let (used, amount) = recipe.energy.expect("a leaven");
            assert_eq!(used, leaven, "{key} is raised with {leaven:?}");
            assert!(amount > 0.0 && amount < 0.2, "{key}");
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
fn a_bakery_is_one_building_with_a_type_the_industrial_type_waits_on_the_assembly_line() {
    let catalogue = catalogue();
    assert_eq!(
        catalogue.requires(Building::Bakery),
        None,
        "anyone can build a bakery"
    );
    let loaf = id(&catalogue, "loaf_bread");
    let all = catalogue.modes_for(Building::Bakery, loaf);
    let types: Vec<_> = all.iter().filter(|mode| mode.axis == "type").collect();
    assert_eq!(types[0].key, "neighbourhood");
    assert_eq!((types[0].output, types[0].jobs), (1.0, 1.0));
    assert!(types[0].requires.is_none());
    let industrial = types.iter().find(|mode| mode.key == "industrial").unwrap();
    assert_eq!(industrial.requires.as_deref(), Some("assembly_line"));
    assert!(industrial.output >= 3.5, "several times the bread");
    assert!(
        industrial.jobs > 1.0 && industrial.jobs < industrial.output,
        "with fewer people for each loaf"
    );
    // Every bread is offered the same types.
    for (bread, _, _) in BREADS {
        for key in [bread.to_owned(), format!("sourdough_{bread}")] {
            let count = catalogue
                .modes_for(Building::Bakery, id(&catalogue, &key))
                .iter()
                .filter(|mode| mode.axis == "type")
                .count();
            assert_eq!(count, types.len(), "{key}");
        }
    }
    // There is no separate building for it.
    assert!(Building::parse("industrial_bakery").is_none());
}

#[test]
fn every_bread_has_a_ladder_of_power_a_type_and_ways_of_its_own() {
    let catalogue = catalogue();
    for (bread, _, _) in BREADS {
        for key in [bread.to_owned(), format!("sourdough_{bread}")] {
            let good = id(&catalogue, &key);
            let modes = catalogue.modes_for(Building::Bakery, good);
            let own = modes.iter().filter(|mode| mode.good == Some(good)).count();
            let ladder = modes
                .iter()
                .filter(|mode| mode.good.is_none() && mode.axis.is_empty())
                .count();
            assert!(own >= 2, "{key}: {own} ways of its own");
            assert_eq!(ladder, 6, "{key}");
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
            .recipe_for(Building::YeastPlant, yeast)
            .unwrap()
            .input,
        id(&catalogue, "barley")
    );
    assert_eq!(
        catalogue
            .recipe_for(Building::CultureHouse, starter)
            .unwrap()
            .input,
        id(&catalogue, "wheat_flour")
    );
    for (building, good) in [
        (Building::YeastPlant, yeast),
        (Building::CultureHouse, starter),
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
fn a_working_bakery_uses_flour_and_leaven_and_an_industrial_one_makes_several_times_as_much() {
    use moc_core::{CountryTag, IndustryLedger, Plot, Pools};
    let catalogue = catalogue();
    let owner = CountryTag::new("USA").unwrap();
    let baguette = id(&catalogue, "sourdough_baguette");
    let make = |type_: Option<&str>| {
        let mut ledger = IndustryLedger::default();
        let plot = Plot {
            state: 1,
            province: 0,
            owner,
        };
        ledger
            .build(plot, Building::Bakery, 3, Pools::default())
            .unwrap();
        ledger.assign(plot, Building::Bakery, baguette, 3);
        if let Some(type_) = type_ {
            assert!(ledger.set_mode(plot, Building::Bakery, baguette, Some(type_)));
        }
        let operations = moc_core::market::operations(&ledger, owner, &catalogue);
        let operation = operations
            .into_iter()
            .find(|operation| operation.building == Building::Bakery)
            .expect("a bakery operates");
        let made = operation
            .outputs
            .iter()
            .find(|(good, _)| *good == baguette)
            .map(|(_, units)| *units)
            .expect("it bakes baguettes");
        let wanted = |key: &str| {
            operation
                .inputs
                .iter()
                .find(|(good, _)| *good == id(&catalogue, key))
                .map(|(_, units)| *units)
        };
        (
            made,
            wanted("wheat_flour"),
            wanted("sourdough_starter"),
            wanted("yeast"),
        )
    };
    let (small, flour, starter, yeast) = make(None);
    // Flour goes in, and the starter that raises it; sourdough is not raised with yeast.
    assert!(
        flour.unwrap() > 0.5 * small && flour.unwrap() < small,
        "dough takes up water"
    );
    assert!(starter.unwrap() > 0.0);
    assert_eq!(yeast, None);
    // The same bakery worked as an industrial one makes several times as much and eats as much more flour.
    let (big, big_flour, big_starter, _) = make(Some("industrial"));
    assert!(big >= 3.5 * small, "{big} against {small}");
    assert!(big_flour.unwrap() >= 3.5 * flour.unwrap());
    assert!(big_starter.unwrap() >= 3.5 * starter.unwrap());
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
