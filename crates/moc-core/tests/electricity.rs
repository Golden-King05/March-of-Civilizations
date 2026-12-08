//! Electricity: made where it is used, by plants set to fuels or to forces.

use moc_core::market::Population;
use moc_core::{Building, Catalogue, CountryTag, GoodId, Market, Operation, Plot, Pools};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn id(catalogue: &Catalogue, key: &str) -> GoodId {
    catalogue.id_of(key).unwrap()
}

fn owner() -> CountryTag {
    CountryTag::new("USA").unwrap()
}

/// One plant (or smelter, or mine) of `building` set to `good`, standing in
/// `province`, as the operations the market would resolve.
fn standing(catalogue: &Catalogue, works: &[(u32, Building, &str, u32)]) -> Vec<Operation> {
    let mut ledger = moc_core::IndustryLedger::default();
    let pools = Pools {
        surface_mine: 1000,
        ..Pools::default()
    };
    for &(province, building, good, count) in works {
        let plot = Plot {
            state: 1,
            province,
            owner: owner(),
        };
        ledger.build(plot, building, count, pools).unwrap();
        ledger.assign(plot, building, id(catalogue, good), count);
    }
    moc_core::market::operations(&ledger, owner(), catalogue)
}

fn run(catalogue: &Catalogue, operations: &[Operation]) -> Market {
    let mut market = Market::default();
    // Two provinces of five million, each with some people schooled enough to work.
    for province in [1, 2] {
        market.set_education(province, [0.5, 0.3, 0.15, 0.05], catalogue);
    }
    let people = Population::new([(1, 5_000_000), (2, 5_000_000)]);
    for _ in 0..80 {
        market.resolve(operations, people.clone(), catalogue, &|_| false, None);
    }
    market
}

/// What one plant of this kind set to this makes of electricity and burns of its
/// fuel, in a week at full staffing.
fn week(catalogue: &Catalogue, building: Building, good: &str) -> (f32, Vec<(GoodId, f32)>) {
    let operations = standing(catalogue, &[(0, building, good, 1)]);
    let operation = &operations[0];
    let electricity = id(catalogue, "electricity");
    let made = operation
        .outputs
        .iter()
        .filter(|(output, _)| *output == electricity)
        .map(|(_, amount)| *amount)
        .sum();
    (made, operation.inputs.clone())
}

#[test]
fn electricity_is_not_carried_from_one_province_to_another() {
    let catalogue = catalogue();
    // A dam in province 1 and a smelter with all the ore it could want in
    // province 2: the power is next door and might as well be on the moon.
    let apart = run(
        &catalogue,
        &standing(
            &catalogue,
            &[
                (1, Building::RenewablePowerPlant, "hydropower", 3),
                (2, Building::SurfaceMine, "bauxite", 20),
                (2, Building::Smelter, "aluminium", 1),
            ],
        ),
    );
    assert!(apart.power_quote(1).supply > 0.0);
    assert_eq!(apart.power_quote(2).supply, 0.0);
    assert_eq!(apart.quote(id(&catalogue, "aluminium")).supply, 0.0);
    assert!(
        apart
            .idle()
            .iter()
            .any(|idled| idled.building == Building::Smelter),
        "the smelter should be idle for want of power in its own province"
    );
    // The same dam in the smelter's own province and it runs.
    let together = run(
        &catalogue,
        &standing(
            &catalogue,
            &[
                (2, Building::RenewablePowerPlant, "hydropower", 3),
                (2, Building::SurfaceMine, "bauxite", 20),
                (2, Building::Smelter, "aluminium", 1),
            ],
        ),
    );
    // Not necessarily in full: at ten people a hundred of aluminium the margin is a
    // thin one, and a smelter that is barely worth running runs part-staffed.
    assert!(together.quote(id(&catalogue, "aluminium")).supply > 0.1);
}

