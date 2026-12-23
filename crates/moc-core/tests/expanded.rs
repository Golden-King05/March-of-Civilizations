//! Expanded goods: what a good is made from becomes a good of its own.

use moc_core::taste::{Group, Kind, Tastes, Trend};
use moc_core::{Building, Catalogue, CountryTag, Market, Operation, Plot, Pools};

fn assets() -> &'static std::path::Path {
    std::path::Path::new("../../assets")
}

fn types() -> Catalogue {
    Catalogue::load(assets()).expect("the shipped catalogue must load")
}

fn expanded() -> Catalogue {
    Catalogue::load_expanded(assets()).expect("the expanded catalogue must load")
}

fn id(catalogue: &Catalogue, key: &str) -> moc_core::GoodId {
    catalogue
        .id_of(key)
        .unwrap_or_else(|| panic!("no good `{key}`"))
}

#[test]
fn good_types_is_the_catalogue_as_it_always_was() {
    let catalogue = types();
    assert!(!catalogue.is_expanded());
    assert!(catalogue.id_of("meat").is_some());
    assert!(catalogue.id_of("pork").is_none());
    assert!(!catalogue.is_hidden(id(&catalogue, "meat")));
}

#[test]
fn expanding_adds_goods_after_the_old_ones_so_every_good_keeps_its_place() {
    let (before, after) = (types(), expanded());
    assert!(after.is_expanded());
    assert!(
        after.len() > before.len() + 30,
        "{} against {}",
        after.len(),
        before.len()
    );
    for good in before.goods() {
        assert_eq!(after.id_of(&good.key), Some(good.id), "{} moved", good.key);
    }
    for key in [
        "beef",
        "pork",
        "chicken",
        "venison",
        "turkey",
        "mutton",
        "cows_milk",
        "hen_eggs",
    ] {
        let made = id(&after, key);
        assert!(made.index() >= before.len(), "{key} is new");
    }
}

#[test]
fn meat_is_split_completely_and_hidden() {
    let catalogue = expanded();
    let meat = id(&catalogue, "meat");
    assert!(catalogue.is_hidden(meat));
    let split: Vec<&str> = catalogue
        .split_of(meat)
        .iter()
        .map(|&made| catalogue.get(made).unwrap().key.as_str())
        .collect();
    for key in ["beef", "pork", "chicken", "venison", "turkey"] {
        assert!(split.contains(&key), "{key} in {split:?}");
    }
    // Nothing is left to be plain meat: every source of it went somewhere.
    for good in catalogue.goods() {
        for building in [Building::Pasture, Building::HuntingPost] {
            if good.yield_from(building).is_some() {
                assert!(
                    catalogue
                        .outputs_of(good.id, building)
                        .iter()
                        .all(|output| output.good != meat),
                    "{} still makes plain meat",
                    good.key
                );
            }
        }
    }
}

#[test]
fn what_a_building_makes_follows_its_source() {
    let catalogue = expanded();
    let makes = |source: &str, building| -> Vec<String> {
        catalogue
            .outputs_of(id(&catalogue, source), building)
            .iter()
            .map(|output| catalogue.get(output.good).unwrap().key.clone())
            .collect()
    };
    let pigs = makes("pigs", Building::Pasture);
    assert!(pigs.contains(&"pork".to_owned()), "{pigs:?}");
    assert!(pigs.contains(&"pigskin".to_owned()), "{pigs:?}");
    assert!(!pigs.contains(&"meat".to_owned()));
    let cattle = makes("cattle", Building::Pasture);
    assert!(cattle.contains(&"beef".to_owned()) && cattle.contains(&"cows_milk".to_owned()));
    // Several sources can become one good: deer and elk are both venison.
    assert!(makes("deer", Building::HuntingPost).contains(&"venison".to_owned()));
    assert!(makes("elk", Building::HuntingPost).contains(&"venison".to_owned()));
    // A source with nothing to split makes what it always made.
    assert_eq!(makes("wheat", Building::Field), vec!["wheat".to_owned()]);
}

