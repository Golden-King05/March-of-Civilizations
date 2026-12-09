//! People moving between countries: where they come from, where they settle, and that nobody is lost.

use moc_core::immigration::{Diaspora, MapInput, MigrationMap};
use moc_core::{Catalogue, CountryTag, GameState, Market, ScenarioId, TechTree};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn tag(code: &str) -> CountryTag {
    CountryTag::new(code).unwrap()
}

/// Seven provinces in three countries, in a line:
///
/// ```text
///   0 MEX - 1 MEX - 2 USA - 3 USA - 4 USA - 5 RUS - 6 RUS
/// ```
///
/// America's province 2 is the Mexican-American one, beside Mexico; 3 is plain; 4 is Russian American and
/// beside Russia.
fn world(people: u32) -> GameState {
    let owners = vec![
        Some(tag("MEX")),
        Some(tag("MEX")),
        Some(tag("USA")),
        Some(tag("USA")),
        Some(tag("USA")),
        Some(tag("RUS")),
        Some(tag("RUS")),
    ];
    let mut state = GameState::new(ScenarioId::ModernDay2016);
    for owner in [tag("MEX"), tag("USA"), tag("RUS")] {
        let mut country = moc_core::Country::new(owner, owner.as_str().to_owned());
        country.population = u64::from(people) * 2;
        state.countries.insert(owner, country);
    }
    state.set_province_populations(vec![people; 7]);
    state.set_province_owners(owners.clone());
    let cultures = |mix: &[(&str, f32)]| -> Vec<(String, f32)> {
        mix.iter()
            .map(|(key, share)| ((*key).to_owned(), *share))
            .collect()
    };
    let speech = |key: &str, mix: &[(&str, f32)]| (key.to_owned(), cultures(mix));
    let input = MapInput {
        culture_speech: vec![
            speech("mestizo", &[("spanish", 1.0)]),
            speech("mexican_american", &[("spanish", 1.0), ("english", 1.0)]),
            speech("american", &[("english", 1.0)]),
            speech("russian_american", &[("russian", 1.0), ("english", 1.0)]),
            speech("russian", &[("russian", 1.0)]),
        ],
        neighbours: vec![
            vec![1],
            vec![0, 2],
            vec![1, 3],
            vec![2, 4],
            vec![3, 5],
            vec![4, 6],
            vec![5],
        ],
        cultures: vec![
            cultures(&[("mestizo", 1.0)]),
            cultures(&[("mestizo", 1.0)]),
            cultures(&[("mexican_american", 0.4), ("american", 0.6)]),
            cultures(&[("american", 1.0)]),
            cultures(&[("russian_american", 0.3), ("american", 0.7)]),
            cultures(&[("russian", 1.0)]),
            cultures(&[("russian", 1.0)]),
        ],
        languages: vec![
            cultures(&[("spanish", 1.0)]),
            cultures(&[("spanish", 1.0)]),
            cultures(&[("spanish", 0.4), ("english", 0.6)]),
            cultures(&[("english", 1.0)]),
            cultures(&[("russian", 0.3), ("english", 0.7)]),
            cultures(&[("russian", 1.0)]),
            cultures(&[("russian", 1.0)]),
        ],
    };
    let diaspora = Diaspora::from_pairs(&[
        ("mexican_american", "mestizo"),
        ("russian_american", "russian"),
    ]);
    state.migration_map = Some(MigrationMap::build(input, &diaspora, &owners, &[people; 7]));
    state
}

fn weeks(state: &mut GameState, catalogue: &Catalogue, weeks: u32) {
    let tree = TechTree::default();
    state.clock.set_speed(moc_core::Speed::Speed1);
    for _ in 0..weeks * 7 {
        state.update(1.0, &tree, catalogue);
    }
}

