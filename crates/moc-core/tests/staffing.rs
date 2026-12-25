//! Hiring, firing and what a half-staffed building makes.
//!
//! A building is not productive because it stands: it needs people, and it gets
//! them only while it earns more than it spends.

use moc_core::market::NATIONAL;
use moc_core::{Building, Catalogue, Market, Operation};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn fields(catalogue: &Catalogue, key: &str, count: u32, amount: f32) -> Operation {
    let good = catalogue.id_of(key).unwrap();
    Operation {
        province: 0,
        building: Building::Field,
        product: good,
        count,
        outputs: vec![(good, amount)],
        inputs: Vec::new(),
        overhead: 0.0,
        jobs_scale: 1.0,
    }
}

/// A buyer abroad for this much of a good every week, so that farms far bigger than the people could eat sell it.
fn order(market: &mut Market, catalogue: &Catalogue, orders: &[(&str, f32)]) {
    let wanted = orders
        .iter()
        .map(|&(key, amount)| (catalogue.id_of(key).unwrap(), amount))
        .collect();
    market.set_trade(Default::default(), wanted);
}

fn run(market: &mut Market, catalogue: &Catalogue, operations: &[Operation], people: u64, n: u32) {
    for _ in 0..n {
        market.resolve(operations, people, catalogue, &|_| false, None);
    }
}

fn workers(market: &Market, building: Building) -> f64 {
    market
        .staffing()
        .iter()
        .filter(|staff| staff.building == building)
        .map(|staff| staff.workers)
        .sum()
}

/// The people in a workplace of `building`: its workers, and its managers.
fn staff(market: &Market, building: Building) -> (f64, f64) {
    market
        .staffing()
        .iter()
        .filter(|record| record.building == building)
        .fold((0.0, 0.0), |(workers, managers), record| {
            (
                workers + record.workers,
                managers + record.managers.iter().sum::<f64>(),
            )
        })
}

#[test]
fn a_productive_building_hires_a_little_at_a_time_up_to_its_jobs() {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    let ops = [fields(&catalogue, "wheat", 2, 10.0)];
    let jobs = f64::from(catalogue.jobs(Building::Field)) * 2.0;
    let rate = f64::from(catalogue.income().unwrap().hiring_rate);

    let mut market = Market::default();
    // A fifth of the people have been through high school, so there are managers
    // of the right level to hire.
    market.set_education(NATIONAL, [0.8, 0.2, 0.0, 0.0], &catalogue);
    run(&mut market, &catalogue, &ops, 1_000_000, 1);
    let (first, bosses) = staff(&market, Building::Field);
    assert!((first - jobs * rate).abs() < 1.0, "first week {first}");
    let wanted = f64::from(catalogue.managers(Building::Field)) * 2.0;
    assert!((bosses - wanted * rate).abs() < 1.0, "managers {bosses}");
    // Output is that share of full output, not all of it: a quarter staffed, and
    // managed in full, since the managers it has are the managers a quarter-staffed
    // workplace needs.
    let expected = 10.0 * rate;
    assert!(
        (f64::from(market.quote(wheat).supply) - expected).abs() < 0.01,
        "{} vs {expected}",
        market.quote(wheat).supply
    );

    run(&mut market, &catalogue, &ops, 1_000_000, 10);
    assert_eq!(staff(&market, Building::Field), (jobs, wanted));
    assert!((market.quote(wheat).supply - 10.0).abs() < 0.01);
}

#[test]
fn a_building_short_of_people_makes_only_what_its_people_can() {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    // Ten thousand jobs and two thousand people to fill them, managers and all.
    let ops = [fields(&catalogue, "wheat", 8, 10.0)];
    let mut market = Market::default();
    order(&mut market, &catalogue, &[("wheat", 10.0)]);
    market.set_education(NATIONAL, [0.8, 0.2, 0.0, 0.0], &catalogue);
    run(&mut market, &catalogue, &ops, 2_000, 20);
    let (workers, managers) = staff(&market, Building::Field);
    assert_eq!(workers + managers, 2_000.0);
    // Staffed to under a fifth of its jobs, so it makes under a fifth of its wheat.
    let made = market.quote(wheat).supply;
    assert!(made > 0.0 && made < 2.0, "{made}");
}

