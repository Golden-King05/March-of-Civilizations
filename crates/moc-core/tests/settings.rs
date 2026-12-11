//! The settings of one game: switches that belong to the campaign, are saved with it, and change what it does.

use moc_core::immigration::{Diaspora, MapInput, MigrationMap};
use moc_core::taste::Tastes;
use moc_core::{
    Building, Catalogue, CountryTag, GameState, Money, Plot, Pools, ScenarioId, Setting, TechTree,
};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn usa() -> CountryTag {
    CountryTag::new("USA").unwrap()
}

#[test]
fn a_new_game_has_every_setting_as_the_game_usually_is() {
    let state = GameState::new(ScenarioId::ModernDay2016);
    for setting in Setting::ALL {
        // Expanded goods is the one that is not how the game usually is.
        let usual = setting != Setting::ExpandedGoods;
        assert_eq!(state.setting(setting), usual, "{setting:?} at the start");
    }
}

#[test]
fn each_setting_turns_off_and_on_and_the_end_date_one_is_the_other_way_round() {
    let mut state = GameState::new(ScenarioId::ModernDay2016);
    for setting in Setting::ALL {
        state.set_setting(setting, false);
        assert!(!state.setting(setting), "{setting:?} off");
        state.set_setting(setting, true);
        assert!(state.setting(setting), "{setting:?} on");
    }
    state.set_setting(Setting::EndDate, false);
    assert!(state.end_date_disabled, "off means the campaign runs on");
    state.set_setting(Setting::Taxes, false);
    assert!(!state.taxes_enabled);
}

#[test]
fn settings_are_saved_with_the_game_and_an_old_save_has_them_on() {
    let mut state = GameState::new(ScenarioId::ModernDay2016);
    state.set_setting(Setting::Tastes, false);
    state.set_setting(Setting::Taxes, false);
    state.set_setting(Setting::ExpandedGoods, true);
    let text = serde_json::to_string(&state).unwrap();
    let loaded: GameState = serde_json::from_str(&text).unwrap();
    assert!(
        loaded.setting(Setting::ExpandedGoods),
        "a save remembers its goods"
    );
    assert!(!loaded.setting(Setting::Tastes));
    assert!(!loaded.setting(Setting::Taxes));

    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    let fields = value.as_object_mut().unwrap();
    fields.remove("tastes_enabled");
    fields.remove("taxes_enabled");
    fields.remove("expanded_goods");
    fields.remove("ai_enabled");
    let old: GameState = serde_json::from_value(value).unwrap();
    assert!(old.setting(Setting::Tastes) && old.setting(Setting::Taxes));
    assert!(
        old.setting(Setting::CountryAi),
        "an old save has its countries run themselves"
    );
    assert!(
        !old.setting(Setting::ExpandedGoods),
        "an old save has good types"
    );
}

/// A campaign of one country with a field of wheat, run for eight weeks.
fn treasury_after_eight_weeks(taxes: bool) -> Money {
    let catalogue = catalogue();
    let mut state = GameState::new(ScenarioId::GrandCampaign1836);
    state.set_setting(Setting::Taxes, taxes);
    let owner = usa();
    let start = Money(1_000_000);
    let country = state.countries.entry(owner).or_insert_with(|| {
        let mut country = moc_core::Country::new(owner, "United States".to_owned());
        country.treasury = start;
        country
    });
    country.population = 1_000_000;
    let plot = Plot {
        state: 1,
        province: 10,
        owner,
    };
    let pools = Pools {
        productive_land: 50,
        marine_space: 0,
        wilderness: 20,
        ..Pools::default()
    };
    let wheat = catalogue.id_of("wheat").unwrap();
    state
        .industry
        .build(plot, Building::Field, 10, pools)
        .unwrap();
    state.industry.assign(plot, Building::Field, wheat, 10);
    let tree = TechTree::default();
    state.clock.set_speed(moc_core::Speed::Speed1);
    for _ in 0..8 * 7 {
        state.update(1.0, &tree, &catalogue);
    }
    state.country(owner).unwrap().treasury
}

#[test]
fn a_game_set_up_without_taxes_collects_none() {
    assert!(treasury_after_eight_weeks(true) > Money(1_000_000));
    assert_eq!(treasury_after_eight_weeks(false), Money(1_000_000));
}

#[test]
fn a_game_set_up_without_tastes_has_no_appetites() {
    let catalogue = catalogue();
    let mut state = GameState::new(ScenarioId::ModernDay2016);
    let owner = usa();
    let mut country = moc_core::Country::new(owner, "United States".to_owned());
    country.population = 100;
    state.countries.insert(owner, country);
    state.set_province_populations(vec![100]);
    state.set_province_owners(vec![Some(owner)]);
    let mix = |key: &str| vec![(key.to_owned(), 1.0_f32)];
    state.migration_map = Some(MigrationMap::build(
        MapInput {
            neighbours: vec![Vec::new()],
            cultures: vec![mix("amish")],
            languages: vec![mix("english")],
            culture_speech: Vec::new(),
        },
        &Diaspora::default(),
        &[Some(owner)],
        &[100],
    ));
    let directory =
        std::env::temp_dir().join(format!("moc-settings-tastes-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("tastes.csv"),
        "kind,scope,group,good,strength,start,rise_weeks,hold_weeks,fall_weeks,note\n\
         taboo,culture,amish,electricity,,,,,,\n",
    )
    .unwrap();
    state.tastes = Tastes::load(&directory, &|key| key == "amish").unwrap();
    let _ = std::fs::remove_dir_all(&directory);

    assert!(
        state.appetites(owner, &catalogue).home_power_refused(0) > 0.0,
        "the Amish refuse electricity"
    );
    state.set_setting(Setting::Tastes, false);
    assert!(state.appetites(owner, &catalogue).is_empty());
}
