//! Managers, and the schooling that jobs ask of their workers.

use moc_core::market::NATIONAL;
use moc_core::{Building, Catalogue, Level, Market, Operation};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn work(
    catalogue: &Catalogue,
    building: Building,
    key: &str,
    count: u32,
    amount: f32,
) -> Operation {
    let good = catalogue.id_of(key).unwrap();
    Operation {
        province: 0,
        building,
        product: good,
        count,
        outputs: vec![(good, amount)],
        inputs: Vec::new(),
        overhead: 0.0,
        jobs_scale: 1.0,
    }
}

fn run(
    market: &mut Market,
    catalogue: &Catalogue,
    operations: &[Operation],
    tech: &dyn Fn(&str) -> bool,
    people: u64,
    weeks: u32,
) {
    for _ in 0..weeks {
        market.resolve(operations, people, catalogue, tech, None);
    }
}

fn record(market: &Market, building: Building) -> moc_core::Staffing {
    *market
        .staffing()
        .iter()
        .find(|staff| staff.building == building)
        .expect("that workplace should be staffed")
}

fn none(_: &str) -> bool {
    false
}

#[test]
fn managers_are_one_rung_above_their_workers_and_university_has_nothing_above() {
    assert_eq!(Level::Uneducated.managed_by(), Level::HighSchool);
    assert_eq!(Level::HighSchool.managed_by(), Level::College);
    assert_eq!(Level::College.managed_by(), Level::University);
    assert_eq!(Level::University.managed_by(), Level::University);
}

#[test]
fn what_a_job_asks_depends_on_the_building_the_good_and_what_the_country_knows() {
    let catalogue = catalogue();
    let coal = catalogue.id_of("coal").unwrap();
    let wheat = catalogue.id_of("wheat").unwrap();
    // Farming asks little, mining by hand asks as little, and the old oil rig a
    // little more.
    assert_eq!(
        catalogue.job_level(Building::Field, wheat, &none),
        Level::Uneducated
    );
    assert_eq!(
        catalogue.job_level(Building::Mineshaft, coal, &none),
        Level::Uneducated
    );
    assert_eq!(
        catalogue.job_level(Building::OilWell, coal, &none),
        Level::HighSchool
    );
    // A mine run by electricity wants high school, and by automated machine tools
    // wants college: the same building, a later technology.
    let with = |key: &'static str| move |tech: &str| tech == key;
    assert_eq!(
        catalogue.job_level(Building::Mineshaft, coal, &with("alternating_current")),
        Level::HighSchool
    );
    assert_eq!(
        catalogue.job_level(Building::Mineshaft, coal, &with("automated_machine_tools")),
        Level::College
    );
    // Every building that has workers also has managers.
    for building in Building::ALL {
        if !matches!(building, Building::School | Building::Housing) {
            assert!(catalogue.managers(building) > 0, "{}", building.key());
        }
    }
}

#[test]
fn a_workplace_hires_managers_as_soon_as_it_has_workers() {
    let catalogue = catalogue();
    let mut market = Market::default();
    market.set_education(NATIONAL, [0.8, 0.2, 0.0, 0.0], &catalogue);
    let ops = [work(&catalogue, Building::Field, "wheat", 1, 10.0)];
    run(&mut market, &catalogue, &ops, &none, 1_000_000, 1);
    let staff = record(&market, Building::Field);
    assert!(staff.workers > 0.0);
    assert!(staff.managers.iter().sum::<f64>() > 0.0, "{staff:?}");
}

#[test]
fn farm_managers_are_high_school_graduates_and_workers_need_nothing() {
    let catalogue = catalogue();
    let mut market = Market::default();
    market.set_education(NATIONAL, [0.8, 0.2, 0.0, 0.0], &catalogue);
    let ops = [work(&catalogue, Building::Field, "wheat", 1, 10.0)];
    run(&mut market, &catalogue, &ops, &none, 1_000_000, 20);
    let staff = record(&market, Building::Field);
    assert_eq!(staff.needs, Level::Uneducated);
    // Managers of the right level, and none from below.
    assert!(staff.managers[Level::HighSchool.index()] > 0.0);
    assert_eq!(staff.managers[Level::Uneducated.index()], 0.0);
    // Workers come from the uneducated first, which keeps the educated free.
    assert!(staff.by_level[Level::Uneducated.index()] > 0.0);
    assert_eq!(staff.by_level[Level::HighSchool.index()], 0.0);
}

