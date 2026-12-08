//! The smelter: bauxite and a great deal of coal in, aluminium out.

use moc_core::market::NATIONAL;
use moc_core::{Building, Catalogue, CountryTag, GoodId, Market, Operation, Plot, Pools};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn id(catalogue: &Catalogue, key: &str) -> GoodId {
    catalogue.id_of(key).unwrap()
}

/// A country with this many surface mines on bauxite, shafts on coal and
/// smelters on aluminium, as the weekly operations a market would resolve.
fn country(catalogue: &Catalogue, bauxite: u32, coal: u32, smelters: u32) -> Vec<Operation> {
    let owner = CountryTag::new("USA").unwrap();
    let plot = Plot {
        state: 1,
        province: 0,
        owner,
    };
    let pools = Pools {
        surface_mine: 1000,
        mineshaft: 1000,
        ..Pools::default()
    };
    let mut ledger = moc_core::IndustryLedger::default();
    ledger
        .build(plot, Building::SurfaceMine, bauxite, pools)
        .unwrap();
    ledger.assign(
        plot,
        Building::SurfaceMine,
        id(catalogue, "bauxite"),
        bauxite,
    );
    ledger
        .build(plot, Building::Mineshaft, coal, pools)
        .unwrap();
    ledger.assign(plot, Building::Mineshaft, id(catalogue, "coal"), coal);
    ledger
        .build(plot, Building::Smelter, smelters, Pools::default())
        .unwrap();
    ledger.assign(
        plot,
        Building::Smelter,
        id(catalogue, "aluminium"),
        smelters,
    );
    moc_core::market::operations(&ledger, owner, catalogue)
}

fn run(catalogue: &Catalogue, operations: &[Operation]) -> Market {
    let mut market = Market::default();
    market.set_education(NATIONAL, [0.5, 0.3, 0.15, 0.05], catalogue);
    for _ in 0..80 {
        market.resolve(operations, 5_000_000u64, catalogue, &|_| false, None);
    }
    market
}

fn smelter_workers(market: &Market) -> f64 {
    market
        .staffing()
        .iter()
        .filter(|record| record.building == Building::Smelter)
        .map(|record| record.workers)
        .sum()
}

#[test]
fn with_ore_and_coal_to_burn_a_smelter_runs_and_aluminium_is_dear() {
    let catalogue = catalogue();
    let market = run(&catalogue, &country(&catalogue, 20, 30, 1));
    let aluminium = market.quote(id(&catalogue, "aluminium"));
    assert!(
        smelter_workers(&market) >= f64::from(catalogue.jobs(Building::Smelter)) - 1.0,
        "staffed in full"
    );
    assert!((aluminium.supply - 1.0).abs() < 0.01, "{aluminium:?}");
    // Nobody can make much of it and everybody would buy some.
    assert!(aluminium.price > 50.0, "{aluminium:?}");
}

#[test]
fn a_smelter_stands_idle_in_a_country_short_of_coal_however_much_bauxite_it_has() {
    let catalogue = catalogue();
    // Twenty surface mines on bauxite and only five shafts' worth of coal: the
    // ore is there and the fuel to work it is not.
    let market = run(&catalogue, &country(&catalogue, 20, 5, 1));
    let aluminium = market.quote(id(&catalogue, "aluminium"));
    assert_eq!(aluminium.supply, 0.0, "{aluminium:?}");
    assert_eq!(smelter_workers(&market), 0.0);
    assert!(
        market
            .idle()
            .iter()
            .any(|idled| idled.building == Building::Smelter),
        "the smelter should be recorded as idle"
    );
    // And it stops asking for either input once it has given up.
    assert_eq!(market.quote(id(&catalogue, "bauxite")).demand, 0.0);
}

#[test]
fn coal_is_what_a_smelter_wants_most() {
    // Bauxite and coal in the same proportion as the recipe asks for them: the
    // fuel is the larger order, which is the whole character of the metal.
    let catalogue = catalogue();
    let operations = country(&catalogue, 20, 30, 1);
    let smelter = operations
        .iter()
        .find(|operation| operation.building == Building::Smelter)
        .unwrap();
    let wanted = |key: &str| {
        smelter
            .inputs
            .iter()
            .find(|(good, _)| *good == id(&catalogue, key))
            .map(|(_, amount)| *amount)
            .unwrap()
    };
    assert!(wanted("coal") > wanted("bauxite") * 1.5);
}
