//! Looks after the translations.
//!
//! ```text
//! i18n report            how far each language has got, in all and by area of the game
//! i18n check             whether the registry and the code agree (the gate runs the same check)
//! i18n audit [--list]    text in the code that is not yet in the registry, by file (or each line)
//! i18n template <code>   a file for a translator, with every phrase, its context and its English
//! i18n sync              writes assets/lang/en_data.tsv from the data files (goods, technologies, peoples ...)
//! ```
//!
//! Run from the root of the repository.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use moc_core::i18n::Catalogue;
use moc_tools::i18n::{audit, check, lang_folder, read_full_registry, sync_data_registry};

fn main() -> Result<()> {
    let root = PathBuf::from(".");
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("report") => report(&root),
        Some("check") => {
            let problems = check(&root);
            for problem in &problems {
                println!("{problem}");
            }
            if problems.is_empty() {
                println!("The registry and the code agree.");
                Ok(())
            } else {
                bail!("{} problem(s)", problems.len())
            }
        }
        Some("audit") => {
            let list = args.next().as_deref() == Some("--list");
            let found = audit(&root);
            let mut by_file: std::collections::BTreeMap<&PathBuf, usize> = Default::default();
            for item in &found {
                *by_file.entry(&item.file).or_default() += 1;
                if list {
                    println!("{}:{}: {}", item.file.display(), item.line, item.text);
                }
            }
            println!();
            for (file, count) in &by_file {
                println!("{count:5}  {}", file.display());
            }
            println!("{:5}  not yet in the registry", found.len());
            Ok(())
        }
        Some("sync") => {
            let changed = sync_data_registry(&root)?;
            println!(
                "{}",
                if changed {
                    "assets/lang/en_data.tsv written."
                } else {
                    "assets/lang/en_data.tsv is up to date."
                }
            );
            Ok(())
        }
        Some("template") => {
            let code = args.next().context("which language? `i18n template de`")?;
            let (registry, _) = read_full_registry(&root);
            let catalogue = Catalogue::load(&lang_folder(&root), None);
            let language = catalogue
                .get(&code)
                .with_context(|| format!("`{code}` is not in assets/lang/languages.tsv"))?;
            print!("{}", language.template(&registry));
            Ok(())
        }
        _ => bail!("i18n report | check | audit [--list] | sync | template <code>"),
    }
}

fn report(root: &std::path::Path) -> Result<()> {
    let (registry, problems) = read_full_registry(root);
    for problem in problems {
        println!("registry: {problem}");
    }
    println!("{} phrases in the registry (English).\n", registry.len());
    let catalogue = Catalogue::load(&lang_folder(root), None);
    if catalogue.languages().is_empty() {
        println!("No other language yet: add one to assets/lang/languages.tsv.");
    }
    for language in catalogue.languages() {
        let all = language.coverage(&registry);
        println!(
            "{} ({}): {}% translated: {} of {} phrases; {} outdated, {} invalid, {} missing",
            language.info.name,
            language.info.code,
            all.percent(),
            all.translated,
            all.total,
            all.outdated,
            all.invalid,
            all.missing
        );
        for (area, coverage) in language.coverage_by_area(&registry) {
            println!(
                "    {area:<14} {:>3}%  {}/{}",
                coverage.percent(),
                coverage.translated,
                coverage.total
            );
        }
    }
    Ok(())
}
