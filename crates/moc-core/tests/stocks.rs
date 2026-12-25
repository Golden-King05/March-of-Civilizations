//! Forests and game: stocks that grow back, and can be used up.
//!
//! A lumber camp fells wood from standing forest and a hunting post takes game from the
//! wild. Each province keeps how much of either is left. What a building takes is decided
//! by how it is worked (the tool it fells with, the way it harvests), and the stock grows
//! back at a rate of its own, so whether it lasts is a matter of how hard it is worked.

use moc_core::economy::Resource;
use moc_core::stock::StockLedger;
use moc_core::{Building, Catalogue, CountryTag, GoodId, IndustryLedger, Plot, Pools};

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

/// How one choice of ways of working is set: the keys of every way on its axis, and the one
/// picked.
fn choose(
    catalogue: &Catalogue,
    ledger: &mut IndustryLedger,
    building: Building,
    good: GoodId,
    key: &str,
) {
    let axes = catalogue.axes(building, good);
    let (_, modes) = axes
        .iter()
        .find(|(_, modes)| modes.iter().any(|mode| mode.key == key))
        .unwrap_or_else(|| panic!("no way of working called {key}"));
    let keys: Vec<&str> = modes.iter().map(|mode| mode.key.as_str()).collect();
    let plain = modes[0].key == key;
    assert!(ledger.choose_mode(plot(), building, good, key, &keys, plain));
}

/// Lumber camps standing in a province with forest for ten, worked the ways given.
fn camps(catalogue: &Catalogue, count: u32, ways: &[&str]) -> (IndustryLedger, StockLedger) {
    let wood = id(catalogue, "wood");
    let mut ledger = IndustryLedger::default();
    let pools = Pools {
        forest: 10,
        ..Pools::default()
    };
    ledger
        .build(plot(), Building::LumberCamp, count, pools)
        .unwrap();
    ledger.assign(plot(), Building::LumberCamp, wood, count);
    for way in ways {
        choose(catalogue, &mut ledger, Building::LumberCamp, wood, way);
    }
    let mut stocks = StockLedger::default();
    stocks.set_room(plot().province, 10, 0);
    (ledger, stocks)
}

/// Posts standing in a province with wild country for ten, taking deer.
fn posts(catalogue: &Catalogue, count: u32, way: Option<&str>) -> (IndustryLedger, StockLedger) {
    let deer = id(catalogue, "deer");
    let mut ledger = IndustryLedger::default();
    let pools = Pools {
        wilderness: 10,
        ..Pools::default()
    };
    ledger
        .build(plot(), Building::HuntingPost, count, pools)
        .unwrap();
    ledger.assign(plot(), Building::HuntingPost, deer, count);
    if let Some(way) = way {
        choose(catalogue, &mut ledger, Building::HuntingPost, deer, way);
    }
    let mut stocks = StockLedger::default();
    stocks.set_room(plot().province, 0, 10);
    (ledger, stocks)
}

fn work(catalogue: &Catalogue, ledger: &IndustryLedger, stocks: &mut StockLedger, weeks: u32) {
    for _ in 0..weeks {
        stocks.tick(ledger, catalogue, None);
    }
}

#[test]
fn wood_is_felled_from_forest_and_not_grown_in_a_field() {
    let catalogue = catalogue();
    let wood = catalogue.get(id(&catalogue, "wood")).unwrap();
    assert_eq!(wood.yield_from(Building::LumberCamp), Some(1.0));
    assert_eq!(wood.yield_from(Building::Field), None);
    assert_eq!(Building::LumberCamp.draws_on(), Resource::Forest);
    assert!(Building::LumberCamp.renews() && Building::HuntingPost.renews());
    assert!(!Building::Field.renews());
    // And each grows back at a rate of its own: a forest slowest, a deer faster, a tiger
    // slower than a deer; and a species without a figure of its own gets its category's.
    let rate = |key: &str| catalogue.regrowth(id(&catalogue, key)).unwrap();
    assert!(rate("wood") < rate("deer"));
    assert!(rate("tiger") < rate("deer"));
    assert!(
        rate("swans") > 0.0,
        "a species without a row gets the game default"
    );
}

