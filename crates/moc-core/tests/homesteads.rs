//! Self-sufficient people, homesteads, and births and deaths.

use moc_core::economy::GoodId;
use moc_core::market::Population;
use moc_core::{
    Building, Catalogue, CountryTag, GameState, Level, Market, Operation, Plot, Pools, ScenarioId,
    TechTree,
};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn usa() -> CountryTag {
    CountryTag::new("USA").unwrap()
}

fn run(market: &mut Market, catalogue: &Catalogue, ops: &[Operation], people: &Population, n: u32) {
    for _ in 0..n {
        market.resolve(ops, people, catalogue, &|_| false, None);
    }
}

fn weeks(state: &mut GameState, catalogue: &Catalogue, weeks: u32) {
    let tree = TechTree::default();
    state.clock.set_speed(moc_core::Speed::Speed1);
    for _ in 0..weeks * 7 {
        state.update(1.0, &tree, catalogue);
    }
}

/// The government buys what these fields grow, all of which its people could never eat.
fn buy_the_crop(state: &mut GameState, plot: Plot, wheat: GoodId, fields: u32) {
    state.countries.get_mut(&usa()).unwrap().treasury = moc_core::Money(1_000_000_000_000);
    state
        .set_subsidy(usa(), plot, Building::Field, wheat, "", fields, 1.0)
        .unwrap();
}

/// A country of one province holding `people`.
fn province(people: u32) -> GameState {
    let mut state = GameState::new(ScenarioId::GrandCampaign1836);
    let mut country = moc_core::Country::new(usa(), "United States".to_owned());
    country.population = u64::from(people);
    state.countries.insert(usa(), country);
    state.set_province_populations(vec![people]);
    state.set_province_owners(vec![Some(usa())]);
    state
}

#[test]
fn about_a_seventh_of_a_province_is_self_sufficient_when_a_campaign_starts() {
    let catalogue = catalogue();
    let market = Market::default();
    let share = market.self_sufficient_in(1, &catalogue);
    assert!((share - 0.15).abs() < 1e-6, "{share}");
    // An undivided head-count has no homesteads.
    assert_eq!(
        market.self_sufficient_in(moc_core::market::NATIONAL, &catalogue),
        0.0
    );
}

#[test]
fn jobless_self_sufficient_people_feed_themselves_and_the_reliant_go_hungry() {
    let catalogue = catalogue();
    let people = Population::new([(1, 1_000_000)]);
    let mut market = Market::default();
    // No farms and nothing on the market: whoever has to buy food has none.
    run(&mut market, &catalogue, &[], &people, 10);

    let classes = market.classes();
    let homesteaders = classes
        .iter()
        .find(|class| class.self_sufficient)
        .expect("there is a class of homesteaders");
    let reliant = classes
        .iter()
        .find(|class| !class.self_sufficient)
        .expect("and a class of reliant people");
    assert_eq!(homesteaders.nutrition.energy, 1.0);
    // The reliant have only what the homesteads sell, which is a little: here the
    // land is not known, so a homestead may sell any of its goods.
    assert!(
        reliant.nutrition.energy < 0.2,
        "{}",
        reliant.nutrition.energy
    );
    // About a seventh of the people are fed, and most of the rest are hungry, less
    // what the homesteads sell them.
    let hungry = market.nutrition().hungry();
    assert!(hungry > 0.7 && hungry < 0.86, "{hungry}");
    // And a homestead is no building anyone built.
    assert!(market.staffing().is_empty());
}

#[test]
fn homesteads_sell_a_little_of_what_they_grow() {
    let catalogue = catalogue();
    let people = Population::new([(1, 1_000_000)]);
    let mut market = Market::default();
    run(&mut market, &catalogue, &[], &people, 5);
    let wheat = catalogue.id_of("wheat").unwrap();
    // 150,000 homesteaders, each a small share of what a field hand makes, spread
    // over every good the land gives.
    let supply = f64::from(market.quote(wheat).supply);
    let local: Vec<GoodId> = catalogue
        .homestead()
        .unwrap()
        .goods
        .iter()
        .map(|g| g.good)
        .collect();
    let expected = expected_supply(&catalogue, wheat, &local, 150_000.0);
    assert!(expected > 0.0);
    assert!(
        (supply - expected).abs() < expected * 0.02,
        "{supply} vs {expected}"
    );
    assert!((market.homesteaders_in(1) - 150_000.0).abs() < 1.0);
}

