//! What peoples and faiths will not buy, cannot get enough of, and are taken with for a while.

use moc_core::immigration::{Diaspora, MapInput, MigrationMap};
use moc_core::market::Population;
use moc_core::taste::{Group, Kind, Tastes, Trend};
use moc_core::{Appetites, Building, Catalogue, CountryTag, Date, Market, Operation, Plot, Pools};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

/// Writes the three taste files into a fresh folder and reads them.
fn tastes(name: &str, tastes: &str) -> Tastes {
    let directory = std::env::temp_dir().join(format!("moc-tastes-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("religions.csv"),
        "key,name,description\nplain,Plain church,A church.\nkosher,Kashrut,Dietary law.\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("culture_religions.csv"),
        "culture,religion,share\namish,plain,1.0\nhasid,kosher,0.8\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("tastes.csv"),
        format!(
            "kind,scope,group,good,strength,start,rise_weeks,hold_weeks,fall_weeks,note\n{tastes}"
        ),
    )
    .unwrap();
    let loaded = Tastes::load(&directory, &|key| {
        ["amish", "american", "hasid"].contains(&key)
    })
    .unwrap_or_else(|error| panic!("{error}"));
    let _ = std::fs::remove_dir_all(&directory);
    loaded
}

fn load_error(contents: &str) -> String {
    // Tests run side by side in one process, so each gets a folder of its own.
    static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let directory = std::env::temp_dir().join(format!(
        "moc-tastes-bad-{}-{}",
        std::process::id(),
        COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("religions.csv"),
        "key,name,description\nplain,Plain,x\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("tastes.csv"),
        format!(
            "kind,scope,group,good,strength,start,rise_weeks,hold_weeks,fall_weeks,note\n{contents}"
        ),
    )
    .unwrap();
    let error = Tastes::load(&directory, &|key| key == "amish")
        .expect_err("these rows should be refused")
        .to_string();
    let _ = std::fs::remove_dir_all(&directory);
    error
}

/// Three provinces: 0 is American, 1 is half Amish and half American, 2 is Amish; and the Hasidim, who
/// follow the dietary law four in five, live in 3.
fn map() -> MigrationMap {
    let mix = |entries: &[(&str, f32)]| -> Vec<(String, f32)> {
        entries
            .iter()
            .map(|(key, share)| ((*key).to_owned(), *share))
            .collect()
    };
    let input = MapInput {
        neighbours: vec![Vec::new(); 4],
        cultures: vec![
            mix(&[("american", 1.0)]),
            mix(&[("amish", 0.5), ("american", 0.5)]),
            mix(&[("amish", 1.0)]),
            mix(&[("hasid", 1.0)]),
        ],
        languages: vec![mix(&[("english", 1.0)]); 4],
        culture_speech: Vec::new(),
    };
    MigrationMap::build(input, &Diaspora::default(), &[None; 4], &[100; 4])
}

fn today() -> Date {
    Date::ymd(2016, 3, 1)
}

fn appetites(tastes: &Tastes, trends: &[Trend], at: Date, catalogue: &Catalogue) -> Appetites {
    let people: Vec<(u32, f64)> = (0..4).map(|province| (province, 100.0)).collect();
    tastes.appetites(trends, at, &people, &map(), catalogue)
}

fn trend(kind: Kind, group: Group, good: &str, strength: f32) -> Trend {
    Trend {
        kind,
        group,
        good: good.to_owned(),
        strength,
        start: today(),
        rise_weeks: 8,
        hold_weeks: 26,
        fall_weeks: 26,
    }
}

#[test]
fn the_shipped_tastes_load_and_name_goods_households_buy() {
    let cultures = moc_core::Cultures::load(std::path::Path::new("../../assets"))
        .expect("the shipped cultures must load");
    let catalogue = catalogue();
    let tastes = cultures.tastes();
    assert!(!tastes.rules().is_empty());
    assert_eq!(
        tastes.problems(&catalogue),
        Vec::<String>::new(),
        "every taste names a good households buy"
    );
    // The Old Order Amish will not have electricity, and that is the faith's rule, not the people's.
    let amish = tastes
        .rules()
        .iter()
        .find(|rule| rule.good == "electricity")
        .expect("the Amish taboo");
    assert_eq!(amish.kind, Kind::Taboo);
    assert_eq!(amish.group, Group::Religion("old_order_amish".to_owned()));
    assert_eq!(
        tastes.religions_of("amish"),
        [("old_order_amish".to_owned(), 1.0)]
    );
    assert!(tastes.religion("old_order_amish").is_some());
}

#[test]
fn the_files_are_checked() {
    for (row, expect) in [
        ("sulk,culture,amish,wheat,1,,,,,", "not a taste"),
        ("taboo,culture,martian,wheat,,,,,,", "not a culture"),
        ("taboo,religion,nowhere,wheat,,,,,,", "not a religion"),
        ("taboo,nation,amish,wheat,,,,,,", "not a scope"),
        ("taboo,culture,amish,,,,,,,", "needs a good"),
        ("fixation,culture,amish,wheat,,,,,,", "strength"),
        ("fad,everyone,,wheat,2,tomorrow,,,,", "start date"),
    ] {
        let error = load_error(row);
        assert!(error.contains(expect), "`{row}` gave `{error}`");
    }
}

#[test]
fn a_taboo_belongs_to_the_faith_and_reaches_every_province_where_its_followers_live() {
    let catalogue = catalogue();
    let tastes = tastes(
        "taboo",
        "taboo,religion,plain,electricity,,,,,,\ntaboo,religion,kosher,pork,,,,,,\n",
    );
    let appetites = appetites(&tastes, &[], today(), &catalogue);
    assert_eq!(appetites.home_power_refused(0), 0.0);
    assert!(
        (appetites.home_power_refused(1) - 0.5).abs() < 1e-6,
        "half Amish"
    );
    assert_eq!(appetites.home_power_refused(2), 1.0);
    assert_eq!(
        appetites.home_power_refused(3),
        0.0,
        "the other faith's taboo is another good"
    );
}

#[test]
fn a_taboo_takes_its_groups_share_off_what_the_country_buys() {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    // A quarter of the people are Amish: 100 in province 1 and 2 of every 4.
    let tastes = tastes("share", "taboo,culture,amish,wheat,,,,,,\n");
    let appetites = appetites(&tastes, &[], today(), &catalogue);
    // 150 of the 400 are Amish.
    assert!((appetites.scale_of(wheat) - (1.0 - 150.0 / 400.0)).abs() < 1e-5);
    assert_eq!(appetites.craving_of(wheat), 0.0);
    // A good nobody has a taste about is untouched.
    let oats = catalogue.id_of("oats").unwrap();
    assert_eq!(appetites.scale_of(oats), 1.0);
}

#[test]
fn a_fixation_always_buys_more_and_asks_for_servings_on_top() {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    let tastes = tastes("fixation", "fixation,culture,amish,wheat,0.5,,,,,\n");
    let appetites = appetites(&tastes, &[], today(), &catalogue);
    assert!(appetites.scale_of(wheat) > 1.0);
    assert!(appetites.craving_of(wheat) > 0.0);
}

#[test]
fn a_fad_builds_up_and_a_disfavour_cuts_back() {
    let catalogue = catalogue();
    let oil = catalogue.id_of("cooking_oil").unwrap();
    let nothing = tastes("trends", "");
    let fad = trend(Kind::Fad, Group::Everyone, "cooking_oil", 2.0);
    let weeks = |count: i32| {
        appetites(
            &nothing,
            std::slice::from_ref(&fad),
            today().add_days(count * 7),
            &catalogue,
        )
    };
    assert!(weeks(-1).is_empty(), "before it starts there is nothing");
    let early = weeks(2).craving_of(oil);
    let later = weeks(6).craving_of(oil);
    let height = weeks(20).craving_of(oil);
    assert!(
        0.0 < early && early < later && later < height,
        "{early} {later} {height}"
    );
    assert!(weeks(20).scale_of(oil) > 2.0, "triples at its height");
    let fading = weeks(8 + 26 + 13).craving_of(oil);
    assert!(0.0 < fading && fading < height, "half way back down");
    assert!(weeks(70).is_empty(), "it is over");

    // A disfavour buys less and craves nothing.
    let slump = trend(Kind::Disfavour, Group::Everyone, "cooking_oil", 0.6);
    let out = appetites(&nothing, &[slump], today().add_days(20 * 7), &catalogue);
    assert!((out.scale_of(oil) - 0.4).abs() < 1e-5);
    assert_eq!(out.craving_of(oil), 0.0);
}

#[test]
fn a_fad_among_one_people_only_moves_that_peoples_share() {
    let catalogue = catalogue();
    let oil = catalogue.id_of("cooking_oil").unwrap();
    let nothing = tastes("group", "");
    let fad = trend(
        Kind::Fad,
        Group::Culture("amish".to_owned()),
        "cooking_oil",
        1.0,
    );
    let all = appetites(&nothing, &[fad], today().add_days(20 * 7), &catalogue);
    // 150 of 400 are Amish, so the craving is the share of that, per person.
    let serving_share = 150.0 / 400.0;
    let everyone = appetites(
        &nothing,
        &[trend(Kind::Fad, Group::Everyone, "cooking_oil", 1.0)],
        today().add_days(20 * 7),
        &catalogue,
    );
    let ratio = all.craving_of(oil) / everyone.craving_of(oil);
    assert!((ratio - serving_share).abs() < 1e-4, "{ratio}");
}

#[test]
fn goods_households_never_buy_cannot_be_fashionable() {
    let catalogue = catalogue();
    let nothing = tastes("never", "");
    let fad = trend(Kind::Fad, Group::Everyone, "tungsten", 2.0);
    assert!(appetites(&nothing, &[fad], today().add_days(20 * 7), &catalogue).is_empty());
}

// --- In the market ------------------------------------------------------------------------------------

fn run(market: &mut Market, catalogue: &Catalogue, operations: &[Operation], people: u64) {
    for _ in 0..40 {
        market.resolve(operations, people, catalogue, &|_| false, None);
    }
}

fn fields(catalogue: &Catalogue) -> Vec<Operation> {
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
    for key in ["wheat", "potatoes", "cooking_oil"] {
        if let Some(good) = catalogue.id_of(key) {
            ledger.build(plot, Building::Field, 8, pools).unwrap();
            ledger.assign(plot, Building::Field, good, 8);
        }
    }
    moc_core::market::operations(&ledger, owner, catalogue)
}

#[test]
fn a_fad_puts_a_good_on_tables_that_never_had_it() {
    let catalogue = catalogue();
    let oil = catalogue.id_of("cooking_oil").unwrap();
    let operations: Vec<Operation> = fields(&catalogue)
        .into_iter()
        .filter(|operation| operation.product != oil)
        .collect();
    let people = 1_000_000;

    let mut plain = Market::default();
    run(&mut plain, &catalogue, &operations, people);

    let nothing = tastes("market", "");
    let fad = trend(Kind::Fad, Group::Everyone, "cooking_oil", 3.0);
    let mut crazed = Market::default();
    crazed.set_appetites(appetites(
        &nothing,
        &[fad],
        today().add_days(20 * 7),
        &catalogue,
    ));
    run(&mut crazed, &catalogue, &operations, people);

    assert!(
        crazed.quote(oil).demand > plain.quote(oil).demand,
        "a craze for olive oil: {} against {}",
        crazed.quote(oil).demand,
        plain.quote(oil).demand
    );
}

#[test]
fn a_people_that_gives_up_a_food_eats_something_else() {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    let operations = fields(&catalogue);
    let people = 1_000_000;
    let energy = |market: &Market| -> f32 {
        catalogue
            .goods()
            .iter()
            .filter_map(|good| {
                let food = good.food.as_ref()?;
                Some(market.quote(good.id).demand * food.calories)
            })
            .sum()
    };

    let mut plain = Market::default();
    run(&mut plain, &catalogue, &operations, people);

    // Everyone gives up wheat.
    let tastes = tastes("food", "taboo,culture,american,wheat,,,,,,\n");
    let mut abstaining = Market::default();
    let people_map: Vec<(u32, f64)> = vec![(0, 100.0)];
    abstaining.set_appetites(tastes.appetites(&[], today(), &people_map, &map(), &catalogue));
    run(&mut abstaining, &catalogue, &operations, people);

    assert!(
        abstaining.quote(wheat).demand < plain.quote(wheat).demand * 0.05,
        "nobody wants wheat: {} against {}",
        abstaining.quote(wheat).demand,
        plain.quote(wheat).demand
    );
    let (kept, lost) = (energy(&abstaining), energy(&plain));
    assert!(
        kept > lost * 0.8,
        "the energy comes from other foods: {kept} against {lost}"
    );
}

#[test]
fn a_people_with_no_electricity_in_its_homes_lights_them_with_lamps() {
    let catalogue = catalogue();
    let owner = CountryTag::new("USA").unwrap();
    let mut ledger = moc_core::IndustryLedger::default();
    let pools = Pools::default();
    for province in [1, 2] {
        let plot = Plot {
            state: 1,
            province,
            owner,
        };
        ledger
            .build(plot, Building::RenewablePowerPlant, 40, pools)
            .unwrap();
        ledger.assign(
            plot,
            Building::RenewablePowerPlant,
            catalogue.id_of("hydropower").unwrap(),
            40,
        );
    }
    let operations = moc_core::market::operations(&ledger, owner, &catalogue);
    let people = Population::new([(1, 5_000_000), (2, 5_000_000)]);
    let run_with = |appetites: Appetites| {
        let mut market = Market::default();
        for province in [1, 2] {
            market.set_education(province, [0.5, 0.3, 0.15, 0.05], &catalogue);
        }
        market.set_appetites(appetites);
        for _ in 0..40 {
            market.resolve(&operations, people.clone(), &catalogue, &|_| false, None);
        }
        market.lit()
    };

    let free = run_with(Appetites::default());
    assert!(free > 0.6, "most are wired: {free}");

    // Province 2 is wholly Amish: its half of the country is not wired.
    let tastes = tastes("lamps", "taboo,culture,amish,electricity,,,,,,\n");
    let amish_map = {
        let mix = |entries: &[(&str, f32)]| -> Vec<(String, f32)> {
            entries
                .iter()
                .map(|(key, share)| ((*key).to_owned(), *share))
                .collect()
        };
        MigrationMap::build(
            MapInput {
                neighbours: vec![Vec::new(); 3],
                cultures: vec![
                    mix(&[("american", 1.0)]),
                    mix(&[("american", 1.0)]),
                    mix(&[("amish", 1.0)]),
                ],
                languages: vec![mix(&[("english", 1.0)]); 3],
                culture_speech: Vec::new(),
            },
            &Diaspora::default(),
            &[None; 3],
            &[100; 3],
        )
    };
    let refused = tastes.appetites(
        &[],
        today(),
        &[(1, 5_000_000.0), (2, 5_000_000.0)],
        &amish_map,
        &catalogue,
    );
    assert_eq!(refused.home_power_refused(2), 1.0);
    let lit = run_with(refused);
    assert!(
        (lit - free / 2.0).abs() < 0.05,
        "half the country keeps its lamps: lit {lit} against {free}"
    );
}

#[test]
fn fashions_are_saved_with_the_game_and_the_rules_are_not() {
    use moc_core::{GameState, ScenarioId};
    let mut state = GameState::new(ScenarioId::ModernDay2016);
    state
        .start_trend(
            Kind::Fad,
            Group::Culture("amish".to_owned()),
            "olive_oil",
            2.5,
            (4, 10, 12),
        )
        .unwrap();
    state.tastes = tastes("saved", "taboo,culture,amish,wheat,,,,,,\n");
    let text = serde_json::to_string(&state).unwrap();
    let loaded: GameState = serde_json::from_str(&text).unwrap();
    assert_eq!(
        loaded.trends, state.trends,
        "a craze under way survives a save"
    );
    assert!(
        loaded.tastes.rules().is_empty(),
        "the taboos are read from the culture files again, not saved"
    );

    // A save from before there were fashions has none.
    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    value.as_object_mut().unwrap().remove("trends");
    let old: GameState = serde_json::from_value(value).unwrap();
    assert!(old.trends.is_empty());
}

#[test]
fn only_fads_and_disfavours_can_be_started_in_a_game() {
    use moc_core::{GameState, ScenarioId};
    let mut state = GameState::new(ScenarioId::ModernDay2016);
    for kind in [Kind::Taboo, Kind::Fixation] {
        assert!(
            state
                .start_trend(kind, Group::Everyone, "wheat", 1.0, (1, 1, 1))
                .is_err(),
            "{} lasts for good",
            kind.key()
        );
    }
    assert!(
        state
            .start_trend(Kind::Fad, Group::Everyone, "wheat", 0.0, (1, 1, 1))
            .is_err()
    );
    assert!(state.trends.is_empty());
}

// --- Sources of a good --------------------------------------------------------------------------------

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
        let good = catalogue.id_of(key).unwrap();
        ledger
            .build(plot, Building::Pasture, *count, pools)
            .unwrap();
        ledger.assign(plot, Building::Pasture, good, *count);
    }
    moc_core::market::operations(&ledger, owner, catalogue)
}