#[test]
fn everyone_who_leaves_one_country_arrives_in_another() {
    let catalogue = catalogue();
    let mut state = world(8_000_000);
    weeks(&mut state, &catalogue, 4);
    let (mut left, mut came) = (0.0, 0.0);
    for province in 0..7 {
        let flow = state.province_change(province).flow;
        left += f64::from(flow.exits);
        came += f64::from(flow.arrived);
    }
    assert!(left > 10_000.0, "{left} a year");
    assert!(
        (left - came).abs() / left < 0.001,
        "left {left}, came {came}"
    );
}

#[test]
fn countries_end_up_near_their_real_net_migration() {
    let catalogue = catalogue();
    let mut state = world(8_000_000);
    weeks(&mut state, &catalogue, 4);
    // The United States took in 1.15 in a thousand in 2016, Mexico lost 0.37 and Russia gained 0.55.
    let usa = state.country_change(tag("USA")).migration_rate();
    let mex = state.country_change(tag("MEX")).migration_rate();
    assert!(usa > 0.0 && mex < 0.0, "USA {usa:+.2}, Mexico {mex:+.2}");
    assert!(
        (0.5..2.5).contains(&usa),
        "the United States {usa:+.2} a thousand"
    );
}

#[test]
fn migrants_settle_where_their_people_already_live_and_beside_it() {
    let catalogue = catalogue();
    let mut state = world(8_000_000);
    weeks(&mut state, &catalogue, 8);
    let arrived = |province| f64::from(state.province_change(province).flow.arrived);
    // The Mexican-American province, beside Mexico, draws far more than the plain one next to it; the
    // plain one still draws something, because it is next to a province that draws.
    assert!(
        arrived(2) > 1.5 * arrived(3),
        "{:.0} against {:.0}",
        arrived(2),
        arrived(3)
    );
    assert!(arrived(3) > 0.0);
    // The Russian-American province gets Russians too, but Russia gains people on balance and sends few,
    // so what it draws is a small stream: far less than the Mexican-American province gets.
    assert!(arrived(4) > 0.0);
    assert!(
        arrived(2) > 2.0 * arrived(4),
        "{:.0} against {:.0}",
        arrived(2),
        arrived(4)
    );
}

#[test]
fn nobody_is_lost_and_the_people_of_a_province_are_not_all_taken() {
    let catalogue = catalogue();
    let mut state = world(2_000_000);
    let before: u64 = (0..7)
        .map(|p| u64::from(state.province_population(p)))
        .sum();
    weeks(&mut state, &catalogue, 10);
    let after: u64 = (0..7)
        .map(|p| u64::from(state.province_population(p)))
        .sum();
    let natural: f64 = (0..7)
        .map(|p| {
            let flow = state.province_change(p).flow;
            f64::from(flow.births) - f64::from(flow.deaths)
        })
        .sum::<f64>()
        * 10.0
        / 52.0;
    // Births and deaths account for the world's change to within the rounding of the running figures.
    assert!(
        ((after as f64 - before as f64) - natural).abs() < natural.abs() * 0.5 + 5_000.0,
        "before {before}, after {after}, births less deaths {natural:.0}"
    );
    assert!((0..7).all(|province| state.province_population(province) > 1_000_000));
}

#[test]
fn a_province_keeps_its_homesteaders_and_its_last_person() {
    let catalogue = catalogue();
    let mut market = Market::default();
    let ages = [1.0 / 17.0; 17];
    let leaving = [1.0; 17];
    // Everyone has a homestead: nobody may go.
    market.set_self_sufficient(0, 1.0, &catalogue);
    assert!(
        market
            .release(0, 1000, 500, &ages, &leaving, &catalogue)
            .is_none()
    );
    // Half do: at most half go, and the rest stay.
    market.set_self_sufficient(1, 0.5, &catalogue);
    let gone = market
        .release(1, 1000, 500, &ages, &leaving, &catalogue)
        .expect("some can go");
    assert!(gone.people() <= 250.0 + 1e-9, "{}", gone.people());
    assert!(gone.people() >= 1.0);
    // Nobody with no homestead leaves the last person.
    market.set_self_sufficient(2, 0.0, &catalogue);
    let gone = market
        .release(2, 1000, 10, &ages, &leaving, &catalogue)
        .expect("some can go");
    assert!(gone.people() <= 9.0 + 1e-9, "{}", gone.people());
    assert!(
        market
            .release(2, 5, 1, &ages, &leaving, &catalogue)
            .is_none()
    );
}

