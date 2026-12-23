//! Ships, dry docks and ports: the first steps of trade.
//!
//! A dry dock builds wooden or metal ships; a fishery and a port use them up every week; a port turns
//! them into trade capacity, a number kept on the province and added up by state.

use moc_core::market::{NATIONAL, Population};
use moc_core::{Building, Catalogue, CountryTag, GoodId, Market, Operation, Plot, Pools};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn id(catalogue: &Catalogue, key: &str) -> GoodId {
    catalogue.id_of(key).unwrap()
}

fn plot(province: u32) -> Plot {
    Plot {
        state: 1,
        province,
        owner: CountryTag::new("USA").unwrap(),
    }
}

/// A coast with `fisheries` fishermen, `docks` dry docks on wooden ships fed by `camps` lumber camps, and
/// `ports` ports in another province, all as the operations a market resolves.
fn coast(
    catalogue: &Catalogue,
    fisheries: u32,
    docks: u32,
    camps: u32,
    ports: u32,
) -> Vec<Operation> {
    let mut ledger = moc_core::IndustryLedger::default();
    let pools = Pools {
        marine_space: 100,
        forest: 400,
        harbour: 50,
        ..Pools::default()
    };
    let owner = CountryTag::new("USA").unwrap();
    let make = |ledger: &mut moc_core::IndustryLedger, province, building, good: &str, count| {
        if count > 0 {
            ledger
                .build(plot(province), building, count, pools)
                .unwrap();
            ledger.assign(plot(province), building, id(catalogue, good), count);
        }
    };
    make(&mut ledger, 0, Building::Fishery, "fish", fisheries);
    make(&mut ledger, 0, Building::DryDock, "wooden_ship", docks);
    make(&mut ledger, 0, Building::LumberCamp, "wood", camps);
    make(&mut ledger, 1, Building::Port, "trade_capacity", ports);
    moc_core::market::operations(&ledger, owner, catalogue)
}

fn run(catalogue: &Catalogue, operations: &[Operation]) -> Market {
    let mut market = Market::default();
    for province in [NATIONAL, 0, 1] {
        market.set_education(province, [0.5, 0.3, 0.15, 0.05], catalogue);
    }
    let people = Population::new([(0, 3_000_000), (1, 3_000_000)]);
    for _ in 0..80 {
        market.resolve(operations, people.clone(), catalogue, &|_| false, None);
    }
    market
}

fn workers(market: &Market, building: Building) -> f64 {
    market
        .staffing()
        .iter()
        .filter(|record| record.building == building)
        .map(|record| record.workers)
        .sum()
}

#[test]
fn there_are_two_ships_and_trade_capacity_is_not_a_good_anyone_carries() {
    let catalogue = catalogue();
    for ship in ["wooden_ship", "metal_ship"] {
        let good = &catalogue.goods()[id(&catalogue, ship).index()];
        assert_eq!(good.category, "ship");
        assert!(good.is_traded(), "{ship}");
        assert!(
            good.yield_from(Building::DryDock).is_some(),
            "a dry dock builds {ship}"
        );
    }
    let capacity = catalogue.trade_capacity().expect("trade capacity exists");
    let good = &catalogue.goods()[capacity.index()];
    assert!(!good.is_traded(), "it is a number on a state, not a cargo");
    assert!(good.yield_from(Building::Port).is_some());
}

#[test]
fn metal_ships_wait_for_steam_and_wooden_ones_do_not() {
    let catalogue = catalogue();
    let wooden = &catalogue.goods()[id(&catalogue, "wooden_ship").index()];
    let metal = &catalogue.goods()[id(&catalogue, "metal_ship").index()];
    assert_eq!(wooden.method_requires(Building::DryDock), None);
    assert_eq!(
        metal.method_requires(Building::DryDock),
        Some("steam_shipping_lines")
    );
}

#[test]
fn fishermen_without_a_yard_drive_the_price_of_boats_to_the_ceiling() {
    let catalogue = catalogue();
    let market = run(&catalogue, &coast(&catalogue, 2, 0, 0, 0));
    let ships = market.quote(id(&catalogue, "wooden_ship"));
    assert_eq!(ships.supply, 0.0);
    assert!(
        ships.demand > 0.0,
        "a fishery asks for boats every week: {ships:?}"
    );
    assert!(ships.price > 90.0, "{ships:?}");
}