#[test]
fn a_lumber_camp_has_a_choice_of_tool_and_a_choice_of_harvest() {
    let catalogue = catalogue();
    let wood = id(&catalogue, "wood");
    let axes = catalogue.axes(Building::LumberCamp, wood);
    assert_eq!(axes.len(), 2, "tool and harvest");
    let keys = |axis: &str| -> Vec<&str> {
        axes.iter()
            .find(|(name, _)| name == axis)
            .map(|(_, modes)| modes.iter().map(|mode| mode.key.as_str()).collect())
            .unwrap_or_default()
    };
    // Nothing, then coal, then oil.
    assert_eq!(keys("tools"), ["hand_tools", "steam_donkeys", "chainsaws"]);
    // Total, then semi, then regenerative, each taking less than the one before.
    assert_eq!(
        keys("harvest"),
        ["total_harvesting", "semi_harvesting", "regenerative"]
    );
    let output = |key: &str| {
        catalogue
            .mode(Building::LumberCamp, wood, key)
            .unwrap()
            .output
    };
    assert!(output("total_harvesting") > output("semi_harvesting"));
    assert!(output("semi_harvesting") > output("regenerative"));
    // The tools burn what they say: coal for the steam engine and oil for the saw.
    let uses = |key: &str| -> Vec<GoodId> {
        catalogue
            .mode(Building::LumberCamp, wood, key)
            .unwrap()
            .inputs
            .iter()
            .map(|(good, _)| *good)
            .collect()
    };
    assert!(uses("steam_donkeys").contains(&id(&catalogue, "coal")));
    assert!(uses("chainsaws").contains(&id(&catalogue, "gasoline")));
    assert!(uses("hand_tools").is_empty());
}

#[test]
fn the_two_choices_stack_and_each_replaces_only_its_own() {
    let catalogue = catalogue();
    let wood = id(&catalogue, "wood");
    let (mut ledger, _) = camps(&catalogue, 2, &["chainsaws", "regenerative"]);
    let mut chosen = ledger.modes_chosen(plot(), Building::LumberCamp, wood);
    chosen.sort_unstable();
    assert_eq!(chosen, ["chainsaws", "regenerative"]);

    // What it makes and who it employs multiply across the two.
    let plain = {
        let (ledger, _) = camps(&catalogue, 2, &[]);
        moc_core::market::operations(&ledger, owner(), &catalogue)
    };
    let stacked = moc_core::market::operations(&ledger, owner(), &catalogue);
    let made = |operations: &[moc_core::Operation]| -> f32 {
        operations[0]
            .outputs
            .iter()
            .map(|(_, amount)| *amount)
            .sum()
    };
    let saw = catalogue
        .mode(Building::LumberCamp, wood, "chainsaws")
        .unwrap();
    let regen = catalogue
        .mode(Building::LumberCamp, wood, "regenerative")
        .unwrap();
    assert!((made(&stacked) / made(&plain) - saw.output * regen.output).abs() < 1e-3);
    assert!((stacked[0].jobs_scale - saw.jobs * regen.jobs).abs() < 1e-4);
    // The saw drinks oil, for each camp.
    assert!(
        stacked[0]
            .inputs
            .iter()
            .any(|(good, _)| *good == id(&catalogue, "gasoline"))
    );

    // Going back to hand tools drops the saw and keeps the regenerative way.
    choose(
        &catalogue,
        &mut ledger,
        Building::LumberCamp,
        wood,
        "hand_tools",
    );
    assert_eq!(
        ledger.modes_chosen(plot(), Building::LumberCamp, wood),
        ["regenerative"]
    );
    // And going back to total harvesting drops that one too, which is no choice at all.
    choose(
        &catalogue,
        &mut ledger,
        Building::LumberCamp,
        wood,
        "total_harvesting",
    );
    assert!(
        ledger
            .modes_chosen(plot(), Building::LumberCamp, wood)
            .is_empty()
    );
}