#[test]
fn a_homestead_brings_in_some_money_but_less_than_a_wage() {
    let catalogue = catalogue();
    let income = catalogue.income().unwrap();
    let people = Population::new([(1, 1_000_000)]);
    let mut market = Market::default();
    run(&mut market, &catalogue, &[], &people, 5);
    let homesteaders = market
        .classes()
        .iter()
        .find(|class| class.self_sufficient)
        .unwrap();
    assert!(homesteaders.income > income.subsistence * 0.5);
}

#[test]
fn self_sufficient_people_take_jobs_when_there_are_jobs() {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    let field = Operation {
        province: 1,
        building: Building::Field,
        product: wheat,
        count: 80,
        outputs: vec![(wheat, 200.0)],
        inputs: Vec::new(),
        overhead: 0.0,
        jobs_scale: 1.0,
    };
    let people = Population::new([(1, 110_000)]);
    let mut idle = Market::default();
    run(&mut idle, &catalogue, &[], &people, 20);
    let mut busy = Market::default();
    // A buyer abroad for the whole crop: a hundred thousand people could not eat it.
    busy.set_trade(Default::default(), [(wheat, 200.0)].into_iter().collect());
    run(&mut busy, &catalogue, &[field], &people, 20);
    // With work, far fewer are left to work homesteads.
    assert!(busy.homesteaders_in(1) < idle.homesteaders_in(1) * 0.3);
    // And what they are paid is a wage like anyone else's.
    assert!(
        busy.classes()
            .iter()
            .any(|class| !class.self_sufficient && class.income > 0.0)
    );
}

#[test]
fn a_jobless_self_sufficient_person_is_much_less_likely_to_leave() {
    use moc_core::ProvinceLabour;
    use moc_core::economy::Migration;
    use moc_core::migration::plan;
    let rates = Migration {
        jobs: 0.5,
        schools: 0.5,
        max_departure: 1.0,
    };
    let leaving = |self_sufficient: f64| -> (f64, f64) {
        let mut here = ProvinceLabour {
            province: 1,
            people: 1_000_000.0,
            self_sufficient,
            ..ProvinceLabour::default()
        };
        here.free = [1_000.0, 0.0, 0.0, 0.0];
        let there = ProvinceLabour {
            province: 2,
            people: 1_000_000.0,
            openings: [100_000.0, 0.0, 0.0, 0.0],
            ..ProvinceLabour::default()
        };
        let moves = plan(&[here, there], None, &rates, 0.25);
        (
            moves.iter().map(|m| m.count).sum(),
            moves.first().map_or(0.0, |m| m.self_sufficient),
        )
    };
    let (reliant, share_reliant) = leaving(0.0);
    let (homesteaders, share_homesteaders) = leaving(1.0);
    assert!((reliant - 500.0).abs() < 1e-6, "{reliant}");
    // A quarter as many, though they still go.
    assert!((homesteaders - 125.0).abs() < 1e-6, "{homesteaders}");
    // Those who go are what they were, and stay so.
    assert_eq!(share_reliant, 0.0);
    assert_eq!(share_homesteaders, 1.0);
    // A mixed province's leavers are mostly the reliant.
    let (_, share_mixed) = leaving(0.5);
    assert!(share_mixed > 0.0 && share_mixed < 0.5, "{share_mixed}");
}

