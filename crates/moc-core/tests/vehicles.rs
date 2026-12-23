//! Parts Works, Vehicle Plants and horses.

use moc_core::{Building, Catalogue, CountryTag, GoodId, IndustryLedger, Operation, Plot};

fn catalogue() -> Catalogue {
    let assets = std::path::Path::new("../../assets");
    Catalogue::load_expanded(assets).expect("the shipped catalogue must load")
}

fn id(catalogue: &Catalogue, key: &str) -> GoodId {
    catalogue.id_of(key).unwrap_or_else(|| panic!("no {key}"))
}

const VEHICLES: [&str; 10] = [
    "motorcycle",
    "electric_motorcycle",
    "car",
    "electric_car",
    "suv",
    "electric_suv",
    "pickup_truck",
    "electric_pickup",
    "semi_truck",
    "electric_semi",
];

const PARTS: [&str; 6] = [
    "motorcycle_engine",
    "car_engine",
    "semi_engine",
    "tyres",
    "car_battery",
    "ev_battery",
];

/// One building on a plot, set to `good` and worked the way `mode` says (or the plain way).
fn one(catalogue: &Catalogue, building: Building, good: &str, mode: Option<&str>) -> Operation {
    let plot = Plot {
        state: 1,
        province: 4,
        owner: CountryTag::new("USA").unwrap(),
    };
    let mut ledger = IndustryLedger::default();
    let good = id(catalogue, good);
    ledger.place(plot, building, 1);
    ledger.assign(plot, building, good, 1);
    if mode.is_some() {
        assert!(ledger.set_mode(plot, building, good, mode));
    }
    let operations = moc_core::market::operations(&ledger, plot.owner, catalogue);
    assert_eq!(operations.len(), 1);
    operations.into_iter().next().unwrap()
}

fn amount(lines: &[(GoodId, f32)], good: GoodId) -> f32 {
    lines
        .iter()
        .filter(|(line, _)| *line == good)
        .map(|(_, amount)| *amount)
        .sum()
}

#[test]
fn each_vehicle_is_put_together_from_parts_and_materials() {
    let catalogue = catalogue();
    for vehicle in VEHICLES {
        let recipe = catalogue
            .recipe_for(Building::VehiclePlant, id(&catalogue, vehicle))
            .unwrap_or_else(|| panic!("no recipe for {vehicle}"));
        let inputs: Vec<GoodId> = std::iter::once(recipe.input)
            .chain(recipe.also.iter().map(|(good, _)| *good))
            .collect();
        assert!(inputs.contains(&id(&catalogue, "tyres")), "{vehicle}");
        assert!(inputs.contains(&id(&catalogue, "steel")), "{vehicle}");
        let battery = if vehicle.starts_with("electric_") {
            "ev_battery"
        } else {
            "car_battery"
        };
        assert!(inputs.contains(&id(&catalogue, battery)), "{vehicle}");
        // An operation asks for every one of them.
        let operation = one(&catalogue, Building::VehiclePlant, vehicle, None);
        for good in inputs {
            assert!(amount(&operation.inputs, good) > 0.0, "{vehicle}");
        }
        assert!(amount(&operation.outputs, id(&catalogue, vehicle)) > 0.0);
    }
    for part in PARTS {
        assert!(
            catalogue
                .recipe_for(Building::PartsWorks, id(&catalogue, part))
                .is_some(),
            "{part}"
        );
    }
    // Pickups run on car engines, and semi-trucks on their own.
    let engine = |vehicle: &str| {
        catalogue
            .recipe_for(Building::VehiclePlant, id(&catalogue, vehicle))
            .unwrap()
            .input
    };
    assert_eq!(engine("pickup_truck"), id(&catalogue, "car_engine"));
    assert_eq!(engine("semi_truck"), id(&catalogue, "semi_engine"));
}