#[test]
fn each_province_has_its_own_price_for_electricity() {
    let catalogue = catalogue();
    // Plenty in province 1, none in province 2, though a smelter there wants some.
    let market = run(
        &catalogue,
        &standing(
            &catalogue,
            &[
                (1, Building::RenewablePowerPlant, "hydropower", 3),
                (2, Building::Smelter, "aluminium", 1),
            ],
        ),
    );
    let glut = market.power_quote(1);
    let famine = market.power_quote(2);
    // Where the dams stand nobody wants the power, so it is nearly free; where
    // somebody does and nothing is made it has run to the ceiling (or the
    // smelter has given up and stopped asking, which leaves its last price).
    assert!(glut.price < 5.0, "{glut:?}");
    assert!(famine.price > glut.price, "{famine:?}");
}

#[test]
fn a_unit_of_fuel_makes_the_most_power_as_gas_then_oil_then_coal_then_wood() {
    let catalogue = catalogue();
    let per_fuel = |good: &str, fuel: &str| {
        let (made, inputs) = week(&catalogue, Building::FossilPowerPlant, good);
        let burned = inputs
            .iter()
            .find(|(input, _)| *input == id(&catalogue, fuel))
            .map(|(_, amount)| *amount)
            .unwrap();
        made / burned
    };
    let gas = per_fuel("gas_fired", "natural_gas");
    let oil = per_fuel("oil_fired", "oil");
    let coal = per_fuel("coal_fired", "coal");
    let wood = per_fuel("wood_fired", "wood");
    assert!(
        gas > oil && oil > coal && coal > wood,
        "{gas} {oil} {coal} {wood}"
    );
    // Wood is hopeless: a fifth of what coal gives.
    assert!(wood < coal / 3.0, "{wood} against {coal}");
}

#[test]
fn nobody_burns_wood_for_power_who_can_burn_coal() {
    // At the same price for both, which is what a market starts from, a plant
    // that burns wood spends more on fuel than it makes in electricity, and a
    // plant that burns coal makes a good profit.
    let catalogue = catalogue();
    let price = moc_core::market::EQUILIBRIUM_PRICE;
    let margin = |good: &str| {
        let (made, inputs) = week(&catalogue, Building::FossilPowerPlant, good);
        let bill: f32 = inputs.iter().map(|(_, amount)| amount * price).sum();
        made * price - bill
    };
    assert!(margin("coal_fired") > 0.0);
    assert!(margin("wood_fired") < 0.0);
}

#[test]
fn a_reactor_makes_far_more_power_from_far_less_fuel_than_coal_does() {
    let catalogue = catalogue();
    let per_fuel = |building, good: &str, fuel: &str| {
        let (made, inputs) = week(&catalogue, building, good);
        let burned = inputs
            .iter()
            .find(|(input, _)| *input == id(&catalogue, fuel))
            .map(|(_, amount)| *amount)
            .unwrap();
        (made, made / burned)
    };
    let (coal_plant, coal) = per_fuel(Building::FossilPowerPlant, "coal_fired", "coal");
    let (reactor, uranium) = per_fuel(Building::NuclearPowerPlant, "uranium_fuelled", "uranium");
    let (_, thorium) = per_fuel(Building::NuclearPowerPlant, "thorium_fuelled", "thorium");
    // A reactor is a bigger plant, and a unit of its fuel is worth dozens of coal.
    assert!(reactor > coal_plant * 3.0);
    assert!(uranium > coal * 30.0, "{uranium} against {coal}");
    assert!(thorium > uranium);
    // Nothing a reactor burns is anything like a mine's whole output.
    let (_, inputs) = week(&catalogue, Building::NuclearPowerPlant, "uranium_fuelled");
    assert!(inputs[0].1 <= 2.0, "{inputs:?}");
}

