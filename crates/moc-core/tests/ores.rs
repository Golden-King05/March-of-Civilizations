//! Mines dig ore; smelters make the metal.

use moc_core::market::NATIONAL;
use moc_core::{Building, Catalogue, CountryTag, IndustryLedger, Market, Plot, Pools};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn id(catalogue: &Catalogue, key: &str) -> moc_core::GoodId {
    catalogue
        .id_of(key)
        .unwrap_or_else(|| panic!("no good `{key}`"))
}

const SMELTED: [&str; 10] = [
    "iron", "copper", "tin", "lead", "zinc", "nickel", "gold", "silver", "cobalt", "lithium",
];

#[test]
fn a_mine_set_to_a_metal_digs_its_ore_and_a_smelter_set_to_it_makes_the_metal() {
    let catalogue = catalogue();
    for metal in SMELTED {
        let (good, ore) = (
            id(&catalogue, metal),
            id(&catalogue, &format!("{metal}_ore")),
        );
        for mine in [Building::SurfaceMine, Building::Mineshaft] {
            if catalogue.get(good).unwrap().yield_from(mine).is_none() {
                continue;
            }
            let made = catalogue.outputs_of(good, mine);
            assert_eq!(made.len(), 1, "{metal} {mine:?}");
            assert_eq!(made[0].good, ore, "{metal} {mine:?} digs ore");
        }
        let smelter = catalogue.outputs_of(good, Building::Smelter);
        assert_eq!(smelter.len(), 1);
        assert_eq!(smelter[0].good, good, "{metal} is what a smelter makes");
        let recipe = catalogue
            .recipe_for(Building::Smelter, good)
            .unwrap_or_else(|| panic!("no smelter recipe for {metal}"));
        assert_eq!(recipe.input, ore, "{metal} is smelted from its own ore");
        assert!(recipe.per_unit > 0.0);
        assert!(recipe.energy.is_some(), "{metal} burns something");
    }
}

#[test]
fn how_hard_a_metal_is_to_win_is_in_the_numbers_alone() {
    let catalogue = catalogue();
    let coal = id(&catalogue, "coal");
    let electricity = catalogue.electricity().unwrap();
    // Coal-equivalents per unit of metal, with a unit of coal worth two and a half of electricity.
    let burn = |metal: &str| -> f32 {
        let recipe = catalogue
            .recipe_for(Building::Smelter, id(&catalogue, metal))
            .unwrap();
        let (fuel, amount) = recipe.energy.unwrap();
        if fuel == coal {
            amount
        } else {
            assert_eq!(fuel, electricity, "{metal}");
            amount / 2.5
        }
    };
    assert!(burn("lead") < burn("iron"));
    assert!(burn("iron") < burn("copper"));
    assert!(burn("copper") < burn("nickel"));
    assert!(
        burn("nickel") < burn("aluminium"),
        "aluminium is the hungriest"
    );
    // Lithium is electrolysis too: nothing but current, and more of it than cobalt, less than aluminium.
    let electric = |metal: &str| -> f32 {
        catalogue
            .recipe_for(Building::Smelter, id(&catalogue, metal))
            .unwrap()
            .energy
            .unwrap()
            .1
    };
    assert!(
        electric("cobalt") < electric("lithium") && electric("lithium") < electric("aluminium")
    );
    // Cobalt burns electricity, iron coal.
    let cobalt = catalogue
        .recipe_for(Building::Smelter, id(&catalogue, "cobalt"))
        .unwrap();
    assert_eq!(cobalt.energy.unwrap().0, electricity);
    let iron = catalogue
        .recipe_for(Building::Smelter, id(&catalogue, "iron"))
        .unwrap();
    assert_eq!(iron.energy.unwrap().0, coal);
    // A rich ore is mostly metal and a poor one is mostly rock.
    let per = |metal: &str| {
        catalogue
            .recipe_for(Building::Smelter, id(&catalogue, metal))
            .unwrap()
            .per_unit
    };
    assert!(per("iron") > per("copper") && per("copper") > per("gold"));
}