#[test]
fn a_building_that_cannot_turn_a_profit_lets_everyone_go_and_waits() {
    let catalogue = catalogue();
    // A glut of wheat holds its price at the floor. A field making one unit a
    // week is worth less at that price than its workers would live on.
    let glut = fields(&catalogue, "wheat", 4, 1_000_000.0);
    let thin = Operation {
        province: 0,
        building: Building::Field,
        product: catalogue.id_of("rye").unwrap(),
        count: 4,
        outputs: vec![(catalogue.id_of("rye").unwrap(), 1.0)],
        inputs: Vec::new(),
        overhead: 0.0,
        jobs_scale: 1.0,
    };
    let rye = catalogue.id_of("rye").unwrap();
    let ops = [glut.clone(), thin.clone()];
    let mut market = Market::default();

    // Rye is worth something at first, so it hires; then the market is flooded
    // with rye and the price falls under what the work can pay.
    let flood = Operation {
        province: 0,
        building: Building::Pasture,
        product: rye,
        count: 4,
        outputs: vec![(rye, 1_000_000.0)],
        inputs: Vec::new(),
        overhead: 0.0,
        jobs_scale: 1.0,
    };
    let ops_flood = [glut, thin.clone(), flood];
    run(&mut market, &catalogue, &ops_flood, 10_000_000, 40);
    let rye_workers = market
        .staffing()
        .iter()
        .find(|staff| staff.building == Building::Field && staff.product == rye)
        .map(|staff| staff.workers)
        .unwrap();
    assert_eq!(
        rye_workers, 0.0,
        "nobody should be left in a loss-making field"
    );
    assert!(
        market.idle().iter().any(|idled| idled.product == rye),
        "and the field is reported idle"
    );
    assert!(market.quote(rye).price < catalogue.base_value(rye) * 0.4);

    // The flood stops. Scarcity brings the price back, and the field hires again.
    let ops_dry = [ops[0].clone(), thin];
    run(&mut market, &catalogue, &ops_dry, 10_000_000, 60);
    let again = market
        .staffing()
        .iter()
        .find(|staff| staff.building == Building::Field && staff.product == rye)
        .map(|staff| staff.workers)
        .unwrap();
    assert!(again > 0.0, "the field should hire again once it can pay");
}

#[test]
fn what_a_worker_is_paid_is_bounded_by_what_the_work_makes() {
    let catalogue = catalogue();
    let income = catalogue.income().unwrap();
    let mut market = Market::default();
    let ops = [fields(&catalogue, "wheat", 4, 40.0)];
    run(&mut market, &catalogue, &ops, 1_000_000, 8);
    let before = market.classes().last().unwrap().income;
    run(&mut market, &catalogue, &ops, 1_000_000, 100);
    let after = market.classes().last().unwrap().income;
    // Pay does not run away: after a hundred more weeks it is where it settled.
    assert!(
        after <= before.max(income.subsistence) * 3.0,
        "{before} -> {after}"
    );
    // And it is never more than the share of what the worker makes.
    let wheat = catalogue.id_of("wheat").unwrap();
    let quote = market.quote(wheat);
    let made_per_worker =
        quote.supply * quote.price / (4.0 * catalogue.jobs(Building::Field) as f32);
    assert!(
        after <= (income.wage_share * made_per_worker * 1.5).max(income.subsistence),
        "pay {after} vs what a worker makes {made_per_worker}"
    );
}

#[test]
fn a_small_pay_gap_is_a_trickle_and_a_big_one_a_rush() {
    let income = catalogue().income().unwrap().clone();
    let trickle = income.quit_rate(0.01);
    assert!(trickle > 0.0 && trickle < 0.01, "1% better pay: {trickle}");
    // Nobody moves for pay that is no better, or worse.
    assert_eq!(income.quit_rate(0.0), 0.0);
    assert_eq!(income.quit_rate(-0.5), 0.0);
    // Double the pay is a rush, and there is a ceiling on how fast.
    assert!(income.quit_rate(1.0) >= 0.25);
    assert_eq!(income.quit_rate(100.0), income.max_quit);
    assert!(income.quit_rate(0.1) > income.quit_rate(0.01) * 5.0);
}

#[test]
fn workers_leave_a_collapsing_workplace_for_better_pay_and_fast() {
    let catalogue = catalogue();
    let rye = catalogue.id_of("rye").unwrap();
    let pasture = |amount: f32| Operation {
        province: 0,
        building: Building::Pasture,
        product: rye,
        count: 4,
        outputs: vec![(rye, amount)],
        inputs: Vec::new(),
        overhead: 0.0,
        jobs_scale: 1.0,
    };
    let fields = fields(&catalogue, "wheat", 8, 10.0);
    // More jobs than people, so everyone has work and the only way into the
    // wheat fields is out of the pasture.
    let people = 9_000;
    let mut market = Market::default();
    order(&mut market, &catalogue, &[("wheat", 10.0), ("rye", 6.0)]);
    run(
        &mut market,
        &catalogue,
        &[fields.clone(), pasture(6.0)],
        people,
        40,
    );
    let at = |market: &Market, building| workers(market, building);
    let (field_before, pasture_before) =
        (at(&market, Building::Field), at(&market, Building::Pasture));
    assert!(
        pasture_before > 1_000.0,
        "the pasture should be staffed: {pasture_before}"
    );

    // The pasture's output collapses to nothing worth the wages.
    run(
        &mut market,
        &catalogue,
        &[fields, pasture(0.0001)],
        people,
        1,
    );
    let (field_after, pasture_after) =
        (at(&market, Building::Field), at(&market, Building::Pasture));
    assert!(
        pasture_after < pasture_before * 0.6,
        "over two-fifths of the people should have gone in a week: {pasture_before} -> {pasture_after}"
    );
    assert!(
        field_after > field_before,
        "and the better job took them in"
    );
}
