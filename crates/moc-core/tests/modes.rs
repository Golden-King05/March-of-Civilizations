//! Ways of working a building: more, new, or fewer.

use moc_core::market::NATIONAL;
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

fn plot() -> Plot {
    Plot {
        state: 1,
        province: 4,
        owner: owner(),
    }
}

/// Two mineshafts set to `good`, worked the way `mode` says (or the plain way).
fn shafts(catalogue: &Catalogue, good: &str, mode: Option<&str>) -> Operation {
    let mut ledger = moc_core::IndustryLedger::default();
    let pools = Pools {
        mineshaft: 100,
        ..Pools::default()
    };
    ledger.build(plot(), Building::Mineshaft, 2, pools).unwrap();
    ledger.assign(plot(), Building::Mineshaft, id(catalogue, good), 2);
    if mode.is_some() {
        assert!(ledger.set_mode(plot(), Building::Mineshaft, id(catalogue, good), mode));
    }
    let operations = moc_core::market::operations(&ledger, owner(), catalogue);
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

/// The first way of each choice of each building: its plain way, which changes nothing and so is not an upgrade.
fn plain_ways(catalogue: &Catalogue) -> Vec<String> {
    let mut seen: Vec<(Building, String)> = Vec::new();
    let mut keys = Vec::new();
    for mode in catalogue.modes().iter() {
        let at = (mode.building, mode.axis.clone());
        if !seen.contains(&at) {
            seen.push(at);
            keys.push(mode.key.clone());
        }
    }
    keys
}

#[test]
fn every_building_with_ways_of_working_starts_with_the_plain_one() {
    let catalogue = catalogue();
    let tree = moc_core::TechTree::load(std::path::Path::new("../../assets")).unwrap();
    let mut buildings: Vec<Building> = catalogue.modes().iter().map(|mode| mode.building).collect();
    buildings.dedup();
    assert!(buildings.contains(&Building::Mineshaft));
    assert!(buildings.contains(&Building::SurfaceMine));
    for building in buildings {
        // Each choice a building has starts with a plain way of its own.
        let mut axes: Vec<&str> = Vec::new();
        for first in catalogue
            .modes()
            .iter()
            .filter(|mode| mode.building == building)
        {
            if axes.contains(&first.axis.as_str()) {
                continue;
            }
            axes.push(first.axis.as_str());
            // It is for every good (or the whole choice is one good's), needs nothing and changes nothing.
            if first.good.is_some() {
                assert!(
                    catalogue
                        .modes()
                        .iter()
                        .filter(|mode| mode.building == building && mode.axis == first.axis)
                        .all(|mode| mode.good == first.good),
                    "{building:?}"
                );
            }
            assert!(first.drops.is_empty());
            assert!(first.requires.is_none());
            assert_eq!((first.output, first.jobs), (1.0, 1.0));
            // The ships a fishery or a port wears out are the one thing a plain way may use.
            assert!(first.outputs.is_empty());
            assert!(first.inputs.is_empty() || first.axis == "vessel");
            assert_eq!(first.renewal, 0.0);
            if first.inputs.is_empty() {
                assert_eq!(first.summary(&catalogue), "the plain way");
            }
        }
    }
    // Every upgrade waits on a technology that is in the tree.
    for mode in catalogue.modes().iter() {
        if let Some(key) = &mode.requires {
            assert!(
                tree.by_key(key).is_some(),
                "{}: no technology `{key}`",
                mode.key
            );
        }
    }
    // Upgrades past the plain way all wait on something.
    assert!(
        catalogue
            .modes()
            .iter()
            .filter(|mode| !plain_ways(&catalogue).contains(&mode.key))
            // The plain way of each choice needs nothing, and so do the ways of harvesting a
            // stock that grows back: replanting is no invention.
            .filter(|mode| mode.axis != "harvest" && mode.key != "hand_tools")
            // Nor is the fuel a smelter burns: cordwood is what there was before coal.
            .filter(|mode| mode.fuel.is_none() && mode.key != "usual_fuel")
            // Nor is keeping horses for meat instead of for work.
            .filter(|mode| mode.axis != "herd")
            .filter(|mode| mode.key != "wooden_boats" && mode.key != "wooden_merchantmen")
            // Personal boats are what a small place has before it has ships; they are limited instead.
            .filter(|mode| mode.limit.is_none())
            .all(|mode| mode.requires.is_some())
    );
}

#[test]
fn the_ladder_does_more_makes_new_things_or_needs_fewer_people() {
    let catalogue = catalogue();
    let mut more = 0;
    let mut new = 0;
    let mut fewer = 0;
    for mode in catalogue
        .modes()
        .iter()
        // The ways of harvesting a forest or a herd take less, on purpose, and are not a
        // ladder: they are what decides whether it is still there.
        .filter(|mode| mode.axis != "harvest")
        // A fuel is a choice, not an upgrade: it changes what is burned and nothing else.
        .filter(|mode| mode.axis != "fuel")
        // Which ships are used up is the same: the plain way is the wooden ship.
        .filter(|mode| mode.axis != "vessel")
        // And what a herd of horses is kept for.
        .filter(|mode| mode.axis != "herd")
        .skip(1)
    {
        more += usize::from(mode.output > 1.0);
        new += usize::from(!mode.outputs.is_empty());
        fewer += usize::from(mode.jobs < 1.0);
        // Nothing is an upgrade that does none of the three.
        assert!(
            mode.output > 1.0
                || !mode.outputs.is_empty()
                || mode.jobs < 1.0
                || plain_ways(&catalogue).contains(&mode.key),
            "{} does nothing",
            mode.key
        );
    }
    assert!(
        more >= 3 && new >= 1 && fewer >= 3,
        "{more} more, {new} new, {fewer} fewer"
    );
    // And the mineshaft has a real ladder: the plain way and several better ones.
    let coal = id(&catalogue, "coal");
    let keys: Vec<&str> = catalogue
        .modes_for(Building::Mineshaft, coal)
        .iter()
        .map(|mode| mode.key.as_str())
        .collect();
    assert_eq!(keys[0], "hand_carrying");
    assert!(keys.len() >= 4, "{keys:?}");
}

#[test]
fn a_way_of_working_that_is_for_one_good_is_offered_for_that_good_alone() {
    let catalogue = catalogue();
    let offered = |building, good: &str| -> Vec<String> {
        catalogue
            .modes_for(building, id(&catalogue, good))
            .iter()
            .map(|mode| mode.key.clone())
            .collect()
    };
    assert!(offered(Building::Mineshaft, "coal").contains(&"gas_drainage".to_owned()));
    assert!(!offered(Building::Mineshaft, "iron").contains(&"gas_drainage".to_owned()));
    assert!(offered(Building::SurfaceMine, "uranium").contains(&"in_situ_leaching".to_owned()));
    assert!(!offered(Building::SurfaceMine, "coal").contains(&"in_situ_leaching".to_owned()));
    // And a building with no ways listed has only the plain, nothing.
    assert!(
        catalogue
            .default_mode(Building::School, id(&catalogue, "high_school_education"))
            .is_none()
    );
}

#[test]
fn the_plain_way_changes_nothing() {
    let catalogue = catalogue();
    let plain = shafts(&catalogue, "coal", None);
    let named = shafts(&catalogue, "coal", Some("hand_carrying"));
    assert_eq!(plain, named);
    assert_eq!(plain.jobs_scale, 1.0);
    assert!(plain.inputs.is_empty());
    // Two shafts of coal, a unit each (the shaft is the coal's best method).
    assert!((amount(&plain.outputs, id(&catalogue, "coal")) - 2.0).abs() < 1e-3);
}

#[test]
fn carts_get_more_out_of_the_ground_and_cost_iron() {
    let catalogue = catalogue();
    let coal = id(&catalogue, "coal");
    let iron = id(&catalogue, "iron");
    let plain = shafts(&catalogue, "coal", None);
    let carts = shafts(&catalogue, "coal", Some("mine_carts"));
    let ratio = amount(&carts.outputs, coal) / amount(&plain.outputs, coal);
    assert!((ratio - 1.4).abs() < 1e-3, "{ratio}");
    // Fed with iron for as long as it works that way: 0.3 each of a good worth the usual 10, two of them, and so
    // less of iron, which is worth more.
    let dear = catalogue.base_value(iron) / 10.0;
    assert!(dear > 1.0);
    assert!((amount(&carts.inputs, iron) - 0.6 / dear).abs() < 1e-3);
    assert_eq!(carts.jobs_scale, 1.0);
}

#[test]
fn some_ways_make_something_else_alongside() {
    let catalogue = catalogue();
    let plain = shafts(&catalogue, "coal", None);
    let drained = shafts(&catalogue, "coal", Some("gas_drainage"));
    let gas = id(&catalogue, "natural_gas");
    assert_eq!(amount(&plain.outputs, gas), 0.0);
    assert!((amount(&drained.outputs, gas) - 0.5).abs() < 1e-3);
    // And the coal itself is still coming up.
    assert!(
        amount(&drained.outputs, id(&catalogue, "coal"))
            > amount(&plain.outputs, id(&catalogue, "coal"))
    );
}

#[test]
fn some_ways_need_fewer_people_for_the_same_work() {
    let catalogue = catalogue();
    let plain = shafts(&catalogue, "iron", None);
    let electric = shafts(&catalogue, "iron", Some("electric_haulage"));
    assert!((electric.jobs_scale - 0.6).abs() < 1e-6);
    // Hand-built workplaces with nothing to buy or sell, so that the only thing that
    // differs is how many people the jobs call for.
    let bare = |scale: f32| Operation {
        outputs: vec![(id(&catalogue, "iron"), 10.0)],
        inputs: Vec::new(),
        jobs_scale: scale,
        ..plain.clone()
    };
    let hired = |scale: f32| {
        let mut market = Market::default();
        market.set_education(NATIONAL, [0.5, 0.3, 0.15, 0.05], &catalogue);
        for _ in 0..60 {
            market.resolve(&[bare(scale)], 5_000_000u64, &catalogue, &|_| false, None);
        }
        market
            .staffing()
            .iter()
            .filter(|record| record.building == Building::Mineshaft)
            .map(|record| record.workers)
            .sum::<f64>()
    };
    let (plain_workers, electric_workers) = (hired(1.0), hired(electric.jobs_scale));
    let jobs = f64::from(catalogue.jobs(Building::Mineshaft)) * 2.0;
    assert!((plain_workers - jobs).abs() < 1.0, "{plain_workers}");
    assert!(
        (electric_workers - jobs * 0.6).abs() < 1.0,
        "{electric_workers}"
    );
}

#[test]
fn a_mode_applies_to_one_thing_a_building_is_set_to_and_not_another() {
    let catalogue = catalogue();
    let mut ledger = moc_core::IndustryLedger::default();
    let pools = Pools {
        mineshaft: 100,
        ..Pools::default()
    };
    ledger.build(plot(), Building::Mineshaft, 4, pools).unwrap();
    ledger.assign(plot(), Building::Mineshaft, id(&catalogue, "coal"), 2);
    ledger.assign(plot(), Building::Mineshaft, id(&catalogue, "iron"), 2);
    let (coal, iron) = (id(&catalogue, "coal"), id(&catalogue, "iron"));
    assert!(ledger.set_mode(plot(), Building::Mineshaft, coal, Some("mine_carts")));
    assert_eq!(
        ledger.mode(plot(), Building::Mineshaft, coal),
        Some("mine_carts")
    );
    assert_eq!(ledger.mode(plot(), Building::Mineshaft, iron), None);
    let operations = moc_core::market::operations(&ledger, owner(), &catalogue);
    let coal_op = operations.iter().find(|op| op.product == coal).unwrap();
    let iron_op = operations.iter().find(|op| op.product == iron).unwrap();
    assert!(!coal_op.inputs.is_empty() && iron_op.inputs.is_empty());
    // There has to be something set to it to work.
    assert!(!ledger.set_mode(
        plot(),
        Building::Mineshaft,
        id(&catalogue, "gold"),
        Some("mine_carts")
    ));
    // And putting the buildings back to idle forgets how they were worked.
    ledger.unassign(plot(), Building::Mineshaft, coal, 2);
    assert_eq!(ledger.mode(plot(), Building::Mineshaft, coal), None);
}