#[test]
fn a_workplace_without_managers_of_the_right_level_makes_less() {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    let ops = [work(&catalogue, Building::Field, "wheat", 1, 10.0)];
    let supply = |share: [f64; 4]| {
        let mut market = Market::default();
        market.set_education(NATIONAL, share, &catalogue);
        run(&mut market, &catalogue, &ops, &none, 1_000_000, 20);
        market.quote(wheat).supply
    };
    let managed = supply([0.8, 0.2, 0.0, 0.0]);
    let unmanaged = supply([1.0, 0.0, 0.0, 0.0]);
    assert!((managed - 10.0).abs() < 0.01, "{managed}");
    // With nobody above the workers' own level, an uneducated manager counts as
    // half of one: a quarter of the output stays, and half of the rest.
    assert!((unmanaged - 6.25).abs() < 0.01, "{unmanaged}");
}

#[test]
fn a_better_qualified_manager_replaces_one_from_the_workers_own_level() {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    let ops = [work(&catalogue, Building::Field, "wheat", 1, 10.0)];
    let mut market = Market::default();
    run(&mut market, &catalogue, &ops, &none, 1_000_000, 20);
    let before = record(&market, Building::Field);
    assert!(before.managers[Level::Uneducated.index()] > 0.0);
    let poor = market.quote(wheat).supply;

    // A high school graduate becomes available, and the building takes them.
    market.set_education(NATIONAL, [0.8, 0.2, 0.0, 0.0], &catalogue);
    run(&mut market, &catalogue, &ops, &none, 1_000_000, 20);
    let after = record(&market, Building::Field);
    assert_eq!(after.managers[Level::Uneducated.index()], 0.0);
    assert!(after.managers[Level::HighSchool.index()] > 0.0);
    assert!(market.quote(wheat).supply > poor);
}

#[test]
fn a_modern_mine_asks_for_college_workers_and_university_managers() {
    let catalogue = catalogue();
    let machines = |tech: &str| tech == "automated_machine_tools";
    let ops = [work(&catalogue, Building::Mineshaft, "coal", 1, 10.0)];

    // Nobody but the uneducated and high school graduates: nobody can work there.
    let mut market = Market::default();
    market.set_education(NATIONAL, [0.7, 0.3, 0.0, 0.0], &catalogue);
    run(&mut market, &catalogue, &ops, &machines, 1_000_000, 20);
    assert_eq!(record(&market, Building::Mineshaft).workers, 0.0);

    // With college and university graduates, it staffs: college workers, and
    // university managers.
    let mut market = Market::default();
    market.set_education(NATIONAL, [0.5, 0.3, 0.15, 0.05], &catalogue);
    run(&mut market, &catalogue, &ops, &machines, 1_000_000, 20);
    let staff = record(&market, Building::Mineshaft);
    assert_eq!(staff.needs, Level::College);
    assert!(staff.workers > 0.0);
    assert_eq!(staff.by_level[Level::Uneducated.index()], 0.0);
    assert_eq!(staff.by_level[Level::HighSchool.index()], 0.0);
    assert!(staff.by_level[Level::College.index()] > 0.0);
    assert!(staff.managers[Level::University.index()] > 0.0);
    assert_eq!(staff.managers[Level::College.index()], 0.0);

    // The same mine without the machines is an uneducated job, and is staffed by
    // the uneducated, with high school managers.
    let mut market = Market::default();
    market.set_education(NATIONAL, [0.5, 0.3, 0.15, 0.05], &catalogue);
    run(&mut market, &catalogue, &ops, &none, 1_000_000, 20);
    let staff = record(&market, Building::Mineshaft);
    assert_eq!(staff.needs, Level::Uneducated);
    assert!(staff.by_level[Level::Uneducated.index()] > 0.0);
    assert!(staff.managers[Level::HighSchool.index()] > 0.0);
}

#[test]
fn managers_are_paid_more_than_workers_and_are_people_too() {
    let catalogue = catalogue();
    let income = catalogue.income().unwrap();
    let mut market = Market::default();
    market.set_education(NATIONAL, [0.8, 0.2, 0.0, 0.0], &catalogue);
    let ops = [work(&catalogue, Building::Field, "wheat", 1, 10.0)];
    run(&mut market, &catalogue, &ops, &none, 1_000_000, 20);
    let staff = record(&market, Building::Field);
    // Managers and workers together are a share of the country's people.
    let on_staff = staff.workers + staff.managers.iter().sum::<f64>();
    assert!(on_staff < 1_000_000.0);
    // A manager earns manager_pay times subsistence, and that is a class of its own.
    let managers_pay = income.subsistence * income.manager_pay;
    assert!(
        market
            .classes()
            .iter()
            .any(|class| (class.income - managers_pay).abs() < 1e-6 || class.income > managers_pay),
        "{:?}",
        market.classes()
    );
}