#[test]
fn water_wind_sun_and_heat_burn_nothing_and_water_gives_the_most() {
    let catalogue = catalogue();
    let mut best_fossil = 0.0_f32;
    for good in ["coal_fired", "oil_fired", "gas_fired", "wood_fired"] {
        best_fossil = best_fossil.max(week(&catalogue, Building::FossilPowerPlant, good).0);
    }
    let mut made = Vec::new();
    for good in ["hydropower", "geothermal", "wind", "solar"] {
        let (electricity, inputs) = week(&catalogue, Building::RenewablePowerPlant, good);
        assert!(inputs.is_empty(), "{good} should burn nothing: {inputs:?}");
        assert!(electricity > 0.0);
        made.push((good, electricity));
    }
    let hydro = made[0].1;
    // More than anything that burns, and more than geothermal.
    assert!(hydro > best_fossil, "{hydro} against {best_fossil}");
    assert!(hydro > made[1].1);
    // And the sun gives the least of the four.
    assert!(made.iter().all(|(_, amount)| *amount >= made[3].1));
}

#[test]
fn power_plants_wait_on_the_inventions_that_make_them() {
    let catalogue = catalogue();
    let tree = moc_core::TechTree::load(std::path::Path::new("../../assets")).unwrap();
    // Every building and every way of using it names a technology that exists.
    for building in [
        Building::FossilPowerPlant,
        Building::RenewablePowerPlant,
        Building::NuclearPowerPlant,
    ] {
        let key = catalogue.requires(building).expect("a plant is gated");
        assert!(tree.by_key(key).is_some(), "{key}");
    }
    for (building, good, tech) in [
        (
            Building::FossilPowerPlant,
            "coal_fired",
            "electric_power_grid",
        ),
        (
            Building::FossilPowerPlant,
            "gas_fired",
            "natural_gas_pipelines",
        ),
        (
            Building::RenewablePowerPlant,
            "hydropower",
            "hydroelectric_power",
        ),
        (
            Building::RenewablePowerPlant,
            "geothermal",
            "geothermal_power",
        ),
        (Building::RenewablePowerPlant, "solar", "renewable_power"),
        (
            Building::NuclearPowerPlant,
            "uranium_fuelled",
            "nuclear_power",
        ),
        (
            Building::NuclearPowerPlant,
            "thorium_fuelled",
            "civil_nuclear_scaling",
        ),
    ] {
        let entry = catalogue.get(id(&catalogue, good)).unwrap();
        assert_eq!(entry.method_requires(building), Some(tech), "{good}");
        assert!(tree.by_key(tech).is_some(), "{tech}");
    }
    // Coal comes early; the reactor comes late.
    let year = |key: &str| tree.get(tree.by_key(key).unwrap()).unwrap().year;
    assert!(year("electric_power_grid") < 1900);
    assert!(year("nuclear_power") > 1950);
}

#[test]
fn geothermal_is_a_resource_in_the_ground_and_the_other_ways_are_not() {
    let catalogue = catalogue();
    assert!(
        catalogue
            .get(id(&catalogue, "geothermal"))
            .unwrap()
            .is_deposit()
    );
    for good in [
        "hydropower",
        "solar",
        "wind",
        "coal_fired",
        "uranium_fuelled",
    ] {
        assert!(
            !catalogue.get(id(&catalogue, good)).unwrap().is_deposit(),
            "{good}"
        );
    }
    // None of the ways of making power is ever bought or sold, but electricity is.
    for good in ["geothermal", "hydropower", "solar", "wind", "coal_fired"] {
        assert!(
            !catalogue.get(id(&catalogue, good)).unwrap().is_traded(),
            "{good}"
        );
    }
    assert!(
        catalogue
            .get(id(&catalogue, "electricity"))
            .unwrap()
            .is_traded()
    );
}

#[test]
fn the_map_has_geothermal_where_it_should_and_not_everywhere() {
    let assets = std::path::Path::new("../../assets/map");
    let text = std::fs::read_to_string(assets.join("province_deposits.csv")).unwrap();
    let fields = text
        .lines()
        .filter(|line| line.contains(",geothermal,"))
        .count();
    let provinces = text
        .lines()
        .skip(1)
        .map(|line| &line[..6])
        .collect::<std::collections::HashSet<_>>()
        .len();
    assert!(fields > 300, "{fields} geothermal fields");
    assert!(fields < provinces / 20, "{fields} of {provinces} provinces");
}
