//! What a country eats, measured against the shipped goods.
//!
//! Each test builds a market whose producers put a few goods on the table and
//! asks what the people ended up eating. Nothing here knows which goods are
//! staples: that is worked out from prices, which is the point.

use moc_core::economy::Nutrient;
use moc_core::{Building, Catalogue, Market, Operation, Tier};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

/// A farm that puts `amount` of one good on the market every week.
fn farm(catalogue: &Catalogue, key: &str, amount: f32) -> Operation {
    let good = catalogue.id_of(key).unwrap_or_else(|| panic!("no `{key}`"));
    Operation {
        province: 0,
        building: Building::OilPress,
        product: good,
        count: 1,
        outputs: vec![(good, amount)],
        inputs: Vec::new(),
        overhead: 0.0,
        jobs_scale: 1.0,
    }
}

/// A market of a million people with these goods supplied in these amounts.
fn market_of(catalogue: &Catalogue, supplies: &[(&str, f32)]) -> Market {
    let operations: Vec<Operation> = supplies
        .iter()
        .map(|(key, amount)| farm(catalogue, key, *amount))
        .collect();
    let mut market = Market::default();
    // Prices are discovered over several weeks, not set; give them time.
    for _ in 0..30 {
        market.resolve(&operations, 1_000_000, catalogue, &|_| false, None);
    }
    market
}

const PLENTY: f32 = 1_000_000.0;

#[test]
fn a_country_with_grain_and_oil_never_has_a_fat_problem() {
    let catalogue = catalogue();
    let market = market_of(
        &catalogue,
        &[
            ("wheat", PLENTY),
            ("cooking_oil", PLENTY),
            ("meat", PLENTY),
            ("fish", PLENTY),
        ],
    );
    let nutrition = market.nutrition();
    assert!(nutrition.measured);
    assert!(nutrition.energy > 0.95, "energy {}", nutrition.energy);
    assert_eq!(nutrition.cover[Nutrient::Fats.index()], 1.0);
}

#[test]
fn a_people_cannot_live_on_oil_alone() {
    // Oil is a fat and nothing else, so a country with only oil is fed in one
    // nutrient and starving in every other.
    let catalogue = catalogue();
    let market = market_of(&catalogue, &[("olive_oil", PLENTY), ("tallow", PLENTY)]);
    let nutrition = market.nutrition();
    assert!(nutrition.energy < 0.4, "energy {}", nutrition.energy);
    assert_eq!(nutrition.cover[Nutrient::Carbs.index()], 0.0);
    assert_eq!(nutrition.cover[Nutrient::Protein.index()], 0.0);
}

#[test]
fn a_country_with_no_food_at_all_starves() {
    let catalogue = catalogue();
    let market = market_of(&catalogue, &[]);
    assert!(market.nutrition().measured);
    assert_eq!(market.nutrition().energy, 0.0);
}

#[test]
fn bread_alone_leaves_the_fat_short() {
    let catalogue = catalogue();
    let market = market_of(&catalogue, &[("wheat", PLENTY)]);
    let nutrition = market.nutrition();
    assert!(nutrition.energy > 0.9, "energy {}", nutrition.energy);
    assert!(nutrition.cover[Nutrient::Fats.index()] < 1.0);
}

#[test]
fn rice_is_a_staple_where_it_is_plentiful_and_a_luxury_where_it_is_not() {
    let catalogue = catalogue();
    let rice = catalogue.id_of("rice").unwrap();

    // A rice country: rice everywhere, a little wheat.
    let china = market_of(&catalogue, &[("rice", 40.0), ("wheat", 2.0)]);
    assert_eq!(china.tier(rice, &catalogue), Some(Tier::Staple));

    // A wheat country that gets a trickle of rice.
    let europe = market_of(&catalogue, &[("wheat", 600.0), ("rice", 0.2)]);
    assert_eq!(europe.tier(rice, &catalogue), Some(Tier::Luxury));
}

#[test]
fn a_country_whose_homes_are_wired_stops_buying_lamp_oil() {
    use moc_core::{Building, Operation};
    let catalogue = catalogue();
    let tallow = catalogue.id_of("tallow").unwrap();
    let linseed = catalogue.id_of("linseed_oil").unwrap();
    let electricity = catalogue.electricity().unwrap();
    let dark = Market::default();
    let mut dark = dark;
    dark.resolve(&[], 1_000_000, &catalogue, &|_| false, None);

    // The same million people with a power plant standing in their province,
    // making far more than their homes could use.
    let plant = Operation {
        province: 0,
        building: Building::RenewablePowerPlant,
        product: catalogue.id_of("hydropower").unwrap(),
        count: 1,
        outputs: vec![(electricity, 10_000.0)],
        inputs: Vec::new(),
        overhead: 0.0,
        jobs_scale: 1.0,
    };
    let mut lit = Market::default();
    // A plant hires high school leavers, so some of them have to exist.
    lit.set_education(0, [0.5, 0.3, 0.15, 0.05], &catalogue);
    let people = moc_core::market::Population::new([(0, 1_000_000)]);
    for _ in 0..5 {
        lit.resolve(
            &[plant.clone()],
            people.clone(),
            &catalogue,
            &|_| false,
            None,
        );
    }
    // Everyone who is not a homesteader is on the wire: about 85% of them.
    assert!((lit.lit() - 0.85).abs() < 0.02, "{}", lit.lit());
    // Tallow is still a fat people eat, so it keeps some demand; what goes is
    // the lamp's share of it. Linseed oil is mostly a lamp oil, so what is left of
    // its demand is the homesteaders', who are off the grid, and a little for food.
    assert!(dark.quote(tallow).demand > lit.quote(tallow).demand);
    assert!(lit.quote(linseed).demand < dark.quote(linseed).demand * 0.5);
    // And what they buy instead is electricity, in their own province.
    assert!(lit.power_quote(0).demand > 0.0);
}
