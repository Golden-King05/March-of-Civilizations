//! Splitting a sub-province off a province: it takes its part of everything, and nothing is lost.

use moc_core::subdivision::split_pools;
use moc_core::{Building, Catalogue, CountryTag, GameState, Plot, Pools, ScenarioId};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn tag(code: &str) -> CountryTag {
    CountryTag::new(code).unwrap()
}

/// A country of one province of a million people, with buildings on it, and a second country that is
/// empty, which the split-off part can be handed to.
fn world(catalogue: &Catalogue) -> (GameState, Plot) {
    let mut state = GameState::new(ScenarioId::ModernDay2016);
    for code in ["USA", "NYC"] {
        let mut country = moc_core::Country::new(tag(code), code.to_owned());
        country.population = 0;
        state.countries.insert(tag(code), country);
    }
    state.set_province_populations(vec![1_000_000, 0]);
    state.set_province_owners(vec![Some(tag("USA")), None]);
    state.set_uncontacted(0, 100);
    let plot = Plot {
        state: 3,
        province: 0,
        owner: tag("USA"),
    };
    let wheat = catalogue.id_of("wheat").unwrap();
    let rice = catalogue.id_of("rice").unwrap();
    state.industry.place(plot, Building::Field, 12);
    state.industry.assign(plot, Building::Field, wheat, 7);
    state.industry.assign(plot, Building::Field, rice, 3);
    state.industry.place(plot, Building::School, 5);
    state
        .countries
        .get_mut(&tag("USA"))
        .unwrap()
        .market
        .set_education(0, [0.2, 0.5, 0.2, 0.1], catalogue);
    (state, plot)
}

fn buildings(state: &GameState, province: u32) -> u32 {
    state
        .industry
        .specialised()
        .filter(|(plot, ..)| plot.province == province)
        .map(|(.., count)| count)
        .sum::<u32>()
        + state
            .industry
            .idle()
            .filter(|(plot, ..)| plot.province == province)
            .map(|(.., count)| count)
            .sum::<u32>()
}

#[test]
fn one_sub_of_five_takes_a_fifth_of_the_people_and_the_buildings() {
    let catalogue = catalogue();
    let (mut state, _) = world(&catalogue);
    let child = Plot {
        state: 3,
        province: 1,
        owner: tag("USA"),
    };
    let before = buildings(&state, 0);
    assert_eq!(before, 17);
    let split = state.split_province(0, child, 5, None);
    assert_eq!(state.province_population(1), 200_000);
    assert_eq!(state.province_population(0), 800_000);
    assert_eq!(split.people, 200_000);
    // A fifth of the tribal people went too.
    assert_eq!(state.uncontacted_in(1), 20);
    assert_eq!(state.uncontacted_in(0), 80);
    // Nothing was made or lost: what the two have is what there was.
    assert_eq!(buildings(&state, 0) + buildings(&state, 1), before);
    assert_eq!(buildings(&state, 1), split.buildings);
    assert!(
        (3..=4).contains(&buildings(&state, 1)),
        "a fifth of seventeen"
    );
    // The new province's buildings are set to what the old one's were.
    let wheat = catalogue.id_of("wheat").unwrap();
    let fields: u32 = state
        .industry
        .specialised()
        .filter(|(plot, b, g, _)| plot.province == 1 && *b == Building::Field && *g == wheat)
        .map(|(.., n)| n)
        .sum();
    assert!(fields <= 2, "{fields}");
    // And the people are as schooled as they were.
    let market = &state.countries[&tag("USA")].market;
    for (a, b) in market
        .education_in(1, &catalogue)
        .iter()
        .zip(market.education_in(0, &catalogue))
    {
        assert!((a - b).abs() < 1e-12);
    }
}

#[test]
fn splitting_every_sub_off_in_turn_shares_the_province_out_equally() {
    let catalogue = catalogue();
    let (mut state, _) = world(&catalogue);
    let mut subs = 5;
    for province in 1..=4u32 {
        let child = Plot {
            state: 3,
            province,
            owner: tag("USA"),
        };
        state.split_province(0, child, subs, None);
        subs -= 1;
    }
    for province in 0..=4 {
        assert_eq!(state.province_population(province), 200_000, "{province}");
    }
    let total: u32 = (0..=4).map(|province| buildings(&state, province)).sum();
    assert_eq!(total, 17);
}

#[test]
fn a_part_split_off_to_another_country_belongs_to_it() {
    let catalogue = catalogue();
    let (mut state, _) = world(&catalogue);
    let child = Plot {
        state: 3,
        province: 1,
        owner: tag("NYC"),
    };
    state.split_province(0, child, 4, None);
    assert_eq!(state.province_owner(1), Some(tag("NYC")));
    assert_eq!(state.province_owner(0), Some(tag("USA")));
    // Its buildings are the new country's, and so is the record of its people.
    assert!(
        state
            .industry
            .specialised()
            .filter(|(plot, ..)| plot.province == 1)
            .all(|(plot, ..)| plot.owner == tag("NYC"))
    );
    let nyc = &state.countries[&tag("NYC")].market;
    for (got, want) in nyc
        .education_in(1, &catalogue)
        .iter()
        .zip([0.2, 0.5, 0.2, 0.1])
    {
        assert!((got - want).abs() < 1e-9, "{got} against {want}");
    }
}

#[test]
fn the_land_and_deposits_of_the_map_are_shared_by_the_same_rule() {
    let pools = Pools {
        productive_land: 10,
        forest: 5,
        mineshaft: 4,
        ..Pools::default()
    };
    let (taken, left) = split_pools(pools, 5);
    assert_eq!(taken.productive_land, 2);
    assert_eq!(left.productive_land, 8);
    assert_eq!(taken.forest + left.forest, 5);
}
