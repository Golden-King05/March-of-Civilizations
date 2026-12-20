//! Looking after the translation registry from the outside: which phrases the code asks for, whether the registry and
//! the code agree, how far each language has got, and which text in the code has not yet gone into the registry.
//!
//! The registry and the languages themselves are read and judged by [`moc_core::i18n`]; this is the part that reads
//! the source.

use std::path::{Path, PathBuf};

use moc_core::i18n::{Catalogue, Registry};

/// A phrase the code asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Use {
    pub id: String,
    /// Asked for with `tr_plural!`, so it is a base with `.one` and `.other` forms.
    pub plural: bool,
    pub file: PathBuf,
    pub line: usize,
}

/// The source files of the game's crates.
pub fn source_files(root: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    let Ok(crates) = std::fs::read_dir(root.join("crates")) else {
        return files;
    };
    let mut crates: Vec<_> = crates.flatten().map(|entry| entry.path()).collect();
    crates.sort();
    for krate in crates {
        walk(&krate.join("src"), &mut files);
    }
    files
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The string literal that starts at `text` (which begins with `"`), and what follows it. Escapes are kept as written.
fn literal(text: &str) -> Option<(&str, &str)> {
    let body = text.strip_prefix('"')?;
    let mut escaped = false;
    for (index, c) in body.char_indices() {
        match c {
            '\\' if !escaped => escaped = true,
            '"' if !escaped => return Some((&body[..index], &body[index + 1..])),
            _ => escaped = false,
        }
    }
    None
}

/// Every `tr!("id")` and `tr_plural!("id", ..)` in the source.
pub fn used_ids(root: &Path) -> Vec<Use> {
    let mut found = Vec::new();
    for file in source_files(root) {
        // The registry's own documentation and tests name made-up ids.
        if file.ends_with("moc-core/src/i18n.rs") || file.ends_with("moc-tools/src/i18n.rs") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        // Comments are left out, so a phrase named in one is not counted; lines run on, so a call split over several
        // lines is found.
        let code: String = text
            .lines()
            .map(|line| line.split("//").next().unwrap_or(line))
            .collect::<Vec<_>>()
            .join("\n");
        for (name, plural) in [("tr!(", false), ("tr_plural!(", true)] {
            let mut from = 0;
            while let Some(at) = code[from..].find(name) {
                let start = from + at;
                from = start + name.len();
                if code[..start].chars().next_back().is_some_and(is_ident) {
                    continue;
                }
                if let Some((id, _)) = literal(code[from..].trim_start()) {
                    found.push(Use {
                        id: id.to_owned(),
                        plural,
                        file: file.clone(),
                        line: code[..start].matches('\n').count() + 1,
                    });
                }
            }
        }
    }
    found
}

/// Where the translation files are.
pub fn lang_folder(root: &Path) -> PathBuf {
    root.join("assets").join("lang")
}

/// Reads the registry from disk, with a note for each problem in it.
pub fn read_registry(root: &Path) -> (Registry, Vec<String>) {
    match std::fs::read_to_string(lang_folder(root).join("en.tsv")) {
        Ok(text) => Registry::parse(&text),
        Err(error) => (Registry::default(), vec![format!("en.tsv: {error}")]),
    }
}

/// Everything that is wrong between the registry, the code and the language files: ids the code asks for that the
/// registry lacks, phrases in the registry that nothing asks for, plural phrases without both forms, and phrases in a
/// language that the registry does not have. An empty list is a registry in step with the code.
pub fn check(root: &Path) -> Vec<String> {
    let (registry, mut problems) = read_registry(root);
    let used = used_ids(root);
    let mut used_ids: Vec<String> = Vec::new();
    for found in &used {
        let at = format!(
            "{}:{}",
            found
                .file
                .strip_prefix(root)
                .unwrap_or(&found.file)
                .display(),
            found.line
        );
        if found.plural {
            for form in ["one", "other"] {
                let id = format!("{}.{form}", found.id);
                if registry.get(&id).is_none() {
                    problems.push(format!(
                        "{at}: tr_plural!(\"{}\") needs `{id}` in the registry",
                        found.id
                    ));
                }
                used_ids.push(id);
            }
        } else {
            if registry.get(&found.id).is_none() {
                problems.push(format!("{at}: `{}` is not in the registry", found.id));
            }
            used_ids.push(found.id.clone());
        }
    }
    for phrase in registry.phrases() {
        if !used_ids.iter().any(|id| *id == phrase.id) {
            problems.push(format!(
                "`{}` is in the registry but nothing asks for it",
                phrase.id
            ));
        }
    }
    let catalogue = Catalogue::load(&lang_folder(root), None);
    for language in catalogue.languages() {
        for orphan in language.orphans(&registry) {
            problems.push(format!(
                "{}.tsv: `{orphan}` is not in the registry",
                language.info.code
            ));
        }
    }
    problems
}

/// Text in the code that looks like something the player reads and has not gone through the registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Untranslated {
    pub file: PathBuf,
    pub line: usize,
    pub text: String,
}

