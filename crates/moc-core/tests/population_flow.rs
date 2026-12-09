//! The record of births, deaths and moves that the province and country screens show.

use moc_core::{Building, Catalogue, CountryTag, GameState, Plot, Pools, ScenarioId, TechTree};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn usa() -> CountryTag {
    CountryTag::new("USA").unwrap()
}

/// A country with two provinces holding the given numbers of people.
fn country(populations: [u32; 2]) -> GameState {
    let mut state = GameState::new(ScenarioId::GrandCampaign1836);
    let mut country = moc_core::Country::new(usa(), "United States".to_owned());
    country.treasury = moc_core::Money(1_000_000);
    country.population = u64::from(populations[0]) + u64::from(populations[1]);
    state.countries.insert(usa(), country);
    state.set_province_populations(populations.to_vec());
    state.set_province_owners(vec![Some(usa()), Some(usa())]);
    state
}

fn weeks(state: &mut GameState, catalogue: &Catalogue, weeks: u32) {
    let tree = TechTree::default();
    state.clock.set_speed(moc_core::Speed::Speed1);
    for _ in 0..weeks * 7 {
        state.update(1.0, &tree, catalogue);
    }
}

fn plot(province: u32) -> Plot {
    Plot {
        state: 1,
        province,
        owner: usa(),
    }
}

#[test]
fn nothing_is_measured_until_a_week_has_run() {
    let state = country([50_000, 50_000]);
    let change = state.province_change(0);
    assert!(!change.measured);
    assert_eq!(change.people, 50_000);
    assert_eq!(change.flow.births, 0.0);
    assert!(!state.country_change(usa()).measured);
}

#[test]
fn births_and_deaths_are_recorded_and_the_death_rate_is_the_catalogues() {
    let catalogue = catalogue();
    let mut state = country([400_000, 600_000]);
    weeks(&mut state, &catalogue, 8);

    let here = state.province_change(0);
    assert!(here.measured);
    assert!(here.flow.births > 0.0, "{here:?}");
    assert!(here.flow.deaths > 0.0, "{here:?}");
    // Everybody dies at the same rate, 1% a year, so ten in a thousand.
    assert!(
        (here.death_rate() - 10.0).abs() < 0.5,
        "death rate {:.2} per thousand",
        here.death_rate()
    );
    // A province with no work holds its people: those with jobs and homesteaders have children, so
    // the birth rate is a believable figure and not zero or absurd.
    assert!(
        here.birth_rate() > 3.0 && here.birth_rate() < 30.0,
        "birth rate {:.2} per thousand",
        here.birth_rate()
    );
    // The country is its provinces added up.
    let whole = state.country_change(usa());
    assert_eq!(
        whole.people,
        u64::from(state.province_population(0)) + u64::from(state.province_population(1))
    );
    let parts = state.province_change(0).flow.births + state.province_change(1).flow.births;
    assert!((whole.flow.births - parts).abs() < 1e-2);
}

#[test]
fn a_year_of_figures_adds_up_to_the_change_in_people() {
    let catalogue = catalogue();
    let mut state = country([300_000, 700_000]);
    let before = state.country(usa()).unwrap().population as f64;
    weeks(&mut state, &catalogue, 52);
    let after = state.country(usa()).unwrap().population as f64;

    // Over the first year the figure is the mean of the weeks, so it is the year's total: births less
    // deaths less those who left, to a few people in a thousand for the parts of people carried over.
    let change = state.country_change(usa());
    assert!(
        (change.net() - (after - before)).abs() <= 0.005 * before,
        "figures say {:+.0}, the people changed by {:+.0}",
        change.net(),
        after - before
    );
}

#[test]
fn people_who_move_are_counted_leaving_one_province_and_arriving_in_another() {
    let catalogue = catalogue();
    let mut state = country([1_000, 1_000_000]);
    let wheat = catalogue.id_of("wheat").unwrap();
    let pools = Pools {
        productive_land: 50,
        ..Pools::default()
    };
    state
        .industry
        .build(plot(0), Building::Field, 1, pools)
        .unwrap();
    state.industry.assign(plot(0), Building::Field, wheat, 1);
    weeks(&mut state, &catalogue, 30);

    let (jobs, idle) = (state.province_change(0), state.province_change(1));
    assert!(jobs.flow.moved_in > 0.0, "{jobs:?}");
    assert!(idle.flow.moved_out > 0.0, "{idle:?}");
    assert!(jobs.net_migration() > 0.0);
    assert!(idle.net_migration() < 0.0);
    // Inside one country the moves cancel: what the country loses is only those who went abroad.
    let whole = state.country_change(usa());
    assert!(
        (whole.flow.moved_in - whole.flow.moved_out).abs() < 1.0,
        "{whole:?}"
    );
    assert!((whole.net_migration() + f64::from(whole.flow.exits)).abs() < 1.0);
}

#[test]
fn the_record_survives_a_save() {
    let catalogue = catalogue();
    let mut state = country([100_000, 100_000]);
    weeks(&mut state, &catalogue, 3);
    let bytes = serde_json::to_vec(&state).unwrap();
    let restored: GameState = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(restored.flow_weeks, state.flow_weeks);
    assert_eq!(restored.population_flow, state.population_flow);
    assert!(restored.province_change(0).measured);
}