#[test]
fn a_taboo_can_be_on_one_source_of_a_good() {
    let catalogue = catalogue();
    let tastes = tastes("source", "taboo,religion,plain,meat:pigs,,,,,,\n");
    let rule = &tastes.rules()[0];
    assert_eq!(rule.good, "meat");
    assert_eq!(rule.source.as_deref(), Some("pigs"));
    assert_eq!(tastes.problems(&catalogue), Vec::<String>::new());

    let elsewhere = self::tastes("badsource", "taboo,religion,plain,wheat:pigs,,,,,,\n");
    assert_eq!(
        elsewhere.problems(&catalogue),
        vec!["`pigs` makes no `wheat`".to_owned()]
    );
}

#[test]
fn only_a_taboo_can_name_a_source() {
    let error = load_error("fixation,culture,amish,meat:pigs,1,,,,,");
    assert!(error.contains("only a taboo"), "{error}");
}

#[test]
fn the_people_who_refuse_a_source_are_a_segment_of_the_country() {
    let catalogue = catalogue();
    let meat = catalogue.id_of("meat").unwrap();
    let pigs = catalogue.id_of("pigs").unwrap();
    let tastes = tastes("segment", "taboo,religion,plain,meat:pigs,,,,,,\n");
    let appetites = appetites(&tastes, &[], today(), &catalogue);
    let [segment] = appetites.segments() else {
        panic!("one people refuses the pork: {:?}", appetites.segments());
    };
    assert_eq!(segment.good, meat);
    assert_eq!(segment.refused, vec![pigs]);
    // 150 of the 400 follow the Plain church.
    assert!((segment.share - 150.0 / 400.0).abs() < 1e-5);
    // It does not touch what the country asks for as a whole: meat is still wanted.
    assert_eq!(appetites.scale_of(meat), 1.0);
}

