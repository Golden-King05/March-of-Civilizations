//! Pay, tiers and what people can afford, against the shipped goods.
//!
//! A person's income is what they are paid for work. It places them in one of
//! nine tiers twice — against their own country's middle income and against the
//! world's — and those placements decide what they save, what they buy, and who
//! goes hungry first.

use moc_core::{Building, Catalogue, Class, Market, Operation};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

/// `count` fields growing wheat, putting `amount` on the market between them.
fn wheat_fields(catalogue: &Catalogue, count: u32, amount: f32) -> Operation {
    let wheat = catalogue.id_of("wheat").unwrap();
    Operation {
        province: 0,
        building: Building::Field,
        product: wheat,
        count,
        outputs: vec![(wheat, amount)],
        inputs: Vec::new(),
        overhead: 0.0,
        jobs_scale: 1.0,
    }
}

fn weeks(
    catalogue: &Catalogue,
    operations: &[Operation],
    population: u64,
    world: Option<f32>,
) -> Market {
    let mut market = Market::default();
    for _ in 0..30 {
        market.resolve(operations, population, catalogue, &|_| false, world);
    }
    market
}

/// A buyer abroad for this much of a good every week, so that farms far bigger than the people could eat sell it.
fn order(market: &mut Market, catalogue: &Catalogue, orders: &[(&str, f32)]) {
    let wanted = orders
        .iter()
        .map(|&(key, amount)| (catalogue.id_of(key).unwrap(), amount))
        .collect();
    market.set_trade(Default::default(), wanted);
}

#[test]
fn a_country_with_no_jobs_is_all_middle_class_on_subsistence() {
    // Everyone is paid the same, so everyone is the median.
    let catalogue = catalogue();
    let market = weeks(&catalogue, &[], 1_000_000, None);
    let classes = market.classes();
    assert_eq!(classes.len(), 1);
    assert_eq!(classes[0].tier, 5);
    assert_eq!(classes[0].headcount, 1_000_000);
    let subsistence = catalogue.income().unwrap().subsistence;
    assert!((classes[0].income - subsistence).abs() < 1e-9);
}

#[test]
fn people_with_jobs_are_paid_more_and_rank_above_those_without() {
    let catalogue = catalogue();
    // 8 fields employ 40,000 people; 960,000 have nothing to do.
    let market = weeks(
        &catalogue,
        &[wheat_fields(&catalogue, 8, 18.0)],
        1_000_000,
        None,
    );
    let classes = market.classes();
    assert!(classes.len() >= 2, "{classes:?}");
    let workers = classes.last().unwrap();
    let idle = classes.first().unwrap();
    assert!(workers.income > idle.income);
    assert!(workers.tier > idle.tier);
    // Everyone is somewhere.
    let people: u64 = classes.iter().map(|class| class.headcount).sum();
    assert!(people.abs_diff(1_000_000) <= classes.len() as u64);
    // The idle majority are the middle: the median is their income.
    assert_eq!(idle.tier, 5);
}

#[test]
fn more_jobs_than_people_means_higher_pay_not_more_workers() {
    let catalogue = catalogue();
    // 16,000 fields offer twenty million jobs to a hundred thousand people.
    let fields = [wheat_fields(&catalogue, 16_000, 4_000.0)];
    let mut few = Market::default();
    order(&mut few, &catalogue, &[("wheat", 4_000.0)]);
    for _ in 0..30 {
        few.resolve(&fields, 100_000, &catalogue, &|_| false, None);
    }
    let people: u64 = few.classes().iter().map(|class| class.headcount).sum();
    assert!(people.abs_diff(100_000) <= 2);
    // Hardly anybody is left on subsistence; the labour was all taken.
    let subsistence = catalogue.income().unwrap().subsistence;
    let left: u64 = few
        .classes()
        .iter()
        .filter(|class| class.income <= subsistence)
        .map(|class| class.headcount)
        .sum();
    assert!(left < 100, "{left} are still on subsistence");
}

