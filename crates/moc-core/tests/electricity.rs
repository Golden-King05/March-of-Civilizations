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
        // A substation is not set to anything: it has only the one thing to do.
        if !good.is_empty() {
            ledger.assign(plot, building, id(catalogue, good), count);
        }
    }
    moc_core::market::operations(&ledger, owner(), catalogue)
}

fn run(catalogue: &Catalogue, operations: &[Operation]) -> Market {
    run_linked(catalogue, operations, &[])
}

/// The same, with provinces joined by these links.
fn run_linked(catalogue: &Catalogue, operations: &[Operation], links: &[(u32, u32)]) -> Market {
    let mut market = Market::default();
    // Two provinces of five million, each with some people schooled enough to work.
    for province in [1, 2] {
        market.set_education(province, [0.5, 0.3, 0.15, 0.05], catalogue);
    }
    market.set_power_links(links.to_vec());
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
    let value = catalogue.base_value(catalogue.id_of("electricity").unwrap());
    assert!(glut.price < value * 0.7, "{glut:?}");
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
    let oil = per_fuel("oil_fired", "fuel_oil");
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
    assert!(fields > 150, "{fields} geothermal fields");
    assert!(fields < provinces / 20, "{fields} of {provinces} provinces");
}

/// Dams in province 1 and a smelter with ore in province 2, and this many levels of
/// substation in each.
fn dams_and_a_smelter(catalogue: &Catalogue, levels: (u32, u32)) -> Vec<Operation> {
    let mut works = vec![
        (1, Building::RenewablePowerPlant, "hydropower", 5),
        (2, Building::SurfaceMine, "bauxite", 20),
        (2, Building::Smelter, "aluminium", 1),
    ];
    if levels.0 > 0 {
        works.push((1, Building::Substation, "", levels.0));
    }
    if levels.1 > 0 {
        works.push((2, Building::Substation, "", levels.1));
    }
    standing(catalogue, &works)
}

#[test]
fn a_grid_of_substations_carries_a_dams_power_to_a_smelter_in_the_next_province() {
    let catalogue = catalogue();
    let aluminium = id(&catalogue, "aluminium");
    let operations = dams_and_a_smelter(&catalogue, (2, 2));
    // Without the link the smelter has no power; with it, it runs.
    let alone = run(&catalogue, &operations);
    assert_eq!(alone.quote(aluminium).supply, 0.0);
    let joined = run_linked(&catalogue, &operations, &[(1, 2)]);
    assert!(joined.quote(aluminium).supply > 0.1);
    assert!(joined.power_flow(1).0 > 0.0, "province 1 should be sending");
    assert!(joined.power_flow(2).1 > 0.0, "province 2 should be taking");
    // The two provinces are paying much the same for power now.
    let (near, far) = (joined.power_quote(1).price, joined.power_quote(2).price);
    assert!((near - far).abs() < near.max(far) * 0.5, "{near} and {far}");
}

#[test]
fn a_link_to_a_province_with_no_substation_carries_nothing() {
    let catalogue = catalogue();
    let operations = dams_and_a_smelter(&catalogue, (2, 0));
    let market = run_linked(&catalogue, &operations, &[(1, 2)]);
    assert_eq!(market.power_flow(1), (0.0, 0.0));
    assert_eq!(market.quote(id(&catalogue, "aluminium")).supply, 0.0);
}

#[test]
fn each_level_of_substation_lets_a_fixed_amount_through_and_more_levels_let_more() {
    let catalogue = catalogue();
    let per_level = catalogue.power_grid().unwrap().per_level;
    let received = |levels| {
        let market = run_linked(
            &catalogue,
            &dams_and_a_smelter(&catalogue, (levels, levels)),
            &[(1, 2)],
        );
        market.power_flow(2).1
    };
    // The dams could send a hundred and ten and more; one level is a bottleneck.
    let one = received(1);
    assert!(
        one > 0.0 && one <= per_level + 0.5,
        "{one} against {per_level}"
    );
    let two = received(2);
    assert!(two > one + 1.0, "{two} against {one}");
    assert!(two <= 2.0 * per_level + 0.5);
    // Both ends are a bottleneck: lots at the dams and one level at the smelter is
    // still one level's worth.
    let lopsided = run_linked(
        &catalogue,
        &dams_and_a_smelter(&catalogue, (4, 1)),
        &[(1, 2)],
    )
    .power_flow(2)
    .1;
    assert!(lopsided <= per_level + 0.5, "{lopsided}");
}

