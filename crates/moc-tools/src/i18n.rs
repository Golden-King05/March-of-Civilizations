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
    /// The names of the values given, as in `tr!("x", name = value)`; `None` for a call that cannot be read this way.
    pub args: Option<Vec<String>>,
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

/// The names of the values in the rest of a call, after its first argument: for `, name = a, other = b)` they are
/// `name` and `other`. Reads as far as the bracket that closes the call.
fn call_names(rest: &str) -> Vec<String> {
    let mut names = Vec::new();
    let (mut depth, mut chars) = (0usize, rest.char_indices().peekable());
    let mut token = String::new();
    let mut at_start = true;
    while let Some((index, c)) = chars.next() {
        match c {
            '"' => {
                // Skip a string whole.
                let mut escaped = false;
                for (_, d) in chars.by_ref() {
                    if d == '\\' && !escaped {
                        escaped = true;
                    } else if d == '"' && !escaped {
                        break;
                    } else {
                        escaped = false;
                    }
                }
                at_start = false;
                token.clear();
            }
            '(' | '[' | '{' => {
                depth += 1;
                at_start = false;
                token.clear();
            }
            ')' | ']' | '}' => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
                token.clear();
            }
            ',' if depth == 0 => {
                at_start = true;
                token.clear();
            }
            _ if c.is_whitespace() => {
                if !token.is_empty() && at_start {
                    // A name may be followed by a space before its `=`.
                    let tail = rest[index..].trim_start();
                    if tail.starts_with('=') && !tail.starts_with("==") {
                        names.push(std::mem::take(&mut token));
                        at_start = false;
                    }
                }
            }
            '=' if depth == 0 && at_start && !token.is_empty() => {
                if !rest[index..].starts_with("==") {
                    names.push(std::mem::take(&mut token));
                }
                at_start = false;
            }
            _ if at_start && depth == 0 && (c.is_alphanumeric() || c == '_') => token.push(c),
            _ => {
                if depth == 0 {
                    at_start = false;
                    token.clear();
                }
            }
        }
    }
    names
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
        for (name, plural, macro_call) in [
            ("tr!(", false, true),
            ("tr_plural!(", true, true),
            ("tr_args(", false, false),
            ("tr(", false, false),
        ] {
            let mut from = 0;
            while let Some(at) = code[from..].find(name) {
                let start = from + at;
                from = start + name.len();
                if code[..start].chars().next_back().is_some_and(is_ident) {
                    continue;
                }
                let Some((id, rest)) = literal(code[from..].trim_start()) else {
                    continue;
                };
                found.push(Use {
                    id: id.to_owned(),
                    args: macro_call.then(|| call_names(rest)),
                    plural,
                    file: file.clone(),
                    line: code[..start].matches('\n').count() + 1,
                });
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
/// Phrases the code asks for by an id it builds at run time (`date.month.{n}`) or from inside the registry's own code
/// (`date.long`, `number.percent`): never reported as unused.
const DYNAMIC_PREFIXES: [&str; 2] = ["date.", "number."];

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
        let ids: Vec<String> = if found.plural {
            ["one", "other"]
                .iter()
                .map(|form| format!("{}.{form}", found.id))
                .collect()
        } else {
            vec![found.id.clone()]
        };
        for id in ids {
            match registry.get(&id) {
                None => problems.push(format!("{at}: `{id}` is not in the registry")),
                Some(phrase) => {
                    // The values the call gives must be the placeholders the phrase has: a name that is not
                    // there would be left in the text as it is written.
                    if let Some(args) = &found.args {
                        let mut wanted = moc_core::i18n::placeholders(&phrase.english);
                        if found.plural {
                            wanted.retain(|name| name != "n");
                        }
                        let mut given = args.clone();
                        wanted.sort();
                        given.sort();
                        if wanted != given {
                            problems.push(format!(
                                "{at}: `{id}` has {} but the call gives {}",
                                if wanted.is_empty() {
                                    "no values".to_owned()
                                } else {
                                    format!("{{{}}}", wanted.join("}, {"))
                                },
                                if given.is_empty() {
                                    "no values".to_owned()
                                } else {
                                    given.join(", ")
                                }
                            ));
                        }
                    }
                }
            }
            used_ids.push(id);
        }
    }
    for phrase in registry.phrases() {
        if !used_ids.iter().any(|id| *id == phrase.id)
            && !DYNAMIC_PREFIXES
                .iter()
                .any(|prefix| phrase.id.starts_with(prefix))
        {
            problems.push(format!(
                "`{}` is in the registry but nothing asks for it",
                phrase.id
            ));
        }
    }
    let on_disk =
        std::fs::read_to_string(lang_folder(root).join(moc_core::i18n::DATA_REGISTRY_FILE))
            .unwrap_or_default();
    if on_disk != data_registry_text(root) {
        problems.push(
            "assets/lang/en_data.tsv is out of date with the data files: run `cargo run -p moc-tools --bin i18n -- sync`"
                .to_owned(),
        );
    }
    let (full, _) = read_full_registry(root);
    let catalogue = Catalogue::load(&lang_folder(root), None);
    for language in catalogue.languages() {
        for orphan in language.orphans(&full) {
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

/// Which crates' text is meant for players and goes through the registry. The editor and the tools are for the people who
/// make the game. The launcher is a separate program that never depends on the game's crates, so it cannot use the
/// registry yet and stays English until it has a small translation module of its own.
const PLAYER_CRATES: [&str; 1] = ["moc-app"];

/// The marker a file carries to say that its text is not for translating: `//! i18n-exempt: why`.
const EXEMPT_FILE: &str = "i18n-exempt:";
/// The marker a line carries to say the same of itself: `// no-tr: why`.
const EXEMPT_LINE: &str = "no-tr";

/// Lines that hold a string which is not for the player, however much it looks like words: names of things for the
/// program, messages for the log and for a programmer, paths.
const NOT_SHOWN: [&str; 37] = [
    "strip_prefix(",
    "var_os(",
    "(Button::",
    "(Axis::",
    "(KeyCode::",
    "FontFamily::",
    "Panel::left(",
    "Panel::right(",
    "Panel::top(",
    "Panel::bottom(",
    "load_texture(",
    "Grid::new(",
    "with_title(",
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

/// One kind of text that lives in a data file: which file, how its id is made from the row, and which columns hold
/// words for the player.
struct DataSource {
    file: &'static str,
    /// The id of a row: `good.{key}`. `{column}` is the row's value, slugged; `{column|all}` uses `all` when it is empty.
    id: &'static str,
    /// The columns that hold text: the column, the end of the id (`.name`) and what a translator is told.
    texts: &'static [(&'static str, &'static str, &'static str)],
}

const DATA_SOURCES: &[DataSource] = &[
    DataSource {
        file: "economy/companies.csv",
        id: "company.{key}",
        texts: &[(
            "name",
            ".name",
            "Name of a company, a parody of a real one: keep the joke if your language can (assets/economy/companies.csv)",
        )],
    },
    DataSource {
        file: "economy/exchanges.csv",
        id: "exchange.{key}",
        texts: &[(
            "name",
            ".name",
            "Name of a stock exchange, a parody of a real one: keep the joke if your language can (assets/economy/exchanges.csv)",
        )],
    },
    DataSource {
        file: "map/canals.csv",
        id: "canal.{canal}",
        texts: &[(
            "name",
            ".name",
            "Name of a real canal, shown on its building's page (assets/map/canals.csv)",
        )],
    },
    DataSource {
        file: "economy/goods.csv",
        id: "good.{key}",
        texts: &[
            (
                "name",
                ".name",
                "Name of a good, shown wherever the good is (assets/economy/goods.csv)",
            ),
            (
                "description",
                ".description",
                "What a good is, shown when the player points at it (assets/economy/goods.csv)",
            ),
        ],
    },
    DataSource {
        file: "economy/goods.csv",
        id: "good_category.{category}",
        texts: &[(
            "category",
            "",
            "Name of a group of goods, over its goods in the market screen (assets/economy/goods.csv)",
        )],
    },
    DataSource {
        file: "economy/expanded_goods.csv",
        id: "expanded_good.{key}",
        texts: &[
            (
                "name",
                ".name",
                "Name of a good that is its own good only when goods are expanded (assets/economy/expanded_goods.csv)",
            ),
            (
                "description",
                ".description",
                "What an expanded good is (assets/economy/expanded_goods.csv)",
            ),
        ],
    },
    DataSource {
        file: "economy/modes.csv",
        id: "mode.{building}.{good|all}.{mode}",
        texts: &[
            (
                "name",
                ".name",
                "Name of a way of working a building (assets/economy/modes.csv)",
            ),
            (
                "description",
                ".description",
                "What a way of working a building does (assets/economy/modes.csv)",
            ),
        ],
    },
    DataSource {
        file: "economy/income_tiers.csv",
        id: "income_tier.{tier}",
        texts: &[(
            "name",
            ".name",
            "Name of an income tier of the people, from the poorest to the richest (assets/economy/income_tiers.csv)",
        )],
    },
    DataSource {
        file: "tech/technologies.csv",
        id: "tech.{key}",
        texts: &[
            (
                "name",
                ".name",
                "Name of a technology (assets/tech/technologies.csv)",
            ),
            (
                "description",
                ".description",
                "What a technology is and does (assets/tech/technologies.csv)",
            ),
        ],
    },
    DataSource {
        file: "culture/cultures.csv",
        id: "culture.{key}",
        texts: &[
            (
                "name",
                ".name",
                "Name of a people (a culture), shown on the map and in the panels (assets/culture/cultures.csv)",
            ),
            (
                "description",
                ".description",
                "A paragraph about a people (assets/culture/cultures.csv)",
            ),
        ],
    },
    DataSource {
        file: "culture/languages.csv",
        id: "language.{key}",
        texts: &[
            (
                "name",
                ".name",
                "Name of a language (assets/culture/languages.csv)",
            ),
            (
                "description",
                ".description",
                "A paragraph about a language (assets/culture/languages.csv)",
            ),
        ],
    },
    DataSource {
        file: "culture/religions.csv",
        id: "religion.{key}",
        texts: &[
            (
                "name",
                ".name",
                "Name of a faith (assets/culture/religions.csv)",
            ),
            (
                "description",
                ".description",
                "A paragraph about a faith and what it asks of those who follow it (assets/culture/religions.csv)",
            ),
        ],
    },
    DataSource {
        file: "culture/tastes.csv",
        id: "taste.{kind}.{scope}.{group}.{good}",
        texts: &[(
            "note",
            ".note",
            "The reason a people or a faith refuses, craves or fancies a good, shown to the player (assets/culture/tastes.csv)",
        )],
    },
];

/// Fills `{column}` and `{column|default}` in an id from a row.
fn data_id(template: &str, row: &std::collections::HashMap<String, String>) -> Option<String> {
    let mut out = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let close = rest[open..].find('}')? + open;
        let spec = &rest[open + 1..close];
        let (column, default) = spec.split_once('|').unwrap_or((spec, ""));
        let value = row.get(column).map_or("", |v| v.trim());
        let part = moc_core::i18n::slug(if value.is_empty() { default } else { value });
        if part.is_empty() {
            return None;
        }
        out.push_str(&part);
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// The phrases that live in the game's data files, in the order of the files: what the data registry holds. Each row of
/// text becomes one phrase; the same id twice (an expanded good listed for several sources) is one phrase.
pub fn data_phrases(root: &Path) -> Vec<moc_core::i18n::Phrase> {
    let mut phrases: Vec<moc_core::i18n::Phrase> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for source in DATA_SOURCES {
        let path = root.join("assets").join(source.file);
        let Ok(mut reader) = csv::ReaderBuilder::new()
            .comment(Some(b'#'))
            .flexible(true)
            .from_path(&path)
        else {
            continue;
        };
        let Ok(headers) = reader.headers().cloned() else {
            continue;
        };
        for record in reader.records().flatten() {
            let row: std::collections::HashMap<String, String> = headers
                .iter()
                .zip(record.iter())
                .map(|(h, v)| (h.to_owned(), v.to_owned()))
                .collect();
            let Some(base) = data_id(source.id, &row) else {
                continue;
            };
            for (column, suffix, context) in source.texts {
                let text = row.get(*column).map_or("", |t| t.trim());
                if text.is_empty() {
                    continue;
                }
                let id = format!("{base}{suffix}");
                if seen.insert(id.clone()) {
                    phrases.push(moc_core::i18n::Phrase {
                        id,
                        context: (*context).to_owned(),
                        english: text.to_owned(),
                    });
                }
            }
        }
    }
    phrases
}

/// The text of the data registry file as the data files make it now.
pub fn data_registry_text(root: &Path) -> String {
    let mut out = String::from(
        "# GENERATED by `cargo run -p moc-tools --bin i18n -- sync` from the data files. Do not edit by hand: change the data file\n\
         # and run it again. id\tcontext\tEnglish\n",
    );
    for phrase in data_phrases(root) {
        out.push_str(&format!(
            "{}\t{}\t{}\n",
            phrase.id,
            moc_core::i18n::escape(&phrase.context),
            moc_core::i18n::escape(&phrase.english)
        ));
    }
    out
}

/// Writes the data registry file. Returns whether it changed.
pub fn sync_data_registry(root: &Path) -> std::io::Result<bool> {
    let path = lang_folder(root).join(moc_core::i18n::DATA_REGISTRY_FILE);
    let text = data_registry_text(root);
    if std::fs::read_to_string(&path).is_ok_and(|current| current == text) {
        return Ok(false);
    }
    std::fs::write(path, text)?;
    Ok(true)
}

/// The registry of the interface and the data together, as it is on disk.
pub fn read_full_registry(root: &Path) -> (Registry, Vec<String>) {
    let (mut registry, mut problems) = read_registry(root);
    match std::fs::read_to_string(lang_folder(root).join(moc_core::i18n::DATA_REGISTRY_FILE)) {
        Ok(text) => {
            let (data, more) = Registry::parse(&text);
            problems.extend(more);
            registry.extend(data);
        }
        Err(_) => problems.push("en_data.tsv is missing: run `i18n sync`".to_owned()),
    }
    (registry, problems)
}