#[test]
fn ore_goes_through_a_smelter_to_become_metal() {
    let catalogue = catalogue();
    let owner = CountryTag::new("USA").unwrap();
    let mut ledger = IndustryLedger::default();
    let plot = Plot {
        state: 1,
        province: 0,
        owner,
    };
    let pools = Pools {
        mineshaft: 20,
        ..Pools::default()
    };
    let (iron, coal) = (id(&catalogue, "iron"), id(&catalogue, "coal"));
    for (building, good, count) in [
        (Building::Mineshaft, iron, 6),
        (Building::Mineshaft, coal, 4),
        (Building::Smelter, iron, 2),
    ] {
        ledger.build(plot, building, count, pools).unwrap();
        ledger.assign(plot, building, good, count);
    }
    let operations = moc_core::market::operations(&ledger, owner, &catalogue);
    let mut market = Market::default();
    // A fifth of the people have been through high school, which is what a smelter asks of its workers.
    market.set_education(NATIONAL, [0.7, 0.3, 0.0, 0.0], &catalogue);
    for _ in 0..120 {
        market.resolve(&operations, 2_000_000u64, &catalogue, &|_| false, None);
    }
    let ore = market.quote(id(&catalogue, "iron_ore"));
    let metal = market.quote(iron);
    assert!(ore.supply > 0.0, "the mines dig ore: {ore:?}");
    assert!(metal.supply > 0.0, "the smelters make iron: {metal:?}");
    // The metal is made from the ore, so there is less of it than there was ore, by what a smelter gets from a unit.
    assert!(metal.supply < ore.supply, "{metal:?} {ore:?}");
    // And the mines dig no iron: what is on sale is what the smelters made.
    assert!(market.quote(coal).demand > 0.0, "the smelters burn coal");
}

fn fuel_keys(catalogue: &Catalogue, metal: &str) -> Vec<String> {
    let axes = catalogue.axes(Building::Smelter, id(catalogue, metal));
    assert_eq!(axes.len(), 1, "{metal} has one choice: its fuel");
    axes[0].1.iter().map(|mode| mode.key.clone()).collect()
}

#[test]
fn what_a_smelter_burns_is_a_way_of_working_it_that_a_metal_may_not_have() {
    let catalogue = catalogue();
    // Iron can burn cordwood, gas, oil or electricity instead of coal.
    assert_eq!(
        fuel_keys(&catalogue, "iron"),
        [
            "usual_fuel",
            "charcoal",
            "gas_fired",
            "oil_fired",
            "electric_furnace"
        ]
    );
    // Nickel is too hard for a wood fire.
    assert!(!fuel_keys(&catalogue, "nickel").contains(&"charcoal".to_owned()));
    // Electrolysis and electro-winning are not fuels to swap.
    assert_eq!(fuel_keys(&catalogue, "aluminium"), ["usual_fuel"]);
    assert_eq!(fuel_keys(&catalogue, "cobalt"), ["usual_fuel"]);
    // And what is not a smelter, a dry dock (which forges hulls) or a steel mill has no fuel to choose.
    assert!(
        catalogue
            .modes()
            .iter()
            .filter(|mode| mode.fuel.is_some())
            .all(|mode| matches!(
                mode.building,
                Building::Smelter | Building::DryDock | Building::IndustrialMill
            ))
    );
}

fn burned(catalogue: &Catalogue, metal: &str, way: Option<&str>) -> Vec<(String, f32)> {
    let owner = CountryTag::new("USA").unwrap();
    let mut ledger = IndustryLedger::default();
    let plot = Plot {
        state: 1,
        province: 0,
        owner,
    };
    let good = id(catalogue, metal);
    ledger
        .build(plot, Building::Smelter, 1, Pools::default())
        .unwrap();
    ledger.assign(plot, Building::Smelter, good, 1);
    if let Some(key) = way {
        let axes = catalogue.axes(Building::Smelter, good);
        let keys: Vec<&str> = axes[0].1.iter().map(|mode| mode.key.as_str()).collect();
        assert!(ledger.choose_mode(plot, Building::Smelter, good, key, &keys, false));
    }
    let operations = moc_core::market::operations(&ledger, owner, catalogue);
    let ore = id(catalogue, &format!("{metal}_ore"));
    operations[0]
        .inputs
        .iter()
        .filter(|(input, _)| *input != ore)
        .map(|(input, amount)| (catalogue.get(*input).unwrap().key.clone(), *amount))
        .collect()
}