#[test]
fn with_a_dry_dock_beside_the_fishermen_the_boats_get_built_and_the_fish_get_caught() {
    let catalogue = catalogue();
    let operations = coast(&catalogue, 2, 1, 6, 0);
    let ship = id(&catalogue, "wooden_ship");
    // The yard sells more than two fisheries wear out, so it hires and lays off by turns: what matters is what
    // it builds over a stretch, not what it did in one week of it.
    let mut market = Market::default();
    for province in [NATIONAL, 0, 1] {
        market.set_education(province, [0.5, 0.3, 0.15, 0.05], &catalogue);
    }
    let people = Population::new([(0, 3_000_000), (1, 3_000_000)]);
    let mut built = 0.0;
    for _ in 0..80 {
        market.resolve(&operations, people.clone(), &catalogue, &|_| false, None);
        built += market.quote(ship).supply;
    }
    assert!(built > 1.0, "{built} boats built");
    let ships = market.quote(ship);
    assert!(ships.demand > 0.0, "the fishery asks for them: {ships:?}");
    assert!(market.quote(id(&catalogue, "fish")).supply > 0.0);
}

#[test]
fn a_port_turns_ships_into_trade_capacity_for_its_own_province() {
    let catalogue = catalogue();
    let market = run(&catalogue, &coast(&catalogue, 0, 2, 12, 1));
    assert!(
        market.trade_capacity_in(1) > 0.0,
        "the port makes capacity: {:?}",
        market.trade_capacity().collect::<Vec<_>>()
    );
    assert_eq!(
        market.trade_capacity_in(0),
        0.0,
        "a province with no port has none"
    );
    // It is a number on the province, not a good in the market.
    let capacity = catalogue.trade_capacity().unwrap();
    assert_eq!(market.quote(capacity).supply, 0.0);
}

#[test]
fn a_port_with_no_ships_makes_no_capacity() {
    let catalogue = catalogue();
    let market = run(&catalogue, &coast(&catalogue, 0, 0, 0, 1));
    assert_eq!(
        market
            .trade_capacity()
            .map(|(_, amount)| amount)
            .sum::<f32>(),
        0.0
    );
}

#[test]
fn a_port_is_never_let_go_for_want_of_profit() {
    let catalogue = catalogue();
    // Ships are dear and the port earns next to nothing directly: it is the state that gains.
    let market = run(&catalogue, &coast(&catalogue, 0, 2, 12, 1));
    assert!(
        workers(&market, Building::Port) >= f64::from(catalogue.jobs(Building::Port)) - 1.0,
        "staffed in full: {}",
        workers(&market, Building::Port)
    );
}

#[test]
fn the_very_rich_buy_ships_for_pleasure_and_nobody_else_does() {
    let catalogue = catalogue();
    let wanted: Vec<_> = catalogue
        .needs()
        .iter()
        // Fine cheese, motor cars, driving and flying start lower down than a yacht.
        .filter(|need| {
            need.min_tier > 0
                && !["fine_cheese", "motorcars", "motoring", "air_travel"]
                    .contains(&need.key.as_str())
        })
        .collect();
    assert!(!wanted.is_empty(), "some need is for the rich alone");
    for need in &wanted {
        assert!(need.min_tier >= 8, "{}: only the richest tiers", need.key);
        assert!(
            need.goods
                .iter()
                .any(|good| catalogue.goods()[good.index()].category == "ship"),
            "{} is about ships",
            need.key
        );
    }
}

/// What the ports of province 1 carry in a week on average over a long stretch, so that a yard hiring and
/// firing its way to a level does not decide it.
fn average_capacity(catalogue: &Catalogue, operations: &[Operation]) -> f32 {
    let mut market = Market::default();
    for province in [NATIONAL, 0, 1] {
        market.set_education(province, [0.5, 0.3, 0.15, 0.05], catalogue);
    }
    let people = Population::new([(0, 3_000_000), (1, 3_000_000)]);
    let mut total = 0.0;
    for week in 0..160 {
        market.resolve(operations, people.clone(), catalogue, &|_| false, None);
        if week >= 80 {
            total += market.trade_capacity_in(1);
        }
    }
    total / 80.0
}

#[test]
fn a_port_short_of_ships_moves_less_than_one_with_all_it_wants() {
    let catalogue = catalogue();
    let few = average_capacity(&catalogue, &coast(&catalogue, 0, 1, 12, 8));
    let many = average_capacity(&catalogue, &coast(&catalogue, 0, 6, 12, 8));
    assert!(many > few, "{many} against {few}");
}

