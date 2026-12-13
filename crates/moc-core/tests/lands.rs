//! A country in two pieces: what its separated land needs carried, and what ports can carry it.

use moc_core::immigration::MigrationMap;
use moc_core::{Building, Catalogue, CountryTag, GameState, Plot, Pools, ScenarioId, TechTree};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn tag(text: &str) -> CountryTag {
    CountryTag::new(text).unwrap()
}

/// A country of two provinces, `home` with nine in ten of its people, fields, timber and a dry dock and a port,
/// and `island` with the rest and, if asked, a port of its own. The two touch if `joined`.
fn country(catalogue: &Catalogue, island_port: bool, joined: bool) -> GameState {
    let mut state = GameState::new(ScenarioId::GrandCampaign1836);
    let usa = tag("USA");
    let mut nation = moc_core::Country::new(usa, "United States".to_owned());
    nation.treasury = moc_core::Money(1_000_000);
    state.countries.insert(usa, nation);
    state.province_owners = vec![Some(usa), Some(usa)];
    state.set_province_populations(vec![900_000, 100_000]);
    state.migration_map = Some(MigrationMap::from_neighbours(if joined {
        vec![vec![1], vec![0]]
    } else {
        vec![vec![], vec![]]
    }));
    let pools = Pools {
        productive_land: 400,
        forest: 400,
        harbour: 50,
        marine_space: 100,
        ..Pools::default()
    };
    let plot = |province| Plot {
        state: 1,
        province,
        owner: usa,
    };
    let mut build = |province: u32, building, good: &str, count| {
        state
            .industry
            .build(plot(province), building, count, pools)
            .unwrap();
        state.industry.assign(
            plot(province),
            building,
            catalogue.id_of(good).unwrap(),
            count,
        );
    };
    build(0, Building::Field, "wheat", 60);
    build(0, Building::LumberCamp, "wood", 40);
    build(0, Building::DryDock, "wooden_ship", 2);
    build(0, Building::Port, "trade_capacity", 2);
    if island_port {
        build(1, Building::Port, "trade_capacity", 2);
    }
    state
}

fn run_weeks(state: &mut GameState, weeks: u32, catalogue: &Catalogue) {
    let tree = TechTree::default();
    state.clock.set_speed(moc_core::Speed::Speed1);
    for _ in 0..weeks * 7 {
        state.update(1.0, &tree, catalogue);
    }
}

#[test]
fn a_country_in_one_piece_ships_nothing_between_its_parts() {
    let catalogue = catalogue();
    let mut state = country(&catalogue, false, true);
    run_weeks(&mut state, 20, &catalogue);
    assert!(!state.lands.contains_key(&tag("USA")));
    assert_eq!(state.countries[&tag("USA")].market.shipping_used(), 0.0);
}

#[test]
fn an_island_without_a_port_cannot_be_fed_or_have_its_surplus_taken() {
    let catalogue = catalogue();
    let mut state = country(&catalogue, false, false);
    run_weeks(&mut state, 20, &catalogue);
    let lands = &state.lands[&tag("USA")];
    assert_eq!(lands.len(), 2);
    assert!(lands[0].home);
    let island = &lands[1];
    assert!(island.need > 0.0, "{island:?}");
    assert_eq!(island.served, 0.0, "it has no port: {island:?}");
    assert!(!island.unmet.is_empty(), "its people go without");
}

#[test]
fn a_port_on_the_island_lets_goods_cross_and_uses_up_capacity() {
    let catalogue = catalogue();
    let mut without = country(&catalogue, false, false);
    let mut with = country(&catalogue, true, false);
    run_weeks(&mut without, 40, &catalogue);
    run_weeks(&mut with, 40, &catalogue);
    let served = |state: &GameState| state.lands[&tag("USA")][1].served;
    assert!(
        served(&with) > served(&without),
        "{} against {}",
        served(&with),
        served(&without)
    );
    let market = &with.countries[&tag("USA")].market;
    assert!(market.shipping_used() > 0.0);
    assert!(market.trade_capacity_free() < market.trade_capacity_total());
}