#[test]
fn meat_is_made_of_what_the_pastures_hold_and_sold_at_one_price() {
    let catalogue = catalogue();
    let meat = catalogue.id_of("meat").unwrap();
    let (cattle, pigs) = (
        catalogue.id_of("cattle").unwrap(),
        catalogue.id_of("pigs").unwrap(),
    );
    let operations = pastures(&catalogue, &[("cattle", 4), ("pigs", 4)]);
    let mut market = Market::default();
    run(&mut market, &catalogue, &operations, 1_000_000);

    let made = market.sources_of(meat);
    let from = |source| {
        made.iter()
            .find(|(good, _)| *good == source)
            .map(|(_, amount)| *amount)
    };
    let (beef, pork) = (from(cattle).expect("beef"), from(pigs).expect("pork"));
    assert!(beef > 0.0 && pork > 0.0);
    let total: f32 = made.iter().map(|(_, amount)| amount).sum();
    assert!(
        (total - market.quote(meat).supply).abs() < 1e-3 * total,
        "{total}"
    );
    // What is made of one thing has no sources to list.
    assert!(
        market
            .sources_of(catalogue.id_of("wheat").unwrap())
            .is_empty()
    );
    assert_eq!(
        market.quote(meat).unsold,
        0.0,
        "nobody refuses anything yet"
    );
}