#[test]
fn an_assembly_line_makes_more_vehicles_and_takes_more_parts() {
    let catalogue = catalogue();
    let hand = one(&catalogue, Building::VehiclePlant, "car", None);
    let line = one(
        &catalogue,
        Building::VehiclePlant,
        "car",
        Some("moving_line"),
    );
    let car = id(&catalogue, "car");
    let engine = id(&catalogue, "car_engine");
    assert!(amount(&line.outputs, car) > 2.0 * amount(&hand.outputs, car));
    assert!(amount(&line.inputs, engine) > 2.0 * amount(&hand.inputs, engine));
    assert!(line.jobs_scale < hand.jobs_scale);
}

#[test]
fn a_kind_of_engine_is_a_way_of_working_of_car_engines_alone() {
    let catalogue = catalogue();
    let offered = |good: &str| -> Vec<String> {
        catalogue
            .modes_for(Building::PartsWorks, id(&catalogue, good))
            .iter()
            .map(|mode| mode.key.clone())
            .collect()
    };
    assert!(offered("car_engine").contains(&"diesel_engines".to_owned()));
    assert!(offered("car_engine").contains(&"hybrid_engines".to_owned()));
    assert!(!offered("tyres").contains(&"diesel_engines".to_owned()));
    assert!(offered("tyres").contains(&"radial".to_owned()));
}

#[test]
fn a_herd_of_horses_is_kept_to_work_or_for_meat() {
    let catalogue = catalogue();
    let horses = id(&catalogue, "horses");
    let meat = id(&catalogue, "horse_meat");
    let working = one(&catalogue, Building::Pasture, "horses", None);
    assert!(amount(&working.outputs, horses) > 0.0);
    assert_eq!(amount(&working.outputs, meat), 0.0);
    let butchered = one(&catalogue, Building::Pasture, "horses", Some("meat_horses"));
    assert_eq!(amount(&butchered.outputs, horses), 0.0);
    assert!(amount(&butchered.outputs, meat) > 0.0);
    // Only horses are kept this way.
    assert!(
        catalogue
            .modes_for(Building::Pasture, id(&catalogue, "cattle"))
            .is_empty()
    );
}

#[test]
fn horses_and_vehicles_are_bought_and_the_old_order_amish_keep_to_the_horse() {
    let catalogue = catalogue();
    let wanted = |key: &str, good: &str| {
        catalogue
            .needs()
            .iter()
            .find(|need| need.key == key)
            .unwrap_or_else(|| panic!("no {key}"))
            .goods
            .contains(&id(&catalogue, good))
    };
    for good in ["horses", "motorcycle", "electric_motorcycle"] {
        assert!(wanted("riding", good), "{good}");
    }
    for good in ["horses", "car", "suv", "pickup_truck", "electric_car"] {
        assert!(wanted("motorcars", good), "{good}");
    }
    // Semi-trucks are bought by freight depots, not by households.
    for need in catalogue.needs() {
        assert!(!need.goods.contains(&id(&catalogue, "semi_truck")));
    }
    for good in ["horses", "semi_truck", "electric_semi"] {
        let good = id(&catalogue, good);
        assert!(
            catalogue
                .recipes()
                .iter()
                .any(|recipe| recipe.building == Building::FreightDepot && recipe.input == good),
            "no depot runs {good:?}"
        );
    }
    let cultures = moc_core::Cultures::load(std::path::Path::new("../../assets")).unwrap();
    let rules = cultures.tastes().rules();
    let taboo = |good: &str| {
        rules
            .iter()
            .any(|rule| rule.good == good && rule.note.contains("Old Order Amish"))
    };
    for vehicle in VEHICLES {
        // Freight is not anybody's own, so semi-trucks are not named.
        assert_eq!(
            taboo(vehicle),
            !vehicle.ends_with("semi") && vehicle != "semi_truck",
            "{vehicle}"
        );
    }
    assert!(!taboo("horses"));
    assert_eq!(cultures.tastes().problems(&catalogue), Vec::<String>::new());
}