#[test]
fn what_people_need_and_eat_follows_every_good_a_good_became() {
    let (before, after) = (types(), expanded());
    let meat = id(&after, "meat");
    for need in after.needs() {
        assert!(
            !need.goods.contains(&meat),
            "{} still wants plain meat",
            need.key
        );
    }
    // Clothing wanted leather and furs, and now wants each kind.
    let clothing = after
        .needs()
        .iter()
        .find(|need| need.key == "clothing")
        .unwrap();
    for key in ["cowhide", "sheep_wool", "beaver_pelts"] {
        assert!(
            clothing.goods.contains(&id(&after, key)),
            "clothing wants {key}"
        );
    }
    assert!(!clothing.goods.contains(&id(&after, "leather")));
    // Pork is as nourishing as meat was, and meat is no longer eaten.
    let food = before.get(id(&before, "meat")).unwrap().food.unwrap();
    assert_eq!(after.get(id(&after, "pork")).unwrap().food, Some(food));
    assert_eq!(after.get(id(&after, "beef")).unwrap().food, Some(food));
    assert_eq!(after.get(meat).unwrap().food, None);
}

#[test]
fn a_homestead_sells_the_meat_of_the_animals_kept_where_it_stands() {
    let catalogue = expanded();
    let homestead = catalogue.homestead().expect("homesteads");
    let sells = |key: &str| {
        homestead
            .goods
            .iter()
            .find(|entry| entry.good == id(&catalogue, key))
    };
    assert!(sells("meat").is_none());
    let pork = sells("pork").expect("pork");
    assert_eq!(
        pork.local,
        moc_core::economy::Local::Animal(vec!["pigs".to_owned()])
    );
    assert!(pork.per_worker > 0.0 && pork.weight > 0.0);
    assert!(sells("chicken").is_some() && sells("beef").is_some());
}

// --- In a market ------------------------------------------------------------------------------------

fn pastures(catalogue: &Catalogue, herds: &[(&str, u32)]) -> Vec<Operation> {
    let owner = CountryTag::new("USA").unwrap();
    let mut ledger = moc_core::IndustryLedger::default();
    let pools = Pools {
        productive_land: 1000,
        ..Pools::default()
    };
    let plot = Plot {
        state: 1,
        province: 0,
        owner,
    };
    for (key, count) in herds {
        let good = id(catalogue, key);
        ledger
            .build(plot, Building::Pasture, *count, pools)
            .unwrap();
        ledger.assign(plot, Building::Pasture, good, *count);
    }
    moc_core::market::operations(&ledger, owner, catalogue)
}

#[test]
fn beef_and_pork_have_prices_of_their_own() {
    let catalogue = expanded();
    let (beef, pork) = (id(&catalogue, "beef"), id(&catalogue, "pork"));
    // A great many pigs and one herd of cattle.
    let operations = pastures(&catalogue, &[("cattle", 1), ("pigs", 12)]);
    let mut market = Market::default();
    for _ in 0..60 {
        market.resolve(&operations, 1_000_000u64, &catalogue, &|_| false, None);
    }
    let (beef_quote, pork_quote) = (market.quote(beef), market.quote(pork));
    assert!(beef_quote.supply > 0.0 && pork_quote.supply > 0.0);
    assert!(
        pork_quote.supply > beef_quote.supply,
        "far more pork than beef: {} against {}",
        pork_quote.supply,
        beef_quote.supply
    );
    assert!(
        beef_quote.price > pork_quote.price,
        "the scarcer meat is the dearer: beef {} pork {}",
        beef_quote.price,
        pork_quote.price
    );
    // And the plain meat is not part of it.
    assert_eq!(market.quote(id(&catalogue, "meat")).supply, 0.0);
}

// --- Tastes ------------------------------------------------------------------------------------------