#[test]
fn only_the_better_off_save() {
    let catalogue = catalogue();
    let market = weeks(
        &catalogue,
        &[wheat_fields(&catalogue, 8, 18.0)],
        1_000_000,
        None,
    );
    let workers: &Class = market.classes().last().unwrap();
    let income = workers.income * workers.headcount as f32;
    // Tier 8 or 9 sets aside a quarter or more of what it earns.
    assert!(workers.tier >= 8, "tier {}", workers.tier);
    assert!(workers.saved >= income * 0.25 - 1e-6);
    // Spending and saving together account for the week's pay.
    // What was saved and kept the week before is lent on, so there can be more to spend than the pay.
    assert!(workers.spent + workers.saved >= income * 0.999);
}

#[test]
fn a_shortage_is_felt_by_the_poor_before_the_rich() {
    let catalogue = catalogue();
    // Far too little wheat for a million people: they need about twenty units a
    // week and there are six.
    let market = weeks(
        &catalogue,
        &[wheat_fields(&catalogue, 8, 6.0)],
        1_000_000,
        None,
    );
    let classes = market.classes();
    let rich = classes.last().unwrap();
    let poor = classes.first().unwrap();
    assert!(
        rich.nutrition.energy > poor.nutrition.energy,
        "rich {} poor {}",
        rich.nutrition.energy,
        poor.nutrition.energy
    );
    assert!(poor.nutrition.hungry() > 0.3);
}

#[test]
fn a_poor_countrys_rich_are_only_middling_in_the_world() {
    let catalogue = catalogue();
    let operations = [wheat_fields(&catalogue, 8, 18.0)];
    let at_home = weeks(&catalogue, &operations, 1_000_000, None);
    // The world's middle income is ten times anything here.
    let median = at_home.medians().0;
    let abroad = weeks(&catalogue, &operations, 1_000_000, Some(median * 10.0));
    let rich_home = at_home.classes().last().unwrap();
    let rich_abroad = abroad.classes().last().unwrap();
    assert_eq!(rich_home.tier, rich_abroad.tier, "home tier is unchanged");
    assert!(
        rich_abroad.global_tier < rich_abroad.tier,
        "global {} home {}",
        rich_abroad.global_tier,
        rich_abroad.tier
    );
}

#[test]
fn the_world_tier_is_only_a_label() {
    // Where a class stands in the world changes nothing it buys: only its money
    // and the prices do.
    let catalogue = catalogue();
    let operations = [wheat_fields(&catalogue, 8, 18.0)];
    let gemstones = catalogue.id_of("gemstones").unwrap();
    let at_home = weeks(&catalogue, &operations, 1_000_000, None);
    let poor_in_the_world = weeks(&catalogue, &operations, 1_000_000, Some(1.0));
    let rich_in_the_world = weeks(&catalogue, &operations, 1_000_000, Some(1e-9));
    for world in [&poor_in_the_world, &rich_in_the_world] {
        assert_eq!(
            world.quote(gemstones).demand,
            at_home.quote(gemstones).demand
        );
        assert_eq!(world.nutrition(), at_home.nutrition());
    }
    assert_ne!(
        poor_in_the_world.classes()[0].global_tier,
        rich_in_the_world.classes()[0].global_tier
    );
}

#[test]
fn a_class_that_cannot_afford_food_goes_hungry_in_a_land_of_plenty() {
    // Money, not supply, is the limit: with grain at the floor price and a
    // subsistence income that buys it, everyone eats; double every price by
    // scarcity and the same income no longer does.
    let catalogue = catalogue();
    let plenty = weeks(
        &catalogue,
        &[wheat_fields(&catalogue, 1, 1_000.0)],
        1_000_000,
        None,
    );
    let fed = plenty.nutrition().energy;
    let dear = weeks(
        &catalogue,
        &[wheat_fields(&catalogue, 1, 16.0)],
        1_000_000,
        None,
    );
    assert!(fed > 0.9, "fed {fed}");
    assert!(dear.nutrition().energy < fed);
}

#[test]
fn the_median_is_the_income_half_the_people_are_paid_at_or_below() {
    use moc_core::Earnings;
    let groups = [
        Earnings {
            headcount: 10.0,
            income: 1.0,
            self_fed: false,
        },
        Earnings {
            headcount: 80.0,
            income: 2.0,
            self_fed: false,
        },
        Earnings {
            headcount: 10.0,
            income: 9.0,
            self_fed: false,
        },
    ];
    assert_eq!(moc_core::market::median(&groups), 2.0);
    assert_eq!(moc_core::market::median(&[]), 0.0);
}
