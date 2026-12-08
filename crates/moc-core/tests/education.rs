//! Schools: who teaches, who is taught, and how fast.

use moc_core::market::Population;
use moc_core::{Building, Catalogue, Level, Market, Operation};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn school(catalogue: &Catalogue, level: Level, count: u32) -> Operation {
    let spec = catalogue.education().unwrap().levels[level.index()].unwrap();
    Operation {
        province: 1,
        building: Building::School,
        product: spec.good,
        count,
        outputs: Vec::new(),
        inputs: Vec::new(),
        overhead: 0.0,
        jobs_scale: 1.0,
    }
}

fn run(
    market: &mut Market,
    catalogue: &Catalogue,
    operations: &[Operation],
    people: u64,
    weeks: u32,
) {
    let population = Population::new([(1, people)]);
    for _ in 0..weeks {
        market.resolve(operations, &population, catalogue, &|_| false, None);
    }
}

fn report(market: &Market, level: Level) -> moc_core::market::SchoolReport {
    *market
        .schools()
        .iter()
        .find(|school| school.level == level)
        .expect("that school should exist")
}

#[test]
fn the_ladder_has_four_levels_and_everyone_starts_at_the_bottom() {
    let catalogue = catalogue();
    let education = catalogue.education().expect("there is schooling");
    assert_eq!(Level::ALL.len(), 4);
    assert!(education.levels[Level::Uneducated.index()].is_none());
    let high = education.levels[Level::HighSchool.index()].unwrap();
    // Elementary, middle and high school together: twelve years, and everybody.
    assert_eq!(high.years, 12.0);
    assert_eq!(high.seeking, 1.0);
    assert_eq!(high.prerequisite, 0.0);
    for level in [Level::College, Level::University] {
        let spec = education.levels[level.index()].unwrap();
        assert_eq!(spec.prerequisite, 0.25, "{level:?}");
        assert!(spec.seeking < 1.0, "only some always try for {level:?}");
    }
    assert_eq!(
        Market::default().education(&catalogue),
        [1.0, 0.0, 0.0, 0.0]
    );
}

#[test]
fn a_school_is_one_building_with_a_variant_for_each_level() {
    let catalogue = catalogue();
    let education = catalogue.education().unwrap();
    for level in [Level::HighSchool, Level::College, Level::University] {
        let good = education.levels[level.index()].unwrap().good;
        let good = catalogue.get(good).unwrap();
        assert!(good.yield_from(Building::School).is_some(), "{}", good.key);
        assert!(good.yield_from(Building::Field).is_none());
    }
    assert_eq!(catalogue.requires(Building::School), None);
}

#[test]
fn a_new_school_is_a_high_school_until_it_is_set_to_something_else() {
    use moc_core::{CountryTag, Plot, Pools};
    let catalogue = catalogue();
    let owner = CountryTag::new("USA").unwrap();
    let plot = Plot {
        state: 1,
        province: 7,
        owner,
    };
    let mut ledger = moc_core::IndustryLedger::default();
    ledger
        .build(plot, Building::School, 2, Pools::default())
        .unwrap();
    let high = catalogue.education().unwrap().levels[Level::HighSchool.index()]
        .unwrap()
        .good;
    let operations = moc_core::market::operations(&ledger, owner, &catalogue);
    assert_eq!(operations.len(), 1);
    assert_eq!(operations[0].product, high);
    assert_eq!(operations[0].count, 2);
    assert_eq!(operations[0].province, 7);
    // And a school sells nothing.
    assert!(operations[0].outputs.is_empty());

    // Set to a college, it is a college.
    let college = catalogue.education().unwrap().levels[Level::College.index()]
        .unwrap()
        .good;
    ledger.assign(plot, Building::School, college, 2);
    let operations = moc_core::market::operations(&ledger, owner, &catalogue);
    assert_eq!(operations.len(), 1);
    assert_eq!(operations[0].product, college);
}

#[test]
fn a_high_school_without_college_graduates_hires_uneducated_teachers_and_is_less_efficient() {
    let catalogue = catalogue();
    let mut market = Market::default();
    run(
        &mut market,
        &catalogue,
        &[school(&catalogue, Level::HighSchool, 1)],
        200_000,
        20,
    );
    let high = report(&market, Level::HighSchool);
    assert_eq!(high.required, 1000.0);
    assert_eq!(
        high.teachers, 1000.0,
        "fully staffed, from whoever is there"
    );
    assert_eq!(high.qualified, 0.0, "none of them are college graduates");
    // Two of them teach as well as one.
    assert!((high.efficiency - 0.5).abs() < 1e-6, "{}", high.efficiency);
}

#[test]
fn teachers_of_the_level_above_make_a_school_fully_efficient() {
    let catalogue = catalogue();
    let mut market = Market::default();
    // A twentieth of the province are college graduates.
    market.set_education(1, [0.95, 0.0, 0.05, 0.0], &catalogue);
    run(
        &mut market,
        &catalogue,
        &[school(&catalogue, Level::HighSchool, 1)],
        200_000,
        20,
    );
    let high = report(&market, Level::HighSchool);
    assert_eq!(high.qualified, 1000.0);
    assert_eq!(high.efficiency, 1.0);
}

