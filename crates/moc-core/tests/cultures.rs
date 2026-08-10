//! The shipped culture content must load and mean what it says.

use moc_core::Cultures;

fn cultures() -> Cultures {
    Cultures::load(std::path::Path::new("../../assets")).expect("the shipped cultures must load")
}

#[test]
fn the_twelve_the_design_calls_for_are_present() {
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