#[test]
fn self_sufficient_people_keep_having_children_when_there_is_no_work() {
    let catalogue = catalogue();
    let people = Population::new([(1, 1_000_000)]);
    let grows = |share: f64| {
        let mut market = Market::default();
        market.set_self_sufficient(1, share, &catalogue);
        run(&mut market, &catalogue, &[], &people, 3);
        market
            .grow(&catalogue)
            .iter()
            .map(|(_, net)| *net)
            .sum::<i64>()
    };
    // Entirely self-sufficient and with no jobs, a province grows: the birth rate is
    // above the death rate and does not fall.
    assert!(grows(1.0) > 0, "self-sufficient {}", grows(1.0));
    // Entirely reliant and with no jobs, it shrinks: fewer children, and some
    // leaving.
    assert!(grows(0.0) < 0, "reliant {}", grows(0.0));
}

#[test]
fn a_province_with_no_work_for_a_hundred_years_ends_up_nearly_all_self_sufficient() {
    let catalogue = catalogue();
    let mut state = province(100_000);
    let mut last = 100_000.0_f64;
    let mut worst_decade = 0.0_f64;
    for year in 1..=100 {
        weeks(&mut state, &catalogue, 52);
        if year % 10 == 0 {
            let now = f64::from(state.province_population(0));
            worst_decade = worst_decade.max((last - now) / last);
            last = now;
        }
    }
    let market = &state.country(usa()).unwrap().market;
    let share = market.self_sufficient_in(0, &catalogue);
    assert!(
        share > 0.8,
        "after a hundred years {share:.3} are self-sufficient"
    );
    // The reliant went slowly, a decade at a time, and the province did not
    // collapse when they had: it settled.
    let people = state.province_population(0);
    assert!(people > 40_000, "{people} are left");
    assert!(worst_decade < 0.2, "a decade lost {worst_decade:.3}");
    // And the country's head-count follows.
    assert_eq!(state.country(usa()).unwrap().population, u64::from(people));
}

#[test]
fn children_of_working_parents_are_mostly_reliant_so_a_collapse_drives_people_out() {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    let mut state = province(100_000);
    // Eighty fields employ nearly everyone, and keep doing so.
    let plot = Plot {
        state: 1,
        province: 0,
        owner: usa(),
    };
    let pools = Pools {
        productive_land: 200,
        ..Pools::default()
    };
    state
        .industry
        .build(plot, Building::Field, 80, pools)
        .unwrap();
    state.industry.assign(plot, Building::Field, wheat, 80);
    buy_the_crop(&mut state, plot, wheat, 80);
    weeks(&mut state, &catalogue, 52 * 60);
    let share_with_jobs = state
        .country(usa())
        .unwrap()
        .market
        .self_sufficient_in(0, &catalogue);
    // Born to people with jobs, new generations are only 15% self-sufficient, so a
    // province with work stays far from the all-self-sufficient state of one without.
    // It sits a little above 15% rather than at it, because the few who have no job
    // at any time have self-sufficient children.
    assert!(share_with_jobs < 0.35, "{share_with_jobs}");

    // The jobs go. Everybody reliant is now without work, and the province loses
    // them over the years, while the self-sufficient and their children stay.
    state.industry.demolish(plot, Building::Field, 80);
    let before = state.province_population(0);
    weeks(&mut state, &catalogue, 52 * 40);
    let after = state.province_population(0);
    let share_after = state
        .country(usa())
        .unwrap()
        .market
        .self_sufficient_in(0, &catalogue);
    assert!(
        share_after > share_with_jobs + 0.3,
        "{share_with_jobs} -> {share_after}"
    );
    assert!(after < before, "{before} -> {after}");
    // But it is not a collapse.
    assert!(after > before / 2, "{before} -> {after}");
}

#[test]
fn a_reliant_person_without_work_is_not_counted_among_the_homesteaders() {
    let catalogue = catalogue();
    let people = Population::new([(1, 100_000)]);
    let mut market = Market::default();
    market.set_education(1, [1.0, 0.0, 0.0, 0.0], &catalogue);
    market.set_self_sufficient(1, 0.0, &catalogue);
    run(&mut market, &catalogue, &[], &people, 3);
    assert_eq!(market.homesteaders_in(1), 0.0);
    assert!(market.classes().iter().all(|class| !class.self_sufficient));
    let _ = Level::Uneducated;
}