fn tastes(rows: &str) -> Tastes {
    static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let directory = std::env::temp_dir().join(format!(
        "moc-expanded-tastes-{}-{}",
        std::process::id(),
        COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("tastes.csv"),
        format!(
            "kind,scope,group,good,strength,start,rise_weeks,hold_weeks,fall_weeks,note\n{rows}"
        ),
    )
    .unwrap();
    let tastes = Tastes::load(&directory, &|key| key == "amish").unwrap();
    let _ = std::fs::remove_dir_all(&directory);
    tastes
}

#[test]
fn a_taboo_on_the_pork_in_meat_is_a_taboo_on_pork_when_pork_is_a_good() {
    use moc_core::immigration::{Diaspora, MapInput, MigrationMap};
    let mix = |key: &str| vec![(key.to_owned(), 1.0_f32)];
    let map = MigrationMap::build(
        MapInput {
            neighbours: vec![Vec::new()],
            cultures: vec![mix("amish")],
            languages: vec![mix("english")],
            culture_speech: Vec::new(),
        },
        &Diaspora::default(),
        &[None],
        &[100],
    );
    let tastes = tastes("taboo,culture,amish,meat:pigs,,,,,,\n");
    let today = moc_core::Date::ymd(2016, 3, 1);
    let people = [(0, 100.0)];

    // Good types: one segment of the people who will not take the pork in the meat.
    let plain = types();
    let a = tastes.appetites(&[], today, &people, &map, &plain);
    assert_eq!(a.segments().len(), 1);
    assert_eq!(a.scale_of(id(&plain, "meat")), 1.0);

    // Expanded goods: they simply will not buy pork.
    let wide = expanded();
    let b = tastes.appetites(&[], today, &people, &map, &wide);
    assert!(b.segments().is_empty());
    assert_eq!(b.scale_of(id(&wide, "pork")), 0.0);
    assert_eq!(b.scale_of(id(&wide, "beef")), 1.0);

    // And the shipped tastes are still valid against both catalogues.
    let cultures = moc_core::Cultures::load(assets()).unwrap();
    assert_eq!(cultures.tastes().problems(&plain), Vec::<String>::new());
    assert_eq!(cultures.tastes().problems(&wide), Vec::<String>::new());
}

#[test]
fn a_fad_for_a_type_of_meat_is_a_fad_for_that_good() {
    let wide = expanded();
    let venison = id(&wide, "venison");
    let tastes = tastes("");
    let fad = Trend {
        kind: Kind::Fad,
        group: Group::Everyone,
        good: "venison".to_owned(),
        strength: 2.0,
        start: moc_core::Date::ymd(2016, 3, 1),
        rise_weeks: 4,
        hold_weeks: 20,
        fall_weeks: 20,
    };
    use moc_core::immigration::{Diaspora, MapInput, MigrationMap};
    let map = MigrationMap::build(
        MapInput {
            neighbours: vec![Vec::new()],
            cultures: vec![vec![("amish".to_owned(), 1.0)]],
            languages: vec![vec![("english".to_owned(), 1.0)]],
            culture_speech: Vec::new(),
        },
        &Diaspora::default(),
        &[None],
        &[100],
    );
    let a = tastes.appetites(
        &[fad],
        moc_core::Date::ymd(2016, 3, 1).add_days(7 * 10),
        &[(0, 100.0)],
        &map,
        &wide,
    );
    assert!(a.craving_of(venison) > 0.0, "venison is the craze");
    assert_eq!(a.craving_of(id(&wide, "beef")), 0.0);
}

fn keys(catalogue: &Catalogue, goods: &[moc_core::GoodId]) -> Vec<String> {
    goods
        .iter()
        .map(|&good| catalogue.get(good).unwrap().key.clone())
        .collect()
}

#[test]
fn good_types_has_one_cooking_oil_and_the_kinds_are_only_what_a_press_is_set_to() {
    let catalogue = types();
    let cooking = id(&catalogue, "cooking_oil");
    assert!(!catalogue.is_hidden(cooking));
    assert!(catalogue.get(cooking).unwrap().food.is_some());
    for kind in [
        "olive_oil",
        "palm_oil",
        "coconut_oil",
        "sunflower_oil",
        "soybean_oil",
    ] {
        let good = id(&catalogue, kind);
        assert!(catalogue.is_hidden(good), "{kind} is hidden");
        assert!(
            catalogue.get(good).unwrap().food.is_none(),
            "{kind} is not food"
        );
        // A press set to it makes cooking oil.
        let made = catalogue.outputs_of(good, Building::OilPress);
        assert_eq!(made.len(), 1, "{kind}");
        assert_eq!(made[0].good, cooking, "{kind}");
        assert!(catalogue.recipe_for(Building::OilPress, good).is_some());
    }
    // Linseed oil is paint, not a cooking oil.
    let linseed = id(&catalogue, "linseed_oil");
    assert!(!catalogue.is_hidden(linseed));
    // Lamps burn cooking oil, and not its kinds.
    let lighting = catalogue
        .needs()
        .iter()
        .find(|need| need.key == "lighting")
        .expect("a lighting need");
    assert!(lighting.goods.contains(&cooking));
    assert!(!lighting.goods.contains(&id(&catalogue, "palm_oil")));
}

#[test]
fn expanded_goods_split_cooking_oil_back_into_the_oils() {
    let catalogue = expanded();
    let cooking = id(&catalogue, "cooking_oil");
    assert!(catalogue.is_hidden(cooking));
    let split = keys(&catalogue, catalogue.split_of(cooking));
    for kind in [
        "olive_oil",
        "palm_oil",
        "coconut_oil",
        "sunflower_oil",
        "soybean_oil",
    ] {
        assert!(split.contains(&kind.to_owned()), "{kind} in {split:?}");
        let good = id(&catalogue, kind);
        assert!(!catalogue.is_hidden(good), "{kind} is sold again");
        assert!(
            catalogue.get(good).unwrap().food.is_some(),
            "{kind} is food"
        );
        // A press set to olive oil makes olive oil.
        assert_eq!(catalogue.outputs_of(good, Building::OilPress)[0].good, good);
        // Everyone who wanted cooking oil wants it.
        let lighting = catalogue
            .needs()
            .iter()
            .find(|need| need.key == "lighting")
            .unwrap();
        assert!(lighting.goods.contains(&good), "{kind} lights lamps");
    }
    assert!(catalogue.get(cooking).unwrap().food.is_none());
}

#[test]
fn tallow_ivory_and_horn_are_one_good_each_until_expanded() {
    let catalogue = types();
    for key in ["tallow", "ivory", "horn"] {
        let good = id(&catalogue, key);
        assert!(!catalogue.is_hidden(good), "{key}");
    }
    for key in ["lard", "elephant_ivory", "antler", "duck_fat"] {
        assert!(catalogue.id_of(key).is_none(), "{key} exists in good types");
    }
    // Ducks and geese give fat, so there is something to split.
    let tallow = id(&catalogue, "tallow");
    assert!(catalogue.yields(id(&catalogue, "ducks"), tallow));
    assert!(catalogue.yields(id(&catalogue, "geese"), tallow));
}

#[test]
fn expanded_goods_split_tallow_ivory_and_horn_by_the_animal() {
    let catalogue = expanded();
    for (product, parts) in [
        (
            "tallow",
            &[
                "beef_tallow",
                "mutton_tallow",
                "lard",
                "bear_grease",
                "duck_fat",
                "goose_fat",
            ][..],
        ),
        (
            "ivory",
            &["elephant_ivory", "hippo_ivory", "walrus_ivory"][..],
        ),
        (
            "horn",
            &["cattle_horn", "antler", "antelope_horn", "rhino_horn"][..],
        ),
    ] {
        let good = id(&catalogue, product);
        assert!(catalogue.is_hidden(good), "{product} is split completely");
        let split = keys(&catalogue, catalogue.split_of(good));
        for part in parts {
            assert!(split.contains(&(*part).to_owned()), "{part} in {split:?}");
        }
    }
    // Which animal makes which.
    for (animal, product, made) in [
        ("cattle", "tallow", "beef_tallow"),
        ("pigs", "tallow", "lard"),
        ("ducks", "tallow", "duck_fat"),
        ("elephants", "ivory", "elephant_ivory"),
        ("walruses", "ivory", "walrus_ivory"),
        ("deer", "horn", "antler"),
        ("elk", "horn", "antler"),
        ("rhinoceros", "horn", "rhino_horn"),
    ] {
        assert_eq!(
            catalogue.expansion_of(id(&catalogue, product), id(&catalogue, animal)),
            Some(id(&catalogue, made)),
            "{animal} {product}"
        );
    }
    // Tallow is still fat to a body and a lamp: every kind of it is.
    let lard = id(&catalogue, "lard");
    assert!(catalogue.get(lard).unwrap().food.is_some());
    let lighting = catalogue
        .needs()
        .iter()
        .find(|need| need.key == "lighting")
        .unwrap();
    assert!(lighting.goods.contains(&id(&catalogue, "goose_fat")));
    // Whale oil is whale oil whatever it came from.
    assert!(!catalogue.is_hidden(id(&catalogue, "whale_oil")));
}

#[test]
fn the_oil_in_cooking_oil_is_remembered_by_what_the_press_was_set_to() {
    let catalogue = types();
    let owner = CountryTag::new("USA").unwrap();
    let mut ledger = moc_core::IndustryLedger::default();
    let pools = Pools {
        productive_land: 1000,
        ..Pools::default()
    };
    let plot = Plot {
        state: 1,
        province: 0,
        owner,
    };
    for kind in ["olive_oil", "palm_oil"] {
        ledger.build(plot, Building::OilPress, 3, pools).unwrap();
        ledger.assign(plot, Building::OilPress, id(&catalogue, kind), 3);
    }
    let operations = moc_core::market::operations(&ledger, owner, &catalogue);
    let mut market = Market::default();
    market.resolve(&operations, 1_000_000u64, &catalogue, &|_| false, None);
    let cooking = id(&catalogue, "cooking_oil");
    assert!(market.quote(cooking).supply > 0.0);
    let from: Vec<String> = market
        .sources_of(cooking)
        .iter()
        .map(|(source, _)| catalogue.get(*source).unwrap().key.clone())
        .collect();
    assert!(from.contains(&"olive_oil".to_owned()), "{from:?}");
    assert!(from.contains(&"palm_oil".to_owned()), "{from:?}");
    // Nothing is sold under the name of the kind.
    assert_eq!(market.quote(id(&catalogue, "olive_oil")).supply, 0.0);
}

#[test]
fn a_fixation_on_olive_oil_is_on_cooking_oil_until_goods_are_expanded() {
    use moc_core::immigration::{Diaspora, MapInput, MigrationMap};
    let mix = |key: &str| vec![(key.to_owned(), 1.0_f32)];
    let map = MigrationMap::build(
        MapInput {
            neighbours: vec![Vec::new()],
            cultures: vec![mix("amish")],
            languages: vec![mix("english")],
            culture_speech: Vec::new(),
        },
        &Diaspora::default(),
        &[None],
        &[100],
    );
    let tastes = tastes("fixation,culture,amish,olive_oil,0.3,,,,,\n");
    let today = moc_core::Date::ymd(2016, 3, 1);
    let people = [(0, 100.0)];

    let plain = types();
    let a = tastes.appetites(&[], today, &people, &map, &plain);
    assert_eq!(a.priority_of(id(&plain, "cooking_oil")), 1.0);

    let wide = expanded();
    let b = tastes.appetites(&[], today, &people, &map, &wide);
    assert_eq!(b.priority_of(id(&wide, "olive_oil")), 1.0);
    assert_eq!(b.priority_of(id(&wide, "palm_oil")), 0.0);
    assert_eq!(b.priority_of(id(&wide, "cooking_oil")), 0.0);
}

/// A country of 100,000 with these works standing, run for half a year.
fn year_of(catalogue: &Catalogue, works: &[(Building, &str, u32)]) -> Market {
    let owner = CountryTag::new("USA").unwrap();
    let mut ledger = moc_core::IndustryLedger::default();
    let plot = Plot {
        state: 1,
        province: 1,
        owner,
    };
    for &(building, good, count) in works {
        ledger.place(plot, building, count);
        ledger.assign(plot, building, id(catalogue, good), count);
    }
    let operations: Vec<Operation> = moc_core::market::operations(&ledger, owner, catalogue);
    let mut market = Market::default();
    market.set_education(1, [0.5, 0.3, 0.15, 0.05], catalogue);
    let people = moc_core::market::Population::new([(1, 100_000)]);
    for _ in 0..26 {
        market.resolve(&operations, people.clone(), catalogue, &|_| true, None);
    }
    market
}

#[test]
fn a_factory_takes_any_kind_of_what_it_is_made_from() {
    let catalogue = expanded();
    let works = [
        (Building::Pasture, "sheep", 40),
        (Building::SpinningMill, "wool_yarn", 1),
        // A weaver to buy the yarn, and households to buy the cloth.
        (Building::TextileMill, "wool_cloth", 1),
    ];
    let market = year_of(&catalogue, &works);
    // Plain wool is no longer sold, so the mill must be fed on the kinds of wool there are.
    let wool = market.input_quote(id(&catalogue, "wool"));
    assert!(wool.supply > 0.0 && wool.demand > 0.0, "{wool:?}");
    assert!(
        market.quote(id(&catalogue, "wool_yarn")).supply > 0.0,
        "{:?}",
        market.quote(id(&catalogue, "wool_yarn"))
    );
}
