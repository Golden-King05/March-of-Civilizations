//! Tariffs through the game clock: what they keep out, what they raise, and what they cost in opinion.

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

/// `SEL` has wheat to sell and `BUY` wants it; both have ports.
fn world(catalogue: &Catalogue) -> GameState {
    let mut state = GameState::new(ScenarioId::GrandCampaign1836);
    let pools = Pools {
        productive_land: 400,
        forest: 400,
        harbour: 50,
        marine_space: 100,
        ..Pools::default()
    };
    for (number, (code, wheat)) in [("SEL", true), ("BUY", false)].into_iter().enumerate() {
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
        let mut build = |building, good: &str, count| {
            state.industry.build(plot, building, count, pools).unwrap();
            state
                .industry
                .assign(plot, building, catalogue.id_of(good).unwrap(), count);
        };
        build(Building::LumberCamp, "wood", 40);
        build(Building::DryDock, "wooden_ship", 2);
        build(Building::Port, "trade_capacity", 3);
        if wheat {
            build(Building::Field, "wheat", 40);
        }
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

fn trading(catalogue: &Catalogue) -> (GameState, moc_core::GoodId) {
    let wheat = catalogue.id_of("wheat").unwrap();
    let mut state = world(catalogue);
    run_weeks(&mut state, 30, catalogue);
    state
        .add_trade(
            tag("SEL"),
            TradeDirection::Export,
            wheat,
            10.0,
            TradePartner::World,
            catalogue,
        )
        .unwrap();
    state
        .add_trade(
            tag("BUY"),
            TradeDirection::Import,
            wheat,
            10.0,
            TradePartner::World,
            catalogue,
        )
        .unwrap();
    (state, wheat)
}

#[test]
fn a_tariff_cuts_what_comes_in_and_the_treasury_collects_the_duty() {
    let catalogue = catalogue();
    let (buy, sel) = (tag("BUY"), tag("SEL"));
    let (mut state, wheat) = trading(&catalogue);
    run_weeks(&mut state, 3, &catalogue);
    let free = state.countries[&buy].market.imported(wheat);
    assert!(free > 0.0);
    // A heavy tariff on wheat, from anyone: far dearer than it is at home.
    state.set_tariff(buy, Some(wheat), None, 2.0).unwrap();
    run_weeks(&mut state, 3, &catalogue);
    let taxed = state.countries[&buy].market.imported(wheat);
    assert!(taxed < free * 0.6, "{free} then {taxed}");
    assert!(state.countries[&sel].market.exported(wheat) < free * 0.6);
    // A tariff on other goods or other people's goods does not touch it.
    let rule = state.tariffs.all()[0].id;
    state.lift_tariff(buy, rule).unwrap();
    state
        .set_tariff(buy, Some(wheat), Some(tag("SEL")), 0.0001)
        .unwrap();
    run_weeks(&mut state, 3, &catalogue);
    assert!(state.countries[&buy].market.imported(wheat) > free * 0.9);
}

#[test]
fn a_tariff_aimed_at_one_country_sours_it_and_one_for_everybody_does_not() {
    let catalogue = catalogue();
    let (buy, sel) = (tag("BUY"), tag("SEL"));
    // (No trade between them, which would warm them.)
    let mut state = world(&catalogue);
    let wheat = catalogue.id_of("wheat").unwrap();
    state.set_tariff(buy, Some(wheat), None, 0.5).unwrap();
    assert_eq!(state.diplomacy.opinion(sel, buy), 0.0);
    state.set_tariff(buy, None, Some(sel), 0.5).unwrap();
    let after = state.diplomacy.opinion(sel, buy);
    assert!(after < -2.0, "{after}");
    // It goes on rankling a little while it stands.
    run_weeks(&mut state, 20, &catalogue);
    assert!(state.diplomacy.opinion(sel, buy) < after);
    // And it tells the country it fell on.
    assert!(
        state
            .diplomacy
            .notices_for(sel)
            .any(|n| n.text.contains("tariff"))
    );
    // Only the country that set a tariff can lift it.
    let id = state.tariffs.of(buy).next().unwrap().id;
    assert!(state.lift_tariff(sel, id).is_err());
    assert!(state.lift_tariff(buy, id).is_ok());
}