#[test]
fn a_fuel_burns_as_much_as_gives_the_heat_the_usual_one_does() {
    let catalogue = catalogue();
    let coal = burned(&catalogue, "iron", None);
    assert_eq!(coal.len(), 1);
    assert_eq!(coal[0].0, "coal");
    let heat = coal[0].1;
    // Gas is worth two of coal, fuel oil one and six tenths, electricity two fifths, cordwood a fifth.
    for (way, fuel, worth) in [
        ("gas_fired", "natural_gas", 2.0),
        ("oil_fired", "fuel_oil", 1.6),
        ("electric_furnace", "electricity", 0.4),
        ("charcoal", "wood", 0.2),
    ] {
        let used = burned(&catalogue, "iron", Some(way));
        assert_eq!(used.len(), 1, "{way}");
        assert_eq!(used[0].0, fuel, "{way}");
        assert!((used[0].1 * worth - heat).abs() < 1e-4, "{way}: {used:?}");
    }
    // The metal sets how much heat: nickel takes more than iron, whatever it burns.
    let nickel = burned(&catalogue, "nickel", Some("gas_fired"));
    let iron = burned(&catalogue, "iron", Some("gas_fired"));
    assert!(nickel[0].1 > iron[0].1);
}

/// Slots of a deposit a country's provinces hold, from the map's own tables.
fn deposit_slots(country: &str, good: &str) -> u32 {
    let read = |name: &str| -> Vec<csv::StringRecord> {
        csv::ReaderBuilder::new()
            .comment(Some(b'#'))
            .flexible(true)
            .from_path(std::path::Path::new("../../assets/map").join(name))
            .unwrap()
            .records()
            .map(Result::unwrap)
            .collect()
    };
    let states: std::collections::HashSet<String> = read("states.csv")
        .iter()
        .filter(|row| &row[3] == country)
        .map(|row| row[0].to_owned())
        .collect();
    let provinces: std::collections::HashSet<String> = read("provinces.csv")
        .iter()
        .filter(|row| states.contains(&row[2]))
        .map(|row| row[0].to_owned())
        .collect();
    read("province_deposits.csv")
        .iter()
        .filter(|row| &row[1] == good && provinces.contains(&row[0]))
        .map(|row| row[2].parse::<u32>().unwrap())
        .sum()
}

#[test]
fn every_big_country_has_the_ore_to_make_what_its_people_want_and_more() {
    // What a person in a million wants of a metalware metal a week is 0.365, and a slot of iron makes about half a
    // unit of iron a week: the United States wants 118 and its deposits could give 690.
    for (country, people_millions) in [
        ("USA", 323.0),
        ("CHN", 1398.0),
        ("IND", 1366.0),
        ("PAK", 217.0),
    ] {
        let wanted = 0.365 * people_millions;
        for (metal, per_slot) in [("iron", 0.51), ("copper", 0.28), ("zinc", 0.5)] {
            let could_make = f64::from(deposit_slots(country, metal)) * per_slot;
            assert!(
                could_make >= wanted * 1.5,
                "{country}'s {metal} could make {could_make:.0} a week against {wanted:.0} wanted"
            );
        }
    }
}

#[test]
fn lithium_is_dug_as_ore_by_a_pit_a_shaft_or_a_well_and_never_as_metal() {
    let catalogue = catalogue();
    let (lithium, ore) = (id(&catalogue, "lithium"), id(&catalogue, "lithium_ore"));
    for building in [
        Building::SurfaceMine,
        Building::Mineshaft,
        Building::BoreWell,
    ] {
        assert!(
            catalogue
                .get(lithium)
                .unwrap()
                .yield_from(building)
                .is_some(),
            "{building:?} can reach lithium"
        );
        let made = catalogue.outputs_of(lithium, building);
        assert_eq!(made.len(), 1, "{building:?}");
        assert_eq!(made[0].good, ore, "{building:?} makes ore, not metal");
    }
    // Only a smelter on the grid makes the metal, and it has no other fuel to burn.
    let recipe = catalogue
        .recipe_for(Building::Smelter, lithium)
        .expect("a smelter makes lithium");
    assert_eq!(recipe.input, ore);
    assert_eq!(recipe.energy.unwrap().0, catalogue.electricity().unwrap());
    assert_eq!(fuel_keys(&catalogue, "lithium"), ["usual_fuel"]);
}
