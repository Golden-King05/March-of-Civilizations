//! Pops and jobs belong to provinces.
//!
//! Jobs belong to buildings and buildings belong to provinces, so a province's
//! buildings are staffed by that province's people, and by nobody else's.

use moc_core::market::Population;
use moc_core::{
    Building, Catalogue, CountryTag, GameState, Level, Market, Operation, Plot, Pools, ScenarioId,
    TechTree,
};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn make(
    catalogue: &Catalogue,
    province: u32,
    building: Building,
    key: &str,
    amount: f32,
) -> Operation {
    let good = catalogue.id_of(key).unwrap();
    Operation {
        province,
        building,
        product: good,
        count: 1,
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
    people: &Population,
    weeks: u32,
) {
    for _ in 0..weeks {
        market.resolve(operations, people, catalogue, &|_| false, None);
    }
}

fn workers_in(market: &Market, province: u32, building: Building) -> f64 {
    market
        .staffing()
        .iter()
        .filter(|staff| staff.province == province && staff.building == building)
        .map(|staff| staff.workers)
        .sum()
}

#[test]
fn a_provinces_buildings_are_staffed_from_that_provinces_people() {
    let catalogue = catalogue();
    // Province 1 has a field and 800 people; province 2 has a million and no jobs.
    let people = Population::new([(1, 800), (2, 1_000_000)]);
    let ops = [make(&catalogue, 1, Building::Field, "wheat", 10.0)];
    let mut market = Market::default();
    run(&mut market, &catalogue, &ops, &people, 20);
    // The field has 1,250 jobs and a million people live next door, but only the
    // 800 who live in its province can work in it.
    let on_staff = workers_in(&market, 1, Building::Field)
        + market
            .staffing()
            .iter()
            .filter(|staff| staff.province == 1)
            .map(|staff| staff.managers.iter().sum::<f64>())
            .sum::<f64>();
    assert_eq!(on_staff, 800.0);
    // And it is staffed to under two thirds of its jobs, so makes under that much of
    // its output.
    let wheat = catalogue.id_of("wheat").unwrap();
    let made = market.quote(wheat).supply;
    let jobs = f64::from(catalogue.jobs(Building::Field));
    assert!(
        made > 0.0 && f64::from(made) < 10.0 * 800.0 / jobs,
        "{made}"
    );
}

#[test]
fn a_province_with_no_people_cannot_staff_its_buildings() {
    let catalogue = catalogue();
    let people = Population::new([(1, 0), (2, 1_000_000)]);
    let ops = [make(&catalogue, 1, Building::Field, "wheat", 10.0)];
    let mut market = Market::default();
    run(&mut market, &catalogue, &ops, &people, 10);
    assert_eq!(workers_in(&market, 1, Building::Field), 0.0);
    assert!(market.idle().iter().any(|idled| idled.province == 1));
}

#[test]
fn the_same_building_in_two_provinces_is_two_workplaces() {
    let catalogue = catalogue();
    let people = Population::new([(1, 1_000_000), (2, 1_000_000)]);
    let ops = [
        make(&catalogue, 1, Building::Field, "wheat", 10.0),
        make(&catalogue, 2, Building::Field, "wheat", 10.0),
    ];
    let mut market = Market::default();
    run(&mut market, &catalogue, &ops, &people, 12);
    assert_eq!(market.staffing().len(), 2);
    let jobs = f64::from(catalogue.jobs(Building::Field));
    assert_eq!(workers_in(&market, 1, Building::Field), jobs);
    assert_eq!(workers_in(&market, 2, Building::Field), jobs);
}

#[test]
fn workers_move_between_jobs_in_a_province_but_never_between_provinces() {
    let catalogue = catalogue();
    // Province 1: a field and a pasture, with just enough people for both. A
    // better-paid field two provinces over cannot take them.
    let people = Population::new([(1, 6_000), (2, 1_000_000)]);
    let pasture = |amount| make(&catalogue, 1, Building::Pasture, "rye", amount);
    let near = make(&catalogue, 1, Building::Field, "wheat", 10.0);
    let far = make(&catalogue, 2, Building::Field, "wheat", 10.0);
    let mut market = Market::default();
    run(
        &mut market,
        &catalogue,
        &[near.clone(), pasture(6.0), far.clone()],
        &people,
        40,
    );
    let far_before = workers_in(&market, 2, Building::Field);
    let pasture_before = workers_in(&market, 1, Building::Pasture);
    assert!(pasture_before > 0.0);

    run(
        &mut market,
        &catalogue,
        &[near, pasture(0.0001), far],
        &people,
        1,
    );
    // The pasture lets its people go; they are still in province 1, so they cannot
    // be hired by the field in province 2, which is only bounded by its own jobs.
    assert!(workers_in(&market, 1, Building::Pasture) < pasture_before);
    assert_eq!(workers_in(&market, 2, Building::Field), far_before);
    let province_one: f64 = market
        .staffing()
        .iter()
        .filter(|staff| staff.province == 1)
        .map(|staff| staff.workers)
        .sum();
    assert!(province_one <= 6_000.0);
}

#[test]
fn a_school_teaches_the_people_of_its_own_province() {
    let catalogue = catalogue();
    let people = Population::new([(1, 500_000), (2, 500_000)]);
    let spec = catalogue.education().unwrap().levels[Level::HighSchool.index()].unwrap();
    let ops = [Operation {
        province: 1,
        building: Building::School,
        product: spec.good,
        count: 1,
        outputs: Vec::new(),
        inputs: Vec::new(),
        overhead: 0.0,
        jobs_scale: 1.0,
    }];
    let mut market = Market::default();
    run(&mut market, &catalogue, &ops, &people, 40);
    let taught = market.education_in(1, &catalogue)[Level::HighSchool.index()];
    let untouched = market.education_in(2, &catalogue)[Level::HighSchool.index()];
    assert!(taught > 0.0, "province 1 has a school");
    assert_eq!(untouched, 0.0, "province 2 does not");
    assert!(market.students_in(1, &catalogue)[Level::HighSchool.index()] > 0.0);
    assert_eq!(
        market.students_in(2, &catalogue)[Level::HighSchool.index()],
        0.0
    );
    // The country's figure is the two together.
    let whole = market.education(&catalogue)[Level::HighSchool.index()];
    assert!((whole - taught / 2.0).abs() < 1e-9, "{whole} vs {taught}");
}

fn tag(text: &str) -> CountryTag {
    CountryTag::new(text).unwrap()
}

#[test]
fn a_campaign_gives_each_province_its_own_people_from_the_map() {
    let catalogue = catalogue();
    let mut state = GameState::new(ScenarioId::GrandCampaign1836);
    let owner = tag("USA");
    let mut country = moc_core::Country::new(owner, "United States".to_owned());
    country.treasury = moc_core::Money(1_000_000);
    country.population = 1_000_900;
    state.countries.insert(owner, country);
    // Provinces 0 and 1 are American, 2 is not. The map says who owns what.
    state.set_province_populations(vec![900, 1_000_000, 5_000_000]);
    state.set_province_owners(vec![Some(owner), Some(owner), Some(tag("MEX"))]);
    assert_eq!(state.province_owner(1), Some(owner));
    // Fields in the 900-person province: four, which hire a quarter of their jobs a week.
    let plot = Plot {
        state: 1,
        province: 0,
        owner,
    };
    let wheat = catalogue.id_of("wheat").unwrap();
    let pools = Pools {
        productive_land: 50,
        ..Pools::default()
    };
    state
        .industry
        .build(plot, Building::Field, 4, pools)
        .unwrap();
    state.industry.assign(plot, Building::Field, wheat, 4);

    let tree = TechTree::default();
    state.clock.set_speed(moc_core::Speed::Speed1);
    // One week: the first time the market runs. People move between provinces
    // after that, which is for the migration tests; here the question is who a
    // province's buildings hire from.
    for _ in 0..7 {
        state.update(1.0, &tree, &catalogue);
    }
    let market = &state.country(owner).unwrap().market;
    // The field is in the small province, so it is staffed by its 900 people and
    // not by the million in the province beside it.
    let managers: f64 = market
        .staffing()
        .iter()
        .map(|staff| staff.managers.iter().sum::<f64>())
        .sum();
    assert_eq!(workers_in(market, 0, Building::Field) + managers, 900.0);
}
