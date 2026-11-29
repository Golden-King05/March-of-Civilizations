//! The shipped culture content must load and mean what it says.

use moc_core::Cultures;

fn cultures() -> Cultures {
    Cultures::load(std::path::Path::new("../../assets")).expect("the shipped cultures must load")
}

#[test]
fn the_original_twelve_are_still_present() {
    let cultures = cultures();
    for key in [
        "dixie",
        "yankee",
        "midwesterner",
        "cascadian",
        "texan",
        "californian",
        "cajun",
        "cherokee",
        "quebecois",
        "acadian",
        "canadian",
        "miami",
    ] {
        assert!(cultures.culture_by_key(key).is_some(), "`{key}` is missing");
    }
    // And the placeholder, which every unwritten state in the world is made of.
    assert!(cultures.culture_by_key("other").is_some());
}

#[test]
fn the_tejano_split_and_the_sizable_oversight_are_fixed() {
    // Texan and Tejano are two cultures, not one with a secondary language,
    // and the divide is starker than the original design: neither speaks the
    // other's language as a matter of course any more.
    let cultures = cultures();
    let texan = cultures.culture_by_key("texan").expect("Texan exists");
    let tejano = cultures.culture_by_key("tejano").expect("Tejano exists");
    assert_ne!(texan.id, tejano.id);
    let spanish = cultures.language_by_key("spanish").unwrap().id;
    let english = cultures.language_by_key("english").unwrap().id;
    assert!(
        !texan.languages().any(|id| id == spanish),
        "Texan no longer speaks Spanish at all, for the starker divide"
    );
    assert!(tejano.primary.contains(&spanish));
    assert!(tejano.secondary.contains(&english));

    let african_american = cultures
        .culture_by_key("african_american")
        .expect("African American should no longer be an oversight");
    assert!(african_american.primary.contains(&english));
}

#[test]
fn the_new_indigenous_nations_are_present_and_distinct() {
    let cultures = cultures();
    for key in [
        "seminole",
        "navajo",
        "ute",
        "mohawk",
        "oneida",
        "onondaga",
        "cayuga",
        "seneca",
        "tuscarora",
        "ojibwe",
        "odawa",
        "potawatomi",
    ] {
        assert!(cultures.culture_by_key(key).is_some(), "`{key}` is missing");
    }

    // The Haudenosaunee are six nations under one council fire, not one
    // culture, and the same distinction the Francophone section already
    // draws for Québécois, Acadian and Cajun.
    let six: Vec<_> = [
        "mohawk",
        "oneida",
        "onondaga",
        "cayuga",
        "seneca",
        "tuscarora",
    ]
    .iter()
    .map(|key| cultures.culture_id(key).unwrap())
    .collect();
    let unique: std::collections::HashSet<_> = six.iter().collect();
    assert_eq!(
        unique.len(),
        6,
        "each Haudenosaunee nation is its own culture"
    );

    // Seminole is one nation made of two language communities, which is why
    // it gets two primary languages rather than a false single one.
    let seminole = cultures.culture_by_key("seminole").unwrap();
    assert_eq!(seminole.primary.len(), 2);
}

#[test]
fn californian_and_cascadian_are_defined_but_left_for_a_later_era() {
    // The user's own framing: both cultures are real and stay in the
    // catalogue, but neither belongs in the 1836 scenario's placements —
    // that is `province_cultures.csv`'s decision, not this file's, so this test
    // only pins that the *definitions* still exist.
    let cultures = cultures();
    assert!(cultures.culture_by_key("californian").is_some());
    assert!(cultures.culture_by_key("cascadian").is_some());
}