fn inputs_of(
    catalogue: &Catalogue,
    building: Building,
    good: &str,
    modes: &str,
) -> Vec<(String, f32)> {
    let operation =
        moc_core::market::unit_operation(catalogue, building, id(catalogue, good), modes)
            .unwrap_or_else(|| panic!("{building:?} on {good} with {modes:?}"));
    operation
        .inputs
        .iter()
        .map(|(good, amount)| (catalogue.goods()[good.index()].key.clone(), *amount))
        .collect()
}

fn takes(inputs: &[(String, f32)], good: &str) -> f32 {
    inputs
        .iter()
        .find(|(key, _)| key == good)
        .map_or(0.0, |(_, amount)| *amount)
}

#[test]
fn steam_ships_burn_coal_and_diesel_ships_burn_oil_instead() {
    let catalogue = catalogue();
    for (building, good, steam, diesel) in [
        (
            Building::Fishery,
            "fish",
            "steel_trawlers",
            "diesel_trawlers",
        ),
        (Building::Port, "trade_capacity", "steamers", "motor_ships"),
    ] {
        let by_steam = inputs_of(&catalogue, building, good, steam);
        let by_diesel = inputs_of(&catalogue, building, good, diesel);
        assert!(takes(&by_steam, "coal") > 0.0, "{steam}");
        // Trawlers burn diesel and merchant ships the heavier fuel oil.
        let oils = |ship| takes(ship, "diesel") + takes(ship, "fuel_oil");
        assert_eq!(oils(&by_steam), 0.0, "{steam}");
        assert!(oils(&by_diesel) > 0.0, "{diesel}");
        assert_eq!(takes(&by_diesel, "coal"), 0.0, "{diesel}");
        // Both are metal hulls.
        assert!(takes(&by_steam, "metal_ship") > 0.0);
        assert!(takes(&by_diesel, "metal_ship") > 0.0);
    }
}

#[test]
fn diesel_ships_wait_for_the_diesel_engine() {
    let catalogue = catalogue();
    for (building, good, mode) in [
        (Building::Fishery, "fish", "diesel_trawlers"),
        (Building::Port, "trade_capacity", "motor_ships"),
    ] {
        let mode = catalogue
            .mode(building, id(&catalogue, good), mode)
            .unwrap();
        assert_eq!(mode.requires.as_deref(), Some("diesel_engine"));
    }
}

#[test]
fn a_dry_dock_can_forge_hulls_with_oil_instead_of_coal() {
    let catalogue = catalogue();
    let by_coal = inputs_of(&catalogue, Building::DryDock, "metal_ship", "");
    let by_oil = inputs_of(&catalogue, Building::DryDock, "metal_ship", "oil_fired");
    assert!(takes(&by_coal, "coal") > 0.0);
    assert_eq!(takes(&by_oil, "coal"), 0.0);
    // Oil is worth more than coal, so less of it does the same work.
    assert!(
        takes(&by_oil, "fuel_oil") > 0.0 && takes(&by_oil, "fuel_oil") < takes(&by_coal, "coal"),
        "{by_oil:?} against {by_coal:?}"
    );
    // A wooden ship burns nothing.
    let wooden = inputs_of(&catalogue, Building::DryDock, "wooden_ship", "");
    assert_eq!(takes(&wooden, "coal") + takes(&wooden, "fuel_oil"), 0.0);
}

#[test]
fn nuclear_and_electric_ships_are_there_but_far_off() {
    let catalogue = catalogue();
    let tree = moc_core::TechTree::load(std::path::Path::new("../../assets")).unwrap();
    let year = |key: &str| {
        let id = tree.by_key(key).unwrap_or_else(|| panic!("{key}"));
        tree.get(id).unwrap().year
    };
    let fish = id(&catalogue, "fish");
    let trade = catalogue.trade_capacity().unwrap();
    let nuclear = catalogue
        .mode(Building::Port, trade, "nuclear_freighters")
        .unwrap();
    let electric = catalogue
        .mode(Building::Fishery, fish, "electric_trawlers")
        .unwrap();
    let electric_port = catalogue
        .mode(Building::Port, trade, "electric_ships")
        .unwrap();
    assert_eq!(nuclear.requires.as_deref(), Some("civil_nuclear_shipping"));
    assert_eq!(electric.requires.as_deref(), Some("electric_ships"));
    assert_eq!(electric_port.requires.as_deref(), Some("electric_ships"));
    // Nuclear is possible, in the 1960s; electric is a technology of the future.
    assert!(year("civil_nuclear_shipping") < 1970);
    assert!(year("electric_ships") > 2030, "{}", year("electric_ships"));
}

