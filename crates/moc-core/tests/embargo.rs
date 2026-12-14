//! Embargoes through the game clock: what they stop, and what a transit agreement's trade restrictions add.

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

/// `HST` has ports and nothing to sell, `LND` has wheat and no ports, `BUY` has ports and wants wheat, and `OTH` has
/// ports and wheat of its own to sell.
fn world(catalogue: &Catalogue) -> GameState {
    let mut state = GameState::new(ScenarioId::GrandCampaign1836);
    let pools = Pools {
        productive_land: 400,
        forest: 400,
        harbour: 50,
        marine_space: 100,
        ..Pools::default()
    };
    for (number, (code, ports, wheat)) in [
        ("HST", true, false),
        ("LND", false, true),
        ("BUY", true, false),
        ("OTH", true, true),
    ]
    .into_iter()
    .enumerate()
    {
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
        if ports {
            build(Building::LumberCamp, "wood", 40);
            build(Building::DryDock, "wooden_ship", 2);
            build(Building::Port, "trade_capacity", 3);
        }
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

#[test]
fn an_embargo_keeps_the_embargoed_countrys_goods_from_the_one_that_laid_it() {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    let (buy, oth) = (tag("BUY"), tag("OTH"));
    let mut state = world(&catalogue);
    run_weeks(&mut state, 30, &catalogue);
    state
        .add_trade(
            oth,
            TradeDirection::Export,
            wheat,
            10.0,
            TradePartner::World,
            &catalogue,
        )
        .unwrap();
    state
        .add_trade(
            buy,
            TradeDirection::Import,
            wheat,
            10.0,
            TradePartner::World,
            &catalogue,
        )
        .unwrap();
    run_weeks(&mut state, 3, &catalogue);
    assert!(
        state.countries[&buy].market.imported(wheat) > 0.0,
        "it trades at first"
    );
    // BUY takes nothing more from OTH.
    state.impose_embargo(buy, oth, false, true).unwrap();
    run_weeks(&mut state, 3, &catalogue);
    assert_eq!(state.countries[&buy].market.imported(wheat), 0.0);
    assert_eq!(state.countries[&oth].market.exported(wheat), 0.0);
    // Lifting it, trade resumes.
    state.lift_embargo(buy, oth).unwrap();
    run_weeks(&mut state, 3, &catalogue);
    assert!(state.countries[&buy].market.imported(wheat) > 0.0);
}

#[test]
fn one_way_embargoes_stop_one_way_only() {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    let (buy, oth) = (tag("BUY"), tag("OTH"));
    let mut state = world(&catalogue);
    run_weeks(&mut state, 30, &catalogue);
    // OTH both sells and buys wheat; BUY only buys. OTH refuses to sell to BUY: BUY gets none.
    state
        .add_trade(
            oth,
            TradeDirection::Export,
            wheat,
            10.0,
            TradePartner::World,
            &catalogue,
        )
        .unwrap();
    state
        .add_trade(
            buy,
            TradeDirection::Import,
            wheat,
            10.0,
            TradePartner::World,
            &catalogue,
        )
        .unwrap();
    state.impose_embargo(oth, buy, true, false).unwrap();
    run_weeks(&mut state, 3, &catalogue);
    assert_eq!(state.countries[&buy].market.imported(wheat), 0.0);
}

/// Trade the landlocked country's wheat to BUY through HST's ports, with HST not selling to BUY.
fn through_the_host(restricted: bool) -> f32 {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    let (hst, lnd, buy) = (tag("HST"), tag("LND"), tag("BUY"));
    let mut state = world(&catalogue);
    run_weeks(&mut state, 30, &catalogue);
    let id = state
        .request_transit(lnd, hst, 0.5, 100, restricted)
        .unwrap();
    state.answer_transit(id, hst, TransitReply::Accept).unwrap();
    state
        .add_trade(
            lnd,
            TradeDirection::Export,
            wheat,
            10.0,
            TradePartner::World,
            &catalogue,
        )
        .unwrap();
    state
        .add_trade(
            buy,
            TradeDirection::Import,
            wheat,
            10.0,
            TradePartner::World,
            &catalogue,
        )
        .unwrap();
    // The host will not sell to BUY.
    state.impose_embargo(hst, buy, true, false).unwrap();
    run_weeks(&mut state, 4, &catalogue);
    state.countries[&buy].market.imported(wheat)
}

#[test]
fn trade_restrictions_make_a_hosts_embargoes_bind_the_trade_that_goes_through_its_ports() {
    // Restricted: the wheat goes out through the host, who sells nothing to BUY: none arrives.
    assert_eq!(through_the_host(true), 0.0);
    // Free: the host's quarrel is its own, and the landlocked country sells to whom it likes.
    assert!(through_the_host(false) > 0.0);
}

#[test]
fn opinions_are_kept_by_the_countries_that_hold_them() {
    let catalogue = catalogue();
    let (hst, buy) = (tag("HST"), tag("BUY"));
    let mut state = world(&catalogue);
    state.impose_embargo(hst, buy, true, true).unwrap();
    assert!(state.diplomacy.opinion(buy, hst) <= -25.0);
    assert_eq!(state.diplomacy.opinion(hst, buy), 0.0);
    run_weeks(&mut state, 10, &catalogue);
    // It keeps costing while it stands.
    assert!(state.diplomacy.opinion(buy, hst) < -25.0);
}

#[test]
fn paying_for_a_release_moves_the_money_and_lifts_the_embargo() {
    let catalogue = catalogue();
    let (hst, buy) = (tag("HST"), tag("BUY"));
    let mut state = world(&catalogue);
    state.impose_embargo(hst, buy, true, true).unwrap();
    let id = state.propose_release(buy, hst, 5_000, 730).unwrap();
    let before = (
        state.countries[&buy].treasury,
        state.countries[&hst].treasury,
    );
    state
        .answer_release(id, hst, moc_core::ReleaseReply::Accept)
        .unwrap();
    assert_eq!(state.countries[&buy].treasury.0, before.0.0 - 5_000);
    assert_eq!(state.countries[&hst].treasury.0, before.1.0 + 5_000);
    assert!(state.diplomacy.embargo(hst, buy).is_none());
    // And BUY has promised: it cannot embargo HST for two years.
    assert!(state.impose_embargo(buy, hst, true, false).is_err());
    // A country that cannot pay cannot buy its way out.
    state.impose_embargo(hst, buy, true, true).unwrap();
    state.countries.get_mut(&buy).unwrap().treasury = moc_core::Money(10);
    let id = state.propose_release(buy, hst, 5_000, 730).unwrap();
    assert!(
        state
            .answer_release(id, hst, moc_core::ReleaseReply::Accept)
            .is_err()
    );
}

#[test]
fn what_the_exporter_thinks_of_the_buyer_decides_how_much_it_sells_it() {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    let (buy, oth) = (tag("BUY"), tag("OTH"));
    let mut state = world(&catalogue);
    run_weeks(&mut state, 30, &catalogue);
    state
        .add_trade(
            oth,
            TradeDirection::Export,
            wheat,
            10.0,
            TradePartner::World,
            &catalogue,
        )
        .unwrap();
    state
        .add_trade(
            buy,
            TradeDirection::Import,
            wheat,
            10.0,
            TradePartner::World,
            &catalogue,
        )
        .unwrap();
    run_weeks(&mut state, 2, &catalogue);
    let liked = state.countries[&buy].market.imported(wheat);
    assert!(liked > 0.0);
    // OTH has come to despise BUY: no embargo, but it sells it the leavings.
    state.diplomacy.shift_opinion(oth, buy, -60.0);
    run_weeks(&mut state, 2, &catalogue);
    let disliked = state.countries[&buy].market.imported(wheat);
    assert!(disliked < liked * 0.5, "{liked} then {disliked}");
    assert!(disliked > 0.0, "it is not an embargo");
}

#[test]
fn trade_that_goes_on_makes_friends() {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    let (buy, oth) = (tag("BUY"), tag("OTH"));
    let mut state = world(&catalogue);
    run_weeks(&mut state, 30, &catalogue);
    state
        .add_trade(
            oth,
            TradeDirection::Export,
            wheat,
            10.0,
            TradePartner::World,
            &catalogue,
        )
        .unwrap();
    state
        .add_trade(
            buy,
            TradeDirection::Import,
            wheat,
            10.0,
            TradePartner::World,
            &catalogue,
        )
        .unwrap();
    run_weeks(&mut state, 52, &catalogue);
    // (Some weeks nothing moves; what is asked is that it goes on.)
    assert!(state.diplomacy.opinion(buy, oth) > 0.0);
    // Each is the warmer to the other, and neither has been asked for anything.
    assert!(state.diplomacy.opinion(buy, oth) > 0.0);
    assert!(state.diplomacy.opinion(oth, buy) > 0.0);
}

#[test]
fn goods_that_flood_a_main_industry_are_a_harm_and_sour_the_buyer() {
    let catalogue = catalogue();
    let wood = catalogue.id_of("wood").unwrap();
    let (buy, oth) = (tag("BUY"), tag("OTH"));
    let mut state = world(&catalogue);
    run_weeks(&mut state, 30, &catalogue);
    // OTH sends BUY a great deal of the wood BUY's own camps make.
    state
        .add_trade(
            oth,
            TradeDirection::Export,
            wood,
            400.0,
            TradePartner::World,
            &catalogue,
        )
        .unwrap();
    state
        .add_trade(
            buy,
            TradeDirection::Import,
            wood,
            400.0,
            TradePartner::World,
            &catalogue,
        )
        .unwrap();
    run_weeks(&mut state, 3, &catalogue);
    let harms = moc_core::competition::harms(&state.countries[&buy], &catalogue, &state.pair_flows);
    let harm = harms
        .iter()
        .find(|harm| harm.good == wood && harm.exporter == oth);
    assert!(harm.is_some_and(|harm| harm.pain() > 0.0), "{harms:?}");
    // Their own makers are not hurt by what they send the other way.
    assert!(
        moc_core::competition::harms(&state.countries[&oth], &catalogue, &state.pair_flows)
            .is_empty()
    );
}
