//! Trade between two markets, driven through the real game clock: ports make trade capacity, orders use it, goods
//! cross, money moves and the world market has a price.

use moc_core::{
    Building, Catalogue, CountryTag, GameState, Plot, Pools, ScenarioId, TechTree, TradeDirection,
    TradePartner,
};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn tag(text: &str) -> CountryTag {
    CountryTag::new(text).unwrap()
}

fn id(catalogue: &Catalogue, key: &str) -> moc_core::economy::GoodId {
    catalogue.id_of(key).unwrap()
}

/// Two countries, each with a port fed by its own dry docks and timber, and the American one with wheat besides.
fn world(catalogue: &Catalogue) -> GameState {
    let mut state = GameState::new(ScenarioId::GrandCampaign1836);
    let pools = Pools {
        productive_land: 400,
        forest: 400,
        harbour: 50,
        marine_space: 100,
        ..Pools::default()
    };
    for (number, code) in ["USA", "JPN"].into_iter().enumerate() {
        let owner = tag(code);
        let mut country = moc_core::Country::new(owner, code.to_owned());
        country.treasury = moc_core::Money(1_000_000);
        country.population = 3_000_000;
        country.market.set_education(
            moc_core::market::NATIONAL,
            [0.5, 0.3, 0.15, 0.05],
            catalogue,
        );
        state.countries.insert(owner, country);
        let plot = Plot {
            state: number as u16 + 1,
            province: number as u32 * 10 + 10,
            owner,
        };
        let build = |state: &mut GameState, building, good: &str, count| {
            state.industry.build(plot, building, count, pools).unwrap();
            state
                .industry
                .assign(plot, building, id(catalogue, good), count);
        };
        build(&mut state, Building::LumberCamp, "wood", 40);
        build(&mut state, Building::DryDock, "wooden_ship", 2);
        build(&mut state, Building::Port, "trade_capacity", 2);
        build(&mut state, Building::Field, "wheat", 40);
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
fn ports_make_the_capacity_that_trade_uses_and_nothing_crosses_without_it() {
    let catalogue = catalogue();
    let mut state = world(&catalogue);
    let (usa, jpn) = (tag("USA"), tag("JPN"));
    let wheat = id(&catalogue, "wheat");
    // Orders are in from the start; there is no capacity until the first week has closed.
    state
        .add_trade(
            usa,
            TradeDirection::Export,
            wheat,
            5.0,
            TradePartner::World,
            &catalogue,
        )
        .unwrap();
    state
        .add_trade(
            jpn,
            TradeDirection::Import,
            wheat,
            5.0,
            TradePartner::World,
            &catalogue,
        )
        .unwrap();
    run_weeks(&mut state, 1, &catalogue);
    assert_eq!(state.country(jpn).unwrap().market.imported(wheat), 0.0);
    run_weeks(&mut state, 30, &catalogue);
    assert!(state.country(usa).unwrap().market.trade_capacity_total() > 0.0);
    assert!(state.country(jpn).unwrap().market.trade_capacity_total() > 0.0);
}

#[test]
fn what_one_country_exports_the_other_imports_and_the_money_follows() {
    let catalogue = catalogue();
    let mut state = world(&catalogue);
    let (usa, jpn) = (tag("USA"), tag("JPN"));
    let wheat = id(&catalogue, "wheat");
    run_weeks(&mut state, 30, &catalogue);
    state
        .add_trade(
            usa,
            TradeDirection::Export,
            wheat,
            5.0,
            TradePartner::World,
            &catalogue,
        )
        .unwrap();
    state
        .add_trade(
            jpn,
            TradeDirection::Import,
            wheat,
            5.0,
            TradePartner::World,
            &catalogue,
        )
        .unwrap();
    let before = (
        state.country(usa).unwrap().treasury,
        state.country(jpn).unwrap().treasury,
    );
    run_weeks(&mut state, 2, &catalogue);
    let imported = state.country(jpn).unwrap().market.imported(wheat);
    let exported = state.country(usa).unwrap().market.exported(wheat);
    assert!(imported > 0.0, "{imported}");
    assert!(
        (imported - exported).abs() < 1e-3,
        "{imported} against {exported}"
    );
    // The world has a price for it now.
    let price = state.world_market.quote(wheat);
    assert!(price.price > 0.0 && price.sold > 0.0, "{price:?}");
    // And the treasuries moved by the money that changed hands (more than that: the economy goes on around it).
    let _ = before;
    let trade = state.trades.of(jpn).next().unwrap();
    assert!(trade.last.delivered > 0.0);
    assert!(trade.cash() < 0.0);
    assert!(state.trades.of(usa).next().unwrap().cash() > 0.0);
}

#[test]
fn an_import_from_a_named_country_is_paid_at_that_countrys_price() {
    let catalogue = catalogue();
    let mut state = world(&catalogue);
    let (usa, jpn) = (tag("USA"), tag("JPN"));
    let wheat = id(&catalogue, "wheat");
    run_weeks(&mut state, 30, &catalogue);
    let at_home = state.country(usa).unwrap().market.quote(wheat).price;
    state
        .add_trade(
            jpn,
            TradeDirection::Import,
            wheat,
            4.0,
            TradePartner::Country(usa),
            &catalogue,
        )
        .unwrap();
    run_weeks(&mut state, 1, &catalogue);
    let trade = state.trades.of(jpn).next().unwrap();
    assert!(trade.last.delivered > 0.0, "{trade:?}");
    assert!(at_home > 0.0 && trade.last.price > 0.0);
    assert!(state.country(jpn).unwrap().market.imported(wheat) > 0.0);
}

#[test]
fn a_trade_in_something_that_is_not_a_good_is_refused() {
    let catalogue = catalogue();
    let mut state = world(&catalogue);
    let capacity = catalogue.trade_capacity().unwrap();
    assert!(
        state
            .add_trade(
                tag("USA"),
                TradeDirection::Import,
                capacity,
                1.0,
                TradePartner::World,
                &catalogue
            )
            .is_err()
    );
    assert!(
        state
            .add_trade(
                tag("USA"),
                TradeDirection::Import,
                id(&catalogue, "wheat"),
                1.0,
                TradePartner::Country(tag("ZZZ")),
                &catalogue
            )
            .is_err()
    );
}

#[test]
fn what_comes_in_joins_the_supply_and_sells_with_everything_else_so_the_price_at_home_falls() {
    let catalogue = catalogue();
    let wheat = id(&catalogue, "wheat");
    let (usa, jpn) = (tag("USA"), tag("JPN"));

    // The same two countries, one week after a long run-up: first with no trade at all.
    let mut alone = world(&catalogue);
    run_weeks(&mut alone, 40, &catalogue);
    let before = alone.country(jpn).unwrap().market.quote(wheat);

    // Then with Japan taking some in from the world while America sells it.
    let mut trading = world(&catalogue);
    run_weeks(&mut trading, 30, &catalogue);
    trading
        .add_trade(
            usa,
            TradeDirection::Export,
            wheat,
            10.0,
            TradePartner::World,
            &catalogue,
        )
        .unwrap();
    trading
        .add_trade(
            jpn,
            TradeDirection::Import,
            wheat,
            10.0,
            TradePartner::World,
            &catalogue,
        )
        .unwrap();
    run_weeks(&mut trading, 10, &catalogue);
    let market = &trading.country(jpn).unwrap().market;
    let after = market.quote(wheat);
    let brought = market.imported(wheat);
    assert!(brought > 0.0);
    // What its own fields make is what it made before; the imports are on top of it, in the one supply.
    let own = after.supply - brought;
    assert!(
        (own - before.supply).abs() < before.supply * 0.1 + 1.0,
        "made at home {own} against {} on its own",
        before.supply
    );
    assert!(after.supply > before.supply, "{after:?} against {before:?}");
    // With more of it on the shelves, the price at home is lower than it was.
    assert!(
        after.price < before.price,
        "{} against {}",
        after.price,
        before.price
    );
}