#[test]
fn the_french_speaking_cultures_are_three_separate_peoples() {
    // The reason culture and language are separate tables. Québécois, Acadian
    // and Cajun share a language and nothing else — two centuries and a
    // continent apart, and one deportation between them.
    let cultures = cultures();
    let french = cultures
        .language_by_key("french")
        .expect("French exists")
        .id;
    let speakers: Vec<&str> = cultures
        .speakers_of(french)
        .map(|culture| culture.key.as_str())
        .collect();
    for key in ["quebecois", "acadian", "cajun"] {
        assert!(speakers.contains(&key), "`{key}` should speak French");
    }
    // And each is its own culture rather than a variant of another.
    assert_ne!(
        cultures.culture_id("quebecois"),
        cultures.culture_id("acadian")
    );
    assert_ne!(cultures.culture_id("acadian"), cultures.culture_id("cajun"));
}

#[test]
fn the_indigenous_cultures_carry_their_own_languages() {
    // The design's own two cases. Cherokee has English *and* Cherokee as
    // everyday languages; Miami speaks English first and keeps Miami-Illinois
    // as the second.
    let cultures = cultures();
    let cherokee = cultures.culture_by_key("cherokee").unwrap();
    let cherokee_language = cultures.language_by_key("cherokee").unwrap().id;
    let english = cultures.language_by_key("english").unwrap().id;
    assert!(
        cherokee.primary.contains(&english) && cherokee.primary.contains(&cherokee_language),
        "the Cherokee should have both as everyday languages"
    );

    let miami = cultures.culture_by_key("miami").unwrap();
    let miami_illinois = cultures.language_by_key("miami_illinois").unwrap().id;
    assert_eq!(
        miami.primary,
        vec![english],
        "English first, as the design says"
    );
    assert!(
        miami.secondary.contains(&miami_illinois),
        "and Miami-Illinois second"
    );
}

#[test]
fn no_culture_exceeds_the_language_ceiling() {
    let cultures = cultures();
    for culture in cultures.cultures() {
        assert!(
            !culture.primary.is_empty(),
            "`{}` speaks nothing",
            culture.key
        );
        assert!(
            culture.primary.len() <= moc_core::culture::MAX_PRIMARY_LANGUAGES,
            "`{}` has too many everyday languages",
            culture.key
        );
    }
}

#[test]
fn every_language_is_spoken_by_somebody() {
    // A language nobody speaks is content that can be read in the file and
    // never seen in the game — the same rule the goods catalogue lives by.
    let cultures = cultures();
    let orphans: Vec<&str> = cultures
        .languages()
        .iter()
        .filter(|language| cultures.speakers_of(language.id).next().is_none())
        .map(|language| language.key.as_str())
        .collect();
    assert!(orphans.is_empty(), "nobody speaks these: {orphans:?}");
}

#[test]
fn the_2016_american_cultures_are_defined_and_distinct() {
    // The peoples the 2016 scenario places across the United States. Pinning
    // them as a set means a culture cannot be quietly dropped from the
    // catalogue while the province rows still name it.
    let cultures = cultures();
    for key in [
        "yankee",
        "dixie",
        "midwesterner",
        "appalachian",
        "african_american",
        "italian_american",
        "west_coaster",
        "cajun",
        "asian_american",
        "chinese_american",
        "korean_american",
    ] {
        assert!(cultures.culture_by_key(key).is_some(), "`{key}` is missing");
    }

    // The Asian American cultures are three peoples and one merged identity:
    // each of the specific ones keeps its own heritage language, and the merged
    // one speaks all three of them as heritage rather than everyday languages.
    let english = cultures.language_by_key("english").expect("english").id;
    let merged = cultures.culture_by_key("asian_american").unwrap();
    assert_eq!(merged.primary, vec![english]);
    assert_eq!(merged.secondary.len(), 3, "Chinese, Korean and Japanese");
    for (key, language) in [
        ("chinese_american", "chinese"),
        ("korean_american", "korean"),
    ] {
        let culture = cultures.culture_by_key(key).unwrap();
        let language = cultures
            .language_by_key(language)
            .expect("heritage language")
            .id;
        assert!(culture.primary.contains(&language), "`{key}`");
        assert!(culture.primary.contains(&english), "`{key}`");
        assert!(
            !merged.primary.contains(&language),
            "the merged identity speaks English day to day"
        );
    }
}