#[test]
fn total_harvesting_takes_the_forest_down_to_nothing_for_good() {
    let catalogue = catalogue();
    let wood = id(&catalogue, "wood");
    let (ledger, mut stocks) = camps(&catalogue, 10, &[]);
    assert_eq!(stocks.level(4, wood), 1.0);
    work(&catalogue, &ledger, &mut stocks, 40);
    let early = stocks.level(4, wood);
    assert!(early < 0.5, "{early} left after 40 weeks");
    work(&catalogue, &ledger, &mut stocks, 400);
    assert_eq!(stocks.level(4, wood), 0.0, "the forest is gone");
    assert_eq!(stocks.yield_factor(4, wood), 0.0);
    // And leaving it alone does not bring it back.
    let (idle, _) = camps(&catalogue, 0, &[]);
    work(&catalogue, &idle, &mut stocks, 5_000);
    assert_eq!(stocks.level(4, wood), 0.0);
}

#[test]
fn semi_harvesting_still_cuts_it_all_down_if_every_camp_is_built() {
    let catalogue = catalogue();
    let wood = id(&catalogue, "wood");
    // Every camp the forest has room for, felling and replanting, by hand: it takes
    // years, but the forest is not going to be there.
    let (ledger, mut stocks) = camps(&catalogue, 10, &["semi_harvesting"]);
    work(&catalogue, &ledger, &mut stocks, 1_000);
    let slow = stocks.level(4, wood);
    assert!(slow > 0.0 && slow < 0.35, "{slow} left after 19 years");
    work(&catalogue, &ledger, &mut stocks, 4_000);
    assert_eq!(stocks.level(4, wood), 0.0);

    // With chainsaws it is gone far sooner.
    let (ledger, mut stocks) = camps(&catalogue, 10, &["semi_harvesting", "chainsaws"]);
    work(&catalogue, &ledger, &mut stocks, 300);
    assert_eq!(stocks.level(4, wood), 0.0);
}

#[test]
fn semi_harvesting_with_room_to_spare_holds_the_forest_up() {
    let catalogue = catalogue();
    let wood = id(&catalogue, "wood");
    // A fifth of the camps the forest has room for, replanting: it settles, and keeps.
    let (ledger, mut stocks) = camps(&catalogue, 2, &["semi_harvesting"]);
    work(&catalogue, &ledger, &mut stocks, 6_000);
    let level = stocks.level(4, wood);
    assert!((0.55..0.9).contains(&level), "{level}");
    assert_eq!(stocks.yield_factor(4, wood), 1.0);
}

#[test]
fn regenerative_forestry_never_runs_out_however_it_is_built_out() {
    let catalogue = catalogue();
    let wood = id(&catalogue, "wood");
    // Every camp, with the fastest saw, taking only what the forest grows.
    let (ledger, mut stocks) = camps(&catalogue, 10, &["regenerative", "chainsaws"]);
    work(&catalogue, &ledger, &mut stocks, 10_000);
    let level = stocks.level(4, wood);
    assert!(level > 0.7, "{level}");
    // It still yields in full, and what it yields is a share of the plain way's.
    assert_eq!(stocks.yield_factor(4, wood), 1.0);
    let operations =
        moc_core::market::operations_with_stocks(&ledger, owner(), &catalogue, &stocks);
    assert!(
        operations[0]
            .outputs
            .iter()
            .all(|(_, amount)| *amount > 0.0)
    );
}

#[test]
fn a_thinned_forest_grows_back_when_the_camps_are_taken_away() {
    let catalogue = catalogue();
    let wood = id(&catalogue, "wood");
    let mut stocks = StockLedger::default();
    stocks.set_level(4, wood, 0.2);
    let (idle, _) = camps(&catalogue, 0, &[]);
    work(&catalogue, &idle, &mut stocks, 1_500);
    assert!(stocks.level(4, wood) > 0.9);
}

#[test]
fn a_thinned_forest_gives_less_wood_and_a_felled_one_none() {
    let catalogue = catalogue();
    let wood = id(&catalogue, "wood");
    let (ledger, mut stocks) = camps(&catalogue, 3, &[]);
    let made = |stocks: &StockLedger| -> f32 {
        moc_core::market::operations_with_stocks(&ledger, owner(), &catalogue, stocks)[0]
            .outputs
            .iter()
            .map(|(_, amount)| *amount)
            .sum()
    };
    let full = made(&stocks);
    assert!(full > 0.0);
    stocks.set_level(4, wood, 0.2);
    assert!((made(&stocks) / full - 0.5).abs() < 0.01);
    stocks.set_level(4, wood, 0.0);
    assert_eq!(made(&stocks), 0.0);
}

