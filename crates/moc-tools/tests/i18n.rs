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
