//! The weekly pulse, driven through the real game clock.
//!
//! The unit tests in `market` prove the arithmetic against a hand-written
//! catalogue. This proves the wiring: that time passing in an actual campaign
//! resolves markets, that it happens weekly rather than daily, and that a
//! country's buildings show up in its own market and nobody else's.

use moc_core::{Building, Catalogue, CountryTag, GameState, Plot, Pools, ScenarioId, TechTree};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn tag(text: &str) -> CountryTag {
    CountryTag::new(text).unwrap()
}

/// A campaign with one country holding one province, and nothing else going on.
fn campaign(catalogue: &Catalogue, population: u64) -> (GameState, Plot) {
    let mut state = GameState::new(ScenarioId::GrandCampaign1836);
    let owner = tag("USA");
    let country = state.countries.entry(owner).or_insert_with(|| {
        let mut country = moc_core::Country::new(owner, "United States".to_owned());
        country.treasury = moc_core::Money(1_000_000);
        country
    });
    country.population = population;
    let _ = catalogue;
    (
        state,
        Plot {
            state: 1,
            province: 10,
            owner,
        },
    )
}

/// One in-game day, at the slowest running speed: one real second per day.
const ONE_DAY: f64 = 1.0;

/// Runs the clock forward `weeks` weeks, a day at a time.
fn run_weeks(state: &mut GameState, weeks: u32, catalogue: &Catalogue) {
    let tree = TechTree::default();
    state.clock.set_speed(moc_core::Speed::Speed1);
    for _ in 0..weeks * 7 {
        state.update(ONE_DAY, &tree, catalogue);
    }
}

#[test]
fn a_specialised_building_puts_its_product_into_its_country_market() {
    let catalogue = catalogue();
    let (mut state, plot) = campaign(&catalogue, 1_000_000);
    let pools = Pools {
        productive_land: 50,
        marine_space: 0,
        wilderness: 20,
        ..Pools::default()
    };
    let wheat = catalogue.id_of("wheat").unwrap();
    state
        .industry
        .build(plot, Building::Field, 10, pools)
        .unwrap();
    assert_eq!(state.industry.assign(plot, Building::Field, wheat, 10), 10);

    run_weeks(&mut state, 3, &catalogue);

    let market = &state.country(plot.owner).unwrap().market;
    assert!(market.has_run(), "three weeks should have closed a week");
    let quote = market.quote(wheat);
    assert!(
        quote.supply > 0.0,
        "ten wheat fields should have made some wheat, got {quote:?}"
    );
}

#[test]
fn a_building_that_was_never_set_to_anything_produces_nothing() {
    // A field with no crop in it is a ploughed acre. It cost money, it holds
    // its share of the pool, and the pulse walks straight past it.
    let catalogue = catalogue();
    let (mut state, plot) = campaign(&catalogue, 0);
    let pools = Pools {
        productive_land: 50,
        marine_space: 0,
        wilderness: 0,
        ..Pools::default()
    };
    state
        .industry
        .build(plot, Building::Field, 10, pools)
        .unwrap();

    run_weeks(&mut state, 3, &catalogue);

    let market = &state.country(plot.owner).unwrap().market;
    let wheat = catalogue.id_of("wheat").unwrap();
    assert_eq!(market.quote(wheat).supply, 0.0);
}

#[test]
fn the_pulse_is_weekly_rather_than_daily() {
    // The whole reason the economy has its own clock. Six days must not resolve
    // anything and eight must resolve exactly once.
    let catalogue = catalogue();
    let (mut state, _) = campaign(&catalogue, 1_000);
    let tree = TechTree::default();
    state.clock.set_speed(moc_core::Speed::Speed1);
    for _ in 0..6 {
        state.update(ONE_DAY, &tree, &catalogue);
    }
    assert_eq!(
        state.country(tag("USA")).unwrap().market.pulses(),
        0,
        "six days is not a week"
    );
    for _ in 0..2 {
        state.update(ONE_DAY, &tree, &catalogue);
    }
    assert_eq!(
        state.country(tag("USA")).unwrap().market.pulses(),
        1,
        "the seventh day closes the week, and the eighth does not close another"
    );
}

#[test]
fn a_population_with_nothing_to_eat_drives_the_price_of_food_up() {
    // The user's own case, from the other side: demand with no supply behind it
    // is what a price is *for*.
    let catalogue = catalogue();
    let (mut state, _) = campaign(&catalogue, 16_000_000);
    let wheat = catalogue.id_of("wheat").unwrap();

    run_weeks(&mut state, 20, &catalogue);

    let market = &state.country(tag("USA")).unwrap().market;
    let quote = market.quote(wheat);
    assert!(quote.demand > 0.0, "sixteen million people have to eat");
    assert!(
        quote.price > moc_core::market::EQUILIBRIUM_PRICE,
        "and with nothing feeding them, food should be dear: {}",
        quote.price
    );
    assert!(
        quote.shortfall() > 0.5,
        "this is a famine and should read as one"
    );
}

#[test]
fn one_country_s_harvest_does_not_feed_another() {
    // Markets are national and nothing crosses a border yet. A country next to
    // a grain surplus starves anyway, which is wrong, and is exactly what trade
    // is for — but it must be *visibly* wrong rather than quietly averaged.
    let catalogue = catalogue();
    let (mut state, plot) = campaign(&catalogue, 1_000_000);
    let neighbour = tag("MEX");
    state.countries.insert(
        neighbour,
        moc_core::Country::new(neighbour, "Mexico".to_owned()),
    );
    let pools = Pools {
        productive_land: 40,
        marine_space: 0,
        wilderness: 0,
        ..Pools::default()
    };
    let wheat = catalogue.id_of("wheat").unwrap();
    state
        .industry
        .build(plot, Building::Field, 20, pools)
        .unwrap();
    state.industry.assign(plot, Building::Field, wheat, 20);

    run_weeks(&mut state, 4, &catalogue);

    let theirs = &state.country(neighbour).unwrap().market;
    assert_eq!(
        theirs.quote(wheat).supply,
        0.0,
        "the harvest belongs to whoever grew it"
    );
    let ours = &state.country(plot.owner).unwrap().market;
    assert!(ours.quote(wheat).supply > 0.0);
}

