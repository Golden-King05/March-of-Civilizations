//! Uncontacted peoples: permanently self-sufficient, and outside the economy.

use moc_core::{
    Building, Catalogue, CountryTag, Cultures, GameState, Plot, Pools, ScenarioId, TechTree,
};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn usa() -> CountryTag {
    CountryTag::new("USA").unwrap()
}

fn country(populations: &[u32]) -> GameState {
    let mut state = GameState::new(ScenarioId::GrandCampaign1836);
    let mut country = moc_core::Country::new(usa(), "United States".to_owned());
    country.population = populations.iter().map(|p| u64::from(*p)).sum();
    country.treasury = moc_core::Money(1_000_000);
    state.countries.insert(usa(), country);
    state.set_province_populations(populations.to_vec());
    state.set_province_owners(vec![Some(usa()); populations.len()]);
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
fn the_uncontacted_tag_is_on_the_peoples_nobody_has_reached() {
    let cultures = Cultures::load(std::path::Path::new("../../assets")).unwrap();
    assert!(cultures.is_uncontacted("mashco_piro"));
    // Peoples some of whom have been contacted are not, as a whole, uncontacted.
    for key in ["guaja", "korubo", "uru_eu_wau_wau", "andamanese", "yankee"] {
        assert!(!cultures.is_uncontacted(key), "{key}");
    }
}

#[test]
fn an_uncontacted_people_is_part_of_a_province_but_not_of_its_economy() {
    let catalogue = catalogue();
    // Ten thousand people, of whom four thousand are uncontacted.
    let mut state = country(&[10_000, 1]);
    state.set_uncontacted(0, 4_000);
    let wheat = catalogue.id_of("wheat").unwrap();
    let plot = Plot {
        state: 1,
        province: 0,
        owner: usa(),
    };
    let pools = Pools {
        productive_land: 50,
        ..Pools::default()
    };
    state
        .industry
        .build(plot, Building::Field, 5, pools)
        .unwrap();
    state.industry.assign(plot, Building::Field, wheat, 5);

    weeks(&mut state, &catalogue, 20);

    let market = &state.country(usa()).unwrap().market;
    // The field has 25,000 jobs. The province has six thousand contacted people to
    // fill them, and not the other four thousand, who are not in the economy.
    let on_staff: f64 = market
        .staffing()
        .iter()
        .map(|staff| staff.workers + staff.managers.iter().sum::<f64>())
        .sum();
    assert!(on_staff <= 6_100.0, "{on_staff} are working");
    assert!(on_staff > 5_000.0, "{on_staff} are working");
    // They are not working homesteads either: that is for the contacted.
    assert!(market.homesteaders_in(0) <= 6_000.0 * 0.5);
    // Their number does not change.
    assert_eq!(state.uncontacted_in(0), 4_000);
}

#[test]
fn an_uncontacted_province_stays_as_it_is() {
    let catalogue = catalogue();
    // A province wholly uncontacted, beside one with jobs it could send people to.
    let mut state = country(&[3_000, 1_000_000]);
    state.set_uncontacted(0, 3_000);
    let wheat = catalogue.id_of("wheat").unwrap();
    let plot = Plot {
        state: 1,
        province: 1,
        owner: usa(),
    };
    let pools = Pools {
        productive_land: 50,
        ..Pools::default()
    };
    state
        .industry
        .build(plot, Building::Field, 40, pools)
        .unwrap();
    state.industry.assign(plot, Building::Field, wheat, 40);

    weeks(&mut state, &catalogue, 52 * 30);

    // Nobody left, nobody was born in or died out: the same three thousand.
    assert_eq!(state.province_population(0), 3_000);
    assert_eq!(state.uncontacted_in(0), 3_000);
}

#[test]
fn the_uncontacted_are_counted_in_the_country_but_never_below_what_they_are() {
    let catalogue = catalogue();
    let mut state = country(&[20_000]);
    state.set_uncontacted(0, 20_000);
    weeks(&mut state, &catalogue, 52 * 10);
    assert_eq!(state.province_population(0), 20_000);
    assert_eq!(state.country(usa()).unwrap().population, 20_000);
}

#[test]
fn the_uncontacted_cannot_outnumber_a_province() {
    let mut state = country(&[1_000]);
    state.set_uncontacted(0, 5_000);
    assert_eq!(state.uncontacted_in(0), 1_000);
    state.set_uncontacted(0, 0);
    assert_eq!(state.uncontacted_in(0), 0);
    assert!(state.province_uncontacted.is_empty());
}

#[test]
fn the_uncontacted_survive_a_save() {
    let mut state = country(&[1_000, 5_000]);
    state.set_uncontacted(1, 700);
    let bytes = moc_core::save::encode("Hidden", &state).unwrap();
    let (_, restored) = moc_core::save::decode(&bytes, std::path::Path::new("test")).unwrap();
    assert_eq!(restored.uncontacted_in(1), 700);
    assert_eq!(restored.uncontacted_in(0), 0);
    // A game with none writes none.
    let json = serde_json::to_string(&country(&[10])).unwrap();
    assert!(!json.contains("province_uncontacted"));
}