#[test]
fn a_substation_needs_people_to_run_it() {
    let catalogue = catalogue();
    let operations = dams_and_a_smelter(&catalogue, (2, 2));
    // Nobody in either province has been to school, so nobody can be hired to run
    // a substation (or a plant), and the grid carries nothing.
    let mut market = Market::default();
    market.set_education(1, [1.0, 0.0, 0.0, 0.0], &catalogue);
    market.set_education(2, [1.0, 0.0, 0.0, 0.0], &catalogue);
    market.set_power_links(vec![(1, 2)]);
    let people = Population::new([(1, 5_000_000), (2, 5_000_000)]);
    for _ in 0..40 {
        market.resolve(&operations, people.clone(), &catalogue, &|_| false, None);
    }
    assert_eq!(market.power_flow(1), (0.0, 0.0));
}

/// Every province that holds some of a good: its state, its size and how it lies.
fn holdings(good: &str) -> Vec<(String, u32, String)> {
    let assets = std::path::Path::new("../../assets/map");
    let state_of: std::collections::HashMap<String, String> =
        std::fs::read_to_string(assets.join("provinces.csv"))
            .unwrap()
            .lines()
            .skip(1)
            .filter_map(|line| {
                let mut part = line.split(',');
                let (hex, _, state) = (part.next()?, part.next()?, part.next()?);
                Some((hex.to_owned(), state.to_owned()))
            })
            .collect();
    std::fs::read_to_string(assets.join("province_deposits.csv"))
        .unwrap()
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut part = line.split(',');
            let (hex, kind, size) = (part.next()?, part.next()?, part.next()?);
            let access = part.next().unwrap_or("");
            (kind == good).then(|| {
                (
                    state_of.get(hex).cloned().unwrap_or_default(),
                    size.parse().unwrap(),
                    access.to_owned(),
                )
            })
        })
        .collect()
}

#[test]
fn uranium_and_thorium_are_real_places_and_each_says_how_the_ore_lies() {
    let uranium = holdings("uranium");
    let thorium = holdings("thorium");
    let at = |table: &[(String, u32, String)], state: &str, access: &str| {
        table
            .iter()
            .filter(|(here, _, how)| here == state && how == access)
            .map(|(_, size, _)| *size)
            .max()
    };
    // Shafts where the ore is deep, and open pits where it is not.
    assert_eq!(
        at(&uranium, "can_saskatchewan", "underground"),
        Some(10),
        "McArthur River"
    );
    assert_eq!(
        at(&uranium, "aus_south_australia", "underground"),
        Some(10),
        "Olympic Dam"
    );
    assert_eq!(
        at(&uranium, "cod_katanga", "underground"),
        Some(9),
        "Shinkolobwe"
    );
    assert_eq!(at(&uranium, "nam_erongo", "surface"), Some(8), "Rossing");
    assert_eq!(
        at(&uranium, "aus_northern_territory", "surface"),
        Some(8),
        "Ranger"
    );
    assert_eq!(at(&uranium, "ner_agadez", "surface"), Some(8), "Arlit");
    assert_eq!(
        at(&uranium, "kaz_south_kazakhstan", "surface"),
        Some(8),
        "Inkai"
    );
    assert!(
        at(&uranium, "cze_karlovarsky", "underground").is_some(),
        "Jachymov"
    );
    assert!(
        at(&uranium, "deu_sachsen", "underground").is_some(),
        "Wismut"
    );
    // Monazite is a beach sand; the Fen complex is a mine.
    assert_eq!(at(&thorium, "ind_kerala", "surface"), Some(10), "Chavara");
    assert!(
        at(&thorium, "bra_espirito_santo", "surface").is_some(),
        "Guarapari"
    );
    assert!(
        at(&thorium, "chn_inner_mongol", "surface").is_some(),
        "Bayan Obo"
    );
    assert!(
        at(&thorium, "nor_telemark", "underground").is_some(),
        "the Fen complex"
    );
    // Nothing is scattered at random: every deposit says how it lies.
    for (state, size, access) in uranium.iter().chain(&thorium) {
        assert!(
            access == "surface" || access == "underground",
            "{state}: a deposit of size {size} with no access"
        );
    }
    // And they are single places, not districts: a few dozen provinces in all.
    assert!((40..80).contains(&uranium.len()), "{}", uranium.len());
    assert!((20..50).contains(&thorium.len()), "{}", thorium.len());
    // Saskatchewan has the richest ore on earth in a handful of provinces, not eighty.
    let saskatchewan = uranium
        .iter()
        .filter(|(state, ..)| state == "can_saskatchewan")
        .count();
    assert!((2..=6).contains(&saskatchewan), "{saskatchewan}");
}
