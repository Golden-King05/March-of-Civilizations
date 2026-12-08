//! Schools, and the people they move up the ladder.

use moc_core::{Building, Catalogue, Level, Market, Operation};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

/// `count` schools set to teach `key`, delivering a unit each a week.
fn school(catalogue: &Catalogue, key: &str, count: u32) -> Operation {
    let good = catalogue.id_of(key).unwrap();
    Operation {
        province: 0,
        building: Building::School,
        product: good,
        count,
        outputs: vec![(good, count as f32)],
        inputs: Vec::new(),
        overhead: 0.0,
    }
}

fn run(market: &mut Market, catalogue: &Catalogue, operations: &[Operation], weeks: u32) {
    for _ in 0..weeks {
        market.resolve(operations, 1_000_000, catalogue, &|_| false, None);
    }
}

#[test]
fn the_ladder_has_four_levels_and_everyone_starts_at_the_bottom() {
    let catalogue = catalogue();
    let education = catalogue.education().expect("there is schooling");
    assert_eq!(Level::ALL.len(), 4);
    assert!(education.levels[Level::Uneducated.index()].is_none());
    for level in [Level::HighSchool, Level::College, Level::University] {
        assert!(education.levels[level.index()].is_some(), "{level:?}");
    }
    let market = Market::default();
    assert_eq!(market.education(&catalogue), [1.0, 0.0, 0.0, 0.0]);
}

#[test]
fn a_school_is_one_building_with_a_variant_for_each_level() {
    let catalogue = catalogue();
    let education = catalogue.education().unwrap();
    for level in [Level::HighSchool, Level::College, Level::University] {
        let good = education.levels[level.index()].unwrap().good;
        let good = catalogue.get(good).unwrap();
        assert!(
            good.yield_from(Building::School).is_some(),
            "{} should be taught by a school",
            good.key
        );
        // And nothing else teaches it.
        assert!(good.yield_from(Building::Field).is_none());
    }
    assert!(catalogue.jobs(Building::School) > 0);
    assert_eq!(catalogue.requires(Building::School), None);
}

#[test]
fn a_high_school_moves_people_up_from_uneducated_and_nobody_else() {
    let catalogue = catalogue();
    let mut market = Market::default();
    run(
        &mut market,
        &catalogue,
        &[school(&catalogue, "high_school_education", 3)],
        30,
    );
    let share = market.education(&catalogue);
    assert!(share[Level::HighSchool.index()] > 0.0, "{share:?}");
    assert!(share[Level::Uneducated.index()] < 1.0);
    // Nobody skips a level, and everybody is counted once.
    assert_eq!(share[Level::College.index()], 0.0);
    assert_eq!(share[Level::University.index()], 0.0);
    assert!((share.iter().sum::<f64>() - 1.0).abs() < 1e-9);
    assert!(market.learning()[Level::HighSchool.index()] > 0.0);
}

#[test]
fn without_a_school_nobody_is_taught() {
    let catalogue = catalogue();
    let mut market = Market::default();
    run(&mut market, &catalogue, &[], 30);
    assert_eq!(market.education(&catalogue), [1.0, 0.0, 0.0, 0.0]);
}

#[test]
fn more_schools_teach_more_people() {
    let catalogue = catalogue();
    let taught = |schools| {
        let mut market = Market::default();
        run(
            &mut market,
            &catalogue,
            &[school(&catalogue, "high_school_education", schools)],
            20,
        );
        market.education(&catalogue)[Level::HighSchool.index()]
    };
    assert!(taught(2) > taught(1));
}

#[test]
fn each_level_has_to_be_reached_through_the_one_below() {
    let catalogue = catalogue();
    // A university alone teaches nobody: there is nobody at college to teach.
    let mut alone = Market::default();
    run(
        &mut alone,
        &catalogue,
        &[school(&catalogue, "university_education", 3)],
        30,
    );
    assert_eq!(alone.education(&catalogue)[Level::University.index()], 0.0);

    // With the rungs beneath it, people get to the top.
    let operations = [
        school(&catalogue, "high_school_education", 4),
        school(&catalogue, "college_education", 3),
        school(&catalogue, "university_education", 3),
    ];
    let mut ladder = Market::default();
    run(&mut ladder, &catalogue, &operations, 200);
    let share = ladder.education(&catalogue);
    assert!(share[Level::University.index()] > 0.0, "{share:?}");
    assert!(share[Level::HighSchool.index()] > 0.0 || share[Level::College.index()] > 0.0);
    assert!((share.iter().sum::<f64>() - 1.0).abs() < 1e-9);
}