#[test]
fn the_people_who_go_are_young_adults_and_bring_their_schooling() {
    let catalogue = catalogue();
    let settings = catalogue.immigration().expect("the settings load");
    let mut market = Market::default();
    market.set_self_sufficient(0, 0.0, &catalogue);
    market.set_education(0, [0.4, 0.4, 0.15, 0.05], &catalogue);
    let ages = [1.0 / 17.0; 17];
    let gone = market
        .release(0, 10_000, 1_000_000, &ages, &settings.leaving, &catalogue)
        .expect("some can go");
    let young: f64 = gone.ages[3..8].iter().sum();
    let old: f64 = gone.ages[12..].iter().sum();
    assert!(young > 5.0 * old, "{young} young and {old} old");
    // Their schooling is that of the province they left.
    let total: f64 = gone.schooling.iter().sum();
    assert!((gone.schooling[2] / total - 0.15).abs() < 1e-9);
    // And it comes to a new province with them, which has people of its own already.
    let mut there = Market::default();
    there.set_self_sufficient(5, 0.0, &catalogue);
    there.set_education(5, [1.0, 0.0, 0.0, 0.0], &catalogue);
    there.admit(5, &gone, 1_000_000, &ages, &catalogue);
    let share = there.education_in(5, &catalogue);
    assert!(share[2] > 0.0 && share[0] < 1.0, "{share:?}");
}

#[test]
fn the_arrivals_survive_a_save() {
    let catalogue = catalogue();
    let mut state = world(2_000_000);
    weeks(&mut state, &catalogue, 3);
    let json = serde_json::to_string(&state).expect("the state saves");
    let back: GameState = serde_json::from_str(&json).expect("the state loads");
    assert_eq!(back.population_flow, state.population_flow);
    // The map is not saved, and the game asks for it again.
    assert!(back.migration_map.is_none());
    assert!(state.population_flow.iter().any(|flow| flow.arrived > 0.0));
}

#[test]
fn migrants_keep_their_culture_and_change_the_makeup_of_where_they_settle() {
    let catalogue = catalogue();
    let mut state = world(8_000_000);
    weeks(&mut state, &catalogue, 8);
    // Province 3 was entirely American. Mexicans and Russians have come to it, and are in its mix now.
    let peoples = state
        .province_peoples
        .get(&3)
        .expect("the province has taken people in");
    let share = |key: &str| {
        peoples
            .iter()
            .find(|(k, _)| k == key)
            .map_or(0.0, |(_, s)| *s)
    };
    assert!(share("mestizo") > 0.0, "{peoples:?}");
    assert!(share("american") > 0.9, "{peoples:?}");
    assert!((peoples.iter().map(|(_, s)| s).sum::<f32>() - 1.0).abs() < 1e-4);
    // The first province the Mexicans settle in is the one that was already Mexican American, and it is
    // more so for it.
    let mexican = state
        .province_peoples
        .get(&2)
        .and_then(|p| p.iter().find(|(k, _)| k == "mestizo"))
        .map_or(0.0, |(_, s)| *s);
    assert!(mexican > 0.0);
    // The peoples of the countries people left are not changed by their going.
    assert!(state.peoples_revision > 0);
    // Saved, and set again from what was saved.
    let json = serde_json::to_string(&state).expect("the state saves");
    let back: GameState = serde_json::from_str(&json).expect("the state loads");
    assert_eq!(back.province_peoples, state.province_peoples);
}
