//! Self-sufficient people, homesteads, and births and deaths.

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
    // The reliant have only what the homesteads sell, which is next to nothing.
    assert!(
        reliant.nutrition.energy < 0.1,
        "{}",
        reliant.nutrition.energy
    );
    // About a seventh of the people are fed, and nearly all the rest are hungry.
    let hungry = market.nutrition().hungry();
    assert!((hungry - 0.85).abs() < 0.05, "{hungry}");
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
    // 150,000 homesteaders at three millionths of a unit each.
    let supply = f64::from(market.quote(wheat).supply);
    assert!((supply - 0.45).abs() < 0.01, "{supply}");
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
        count: 20,
        outputs: vec![(wheat, 200.0)],
        inputs: Vec::new(),
        overhead: 0.0,
    };
    let people = Population::new([(1, 110_000)]);
    let mut idle = Market::default();
    run(&mut idle, &catalogue, &[], &people, 20);
    let mut busy = Market::default();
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
    // Twenty fields employ nearly everyone, and keep doing so.
    let plot = Plot {
        state: 1,
        province: 0,
        owner: usa(),
    };
    let pools = Pools {
        productive_land: 50,
        ..Pools::default()
    };
    state
        .industry
        .build(plot, Building::Field, 20, pools)
        .unwrap();
    state.industry.assign(plot, Building::Field, wheat, 20);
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
    state.industry.demolish(plot, Building::Field, 20);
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
