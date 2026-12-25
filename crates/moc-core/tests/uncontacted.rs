//! Uncontacted peoples: permanently self-sufficient, and outside the economy.

use moc_core::{
    Building, Catalogue, CountryTag, Cultures, GameState, Plot, Pools, ScenarioId, TechTree,
};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn usa() -> CountryTag {
    CountryTag::new("USA").unwrap()
}

fn country(populations: &[u32]) -> GameState {
    let mut state = GameState::new(ScenarioId::GrandCampaign1836);
    let mut country = moc_core::Country::new(usa(), "United States".to_owned());
    country.population = populations.iter().map(|p| u64::from(*p)).sum();
    country.treasury = moc_core::Money(1_000_000);
    state.countries.insert(usa(), country);
    state.set_province_populations(populations.to_vec());
    state.set_province_owners(vec![Some(usa()); populations.len()]);
    state
}

fn weeks(state: &mut GameState, catalogue: &Catalogue, weeks: u32) {
    let tree = TechTree::default();
    state.clock.set_speed(moc_core::Speed::Speed1);
    for _ in 0..weeks * 7 {
        state.update(1.0, &tree, catalogue);
    }
}

#[test]
fn contact_is_a_split_of_a_cultures_people_and_not_a_tag_on_the_culture() {
    let cultures = Cultures::load(std::path::Path::new("../../assets")).unwrap();
    // Wholly uncontacted: nobody has reached them. The Sentinelese are a people of
    // their own, apart from the rest of the Andamanese, with a language of their own.
    for key in ["mashco_piro", "sentinelese"] {
        let contact = cultures.contact(key);
        assert_eq!(
            (contact.uncontacted, contact.semicontacted),
            (1.0, 0.0),
            "{key}"
        );
    }
    let sentinelese = cultures.culture_by_key("sentinelese").unwrap();
    assert_eq!(sentinelese.primary.len(), 1);
    assert_eq!(
        cultures.language(sentinelese.primary[0]).unwrap().key,
        "sentinelese"
    );
    assert!(cultures.culture_by_key("andamanese").unwrap().primary != sentinelese.primary);
    // The rest of the Andamanese all trade.
    let andamanese = cultures.contact("andamanese");
    assert_eq!(
        (andamanese.uncontacted, andamanese.semicontacted),
        (0.0, 1.0)
    );
    // Some peoples are only partly out of contact: part in the forest, part
    // trading, and the rest ordinary.
    for key in ["guaja", "korubo", "uru_eu_wau_wau"] {
        let contact = cultures.contact(key);
        assert!(contact.uncontacted > 0.0, "{key}");
        assert!(contact.semicontacted > 0.0, "{key}");
        assert!(contact.uncontacted + contact.semicontacted <= 1.0, "{key}");
        let (out, trading) = contact.split(1_000);
        assert!(out > 0 && trading > 0 && out + trading <= 1_000, "{key}");
    }
    // A people in contact throughout is not in the file at all.
    assert_eq!(
        cultures.contact("yankee"),
        moc_core::culture::Contact::default()
    );
    // No culture has more than all of its people out of contact.
    for culture in cultures.cultures() {
        let contact = cultures.contact(&culture.key);
        assert!(contact.uncontacted + contact.semicontacted <= 1.0 + 1e-6);
    }
}

#[test]
fn an_uncontacted_people_is_part_of_a_province_but_not_of_its_economy() {
    let catalogue = catalogue();
    // Ten thousand people, of whom four thousand are uncontacted.
    let mut state = country(&[10_000, 1]);
    state.set_uncontacted(0, 4_000);
    let wheat = catalogue.id_of("wheat").unwrap();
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
        .build(plot, Building::Field, 5, pools)
        .unwrap();
    state.industry.assign(plot, Building::Field, wheat, 5);
    // The government buys the crop, all of which ten thousand people could never eat.
    state.countries.get_mut(&usa()).unwrap().treasury = moc_core::Money(1_000_000_000_000);
    state
        .set_subsidy(usa(), plot, Building::Field, wheat, "", 5, 1.0)
        .unwrap();

    weeks(&mut state, &catalogue, 20);

    let market = &state.country(usa()).unwrap().market;
    // The field has 25,000 jobs. The province has six thousand contacted people to
    // fill them, and not the other four thousand, who are not in the economy.
    let on_staff: f64 = market
        .staffing()
        .iter()
        .map(|staff| staff.workers + staff.managers.iter().sum::<f64>())
        .sum();
    assert!(on_staff <= 6_100.0, "{on_staff} are working");
    assert!(on_staff > 5_000.0, "{on_staff} are working");
    // They are not working homesteads either: that is for the contacted.
    assert!(market.homesteaders_in(0) <= 6_000.0 * 0.5);
    // Their number does not change.
    assert_eq!(state.uncontacted_in(0), 4_000);
}

#[test]
fn an_uncontacted_province_stays_as_it_is() {
    let catalogue = catalogue();
    // A province wholly uncontacted, beside one with jobs it could send people to.
    let mut state = country(&[3_000, 1_000_000]);
    state.set_uncontacted(0, 3_000);
    let wheat = catalogue.id_of("wheat").unwrap();
    let plot = Plot {
        state: 1,
        province: 1,
        owner: usa(),
    };
    let pools = Pools {
        productive_land: 50,
        ..Pools::default()
    };
    state
        .industry
        .build(plot, Building::Field, 40, pools)
        .unwrap();
    state.industry.assign(plot, Building::Field, wheat, 40);

    weeks(&mut state, &catalogue, 52 * 30);

    // Nobody left, nobody was born in or died out: the same three thousand.
    assert_eq!(state.province_population(0), 3_000);
    assert_eq!(state.uncontacted_in(0), 3_000);
}

