//! People moving between the provinces of a country.

use moc_core::{
    Building, Catalogue, CountryTag, GameState, Level, Plot, Pools, ScenarioId, TechTree,
};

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

/// Within three per cent: births, deaths and reliant people with no work leaving
/// move a population a little in a few weeks, and these tests are about where people go.
fn close(found: u64, expected: u64) {
    assert!(
        found.abs_diff(expected) * 100 <= expected * 3,
        "{found} is not within 3% of {expected}"
    );
}

fn plot(province: u32) -> Plot {
    Plot {
        state: 1,
        province,
        owner: usa(),
    }
}

fn weeks(state: &mut GameState, catalogue: &Catalogue, weeks: u32) {
    let tree = TechTree::default();
    state.clock.set_speed(moc_core::Speed::Speed1);
    for _ in 0..weeks * 7 {
        state.update(1.0, &tree, catalogue);
    }
}

#[test]
fn the_jobless_move_to_a_province_with_jobs_for_them() {
    let catalogue = catalogue();
    // Province 0 has a field with 5,000 jobs and 1,000 people; province 1 has a
    // million people and nothing for them to do.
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

    let (here, there) = (state.province_population(0), state.province_population(1));
    // Everyone who moved came from somewhere: the people are all still there, give
    // or take the births and deaths of thirty weeks.
    close(u64::from(here) + u64::from(there), 1_001_000);
    assert!(here > 1_000, "province 0 should have grown, has {here}");
    assert!(
        there < 1_000_000,
        "province 1 should have shrunk, has {there}"
    );
    // And they moved for the jobs: no more than there are jobs and managers for.
    assert!(here <= 5_200, "{here} people for 5,100 jobs");
    // The country's head-count is the sum of its provinces'.
    assert_eq!(
        state.country(usa()).unwrap().population,
        u64::from(here) + u64::from(there)
    );
}

#[test]
fn nobody_moves_when_there_is_nowhere_with_jobs() {
    let catalogue = catalogue();
    let mut state = country([300_000, 700_000]);
    weeks(&mut state, &catalogue, 30);
    // Nobody goes anywhere: what changes is births and deaths, which are the same
    // few tenths of a per cent in both.
    close(u64::from(state.province_population(0)), 300_000);
    close(u64::from(state.province_population(1)), 700_000);
}

#[test]
fn people_go_where_a_school_has_places_and_take_their_schooling_with_them() {
    let catalogue = catalogue();
    // Province 0 has a high school with 24,000 seats and only a few thousand people
    // to fill them; province 1 has a hundred thousand and no school.
    let mut state = country([5_000, 100_000]);
    state
        .industry
        .build(plot(0), Building::School, 1, Pools::default())
        .unwrap();
    // Some of province 1's people have been through high school and want college.
    // They have nowhere to go, and nobody offers it.
    weeks(&mut state, &catalogue, 40);

    let (here, there) = (state.province_population(0), state.province_population(1));
    close(u64::from(here) + u64::from(there), 105_000);
    assert!(
        here > 5_000,
        "students should have come, province 0 has {here}"
    );
    assert!(there < 100_000);
    // Those who came are in school: province 0 has students now.
    let market = &state.country(usa()).unwrap().market;
    assert!(market.students_in(0, &catalogue)[Level::HighSchool.index()] > 4_000.0);
}

#[test]
fn a_province_is_never_emptied() {
    let catalogue = catalogue();
    let mut state = country([3, 1_000_000]);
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
    // Province 1 is the sink, not the source, so nobody leaves it empty.
    weeks(&mut state, &catalogue, 5);
    assert!(state.province_population(1) > 0);
}

#[test]
fn a_game_with_no_province_owners_has_nowhere_to_move_between() {
    let catalogue = catalogue();
    let mut state = GameState::new(ScenarioId::GrandCampaign1836);
    let mut country = moc_core::Country::new(usa(), "United States".to_owned());
    country.population = 1_000;
    state.countries.insert(usa(), country);
    state.set_province_populations(vec![500, 500]);
    weeks(&mut state, &catalogue, 10);
    assert_eq!(state.province_population(0), 500);
    assert_eq!(state.province_population(1), 500);
}

#[test]
fn a_place_with_few_opportunities_loses_people_gradually_not_all_at_once() {
    let catalogue = catalogue();
    // A big province with nothing for its people, and a small one with a field that
    // could employ thousands. Plenty of reason to leave, and nothing to stop the
    // people who could.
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

    let mut worst_week = 0.0_f64;
    let mut last = f64::from(state.province_population(1));
    let start = last;
    for _ in 0..52 {
        weeks(&mut state, &catalogue, 1);
        let now = f64::from(state.province_population(1));
        worst_week = worst_week.max((last - now) / last);
        last = now;
    }
    let lost = (start - last) / start;
    let max = f64::from(catalogue.migration().unwrap().max_departure);
    // Never more than the cap in a week (plus the little that a province with no
    // work loses to deaths outnumbering births, and to reliant people leaving for
    // work abroad), and a few per cent over a whole year: steady, and nowhere near
    // a collapse.
    assert!(
        worst_week <= max * 1.01 + 5e-4,
        "worst week lost {worst_week}"
    );
    assert!(lost < 0.06, "a year lost {lost}");
}
