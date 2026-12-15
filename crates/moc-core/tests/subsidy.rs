//! Subsidies through the game clock: what they cost the treasury, what they do for the buildings, and when they stop.

use moc_core::{Building, Catalogue, CountryTag, GameState, Plot, Pools, ScenarioId, TechTree};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn tag(text: &str) -> CountryTag {
    CountryTag::new(text).unwrap()
}

fn plot() -> Plot {
    Plot {
        state: 1,
        province: 10,
        owner: tag("FAR"),
    }
}

/// A country with ten wheat fields and a good many people to work them.
fn world(catalogue: &Catalogue, treasury: i64) -> GameState {
    let mut state = GameState::new(ScenarioId::GrandCampaign1836);
    let pools = Pools {
        productive_land: 400,
        forest: 400,
        ..Pools::default()
    };
    let owner = tag("FAR");
    let mut country = moc_core::Country::new(owner, "Farmland".to_owned());
    country.treasury = moc_core::Money(treasury);
    country.population = 3_000_000;
    country.market.set_education(
        moc_core::market::NATIONAL,
        [0.5, 0.3, 0.15, 0.05],
        catalogue,
    );
    state.countries.insert(owner, country);
    state
        .industry
        .build(plot(), Building::Field, 10, pools)
        .unwrap();
    state.industry.assign(
        plot(),
        Building::Field,
        catalogue.id_of("wheat").unwrap(),
        10,
    );
    state
}

fn run_weeks(state: &mut GameState, weeks: u32, catalogue: &Catalogue) {
    let tree = TechTree::default();
    state.clock.set_speed(moc_core::Speed::Speed1);
    for _ in 0..weeks * 7 {
        state.update(1.0, &tree, catalogue);
    }
}

/// What a week of the subsidies costs the treasury, once the economy has settled.
fn paid(catalogue: &Catalogue, covered: u32, rate: f32) -> f64 {
    let wheat = catalogue.id_of("wheat").unwrap();
    let mut state = world(catalogue, 100_000_000);
    run_weeks(&mut state, 20, catalogue);
    if covered > 0 {
        state
            .set_subsidy(
                tag("FAR"),
                plot(),
                Building::Field,
                wheat,
                "",
                covered,
                rate,
            )
            .unwrap();
    }
    run_weeks(&mut state, 2, catalogue);
    state.countries[&tag("FAR")].market.raised().subsidies
}

#[test]
fn a_subsidy_costs_the_treasury_by_how_many_buildings_it_covers() {
    let catalogue = catalogue();
    assert_eq!(paid(&catalogue, 0, 0.5), 0.0);
    let all = paid(&catalogue, 10, 0.5);
    let some = paid(&catalogue, 5, 0.5);
    assert!(all > 0.0, "{all}");
    // Half the buildings, about half the cost (staffing is not quite the same either way).
    assert!(some > all * 0.35 && some < all * 0.65, "{some} of {all}");
    // And a higher rate costs more.
    assert!(paid(&catalogue, 10, 1.0) > all * 1.5);
}

#[test]
fn a_subsidy_comes_out_of_the_treasury_and_makes_the_buildings_pay_better() {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    let income = |subsidised: bool| {
        let mut state = world(&catalogue, 100_000_000);
        run_weeks(&mut state, 20, &catalogue);
        if subsidised {
            state
                .set_subsidy(tag("FAR"), plot(), Building::Field, wheat, "", 10, 0.5)
                .unwrap();
        }
        let before = state.countries[&tag("FAR")].treasury.0;
        run_weeks(&mut state, 8, &catalogue);
        let market = &state.countries[&tag("FAR")].market;
        (
            state.countries[&tag("FAR")].treasury.0 - before,
            market.raised().total(),
        )
    };
    let (free_change, free_taxes) = income(false);
    let (paying_change, paying_taxes) = income(true);
    // The treasury is the poorer for it, even though the buildings pay it more in tax.
    assert!(
        paying_change < free_change,
        "{paying_change} against {free_change}"
    );
    assert!(
        paying_taxes >= free_taxes,
        "{paying_taxes} against {free_taxes}"
    );
}

#[test]
fn a_subsidy_stops_when_the_treasury_is_empty_and_is_trimmed_to_the_buildings_there() {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    let mut state = world(&catalogue, -100_000_000);
    state
        .set_subsidy(tag("FAR"), plot(), Building::Field, wheat, "", 10, 0.5)
        .unwrap();
    run_weeks(&mut state, 3, &catalogue);
    assert_eq!(
        state.countries[&tag("FAR")].market.raised().subsidies,
        0.0,
        "nothing to pay with"
    );
    // Pull down all but four of the fields: the cover follows.
    let mut state = world(&catalogue, 100_000_000);
    state
        .set_subsidy(tag("FAR"), plot(), Building::Field, wheat, "", 10, 0.5)
        .unwrap();
    state.industry.unassign(plot(), Building::Field, wheat, 6);
    run_weeks(&mut state, 2, &catalogue);
    assert_eq!(state.subsidies.all()[0].count, 4);
}

#[test]
fn only_a_countrys_own_buildings_can_be_subsidised_and_only_as_many_as_stand() {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    let mut state = world(&catalogue, 1_000_000);
    // Not its own.
    assert!(
        state
            .set_subsidy(tag("USA"), plot(), Building::Field, wheat, "", 1, 0.3)
            .is_err()
    );
    // More than stand, or a group that is not there.
    assert!(
        state
            .set_subsidy(tag("FAR"), plot(), Building::Field, wheat, "", 11, 0.3)
            .is_err()
    );
    assert!(
        state
            .set_subsidy(
                tag("FAR"),
                plot(),
                Building::Field,
                wheat,
                "irrigated",
                1,
                0.3
            )
            .is_err()
    );
    assert!(
        state
            .set_subsidy(tag("FAR"), plot(), Building::Field, wheat, "", 1, 3.0)
            .is_err()
    );
    // Four of the ten, and then none.
    state
        .set_subsidy(tag("FAR"), plot(), Building::Field, wheat, "", 4, 0.3)
        .unwrap();
    assert_eq!(state.subsidies.all().len(), 1);
    state
        .set_subsidy(tag("FAR"), plot(), Building::Field, wheat, "", 0, 0.3)
        .unwrap();
    assert!(state.subsidies.all().is_empty());
}