#[test]
fn a_nuclear_ship_carries_most_and_costs_most() {
    let catalogue = catalogue();
    let trade = catalogue.trade_capacity().unwrap();
    let hull = |way: &str| {
        takes(
            &inputs_of(&catalogue, Building::Port, "trade_capacity", way),
            "metal_ship",
        )
    };
    let capacity = |way: &str| {
        moc_core::market::unit_operation(&catalogue, Building::Port, trade, way)
            .unwrap()
            .outputs[0]
            .1
    };
    let nuclear = inputs_of(
        &catalogue,
        Building::Port,
        "trade_capacity",
        "nuclear_freighters",
    );
    assert!(takes(&nuclear, "uranium") > 0.0);
    assert_eq!(takes(&nuclear, "coal") + takes(&nuclear, "fuel_oil"), 0.0);
    // The most a hull can carry, for twice the hull of a steamer.
    assert!(capacity("nuclear_freighters") > capacity("motor_ships"));
    assert!(hull("nuclear_freighters") >= 2.0 * hull("steamers"));
    // Electric ships burn current and nothing else.
    let electric = inputs_of(
        &catalogue,
        Building::Port,
        "trade_capacity",
        "electric_ships",
    );
    assert!(takes(&electric, "electricity") > 0.0);
    assert_eq!(
        takes(&electric, "coal") + takes(&electric, "fuel_oil") + takes(&electric, "uranium"),
        0.0
    );
}

#[test]
fn personal_boats_need_no_ships_and_no_technology_but_are_few_and_small() {
    let catalogue = catalogue();
    let trade = catalogue.trade_capacity().unwrap();
    let boats = catalogue
        .mode(Building::Port, trade, "personal_boats")
        .expect("a port can be worked with personal boats");
    assert!(boats.requires.is_none());
    assert!(boats.inputs.is_empty(), "no ships to buy");
    assert_eq!(boats.limit, Some(5));
    // Less than a wooden merchantman carries, so they are for the small.
    let wooden = catalogue
        .mode(Building::Port, trade, "wooden_merchantmen")
        .unwrap();
    assert!(boats.output < wooden.output + 1.0);
    let operation =
        moc_core::market::unit_operation(&catalogue, Building::Port, trade, "personal_boats")
            .unwrap();
    assert!(operation.inputs.is_empty(), "{:?}", operation.inputs);
    let ships = inputs_of(
        &catalogue,
        Building::Port,
        "trade_capacity",
        "wooden_merchantmen",
    );
    assert!(takes(&ships, "wooden_ship") > 0.0);
}

#[test]
fn personal_boat_ports_make_capacity_with_no_yard_at_all() {
    let catalogue = catalogue();
    let mut ledger = moc_core::IndustryLedger::default();
    let pools = Pools {
        harbour: 50,
        ..Pools::default()
    };
    ledger.build(plot(1), Building::Port, 3, pools).unwrap();
    ledger.assign(
        plot(1),
        Building::Port,
        catalogue.trade_capacity().unwrap(),
        3,
    );
    ledger.set_mode(
        plot(1),
        Building::Port,
        catalogue.trade_capacity().unwrap(),
        Some("personal_boats"),
    );
    let operations =
        moc_core::market::operations(&ledger, CountryTag::new("USA").unwrap(), &catalogue);
    let market = run(&catalogue, &operations);
    // No ships anywhere, and capacity all the same.
    assert!(
        market.trade_capacity_in(1) > 0.0,
        "{:?}",
        market.trade_capacity().collect::<Vec<_>>()
    );
}

#[test]
fn counting_the_buildings_worked_a_way_looks_at_every_group() {
    let catalogue = catalogue();
    let trade = catalogue.trade_capacity().unwrap();
    let mut ledger = moc_core::IndustryLedger::default();
    let pools = Pools {
        harbour: 50,
        ..Pools::default()
    };
    ledger.build(plot(1), Building::Port, 4, pools).unwrap();
    ledger.assign(plot(1), Building::Port, trade, 4);
    assert_eq!(
        ledger.count_with_mode(plot(1), Building::Port, "personal_boats"),
        0
    );
    ledger.set_mode(plot(1), Building::Port, trade, Some("personal_boats"));
    assert_eq!(
        ledger.count_with_mode(plot(1), Building::Port, "personal_boats"),
        4
    );
}
