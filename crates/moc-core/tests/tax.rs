//! A share of every wage and every building's profit goes to the country.

use moc_core::{
    Building, Catalogue, CountryTag, GameState, Market, Operation, Plot, Pools, ScenarioId, Taxes,
    TechTree,
};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn wheat_fields(catalogue: &Catalogue, count: u32, amount: f32, overhead: f32) -> Operation {
    let wheat = catalogue.id_of("wheat").unwrap();
    Operation {
        province: 0,
        building: Building::Field,
        product: wheat,
        count,
        outputs: vec![(wheat, amount)],
        inputs: Vec::new(),
        overhead,
        jobs_scale: 1.0,
    }
}

fn run(taxes: Taxes, operations: &[Operation], people: u64, catalogue: &Catalogue) -> Market {
    let mut market = Market::taxing(taxes);
    for _ in 0..60 {
        market.resolve(operations, people, catalogue, &|_| false, None);
    }
    market
}

#[test]
fn a_market_with_no_taxes_raises_nothing() {
    let catalogue = catalogue();
    let fields = [wheat_fields(&catalogue, 8, 18.0, 0.0)];
    let market = run(Taxes::NONE, &fields, 1_000_000, &catalogue);
    assert_eq!(market.raised().total(), 0.0);
}

#[test]
fn the_standard_tax_is_the_same_everywhere_and_is_a_fifth() {
    assert_eq!(Taxes::standard(), Taxes::flat(0.2));
    let country = moc_core::Country::new(CountryTag::new("USA").unwrap(), "United States");
    assert_eq!(country.market.taxes, Taxes::standard());
}

#[test]
fn a_wage_is_taxed_before_it_is_spent() {
    let catalogue = catalogue();
    let fields = [wheat_fields(&catalogue, 8, 18.0, 0.0)];
    let taxed = Taxes {
        wage: 0.2,
        profit: 0.0,
    };
    let market = run(taxed, &fields, 1_000_000, &catalogue);
    let raised = market.raised();
    assert!(
        raised.wages > 0.0,
        "the workers were paid, so they were taxed"
    );
    assert_eq!(raised.profits, 0.0, "the profit rate was nothing");

    // What the employed take home is four fifths of their pay, so the tax is a quarter of it.
    let earnings = market.earnings(&fields, 1_000_000u64, &catalogue);
    let (_jobless, employed) = earnings.split_last().expect("somebody earns");
    let take_home: f64 = employed
        .iter()
        .map(|group| group.headcount * f64::from(group.income))
        .sum();
    let expected = take_home * 0.25;
    assert!(
        (raised.wages - expected).abs() <= expected * 0.05,
        "raised {} against a quarter of the take-home pay, {expected}",
        raised.wages
    );
}

#[test]
fn the_jobless_and_the_self_sufficient_pay_no_wage_tax() {
    let catalogue = catalogue();
    let market = run(Taxes::standard(), &[], 1_000_000, &catalogue);
    assert_eq!(
        market.raised().total(),
        0.0,
        "nobody was paid a wage and nothing was built"
    );
    let subsistence = catalogue.income().unwrap().subsistence;
    let class = &market.classes()[0];
    assert!(
        (class.income - subsistence).abs() < 1e-6,
        "subsistence is not a wage"
    );
}

#[test]
fn a_profitable_building_pays_a_share_of_what_it_keeps() {
    let catalogue = catalogue();
    let fields = [wheat_fields(&catalogue, 8, 18.0, 0.0)];
    let low = run(
        Taxes {
            wage: 0.0,
            profit: 0.1,
        },
        &fields,
        1_000_000,
        &catalogue,
    );
    let high = run(
        Taxes {
            wage: 0.0,
            profit: 0.4,
        },
        &fields,
        1_000_000,
        &catalogue,
    );
    assert_eq!(low.raised().wages, 0.0);
    assert!(low.raised().profits > 0.0, "wheat fields make a profit");
    let ratio = high.raised().profits / low.raised().profits;
    assert!(
        (ratio - 4.0).abs() < 0.4,
        "four times the rate, {ratio} times the tax"
    );
}

#[test]
fn a_building_that_loses_money_pays_no_profit_tax() {
    let catalogue = catalogue();
    // Overhead far beyond what the fields could ever earn.
    let ruinous = [wheat_fields(&catalogue, 8, 18.0, 1_000_000.0)];
    let market = run(Taxes::flat(0.5), &ruinous, 1_000_000, &catalogue);
    assert_eq!(market.raised().profits, 0.0);
}

#[test]
fn a_save_from_before_taxes_is_given_the_standard_rate() {
    let mut value = serde_json::to_value(Market::taxing(Taxes::NONE)).unwrap();
    value.as_object_mut().unwrap().remove("taxes");
    value.as_object_mut().unwrap().remove("raised");
    let market: Market = serde_json::from_value(value).unwrap();
    assert_eq!(market.taxes, Taxes::standard());
    assert_eq!(market.raised().total(), 0.0);
}

#[test]
fn what_a_week_raises_goes_into_the_treasury() {
    let catalogue = catalogue();
    let mut state = GameState::new(ScenarioId::GrandCampaign1836);
    let owner = CountryTag::new("USA").unwrap();
    let start = moc_core::Money(1_000_000);
    let country = state.countries.entry(owner).or_insert_with(|| {
        let mut country = moc_core::Country::new(owner, "United States".to_owned());
        country.treasury = start;
        country
    });
    country.population = 1_000_000;
    let plot = Plot {
        state: 1,
        province: 10,
        owner,
    };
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
    state.industry.assign(plot, Building::Field, wheat, 10);

    let tree = TechTree::default();
    state.clock.set_speed(moc_core::Speed::Speed1);
    for _ in 0..8 * 7 {
        state.update(1.0, &tree, &catalogue);
    }
    let country = state.country(owner).unwrap();
    assert!(
        country.treasury > start,
        "eight weeks of taxes should have filled the treasury: {}",
        country.treasury
    );
}
