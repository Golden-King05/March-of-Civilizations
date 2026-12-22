//! Housing: one building with a subtype for each kind of home, making a good
//! that never leaves its province.

use moc_core::market::Population;
use moc_core::{Building, Catalogue, CountryTag, GoodId, Market, Operation, Plot, Pools};

const DWELLINGS: [&str; 8] = [
    "mobile_homes",
    "single_family",
    "row_houses",
    "multiplex",
    "apartment_block",
    "mid_rise",
    "high_rise",
    "skyscraper",
];

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn id(catalogue: &Catalogue, key: &str) -> GoodId {
    catalogue
        .id_of(key)
        .unwrap_or_else(|| panic!("no good `{key}`"))
}

/// `count` housing buildings of one subtype in `province`.
fn homes(catalogue: &Catalogue, province: u32, kind: &str, count: u32) -> Vec<Operation> {
    let owner = CountryTag::new("USA").unwrap();
    let mut ledger = moc_core::IndustryLedger::default();
    let plot = Plot {
        state: 1,
        province,
        owner,
    };
    ledger
        .build(plot, Building::Housing, count, Pools::default())
        .unwrap();
    ledger.assign(plot, Building::Housing, id(catalogue, kind), count);
    moc_core::market::operations(&ledger, owner, catalogue)
}

/// Two provinces of 100,000 people, run long enough to staff and price things.
fn run(catalogue: &Catalogue, operations: &[Operation]) -> Market {
    let mut market = Market::default();
    for province in [1, 2] {
        market.set_education(province, [0.5, 0.3, 0.15, 0.05], catalogue);
    }
    let people = Population::new([(1, 100_000), (2, 100_000)]);
    for _ in 0..30 {
        market.resolve(operations, people.clone(), catalogue, &|_| false, None);
    }
    market
}

#[test]
fn every_kind_of_home_is_a_subtype_of_housing_and_the_larger_house_more() {
    let catalogue = catalogue();
    let housing = catalogue.housing().expect("a housing good");
    let mut last = 0.0;
    for kind in DWELLINGS {
        let made: f32 = catalogue
            .outputs_of(id(&catalogue, kind), Building::Housing)
            .iter()
            .filter(|output| output.good == housing)
            .map(|output| output.amount)
            .sum();
        assert!(made > last, "{kind} houses {made}, after {last}");
        last = made;
    }
}

#[test]
fn homes_and_the_kinds_of_home_are_not_traded() {
    let catalogue = catalogue();
    let housing = catalogue.housing().unwrap();
    assert!(catalogue.is_local(housing));
    for kind in DWELLINGS {
        assert!(!catalogue.by_key(kind).unwrap().is_traded(), "{kind}");
    }
}

#[test]
fn a_home_stands_from_its_first_week_with_nobody_working_in_it() {
    let catalogue = catalogue();
    assert_eq!(catalogue.jobs(Building::Housing), 0);
    let mut market = Market::default();
    market.resolve(
        &homes(&catalogue, 1, "apartment_block", 2),
        Population::new([(1, 100_000)]),
        &catalogue,
        &|_| false,
        None,
    );
    assert!((market.home_quote(1).supply - 1.6).abs() < 1e-4);
}

#[test]
fn a_home_houses_only_the_province_it_stands_in() {
    let catalogue = catalogue();
    let market = run(&catalogue, &homes(&catalogue, 1, "apartment_block", 1));
    let (here, there) = (market.home_quote(1), market.home_quote(2));
    assert!(here.supply > 0.0, "{here:?}");
    assert_eq!(there.supply, 0.0, "{there:?}");
    // Everybody but the homesteaders wants a home, built or not.
    assert!(there.demand > 0.0);
    assert!((here.demand - there.demand).abs() < there.demand * 0.01);
}

#[test]
fn a_shortage_of_homes_costs_more_than_a_glut() {
    let catalogue = catalogue();
    // 100,000 people want half a unit: one skyscraper is six times that, and one
    // mobile-home park a fifth of it.
    let glut = run(&catalogue, &homes(&catalogue, 1, "skyscraper", 1));
    let short = run(&catalogue, &homes(&catalogue, 1, "mobile_homes", 1));
    assert!(
        short.home_quote(1).price > glut.home_quote(1).price,
        "short {:?}, glut {:?}",
        short.home_quote(1),
        glut.home_quote(1)
    );
}