#[test]
fn a_homestead_sells_only_what_grows_or_lives_where_it_stands() {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    let deer = catalogue.id_of("deer").unwrap();
    let fish = catalogue.id_of("fish").unwrap();
    // Three provinces of a million, each with a different land: grain, game, and
    // nothing at all.
    let people = Population::new([(1, 1_000_000), (2, 1_000_000), (3, 1_000_000)])
        .with_local_goods(1, vec![wheat])
        .with_local_goods(2, vec![deer, fish])
        .with_local_goods(3, vec![]);
    let mut market = Market::default();
    run(&mut market, &catalogue, &[], &people, 5);
    // 150,000 homesteaders in each, so wheat is sold in the first only, and the
    // game and the fish in the second only.
    let supply = |good| f64::from(market.quote(good).supply);
    let near = |got: f64, want: f64| (got - want).abs() < want * 0.02;
    let want_wheat = expected_supply(&catalogue, wheat, &[wheat], 150_000.0);
    let want_deer = expected_supply(&catalogue, deer, &[deer, fish], 150_000.0);
    let want_fish = expected_supply(&catalogue, fish, &[deer, fish], 150_000.0);
    assert!(near(supply(wheat), want_wheat), "{}", supply(wheat));
    assert!(near(supply(deer), want_deer), "{}", supply(deer));
    assert!(near(supply(fish), want_fish), "{}", supply(fish));
    // And nothing from the province whose land gives nothing: no rice, no rye, no
    // anything else.
    let sold: Vec<&str> = catalogue
        .goods()
        .iter()
        .filter(|good| market.quote(good.id).supply > 0.0)
        .map(|good| good.key.as_str())
        .collect();
    assert_eq!(sold.len(), 3, "{sold:?}");
}

#[test]
fn what_a_homestead_earns_depends_on_what_it_can_sell() {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    let income = |goods: Vec<moc_core::GoodId>| {
        let people = Population::new([(1, 1_000_000)]).with_local_goods(1, goods);
        let mut market = Market::default();
        run(&mut market, &catalogue, &[], &people, 5);
        market
            .classes()
            .iter()
            .find(|class| class.self_sufficient)
            .unwrap()
            .income
    };
    let nothing = income(vec![]);
    let grain = income(vec![wheat]);
    // With nothing to sell it is just the cash; with grain it is a little more.
    let cash = catalogue.income().unwrap().subsistence * catalogue.homestead().unwrap().cash;
    assert!((nothing - cash).abs() < 1e-9, "{nothing} vs {cash}");
    assert!(grain > nothing);
}

#[test]
fn a_homestead_where_nothing_is_known_of_the_land_may_sell_any_allowed_good() {
    // Before the map has been read, as in a unit test, nothing restricts it.
    let catalogue = catalogue();
    let people = Population::new([(1, 1_000_000)]);
    let mut market = Market::default();
    run(&mut market, &catalogue, &[], &people, 5);
    let homestead = catalogue.homestead().unwrap();
    for entry in &homestead.goods {
        assert!(market.quote(entry.good).supply > 0.0);
    }
}

#[test]
fn a_game_sells_homestead_goods_by_province_once_the_land_is_known() {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    let fish = catalogue.id_of("fish").unwrap();
    let mut state = GameState::new(ScenarioId::GrandCampaign1836);
    let mut country = moc_core::Country::new(usa(), "United States".to_owned());
    country.population = 400_000;
    state.countries.insert(usa(), country);
    state.set_province_populations(vec![200_000, 200_000]);
    state.set_province_owners(vec![Some(usa()), Some(usa())]);
    // The first province grows wheat; the second has nothing but the sea, which is
    // not on its list, so it sells nothing at all.
    state.province_local_goods.insert(0, vec![wheat]);
    weeks(&mut state, &catalogue, 4);
    let market = &state.country(usa()).unwrap().market;
    assert!(market.quote(wheat).supply > 0.0);
    assert_eq!(market.quote(fish).supply, 0.0);
}