#[test]
fn a_press_finds_out_for_itself_whether_it_is_worth_running() {
    // The point of discovered prices. Nothing anywhere says what an olive is
    // worth or what olive oil is worth; the press runs its first week to find
    // out, and whether it keeps running depends only on whether the country
    // wants what it makes more than it wants what it eats.
    let catalogue = catalogue();
    let olives = catalogue.id_of("olives").unwrap();
    let olive_oil = catalogue.id_of("olive_oil").unwrap();
    // What the press is set to is olive oil; what it makes, and what is sold, is cooking oil.
    let oil = catalogue.id_of("cooking_oil").unwrap();

    // A country with presses and no groves. Olives get scarce; oil does not.
    let (mut state, plot) = campaign(&catalogue, 1_000_000);
    let pools = Pools {
        productive_land: 100,
        marine_space: 0,
        wilderness: 0,
        ..Pools::default()
    };
    state
        .industry
        .build(plot, Building::OilPress, 5, pools)
        .unwrap();
    state
        .industry
        .assign(plot, Building::OilPress, olive_oil, 5);

    run_weeks(&mut state, 1, &catalogue);
    let market = &state.country(plot.owner).unwrap().market;
    assert!(
        market.quote(oil).supply > 0.0,
        "the first week is run on spec, or nothing ever starts"
    );

    run_weeks(&mut state, 40, &catalogue);
    let market = &state.country(plot.owner).unwrap().market;
    assert!(
        market.quote(olives).price > market.quote(oil).price,
        "olives nobody grows should end up dearer than oil nobody wants: \
         olives {}, oil {}",
        market.quote(olives).price,
        market.quote(oil).price
    );
    assert!(
        !market.idle().is_empty(),
        "and a press that cannot pay for olives should have stopped"
    );
}

#[test]
fn nothing_has_a_price_until_a_market_touches_it() {
    // Every good in the catalogue starts worth nothing, everywhere.
    let catalogue = catalogue();
    let (state, _) = campaign(&catalogue, 0);
    let market = &state.country(tag("USA")).unwrap().market;
    for good in catalogue.goods() {
        assert_eq!(
            market.quote(good.id).price,
            0.0,
            "`{}` should be worth nothing before anyone trades it",
            good.key
        );
    }
}

#[test]
fn a_capital_is_what_lets_a_country_build_its_first_anything() {
    // The bootstrap, through the real clock. Public Works make the labour that
    // builds buildings, and a Public Works is a building — so without the
    // capital standing in as one that nobody built, a country could never lay a
    // brick anywhere.
    let catalogue = catalogue();
    let (mut state, plot) = campaign(&catalogue, 0);
    state.capital_holdings.insert(plot.holding());

    let cost = catalogue.cost(Building::PublicWorks).0 as f32;
    state
        .construction
        .begin(plot.holding(), plot.province, Building::PublicWorks, cost);

    // It should finish on the capital's trickle alone, inside a couple of years.
    run_weeks(&mut state, 104, &catalogue);
    assert!(
        state.construction.sites(plot.holding()).is_empty(),
        "the capital should have raised it: {:?}",
        state.construction.sites(plot.holding())
    );
    let standing = state
        .industry
        .get(plot, Building::PublicWorks)
        .map_or(0, moc_core::Industry::total);
    assert_eq!(standing, 1, "and it should be standing when it is done");

    // And now the holding builds far faster than it did.
    let alone = moc_core::construction::labour(&state.industry, plot.holding(), true);
    assert!(
        alone > moc_core::construction::CAPITAL_LABOUR,
        "one works should be worth more than the capital that built it"
    );
}

#[test]
fn a_holding_with_no_seat_of_government_builds_nothing_ever() {
    let catalogue = catalogue();
    let (mut state, plot) = campaign(&catalogue, 0);
    // No capital, no works.
    state
        .construction
        .begin(plot.holding(), plot.province, Building::Field, 100.0);
    run_weeks(&mut state, 200, &catalogue);
    assert_eq!(
        state.construction.sites(plot.holding()).len(),
        1,
        "the site should have sat there untouched for four years"
    );
}

#[test]
fn five_sites_at_once_leave_a_holding_with_nothing_for_longer() {
    // The compounding rule, end to end: the same labour split five ways means
    // five half-built sheds where one building would already be working.
    let catalogue = catalogue();
    let cost = catalogue.cost(Building::Field).0 as f32;

    let (mut one, plot) = campaign(&catalogue, 0);
    one.capital_holdings.insert(plot.holding());
    one.construction
        .begin(plot.holding(), plot.province, Building::Field, cost);

    let (mut five, _) = campaign(&catalogue, 0);
    five.capital_holdings.insert(plot.holding());
    for _ in 0..5 {
        five.construction
            .begin(plot.holding(), plot.province, Building::Field, cost);
    }

    run_weeks(&mut one, 20, &catalogue);
    run_weeks(&mut five, 20, &catalogue);

    let standing = |state: &GameState| {
        state
            .industry
            .get(plot, Building::Field)
            .map_or(0, moc_core::Industry::total)
    };
    assert_eq!(standing(&one), 1, "the single field should be up");
    assert_eq!(
        standing(&five),
        0,
        "and none of the five should be, though the same work went in"
    );
}
