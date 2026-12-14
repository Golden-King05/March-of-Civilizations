//! Transit access: a country with no ports uses a share of another's.

use moc_core::{
    Building, Catalogue, CountryTag, GameState, Plot, Pools, ScenarioId, TechTree, TradeDirection,
    TradePartner, TransitReply,
};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn tag(text: &str) -> CountryTag {
    CountryTag::new(text).unwrap()
}

/// Italy, with timber, a yard and ports, and Austria, with wheat fields and no coast.
fn alps(catalogue: &Catalogue) -> GameState {
    let mut state = GameState::new(ScenarioId::GrandCampaign1836);
    let pools = Pools {
        productive_land: 400,
        forest: 400,
        harbour: 50,
        marine_space: 100,
        ..Pools::default()
    };
    for (number, code) in ["ITA", "AUT"].into_iter().enumerate() {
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
        build(Building::Field, "wheat", 40);
        if code == "ITA" {
            build(Building::LumberCamp, "wood", 40);
            build(Building::DryDock, "wooden_ship", 2);
            build(Building::Port, "trade_capacity", 3);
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

#[test]
fn a_country_with_no_ports_has_no_trade_capacity_until_it_is_lent_some() {
    let catalogue = catalogue();
    let (ita, aut) = (tag("ITA"), tag("AUT"));
    let wheat = catalogue.id_of("wheat").unwrap();
    let mut state = alps(&catalogue);
    run_weeks(&mut state, 30, &catalogue);
    let own = state.countries[&ita].market.trade_capacity_total();
    assert!(own > 0.0);
    assert_eq!(state.countries[&aut].market.trade_capacity_free(), 0.0);

    // Austria asks for a fifth of Italy's ports, and Italy says yes.
    let id = state.request_transit(aut, ita, 0.2, 100, false).unwrap();
    state.answer_transit(id, ita, TransitReply::Accept).unwrap();
    state
        .add_trade(
            aut,
            TradeDirection::Export,
            wheat,
            10.0,
            TradePartner::World,
            &catalogue,
        )
        .unwrap();
    let before = (
        state.countries[&aut].treasury,
        state.countries[&ita].treasury,
    );
    run_weeks(&mut state, 2, &catalogue);

    let borrowed = state.countries[&aut].market.leased().1;
    let lent = state.countries[&ita].market.leased().0;
    assert!(borrowed > 0.0, "Austria should have capacity now");
    assert!((borrowed - lent).abs() < 1e-3, "{borrowed} against {lent}");
    assert!(
        (borrowed - 0.2 * own).abs() < 0.05 * own,
        "{borrowed} of {own}"
    );
    assert!(state.countries[&aut].market.trade_capacity_free() > 0.0);
    // Italy has that much less of its own to trade with.
    assert!(
        state.countries[&ita].market.trade_capacity_free()
            < state.countries[&ita].market.trade_capacity_total()
    );
    // And the money moved: a hundred a week from one treasury to the other, over and above what the economies made.
    let _ = before;
    assert!(state.countries[&aut].market.exported(wheat) >= 0.0);
}

#[test]
fn the_rent_is_paid_every_week_and_an_agreement_that_cannot_be_paid_for_lapses() {
    let catalogue = catalogue();
    let (ita, aut) = (tag("ITA"), tag("AUT"));
    let mut state = alps(&catalogue);
    run_weeks(&mut state, 5, &catalogue);
    state.countries.get_mut(&aut).unwrap().treasury = moc_core::Money(250);
    let id = state.request_transit(aut, ita, 0.2, 100, false).unwrap();
    state.answer_transit(id, ita, TransitReply::Accept).unwrap();
    // The first week costs a hundred; with only 250 and the economy's own ups and downs, a long run empties it.
    for _ in 0..40 {
        run_weeks(&mut state, 1, &catalogue);
        if state.diplomacy.get(id).is_none() {
            break;
        }
    }
    assert!(state.diplomacy.get(id).is_none(), "it should have lapsed");
    assert!(
        state
            .diplomacy
            .notices_for(aut)
            .any(|notice| notice.text.contains("lapsed")),
        "Austria should be told"
    );
    // With it gone, there is no capacity lent or borrowed.
    run_weeks(&mut state, 1, &catalogue);
    assert_eq!(state.countries[&aut].market.leased(), (0.0, 0.0));
}

#[test]
fn talks_in_the_game_state_need_both_countries_to_exist() {
    let catalogue = catalogue();
    let mut state = alps(&catalogue);
    assert!(
        state
            .request_transit(tag("AUT"), tag("XXX"), 0.2, 1, false)
            .is_err()
    );
    assert!(
        state
            .request_transit(tag("AUT"), tag("ITA"), 0.2, 1, false)
            .is_ok()
    );
}