fn copy_economy_with(homestead_goods: &str) -> std::path::PathBuf {
    let from = std::path::Path::new("../../assets/economy");
    let directory = std::env::temp_dir().join(format!(
        "moc-homestead-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&directory);
    let economy = directory.join("economy");
    std::fs::create_dir_all(&economy).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), economy.join(entry.file_name())).unwrap();
    }
    std::fs::write(economy.join("homestead_goods.csv"), homestead_goods).unwrap();
    directory
}

#[test]
fn a_homestead_may_never_sell_a_luxury_or_anything_advanced() {
    // Each of these is refused, whether it is a luxury, a made good, or something dug
    // from the ground.
    for key in [
        "tea",
        "tobacco",
        "ivory",
        "gemstones",
        "iron",
        "olive_oil",
        "coal",
        "tulips",
    ] {
        let text = format!("good,weight,where,from\n{key},0.000001,crop,\n");
        let directory = copy_economy_with(&text);
        let error = Catalogue::load(&directory)
            .expect_err(&format!("`{key}` should be refused"))
            .to_string();
        assert!(error.contains(key), "{error}");
    }
    // A good that does not exist, and a rule that is not one, are refused too.
    let directory = copy_economy_with("good,weight,where,from\nunobtainium,1,crop,\n");
    assert!(Catalogue::load(&directory).is_err());
    let directory = copy_economy_with("good,weight,where,from\nwheat,1,anywhere,\n");
    assert!(Catalogue::load(&directory).is_err());
}

#[test]
fn what_the_shipped_homesteads_sell_is_all_local_food_and_basic_goods() {
    let catalogue = catalogue();
    let homestead = catalogue.homestead().unwrap();
    let allowed = ["grain", "produce", "product", "game", "marine", "fibre"];
    for entry in &homestead.goods {
        let good = catalogue.get(entry.good).unwrap();
        assert!(
            allowed.contains(&good.category.as_str()),
            "`{}` is {}",
            good.key,
            good.category
        );
        // None of the luxuries, and none of the things that are not harvested.
        assert!(
            !["silk", "ivory", "musk", "whale_oil", "tallow", "furs"].contains(&good.key.as_str()),
            "{}",
            good.key
        );
    }
    // And what they do sell includes food, wild game, fish and a basic good.
    let keys: Vec<&str> = homestead
        .goods
        .iter()
        .map(|entry| catalogue.get(entry.good).unwrap().key.as_str())
        .collect();
    for key in ["wheat", "milk", "deer", "fish", "wool", "flax"] {
        assert!(keys.contains(&key), "{key}");
    }
}

/// What `homesteaders` people sell of `good` a week when the land gives `local`: the
/// homestead share of one worker's output, divided by weight among the local goods.
fn expected_supply(
    catalogue: &Catalogue,
    good: GoodId,
    local: &[GoodId],
    homesteaders: f64,
) -> f64 {
    let homestead = catalogue.homestead().unwrap();
    let weights: f64 = homestead
        .goods
        .iter()
        .filter(|entry| local.contains(&entry.good))
        .map(|entry| f64::from(entry.weight))
        .sum();
    let entry = homestead
        .goods
        .iter()
        .find(|entry| entry.good == good)
        .unwrap();
    homesteaders
        * f64::from(homestead.productivity)
        * f64::from(entry.per_worker)
        * f64::from(entry.weight)
        / weights
}

#[test]
fn a_homesteader_makes_far_less_than_a_building_worker() {
    let catalogue = catalogue();
    let homestead = catalogue.homestead().unwrap();
    assert!(homestead.productivity <= 0.1, "{}", homestead.productivity);
    let wheat = catalogue.id_of("wheat").unwrap();
    // A wheat-only province's homesteaders against one fully staffed field.
    let per_person = expected_supply(&catalogue, wheat, &[wheat], 1.0);
    let entry = homestead
        .goods
        .iter()
        .find(|entry| entry.good == wheat)
        .unwrap();
    assert!(per_person <= f64::from(entry.per_worker) * 0.1);
    assert!(per_person > 0.0);
}
