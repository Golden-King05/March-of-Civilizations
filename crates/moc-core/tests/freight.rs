//! Freight depots: hauling goods over land, opening and closing on their own.

use std::sync::Arc;

use moc_core::delivery::FreightMap;
use moc_core::{Building, Catalogue, Country, CountryTag, GameState, Plot, ScenarioId, TechTree};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn usa() -> CountryTag {
    CountryTag::new("USA").unwrap()
}

fn weeks(state: &mut GameState, catalogue: &Catalogue, weeks: u32) {
    let tree = TechTree::default();
    state.clock.set_speed(moc_core::Speed::Speed1);
    for _ in 0..weeks * 7 {
        state.update(1.0, &tree, catalogue);
    }
}

/// Wheat fields in one province and nearly everyone in another, a thousand kilometres off.
fn farms_far_from_town(catalogue: &Catalogue) -> GameState {
    let mut state = GameState::new(ScenarioId::GrandCampaign1836);
    let mut country = Country::new(usa(), "United States".to_owned());
    country.population = 2_000_000;
    state.countries.insert(usa(), country);
    state.set_province_populations(vec![500_000, 1_500_000]);
    state.set_province_owners(vec![Some(usa()), Some(usa())]);
    state.freight_map = Some(Arc::new(
        FreightMap::new(2, [(0, 1, 1000.0)]).with_states(vec![0, 0]),
    ));
    let farm = Plot {
        state: 0,
        province: 0,
        owner: usa(),
    };
    let wheat = catalogue.id_of("wheat").expect("there is wheat");
    state.industry.place(farm, Building::Field, 400);
    state.industry.assign(farm, Building::Field, wheat, 400);
    state
}

fn depots(state: &GameState, catalogue: &Catalogue) -> Vec<(String, u32, u32)> {
    state
        .industry
        .specialised()
        .filter(|(_, building, ..)| *building == Building::FreightDepot)
        .map(|(plot, _, subtype, count)| {
            let key = catalogue.get(subtype).expect("a good").key.clone();
            (key, plot.province, count)
        })
        .collect()
}

#[test]
fn depots_open_on_their_own_and_haul_with_horses_before_there_are_vehicles() {
    let catalogue = catalogue();
    let mut state = farms_far_from_town(&catalogue);
    weeks(&mut state, &catalogue, 12);

    let standing = depots(&state, &catalogue);
    assert!(!standing.is_empty(), "there is wheat to haul");
    for (subtype, province, _) in &standing {
        assert_eq!(subtype, "horse_haulage");
        // In the state's largest province, where the drivers are.
        assert_eq!(*province, 1);
    }
    let market = &state.countries[&usa()].market;
    let freight = market.quote(catalogue.freight().expect("there is freight"));
    assert!(freight.demand > 0.0);
    assert!(market.freight_served(&catalogue) > 0.0);
}

#[test]
fn a_campaign_opens_with_its_depots_in_place_and_staffed() {
    let catalogue = catalogue();
    let mut state = farms_far_from_town(&catalogue);
    assert!(depots(&state, &catalogue).is_empty());

    state.open_starting_depots(&catalogue, &TechTree::default());

    // Not a day has passed.
    assert_eq!(state.days_elapsed, 0);
    let count: u32 = depots(&state, &catalogue).iter().map(|depot| depot.2).sum();
    assert!(count > 0, "there is wheat to haul");
    let drivers: f64 = state.countries[&usa()]
        .market
        .staffing()
        .iter()
        .filter(|staff| staff.building == Building::FreightDepot)
        .map(|staff| staff.workers)
        .sum();
    assert_eq!(
        drivers,
        f64::from(catalogue.jobs(Building::FreightDepot)) * f64::from(count)
    );
}

#[test]
fn goods_still_arrive_with_no_depots_at_all_but_cost_far_more() {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").expect("there is wheat");
    // The second week: there is wheat to haul and no depot has hauled any of it yet.
    let mut state = farms_far_from_town(&catalogue);
    weeks(&mut state, &catalogue, 2);
    let by_hand = &state.countries[&usa()].market;
    let delivered = |market: &moc_core::Market| {
        market.price_in_province(wheat, 1) / market.price_in_province(wheat, 0)
    };
    // 2% to leave and 6% for the thousand kilometres, four times over because it is carried by hand.
    assert!(
        (delivered(by_hand) - 1.32).abs() < 0.01,
        "{}",
        delivered(by_hand)
    );

    weeks(&mut state, &catalogue, 19);
    let hauled = &state.countries[&usa()].market;
    assert!(delivered(hauled) < 1.31, "{}", delivered(hauled));
}