#[test]
fn the_uncontacted_are_counted_in_the_country_but_never_below_what_they_are() {
    let catalogue = catalogue();
    let mut state = country(&[20_000]);
    state.set_uncontacted(0, 20_000);
    weeks(&mut state, &catalogue, 52 * 10);
    assert_eq!(state.province_population(0), 20_000);
    assert_eq!(state.country(usa()).unwrap().population, 20_000);
}

#[test]
fn the_uncontacted_cannot_outnumber_a_province() {
    let mut state = country(&[1_000]);
    state.set_uncontacted(0, 5_000);
    assert_eq!(state.uncontacted_in(0), 1_000);
    state.set_uncontacted(0, 0);
    assert_eq!(state.uncontacted_in(0), 0);
    assert!(state.province_uncontacted.is_empty());
}

#[test]
fn the_uncontacted_survive_a_save() {
    let mut state = country(&[1_000, 5_000]);
    state.set_uncontacted(1, 700);
    let bytes = moc_core::save::encode("Hidden", &state).unwrap();
    let (_, restored) = moc_core::save::decode(&bytes, std::path::Path::new("test")).unwrap();
    assert_eq!(restored.uncontacted_in(1), 700);
    assert_eq!(restored.uncontacted_in(0), 0);
    // A game with none writes none.
    let json = serde_json::to_string(&country(&[10])).unwrap();
    assert!(!json.contains("province_uncontacted"));
}

#[test]
fn an_uncontacted_people_makes_nothing_for_the_market() {
    let catalogue = catalogue();
    // A province wholly uncontacted, on its own in the country.
    let mut state = country(&[5_000]);
    state.set_uncontacted(0, 5_000);
    weeks(&mut state, &catalogue, 30);
    let market = &state.country(usa()).unwrap().market;
    let wheat = catalogue.id_of("wheat").unwrap();
    // They feed themselves and have children, and that is all: nothing supplied,
    // nothing wanted, nobody in any class.
    assert_eq!(market.quote(wheat).supply, 0.0);
    assert_eq!(market.quote(wheat).demand, 0.0);
    assert!(market.classes().is_empty());
    assert_eq!(market.homesteaders_in(0), 0.0);
}

#[test]
fn a_semicontacted_people_sells_what_it_grows_but_holds_no_job() {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    // 3,000 semi-contacted people alone in a province with a field that has jobs
    // enough for all of them and more.
    let mut state = country(&[3_000, 1]);
    state.set_semicontacted(0, 3_000);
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
        .build(plot, Building::Field, 5, pools)
        .unwrap();
    state.industry.assign(plot, Building::Field, wheat, 5);

    weeks(&mut state, &catalogue, 20);

    let market = &state.country(usa()).unwrap().market;
    // They work homesteads: three thousand of them, selling a little wheat.
    assert!((market.homesteaders_in(0) - 3_000.0).abs() < 1.0);
    assert!(market.quote(wheat).supply > 0.0);
    // They are a class of their own, fed, and with an income from what they sell.
    let class = market
        .classes()
        .iter()
        .find(|class| class.self_sufficient)
        .expect("a class of homesteaders");
    assert_eq!(class.headcount, 3_000);
    assert_eq!(class.nutrition.energy, 1.0);
    assert!(class.income > 0.0);
    // But nobody took a job: the field has none of them, though it has openings.
    let staffed: f64 = market.staffing().iter().map(|staff| staff.workers).sum();
    assert_eq!(staffed, 0.0);
    // And they are all still there, and still semi-contacted.
    assert_eq!(state.province_population(0), 3_000);
    assert_eq!(state.semicontacted_in(0), 3_000);
}

#[test]
fn a_semicontacted_people_does_not_move_and_does_not_change() {
    let catalogue = catalogue();
    let wheat = catalogue.id_of("wheat").unwrap();
    // Semi-contacted people beside a province with jobs they could move to.
    let mut state = country(&[4_000, 1_000_000]);
    state.set_semicontacted(0, 4_000);
    let plot = Plot {
        state: 1,
        province: 1,
        owner: usa(),
    };
    let pools = Pools {
        productive_land: 50,
        ..Pools::default()
    };
    state
        .industry
        .build(plot, Building::Field, 40, pools)
        .unwrap();
    state.industry.assign(plot, Building::Field, wheat, 40);
    weeks(&mut state, &catalogue, 52 * 30);
    assert_eq!(state.province_population(0), 4_000);
    assert_eq!(state.semicontacted_in(0), 4_000);
}

#[test]
fn the_two_tribal_peoples_share_a_province_without_outnumbering_it() {
    let mut state = country(&[1_000]);
    state.set_uncontacted(0, 600);
    state.set_semicontacted(0, 900);
    // Only the 400 left after the uncontacted can be semi-contacted.
    assert_eq!(state.semicontacted_in(0), 400);
    assert_eq!(state.contacted_in(0), 0);
    // And the uncontacted cannot take what the semi-contacted hold: asked for the
    // whole province, they get what the semi-contacted leave.
    state.set_uncontacted(0, 1_000);
    assert_eq!(state.uncontacted_in(0), 600);
    assert_eq!(state.contacted_in(0), 0);
}

#[test]
fn the_semicontacted_survive_a_save() {
    let mut state = country(&[1_000, 5_000]);
    state.set_semicontacted(1, 700);
    let bytes = moc_core::save::encode("Trading", &state).unwrap();
    let (_, restored) = moc_core::save::decode(&bytes, std::path::Path::new("test")).unwrap();
    assert_eq!(restored.semicontacted_in(1), 700);
    let json = serde_json::to_string(&country(&[10])).unwrap();
    assert!(!json.contains("province_semicontacted"));
}
