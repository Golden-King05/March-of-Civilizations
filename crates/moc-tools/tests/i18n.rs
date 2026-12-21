//! The registry of phrases and the code that asks for them must stay in step: this is run with the rest of the tests,
//! so a phrase used but not written down, or written down and never used, fails the gate.

use std::path::Path;

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

#[test]
fn the_registry_and_the_code_agree() {
    let problems = moc_tools::i18n::check(root());
    assert!(problems.is_empty(), "\n{}\n", problems.join("\n"));
}

#[test]
fn every_language_file_listed_can_be_read() {
    let catalogue = moc_core::i18n::Catalogue::load(&moc_tools::i18n::lang_folder(root()), None);
    let (registry, problems) = moc_tools::i18n::read_registry(root());
    assert!(problems.is_empty(), "{problems:?}");
    for language in catalogue.languages() {
        let coverage = language.coverage(&registry);
        assert_eq!(
            coverage.total,
            coverage.translated + coverage.outdated + coverage.invalid + coverage.missing
        );
    }
}

#[test]
fn a_call_that_gives_the_wrong_values_is_found() {
    let dir = std::env::temp_dir().join(format!("moc-i18n-check-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("assets/lang")).unwrap();
    std::fs::create_dir_all(dir.join("crates/demo/src")).unwrap();
    std::fs::write(
        dir.join("assets/lang/en.tsv"),
        "a.one\tctx\tHello {name}\na.two\tctx\t{x} of {y}\na.plural.one\tctx\t{n} thing\na.plural.other\tctx\t{n} things\na.unused\tctx\tNobody asks\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("crates/demo/src/lib.rs"),
        r#"fn f() {
    let _ = tr!("a.one", name = who);
    let _ = tr!("a.two", x = 1, z = 2);
    let _ = tr!(
        "a.one"
    );
    let _ = tr_plural!("a.plural", count);
    let _ = tr!("missing.id");
}
"#,
    )
    .unwrap();
    let problems = moc_tools::i18n::check(&dir).join("\n");
    assert!(
        problems.contains("`a.two` has {x}, {y} but the call gives x, z"),
        "{problems}"
    );
    assert!(
        problems.contains("`a.one` has {name} but the call gives no values"),
        "{problems}"
    );
    assert!(
        problems.contains("`missing.id` is not in the registry"),
        "{problems}"
    );
    assert!(
        problems.contains("`a.unused` is in the registry but nothing asks for it"),
        "{problems}"
    );
    assert!(!problems.contains("a.plural"), "{problems}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// With every piece of data text translated to "§" and the English, loading the data must give back "§" text for each
/// kind: the ids the loaders ask for are the ones the generator writes.
#[test]
fn every_kind_of_data_text_is_asked_for_by_the_id_the_generator_writes() {
    use moc_core::i18n::{LanguageInfo, Plural, Translation};
    let (registry, _) = moc_tools::i18n::read_full_registry(root());
    let data = moc_tools::i18n::data_phrases(root());
    assert!(
        data.len() > 5000,
        "the data registry has {} phrases",
        data.len()
    );
    let mut translation = Translation::new(LanguageInfo {
        code: "xx".into(),
        name: "Test".into(),
        plural: Plural::OneOther,
        decimal: ".".into(),
        group: ",".into(),
        fonts: Vec::new(),
    });
    for phrase in &data {
        translation.set(&phrase.id, &format!("§{}", phrase.english), &phrase.english);
    }
    assert_eq!(
        translation.coverage(&registry).missing,
        registry.len() - data.len()
    );
    moc_core::i18n::use_language(translation);
    let assets = root().join("assets");
    let dump = format!(
        "{:?}\n{:?}\n{:?}\n{:?}",
        moc_core::Catalogue::load(&assets).expect("goods"),
        moc_core::Catalogue::load_expanded(&assets).expect("expanded goods"),
        moc_core::Cultures::load(&assets).expect("cultures"),
        moc_core::TechTree::load(&assets).expect("technologies"),
    );
    moc_core::i18n::use_english();
    // The first phrase of every kind that is asked for when the data is loaded.
    let kinds = [
        "good.",
        "expanded_good.",
        "mode.",
        "income_tier.",
        "tech.",
        "culture.",
        "language.",
        "religion.",
        "taste.",
    ];
    for kind in kinds {
        let first = data
            .iter()
            .find(|phrase| {
                phrase.id.starts_with(kind)
                    && phrase.english.len() < 600
                    && !phrase.english.contains('"')
                    && !phrase.english.contains('\\')
                    && !phrase.english.contains('\n')
            })
            .unwrap_or_else(|| panic!("no data text of kind {kind}"));
        let wanted = format!("\"§{}\"", first.english);
        assert!(
            dump.contains(&wanted),
            "{} ({}) is not asked for by its id",
            first.id,
            kind
        );
    }
}
