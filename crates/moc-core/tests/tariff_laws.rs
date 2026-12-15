//! The tariff laws the 2016 game starts with: the data is whole, and says what the world really charged.

use moc_core::Catalogue;

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn tag(text: &str) -> moc_core::CountryTag {
    moc_core::CountryTag::new(text).unwrap()
}

fn game_tags() -> Vec<moc_core::CountryTag> {
    let text = std::fs::read_to_string("../../assets/economy/demography_countries.csv").unwrap();
    text.lines()
        .filter(|line| !line.starts_with('#') && !line.starts_with("tag,"))
        .filter_map(|line| line.split(',').next())
        .filter(|tag| tag.len() == 3)
        .map(tag_of)
        .collect()
}

fn tag_of(text: &str) -> moc_core::CountryTag {
    tag(text)
}

#[test]
fn nearly_every_country_has_a_schedule_and_every_rate_is_a_share_of_the_price() {
    let catalogue = catalogue();
    let statutes = catalogue.tariff_statutes();
    let tags = game_tags();
    let without: Vec<_> = tags
        .iter()
        .filter(|tag| !statutes.schedules.contains_key(tag))
        .map(|tag| tag.to_string())
        .collect();
    // The ones nobody lives in, and the world total, are the only ones left out.
    assert!(without.len() <= 10, "{without:?}");
    assert!(statutes.schedules.len() > 220);
    for (country, schedule) in &statutes.schedules {
        for rate in [schedule.primary, schedule.manufactured] {
            assert!((0.0..=1.0).contains(&rate), "{country}: {rate}");
        }
    }
}

#[test]
fn only_a_handful_of_countries_are_guessed_and_each_figure_says_where_it_came_from() {
    let text = std::fs::read_to_string("../../assets/economy/tariffs_2016.csv").unwrap();
    let rows: Vec<Vec<&str>> = text
        .lines()
        .filter(|line| !line.starts_with('#') && !line.starts_with("tag,"))
        .map(|line| line.split(',').collect())
        .collect();
    assert!(rows.len() > 220);
    assert!(rows.iter().all(|row| row.len() == 4 && !row[3].is_empty()));
    let guessed: Vec<&str> = rows
        .iter()
        .filter(|row| row[3] == "estimate")
        .map(|row| row[0])
        .collect();
    assert!(guessed.len() <= 8, "{guessed:?}");
    // The ones that were found are not guessed.
    for found in ["TWN", "KOS", "ERI", "TKM", "LBY", "IRQ", "GNQ"] {
        assert!(!guessed.contains(&found), "{found}");
    }
}

#[test]
fn the_schedules_say_what_the_world_really_charged() {
    let catalogue = catalogue();
    let statutes = catalogue.tariff_statutes();
    let usa = statutes.schedules[&tag("USA")];
    // The United States charged under 3% on average on both.
    assert!(usa.primary < 0.04 && usa.manufactured < 0.04);
    // Singapore charged next to nothing; Egypt a great deal on primary goods; India more on farm goods than on factory ones.
    let sgp = statutes.schedules[&tag("SGP")];
    assert!(sgp.primary < 0.02 && sgp.manufactured < 0.01);
    assert!(statutes.schedules[&tag("EGY")].primary > 0.25);
    let ind = statutes.schedules[&tag("IND")];
    assert!(ind.primary > ind.manufactured);
    // The EU's members share one rate.
    let (deu, fra, ita) = (
        statutes.schedules[&tag("DEU")],
        statutes.schedules[&tag("FRA")],
        statutes.schedules[&tag("ITA")],
    );
    assert_eq!(deu, fra);
    assert_eq!(fra, ita);
    // A territory follows its sovereign.
    assert_eq!(statutes.schedules[&tag("PRI")], usa);
}

#[test]
fn the_sector_rules_and_the_blocs_are_real_goods_and_real_countries() {
    let catalogue = catalogue();
    let statutes = catalogue.tariff_statutes();
    let tags = game_tags();
    let rice = catalogue.id_of("rice").unwrap();
    assert!(
        statutes
            .specials
            .iter()
            .any(|special| special.country == tag("JPN")
                && special.good == rice
                && special.rate >= 2.9)
    );
    assert!(
        statutes
            .specials
            .iter()
            .all(|special| special.rate > 0.0 && tags.contains(&special.country))
    );
    assert!(statutes.blocs.len() >= 10);
    let mut seen = std::collections::BTreeMap::new();
    for (name, members) in &statutes.blocs {
        assert!(members.len() >= 2, "{name}");
        for member in members {
            assert!(tags.contains(member), "{name}: {member}");
            // No country is in two blocs, or the "same bloc" test would join them.
            assert!(
                seen.insert(*member, name.clone()).is_none(),
                "{member} is in two blocs"
            );
        }
    }
    let eu = statutes
        .blocs
        .iter()
        .find(|(name, _)| name == "EU")
        .unwrap();
    assert!(eu.1.len() >= 27);
}

#[test]
fn ships_building_work_and_iron_are_manufactured_and_food_is_primary() {
    let catalogue = catalogue();
    let statutes = catalogue.tariff_statutes();
    for key in ["wooden_ship", "metal_ship", "construction", "iron"] {
        let id = catalogue.id_of(key).unwrap();
        assert!(statutes.primary.binary_search(&id).is_err(), "{key}");
    }
    for key in ["wheat", "coal", "copper", "fish", "meat"] {
        let id = catalogue.id_of(key).unwrap();
        assert!(statutes.primary.binary_search(&id).is_ok(), "{key}");
    }
}

#[test]
fn adopted_laws_charge_what_the_data_says() {
    let catalogue = catalogue();
    let mut book = moc_core::TariffBook::default();
    book.adopt(catalogue.tariff_statutes(), 0);
    let rice = catalogue.id_of("rice").unwrap();
    let wheat = catalogue.id_of("wheat").unwrap();
    // Japan keeps rice out; Germany and France trade wheat freely and charge the same on outsiders.
    assert!(book.rate(tag("JPN"), tag("USA"), rice) >= 2.9);
    assert_eq!(book.rate(tag("DEU"), tag("FRA"), wheat), 0.0);
    assert!(book.rate(tag("DEU"), tag("USA"), wheat) > 0.03);
    assert_eq!(
        book.rate(tag("DEU"), tag("USA"), wheat),
        book.rate(tag("FRA"), tag("USA"), wheat)
    );
    // NAFTA is free; a country outside it pays.
    assert_eq!(book.rate(tag("MEX"), tag("USA"), wheat), 0.0);
    assert!(book.rate(tag("MEX"), tag("BRA"), wheat) > 0.0);
}