/// Which crates' text is meant for players. The editor and the tools are for the people who make the game.
const PLAYER_CRATES: [&str; 2] = ["moc-app", "moc-launcher"];

/// The marker a file carries to say that its text is not for translating: `//! i18n-exempt: why`.
const EXEMPT_FILE: &str = "i18n-exempt:";
/// The marker a line carries to say the same of itself: `// no-tr: why`.
const EXEMPT_LINE: &str = "no-tr";

/// Lines that hold a string which is not for the player, however much it looks like words: names of things for the
/// program, messages for the log and for a programmer, paths.
const NOT_SHOWN: [&str; 24] = [
    "Id::new(",
    "id_salt(",
    "log::",
    "panic!(",
    "assert",
    "expect(",
    "unreachable!(",
    "include_str!(",
    "include_bytes!(",
    "env::var(",
    "Path::new(",
    ".join(\"",
    "extension",
    "from_str(",
    "eprintln!(",
    "println!(",
    "tracing::",
    "#[",
    "debug!(",
    "warn!(",
    "info!(",
    "error!(",
    "anyhow!(",
    "bail!(",
];

/// Whether a literal reads as words for a person: not an identifier, a path, a key or a format of numbers.
fn reads_as_words(text: &str) -> bool {
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    if letters < 2 {
        return false;
    }
    // A single lower-case word is a key or a name for the program; words for a person have a space or a capital.
    if !text.contains(' ') && !text.starts_with(|c: char| c.is_uppercase()) {
        return false;
    }
    let identifier = text.chars().all(|c| {
        c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '.' | '-' | ':' | '/')
    });
    if identifier {
        return false;
    }
    !text.contains("::") && !text.contains(".rs") && !text.starts_with("http")
}

/// Every string in the player-facing code that looks like text for the player and is not in the registry, outside
/// tests. A rough net, kept honest by the two markers: a file may say `i18n-exempt:` and a line `no-tr`.
pub fn audit(root: &Path) -> Vec<Untranslated> {
    let mut found = Vec::new();
    for file in source_files(root) {
        let relative = file.strip_prefix(root).unwrap_or(&file).to_path_buf();
        let in_player_crate = PLAYER_CRATES
            .iter()
            .any(|name| relative.starts_with(Path::new("crates").join(name)));
        if !in_player_crate {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        if text
            .lines()
            .take_while(|line| line.starts_with("//!") || line.trim().is_empty())
            .any(|line| line.contains(EXEMPT_FILE))
        {
            continue;
        }
        for (number, line) in text.lines().enumerate() {
            // Everything from the test module on is test code.
            if line.trim() == "#[cfg(test)]" {
                break;
            }
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") || line.contains(EXEMPT_LINE) && line.contains("//") {
                continue;
            }
            let code = line.split(" // ").next().unwrap_or(line);
            if code.contains("tr!(") || code.contains("tr_plural!(") {
                continue;
            }
            if NOT_SHOWN.iter().any(|not| code.contains(not)) {
                continue;
            }
            let mut rest = code;
            while let Some(at) = rest.find('"') {
                let Some((text, after)) = literal(&rest[at..]) else {
                    break;
                };
                rest = after;
                if reads_as_words(text) {
                    found.push(Untranslated {
                        file: relative.clone(),
                        line: number + 1,
                        text: text.to_owned(),
                    });
                }
            }
        }
    }
    found
}