#[test]
fn a_people_that_will_not_take_the_pork_makes_meat_scarcer() {
    let catalogue = catalogue();
    let meat = catalogue.id_of("meat").unwrap();
    // One herd of cattle and a great many pigs: nearly all of the meat is pork.
    let operations = pastures(&catalogue, &[("cattle", 1), ("pigs", 20)]);
    let mut plain = Market::default();
    run(&mut plain, &catalogue, &operations, 1_000_000);

    let tastes = tastes("scarce", "taboo,culture,american,meat:pigs,,,,,,\n");
    let mut refusing = Market::default();
    // Everybody in the country is American, so everybody refuses the pork.
    refusing.set_appetites(tastes.appetites(&[], today(), &[(0, 100.0)], &map(), &catalogue));
    run(&mut refusing, &catalogue, &operations, 1_000_000);

    let (before, after) = (plain.quote(meat), refusing.quote(meat));
    assert!(after.unsold > 0.0, "the pork is left over: {after:?}");
    assert!(
        after.price > before.price,
        "meat they can have is scarcer: {} against {}",
        after.price,
        before.price
    );
}

#[test]
fn a_fixation_or_fad_is_put_first_by_the_people_who_have_it_and_a_taboo_is_not() {
    let catalogue = catalogue();
    let oil = catalogue.id_of("cooking_oil").unwrap();
    // 150 of 400 are Amish.
    let fixed = tastes("first", "fixation,culture,amish,cooking_oil,0.1,,,,,\n");
    let out = appetites(&fixed, &[], today(), &catalogue);
    assert!((out.priority_of(oil) - 150.0 / 400.0).abs() < 1e-4);
    // A fad is put first more and more as it builds; at its height by all who have it.
    let nothing = tastes("trends2", "");
    let fad = trend(Kind::Fad, Group::Everyone, "cooking_oil", 0.5);
    let weeks = |count: i32| {
        appetites(
            &nothing,
            std::slice::from_ref(&fad),
            today().add_days(count * 7),
            &catalogue,
        )
        .priority_of(oil)
    };
    assert!(0.0 < weeks(2) && weeks(2) < weeks(6) && weeks(6) < weeks(20));
    assert!((weeks(20) - 1.0).abs() < 1e-5);
    // Taboos and disfavours put nothing first.
    let taboo = tastes("taboo2", "taboo,culture,amish,cooking_oil,,,,,,\n");
    assert_eq!(
        appetites(&taboo, &[], today(), &catalogue).priority_of(oil),
        0.0
    );
    let slump = trend(Kind::Disfavour, Group::Everyone, "cooking_oil", 0.5);
    assert_eq!(
        appetites(&nothing, &[slump], today().add_days(20 * 7), &catalogue).priority_of(oil),
        0.0
    );
}