#[test]
fn fewer_teachers_per_student_is_less_efficient() {
    let catalogue = catalogue();
    let efficiency = |college_share: f64| {
        let mut market = Market::default();
        market.set_education(
            1,
            [1.0 - college_share, 0.0, college_share, 0.0],
            &catalogue,
        );
        run(
            &mut market,
            &catalogue,
            &[school(&catalogue, Level::HighSchool, 1)],
            200_000,
            30,
        );
        report(&market, Level::HighSchool).efficiency
    };
    // 0.5% college graduates is 1,000 of them; 0.25% is 500 plus 500 from the street.
    let full = efficiency(0.005);
    let half_and_half = efficiency(0.0025);
    let none = efficiency(0.0);
    assert!(
        full > half_and_half && half_and_half > none,
        "{full} {half_and_half} {none}"
    );
    assert!((half_and_half - 0.75).abs() < 0.01, "{half_and_half}");
}

#[test]
fn students_fill_the_seats_and_a_twelfth_graduate_each_year() {
    let catalogue = catalogue();
    let mut market = Market::default();
    market.set_education(1, [0.9, 0.0, 0.1, 0.0], &catalogue);
    run(
        &mut market,
        &catalogue,
        &[school(&catalogue, Level::HighSchool, 1)],
        500_000,
        30,
    );
    let high = report(&market, Level::HighSchool);
    assert_eq!(high.seats, 24_000.0);
    // The seats are full, and stay full as people graduate out of them.
    assert!((high.students - 24_000.0).abs() < 1.0, "{}", high.students);
    // A twelfth of them a year, which is a fifty-second of that a week.
    let weekly = 24_000.0 / 12.0 / 52.0;
    assert!(
        (high.graduated - weekly).abs() < 0.01,
        "{} vs {weekly}",
        high.graduated
    );
    assert!((market.learning()[Level::HighSchool.index()] - weekly).abs() < 0.01);
    // And they become high school graduates.
    assert!(market.education_in(1, &catalogue)[Level::HighSchool.index()] > 0.0);
}

#[test]
fn an_inefficient_school_graduates_fewer_students() {
    let catalogue = catalogue();
    let graduated = |college_share: f64| {
        let mut market = Market::default();
        market.set_education(
            1,
            [1.0 - college_share, 0.0, college_share, 0.0],
            &catalogue,
        );
        run(
            &mut market,
            &catalogue,
            &[school(&catalogue, Level::HighSchool, 1)],
            500_000,
            30,
        );
        report(&market, Level::HighSchool).graduated
    };
    assert!(graduated(0.1) > graduated(0.0) * 1.5);
}

#[test]
fn nobody_skips_a_level_and_everybody_is_counted_once() {
    let catalogue = catalogue();
    let mut market = Market::default();
    market.set_education(1, [0.8, 0.0, 0.2, 0.0], &catalogue);
    run(
        &mut market,
        &catalogue,
        &[school(&catalogue, Level::HighSchool, 2)],
        300_000,
        100,
    );
    let share = market.education_in(1, &catalogue);
    assert!(share[Level::HighSchool.index()] > 0.0);
    assert_eq!(share[Level::University.index()], 0.0);
    assert!((share.iter().sum::<f64>() - 1.0).abs() < 1e-9);
}

#[test]
fn college_is_taught_by_university_graduates_and_university_by_its_own() {
    let catalogue = catalogue();
    let mut market = Market::default();
    // 40% have been to high school, 5% to university.
    market.set_education(1, [0.55, 0.4, 0.0, 0.05], &catalogue);
    let operations = [
        school(&catalogue, Level::College, 1),
        school(&catalogue, Level::University, 1),
    ];
    run(&mut market, &catalogue, &operations, 300_000, 20);
    let college = report(&market, Level::College);
    let university = report(&market, Level::University);
    assert_eq!(college.qualified, college.required);
    assert_eq!(university.qualified, university.required);
    assert_eq!(college.efficiency, 1.0);
    // College students come out of the high school graduates.
    assert!(market.education_in(1, &catalogue)[Level::College.index()] > 0.0);
}

#[test]
fn a_province_needs_a_quarter_of_its_people_at_the_level_below_to_open_its_first_college() {
    let catalogue = catalogue();
    let mut market = Market::default();
    // High school is open to anyone.
    assert!(market.can_teach(Level::HighSchool, 1, &catalogue).is_ok());
    // A fresh province has nobody to fill a college.
    assert!(market.can_teach(Level::College, 1, &catalogue).is_err());
    market.set_education(1, [0.8, 0.2, 0.0, 0.0], &catalogue);
    assert!(market.can_teach(Level::College, 1, &catalogue).is_err());
    market.set_education(1, [0.7, 0.3, 0.0, 0.0], &catalogue);
    assert!(market.can_teach(Level::College, 1, &catalogue).is_ok());
    // A university wants a quarter at college; high school graduates are no use.
    assert!(market.can_teach(Level::University, 1, &catalogue).is_err());
    // Where there are already graduates of a level, more schools are fine.
    market.set_education(1, [0.9, 0.0, 0.0, 0.1], &catalogue);
    assert!(market.can_teach(Level::University, 1, &catalogue).is_ok());
}

#[test]
fn without_teachers_a_school_takes_and_graduates_nobody() {
    let catalogue = catalogue();
    let mut market = Market::default();
    // Nobody lives there, so nobody can teach or be taught.
    run(
        &mut market,
        &catalogue,
        &[school(&catalogue, Level::HighSchool, 1)],
        0,
        10,
    );
    assert!(market.schools().is_empty());
    assert_eq!(market.education_in(1, &catalogue), [1.0, 0.0, 0.0, 0.0]);
}
