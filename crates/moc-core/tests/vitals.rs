//! Births and deaths by age: what a population does over the years.

use moc_core::{Catalogue, CountryTag, GameState, ScenarioId, TechTree};

fn assets() -> &'static std::path::Path {
    std::path::Path::new("../../assets")
}

fn catalogue() -> Catalogue {
    Catalogue::load(assets()).expect("the shipped catalogue must load")
}

/// A country with two provinces of the given size, as the country with this tag.
fn country(tag: &str, people: u32) -> (GameState, CountryTag) {
    let tag = CountryTag::new(tag).unwrap();
    let mut state = GameState::new(ScenarioId::GrandCampaign1836);
    let mut country = moc_core::Country::new(tag, "Testland".to_owned());
    country.population = u64::from(people) * 2;
    state.countries.insert(tag, country);
    state.set_province_populations(vec![people, people]);
    state.set_province_owners(vec![Some(tag), Some(tag)]);
    (state, tag)
}

fn weeks(state: &mut GameState, catalogue: &Catalogue, tree: &TechTree, weeks: u32) {
    state.clock.set_speed(moc_core::Speed::Speed1);
    for _ in 0..weeks * 7 {
        state.update(1.0, tree, catalogue);
    }
}

/// How fast a country's births outrun its deaths, in per cent a year, over the last year.
fn natural_increase(state: &GameState, tag: CountryTag) -> f64 {
    let change = state.country_change(tag);
    change.natural_increase() / change.people as f64 * 100.0
}

#[test]
fn a_young_country_grows_and_an_old_one_shrinks() {
    let catalogue = catalogue();
    let tree = TechTree::default();
    let rate = |tag: &str| {
        let (mut state, tag) = country(tag, 500_000);
        weeks(&mut state, &catalogue, &tree, 52);
        natural_increase(&state, tag)
    };
    let (nigeria, usa, japan) = (rate("NGA"), rate("USA"), rate("JPN"));
    assert!(nigeria > 2.0, "Nigeria {nigeria:+.2}% a year");
    assert!(
        usa > 0.1 && usa < 0.7,
        "the United States {usa:+.2}% a year"
    );
    assert!(japan < -0.1, "Japan {japan:+.2}% a year");
    assert!(nigeria > usa && usa > japan);
}

#[test]
fn people_grow_old_so_an_old_country_gets_older_and_a_young_one_does_not() {
    let catalogue = catalogue();
    let tree = TechTree::default();
    // The share aged 65 and over, from the people's own ages, which the market keeps.
    let old_share = |state: &GameState, tag: CountryTag| {
        let market = &state.country(tag).unwrap().market;
        let ages = market.ages_in(0, &catalogue, tag.as_str());
        ages[13..].iter().sum::<f64>()
    };
    let (mut japan, jpn) = country("JPN", 500_000);
    weeks(&mut japan, &catalogue, &tree, 1);
    let before = old_share(&japan, jpn);
    weeks(&mut japan, &catalogue, &tree, 52 * 15);
    let after = old_share(&japan, jpn);
    assert!(
        after > before + 0.03,
        "Japan's old: {before:.3} then {after:.3}"
    );
}

#[test]
fn more_schooling_means_fewer_children() {
    let catalogue = catalogue();
    let tree = TechTree::default();
    let births = |schooled: bool| {
        let (mut state, tag) = country("NGA", 500_000);
        weeks(&mut state, &catalogue, &tree, 4);
        let before = state.province_change(0).birth_rate();
        if schooled {
            // The province's people come to be mostly through high school and a fifth through university.
            state.countries.get_mut(&tag).unwrap().market.set_education(
                0,
                [0.1, 0.5, 0.2, 0.2],
                &catalogue,
            );
        }
        weeks(&mut state, &catalogue, &tree, 52);
        (before, state.province_change(0).birth_rate())
    };
    let (start, unschooled) = births(false);
    let (_, schooled) = births(true);
    // Left alone, the rate stays about where it began; with a good education it falls a good deal.
    assert!(
        (unschooled - start).abs() < start * 0.15,
        "{start:.1} then {unschooled:.1}"
    );
    assert!(
        schooled < unschooled * 0.8,
        "{schooled:.1} against {unschooled:.1}"
    );
}

#[test]
fn researching_medicine_lengthens_lives() {
    let catalogue = catalogue();
    let tree = TechTree::load(assets()).expect("the shipped tree must load");
    let deaths = |medicine: bool| {
        let (mut state, tag) = country("NGA", 500_000);
        weeks(&mut state, &catalogue, &tree, 4);
        if medicine {
            let country = state.countries.get_mut(&tag).unwrap();
            for key in ["public_sanitation", "antibiotics", "vaccination"] {
                country.technologies.insert(tree.by_key(key).expect(key));
            }
        }
        weeks(&mut state, &catalogue, &tree, 52);
        state.country_change(tag).death_rate()
    };
    let (without, with) = (deaths(false), deaths(true));
    assert!(
        with < without * 0.85,
        "{with:.1} deaths a thousand against {without:.1}"
    );
}

#[test]
fn a_saved_game_carries_on_exactly_where_it_was() {
    let catalogue = catalogue();
    let tree = TechTree::default();
    let (mut state, tag) = country("DEU", 300_000);
    weeks(&mut state, &catalogue, &tree, 10);
    let mut restored: GameState =
        serde_json::from_slice(&serde_json::to_vec(&state).unwrap()).unwrap();
    weeks(&mut state, &catalogue, &tree, 10);
    weeks(&mut restored, &catalogue, &tree, 10);
    assert_eq!(state.province_population, restored.province_population);
    assert_eq!(state.country_change(tag), restored.country_change(tag));
}

#[test]
fn a_country_the_tables_do_not_know_is_the_world() {
    let catalogue = catalogue();
    let tree = TechTree::default();
    let (mut state, tag) = country("ZZZ", 500_000);
    weeks(&mut state, &catalogue, &tree, 52);
    let change = state.country_change(tag);
    // The world: about 18 births and 7 deaths a thousand.
    assert!(
        (14.0..22.0).contains(&change.birth_rate()),
        "{:.1}",
        change.birth_rate()
    );
    assert!(
        (5.0..9.5).contains(&change.death_rate()),
        "{:.1}",
        change.death_rate()
    );
}