#[test]
fn open_hunting_hunts_the_game_out_and_seasons_never_do() {
    let catalogue = catalogue();
    let deer = id(&catalogue, "deer");
    // Posts all over wild country that has room for ten: twice what the land bears.
    let (ledger, mut stocks) = posts(&catalogue, 20, None);
    work(&catalogue, &ledger, &mut stocks, 600);
    assert_eq!(stocks.level(4, deer), 0.0, "the deer are gone");

    // The same posts held to hunting seasons: a fraction of the take, and the herd stays.
    let (ledger, mut stocks) = posts(&catalogue, 20, Some("hunting_seasons"));
    work(&catalogue, &ledger, &mut stocks, 10_000);
    assert!(stocks.level(4, deer) > 0.8, "{}", stocks.level(4, deer));
    assert_eq!(stocks.yield_factor(4, deer), 1.0);
}

#[test]
fn a_tag_limit_holds_while_posts_are_few_and_fails_when_they_are_many() {
    let catalogue = catalogue();
    let deer = id(&catalogue, "deer");
    // As many posts as the land bears: it settles and keeps.
    let (ledger, mut stocks) = posts(&catalogue, 10, Some("tag_limit"));
    work(&catalogue, &ledger, &mut stocks, 5_000);
    let level = stocks.level(4, deer);
    assert!((0.3..0.8).contains(&level), "{level}");
    // As many as can be built, twice that: the herd is pushed down to a remnant that
    // yields next to nothing (deer breed fast enough not to go altogether).
    let (ledger, mut stocks) = posts(&catalogue, 20, Some("tag_limit"));
    work(&catalogue, &ledger, &mut stocks, 5_000);
    assert!(stocks.level(4, deer) < 0.15, "{}", stocks.level(4, deer));
    assert!(stocks.yield_factor(4, deer) < 0.4);
}

#[test]
fn a_herd_that_breeds_slowly_is_hunted_out_where_a_fast_one_is_not() {
    let catalogue = catalogue();
    // The same tag limit and the same posts: deer breed fast enough to keep up and tigers
    // do not.
    let take = |key: &str| -> f32 {
        let good = id(&catalogue, key);
        let mut ledger = IndustryLedger::default();
        let pools = Pools {
            wilderness: 10,
            ..Pools::default()
        };
        ledger
            .build(plot(), Building::HuntingPost, 10, pools)
            .unwrap();
        ledger.assign(plot(), Building::HuntingPost, good, 10);
        choose(
            &catalogue,
            &mut ledger,
            Building::HuntingPost,
            good,
            "tag_limit",
        );
        let mut stocks = StockLedger::default();
        stocks.set_room(4, 0, 10);
        work(&catalogue, &ledger, &mut stocks, 6_000);
        stocks.level(4, good)
    };
    assert!(take("deer") > 0.3);
    assert_eq!(take("tiger"), 0.0);
}

#[test]
fn the_ways_of_harvesting_put_back_more_the_further_down_the_ladder() {
    let catalogue = catalogue();
    for (building, good, ways) in [
        (
            Building::LumberCamp,
            "wood",
            ["total_harvesting", "semi_harvesting", "regenerative"],
        ),
        (
            Building::HuntingPost,
            "deer",
            ["open_hunting", "tag_limit", "hunting_seasons"],
        ),
    ] {
        let good = id(&catalogue, good);
        let renewal: Vec<f32> = ways
            .iter()
            .map(|key| catalogue.mode(building, good, key).unwrap().renewal)
            .collect();
        let output: Vec<f32> = ways
            .iter()
            .map(|key| catalogue.mode(building, good, key).unwrap().output)
            .collect();
        assert_eq!(renewal[0], 0.0);
        assert!(renewal[0] < renewal[1] && renewal[1] < renewal[2]);
        assert!(output[0] > output[1] && output[1] > output[2]);
    }
}

/// A campaign with one country holding one province, running on the real game clock.
fn campaign(population: u64) -> (moc_core::GameState, Plot) {
    let mut state = moc_core::GameState::new(moc_core::ScenarioId::GrandCampaign1836);
    let owner = owner();
    let mut country = moc_core::Country::new(owner, "United States".to_owned());
    country.treasury = moc_core::Money(1_000_000);
    country.population = population;
    state.countries.insert(owner, country);
    // The province holds the people, and the country the province.
    let mut people = vec![0; plot().province as usize + 1];
    people[plot().province as usize] = population as u32;
    state.set_province_populations(people);
    state.set_province_owners(vec![Some(owner); plot().province as usize + 1]);
    state.stocks.set_room(plot().province, 10, 10);
    (state, plot())
}

fn run_weeks(state: &mut moc_core::GameState, catalogue: &Catalogue, weeks: u32) {
    let tree = moc_core::TechTree::default();
    state.clock.set_speed(moc_core::Speed::Speed1);
    for _ in 0..weeks * 7 {
        state.update(1.0, &tree, catalogue);
    }
}

#[test]
fn the_game_clock_wears_down_a_forest_that_its_camps_work() {
    let catalogue = catalogue();
    let wood = id(&catalogue, "wood");
    let (mut state, plot) = campaign(5_000_000);
    let pools = Pools {
        forest: 10,
        ..Pools::default()
    };
    state
        .industry
        .build(plot, Building::LumberCamp, 10, pools)
        .unwrap();
    state.industry.assign(plot, Building::LumberCamp, wood, 10);
    run_weeks(&mut state, &catalogue, 60);
    let left = state.stocks.level(plot.province, wood);
    assert!(
        left < 0.9,
        "{left} of the forest left after a year of camps"
    );

    // The same campaign with nobody to work the camps leaves the forest alone.
    let (mut idle, plot) = campaign(0);
    idle.industry
        .build(plot, Building::LumberCamp, 10, pools)
        .unwrap();
    idle.industry.assign(plot, Building::LumberCamp, wood, 10);
    run_weeks(&mut idle, &catalogue, 60);
    assert_eq!(idle.stocks.level(plot.province, wood), 1.0);
}

#[test]
fn what_has_been_used_survives_a_save() {
    let catalogue = catalogue();
    let wood = id(&catalogue, "wood");
    let (mut state, plot) = campaign(1_000);
    state.stocks.set_level(plot.province, wood, 0.3);
    let directory = std::env::temp_dir().join(format!("moc-stock-save-{}", std::process::id()));
    let manager = moc_core::SaveManager::new(&directory);
    let path = manager
        .save("Forest", &state)
        .expect("a campaign must be savable");
    let (_, restored) = manager.load(&path).expect("and loadable");
    assert_eq!(restored.stocks.level(plot.province, wood), 0.3);
    std::fs::remove_dir_all(&directory).ok();
}

/// Four lumber camps, `steam` of them on coal-fired steam donkeys and the rest on oil
/// chainsaws, however the harvest is done.
fn mixed_camps(
    catalogue: &Catalogue,
    count: u32,
    chainsaws: u32,
    harvest: Option<&str>,
) -> (IndustryLedger, StockLedger) {
    let wood = id(catalogue, "wood");
    let (mut ledger, stocks) = camps(catalogue, count, &["steam_donkeys"]);
    if let Some(harvest) = harvest {
        choose(catalogue, &mut ledger, Building::LumberCamp, wood, harvest);
    }
    if chainsaws > 0 {
        let from = ledger.groups(plot(), Building::LumberCamp, wood)[0]
            .0
            .clone();
        let to = moc_core::industry::replace_axis(
            &from,
            "chainsaws",
            &["hand_tools", "steam_donkeys", "chainsaws"],
            false,
        );
        assert_eq!(
            ledger.move_between(
                plot(),
                Building::LumberCamp,
                &moc_core::industry::Slot::new(wood, &from),
                &moc_core::industry::Slot::new(wood, &to),
                chainsaws,
            ),
            chainsaws
        );
    }
    (ledger, stocks)
}

#[test]
fn three_camps_on_coal_and_one_on_oil_are_one_workplace_that_burns_both() {
    let catalogue = catalogue();
    let wood = id(&catalogue, "wood");
    let (coal, oil, iron) = (
        id(&catalogue, "coal"),
        id(&catalogue, "gasoline"),
        id(&catalogue, "iron"),
    );
    let (ledger, _) = mixed_camps(&catalogue, 4, 1, None);
    assert_eq!(ledger.groups(plot(), Building::LumberCamp, wood).len(), 2);

    let operations = moc_core::market::operations(&ledger, owner(), &catalogue);
    assert_eq!(operations.len(), 1, "one workplace to the market");
    let workplace = &operations[0];
    assert_eq!(workplace.count, 4);

    let steam = catalogue
        .mode(Building::LumberCamp, wood, "steam_donkeys")
        .unwrap();
    let saw = catalogue
        .mode(Building::LumberCamp, wood, "chainsaws")
        .unwrap();
    // The coal goes only to the three camps that burn it, and the oil to the one that does.
    let amount = |lines: &[(GoodId, f32)], good: GoodId| -> f32 {
        lines
            .iter()
            .filter(|(g, _)| *g == good)
            .map(|(_, a)| *a)
            .sum()
    };
    // A camp is a quarter of a whole building, and so is what it burns.
    let quarter = Building::LumberCamp.slot_share();
    assert!((amount(&workplace.inputs, coal) - 3.0 * 0.6 * quarter).abs() < 1e-4);
    // An amount in the data is of a good worth the usual 10; of a dearer one less is used.
    let worth = |good: GoodId| 10.0 / catalogue.base_value(good);
    assert!((amount(&workplace.inputs, oil) - 0.5 * quarter * worth(oil)).abs() < 1e-4);
    assert!((amount(&workplace.inputs, iron) - 4.0 * 0.2 * quarter * worth(iron)).abs() < 1e-4);

    // What it makes is the groups' together, and so are its people.
    let plain = {
        let (ledger, _) = camps(&catalogue, 1, &[]);
        moc_core::market::operations(&ledger, owner(), &catalogue)
            .remove(0)
            .outputs
            .iter()
            .map(|(_, a)| *a)
            .sum::<f32>()
    };
    let made: f32 = workplace.outputs.iter().map(|(_, a)| *a).sum();
    assert!((made / plain - (3.0 * steam.output + saw.output)).abs() < 1e-3);
    assert!((workplace.jobs_scale - (3.0 * steam.jobs + saw.jobs) / 4.0).abs() < 1e-5);

    // All on coal, or all on oil, the same camps are a different workplace.
    let all_steam = {
        let (ledger, _) = mixed_camps(&catalogue, 4, 0, None);
        moc_core::market::operations(&ledger, owner(), &catalogue)
    };
    let all_saws = {
        let (ledger, _) = mixed_camps(&catalogue, 4, 4, None);
        moc_core::market::operations(&ledger, owner(), &catalogue)
    };
    assert_eq!(amount(&all_steam[0].inputs, oil), 0.0);
    assert_eq!(amount(&all_saws[0].inputs, coal), 0.0);
    assert!(workplace.jobs_scale < all_steam[0].jobs_scale);
    assert!(workplace.jobs_scale > all_saws[0].jobs_scale);
}

#[test]
fn a_forest_is_worn_down_by_the_mix_of_ways_its_camps_are_worked() {
    let catalogue = catalogue();
    let wood = id(&catalogue, "wood");
    // Six of the ten camps the forest has room for, replanting.
    let level_after = |chainsaws: u32| -> f32 {
        let (ledger, mut stocks) = mixed_camps(&catalogue, 6, chainsaws, Some("semi_harvesting"));
        work(&catalogue, &ledger, &mut stocks, 300);
        stocks.level(plot().province, wood)
    };
    let (all_steam, half, all_saws) = (level_after(0), level_after(3), level_after(6));
    assert!(
        all_steam > half && half > all_saws,
        "{all_steam} {half} {all_saws}"
    );
}
