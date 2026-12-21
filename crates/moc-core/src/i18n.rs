//! Translation: every phrase the player reads, kept whole and with its context, in one registry.
//!
//! Text is not translated word by word or by number. A phrase is a whole sentence or label, and it is kept with a note
//! of where it appears and what it does, so that a translator sees what they are translating. The registry is
//! `assets/lang/en.tsv`: a line to each phrase, `id`, `context` and the English text, separated by tabs. The code asks
//! for a phrase by its id (`tr!("menu.new_game")`) and gets the text in the language in use, or the English if that
//! language has not got it yet. A language is a file, `assets/lang/<code>.tsv`, with a line to each phrase it has
//! translated: `id`, the translation and a short fingerprint of the English it was made from. When the English later
//! changes, the fingerprint no longer fits and the phrase is shown as *outdated* until someone reads it again.
//!
//! That gives the numbers a language is judged by: how many of the phrases are translated, how many are outdated, how
//! many are missing, in all and by area of the game (the first part of the id: `menu`, `settings`, ...).
//!
//! Placeholders are written `{name}` and are filled in from the call (`tr!("save.slot", number = 3)`); a translation
//! must hold the same ones as the English. Plurals have a phrase to each form, named `id.one` and `id.other` (and
//! `.few` and `.many` for languages that need them); [`tr_plural!`] picks by the number and the language's rule.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::{OnceLock, RwLock};

/// The registry, compiled in so that English is always there, whatever else is or is not on disk.
const ENGLISH_REGISTRY: &str = include_str!("../../../assets/lang/en.tsv");

/// The language the phrases are written in. It needs no file.
pub const ENGLISH: &str = "en";
/// The language that is made out of English by marking every letter, to show up text that has not been routed through
/// the registry and to try layouts with longer words. It is offered only when asked for.
pub const PSEUDO: &str = "qps";

/// One phrase, as the English registry has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phrase {
    /// Where it is kept: `area.screen.thing`, in lower case, with dots and underscores.
    pub id: String,
    /// What a translator needs to know: where it is shown and what it does.
    pub context: String,
    /// The English text, with `{placeholders}`.
    pub english: String,
}

impl Phrase {
    /// The part of the game it belongs to: the first part of the id.
    pub fn area(&self) -> &str {
        area_of(&self.id)
    }
}

/// The part of the game an id belongs to.
pub fn area_of(id: &str) -> &str {
    id.split('.').next().unwrap_or(id)
}

/// Text in a file keeps tabs and line ends as `\t` and `\n`, and a backslash as `\\`.
pub fn escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
}

/// The reverse of [`escape`].
pub fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// A short fingerprint of an English text (FNV-1a, eight hex digits), kept in a translation to know whether the English
/// has changed since.
pub fn fingerprint(english: &str) -> String {
    let mut hash: u32 = 0x811C_9DC5;
    for byte in english.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}")
}

/// The `{placeholders}` in a text, in order of first appearance, without repeats.
pub fn placeholders(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else { break };
        let name = &after[..close];
        if !name.is_empty()
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && !found.iter().any(|seen| seen == name)
        {
            found.push(name.to_owned());
        }
        rest = &after[close + 1..];
    }
    found
}

fn same_placeholders(a: &str, b: &str) -> bool {
    let (mut a, mut b) = (placeholders(a), placeholders(b));
    a.sort();
    b.sort();
    a == b
}

/// Fills `{name}` in a text from `args`. A placeholder with no value is left as it is.
pub fn fill(text: &str, args: &[(&str, &str)]) -> String {
    if args.is_empty() || !text.contains('{') {
        return text.to_owned();
    }
    let mut out = text.to_owned();
    for (name, value) in args {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

/// The phrases of the registry, in the order of the file.
#[derive(Debug, Clone, Default)]
pub struct Registry {
    phrases: Vec<Phrase>,
    index: HashMap<String, usize>,
}

impl Registry {
    /// Reads a registry. Returns what it could read and a note for each line it could not, or that repeats an id.
    pub fn parse(text: &str) -> (Registry, Vec<String>) {
        let mut registry = Registry::default();
        let mut problems = Vec::new();
        for (number, line) in text.lines().enumerate() {
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let mut fields = line.split('\t');
            let (Some(id), Some(context), Some(english)) =
                (fields.next(), fields.next(), fields.next())
            else {
                problems.push(format!(
                    "line {}: needs an id, a context and a text",
                    number + 1
                ));
                continue;
            };
            let id = id.trim();
            if id.is_empty()
                || !id
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_')
            {
                problems.push(format!(
                    "line {}: `{id}` is not an id (lower case, digits, dots, underscores)",
                    number + 1
                ));
                continue;
            }
            if registry.index.contains_key(id) {
                problems.push(format!(
                    "line {}: `{id}` is already in the registry",
                    number + 1
                ));
                continue;
            }
            if english.is_empty() {
                problems.push(format!("line {}: `{id}` has no text", number + 1));
                continue;
            }
            registry.index.insert(id.to_owned(), registry.phrases.len());
            registry.phrases.push(Phrase {
                id: id.to_owned(),
                context: unescape(context),
                english: unescape(english),
            });
        }
        (registry, problems)
    }

    pub fn phrases(&self) -> &[Phrase] {
        &self.phrases
    }

    /// Adds the phrases of another registry that this one does not have.
    pub fn extend(&mut self, other: Registry) {
        for phrase in other.phrases {
            if !self.index.contains_key(&phrase.id) {
                self.index.insert(phrase.id.clone(), self.phrases.len());
                self.phrases.push(phrase);
            }
        }
    }

    pub fn get(&self, id: &str) -> Option<&Phrase> {
        self.index.get(id).map(|&index| &self.phrases[index])
    }

    pub fn len(&self) -> usize {
        self.phrases.len()
    }

    pub fn is_empty(&self) -> bool {
        self.phrases.is_empty()
    }

    /// The registry as a file.
    pub fn to_text(&self) -> String {
        let mut out = String::from("# id\tcontext\tEnglish\n");
        for phrase in &self.phrases {
            out.push_str(&format!(
                "{}\t{}\t{}\n",
                phrase.id,
                escape(&phrase.context),
                escape(&phrase.english)
            ));
        }
        out
    }
}

/// The English registry that is compiled in.
pub fn registry() -> &'static Registry {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let (registry, problems) = Registry::parse(ENGLISH_REGISTRY);
        for problem in problems {
            log::warn!("assets/lang/en.tsv: {problem}");
        }
        registry
    })
}

/// The file of phrases generated from the game's data (names and descriptions of goods, technologies, peoples ...).
pub const DATA_REGISTRY_FILE: &str = "en_data.tsv";

/// An id for a piece of text from a data file: `slug("Cooking oil")` is `cooking_oil`. Lower case, with every run of
/// anything else made one underscore. The tool that writes the data registry and the code that loads the data both use
/// it, so they agree on the ids.
pub fn slug(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

/// The English registry together with the phrases generated from the data files: all there is to translate. The data
/// file is read from `assets/lang` and is missing in a copy of the game that has not got it, which is no matter.
pub fn load_full_registry(assets: &Path) -> Registry {
    let mut registry = registry().clone();
    if let Ok(text) = std::fs::read_to_string(assets.join("lang").join(DATA_REGISTRY_FILE)) {
        let (data, problems) = Registry::parse(&text);
        for problem in problems {
            log::warn!("{DATA_REGISTRY_FILE}: {problem}");
        }
        registry.extend(data);
    }
    registry
}

/// How a language counts: which form of a plural phrase goes with a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plural {
    /// One for exactly 1, other for the rest (English, German, Spanish, Italian, ...).
    OneOther,
    /// One for 0 and 1, other for the rest (French, Portuguese).
    French,
    /// One form for every number (Japanese, Chinese, Korean, Vietnamese).
    Other,
    /// One, few, many and other (Russian, Ukrainian).
    Slavic,
}

/// A plural form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    One,
    Few,
    Many,
    Other,
}

impl Form {
    pub fn key(self) -> &'static str {
        match self {
            Form::One => "one",
            Form::Few => "few",
            Form::Many => "many",
            Form::Other => "other",
        }
    }
}

impl Plural {
    pub fn from_key(key: &str) -> Option<Plural> {
        Some(match key {
            "one_other" => Plural::OneOther,
            "french" => Plural::French,
            "other" => Plural::Other,
            "slavic" => Plural::Slavic,
            _ => return None,
        })
    }

    /// The forms this rule has.
    pub fn forms(self) -> &'static [Form] {
        match self {
            Plural::OneOther | Plural::French => &[Form::One, Form::Other],
            Plural::Other => &[Form::Other],
            Plural::Slavic => &[Form::One, Form::Few, Form::Many, Form::Other],
        }
    }

    /// The form that goes with `n`.
    pub fn form(self, n: i64) -> Form {
        let n = n.unsigned_abs();
        match self {
            Plural::OneOther => {
                if n == 1 {
                    Form::One
                } else {
                    Form::Other
                }
            }
            Plural::French => {
                if n < 2 {
                    Form::One
                } else {
                    Form::Other
                }
            }
            Plural::Other => Form::Other,
            Plural::Slavic => {
                let (last, last_two) = (n % 10, n % 100);
                if last == 1 && last_two != 11 {
                    Form::One
                } else if (2..=4).contains(&last) && !(12..=14).contains(&last_two) {
                    Form::Few
                } else if last == 0 || (5..=9).contains(&last) || (11..=14).contains(&last_two) {
                    Form::Many
                } else {
                    Form::Other
                }
            }
        }
    }
}

/// A language the game can be shown in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageInfo {
    /// `de`, `pt-br`, ...: the name of the file.
    pub code: String,
    /// The language's name in itself: `Deutsch`.
    pub name: String,
    pub plural: Plural,
    /// What stands between the whole part of a number and the fraction: `.` in English, `,` in German.
    pub decimal: String,
    /// What groups the digits of a large number in threes: `,` in English, `.` in German, a thin space in French.
    pub group: String,
    /// The scripts the language is written in, as the keys in `assets/fonts/scripts/fonts.tsv` (`arab`, `jpan`, ...), the
    /// first being the one whose font is tried first. Empty for a language that Latin, Greek and Cyrillic cover.
    pub fonts: Vec<String>,
}

impl LanguageInfo {
    pub fn english() -> LanguageInfo {
        LanguageInfo {
            code: ENGLISH.to_owned(),
            name: "English".to_owned(),
            plural: Plural::OneOther,
            decimal: ".".to_owned(),
            group: ",".to_owned(),
            fonts: Vec::new(),
        }
    }
}

/// Reads `languages.tsv`: a line to each language, `code`, its name in itself, its plural rule and, if it differs from
/// English, the decimal separator and the digit grouping (`.` and `,` when left out; write `none` for no grouping), and
/// last the scripts it is written in, as font keys separated by commas (`hans`, or `arab,aran`).
pub fn parse_languages(text: &str) -> Vec<LanguageInfo> {
    text.lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            let mut fields = line.trim_end_matches(['\r', '\n']).split('\t');
            let code = fields.next()?.trim().to_owned();
            let name = fields.next()?.trim().to_owned();
            let plural = Plural::from_key(fields.next()?.trim())?;
            let decimal = fields
                .next()
                .map(str::trim)
                .filter(|f| !f.is_empty())
                .unwrap_or(".")
                .to_owned();
            // The grouping is often a space of some kind, so it is not trimmed.
            let group = match fields.next().filter(|f| !f.is_empty()) {
                Some("none") => String::new(),
                Some(other) => other.to_owned(),
                None => ",".to_owned(),
            };
            let fonts = fields
                .next()
                .map(|list| {
                    list.split(',')
                        .map(|key| key.trim().to_owned())
                        .filter(|key| !key.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            (!code.is_empty() && !name.is_empty()).then_some(LanguageInfo {
                code,
                name,
                plural,
                decimal,
                group,
                fonts,
            })
        })
        .collect()
}

/// What a language has made of one phrase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Translated from the English as it now is.
    Translated,
    /// Translated, but the English has changed since: it needs reading again. It is still shown.
    Outdated,
    /// Translated, but with other `{placeholders}` than the English: it is not used.
    Invalid,
    /// Not translated.
    Missing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    text: String,
    /// The fingerprint of the English it was translated from, if the file said.
    from: Option<String>,
}

/// The phrases of one language that have been translated.
#[derive(Debug, Clone)]
pub struct Translation {
    pub info: LanguageInfo,
    entries: HashMap<String, Entry>,
}

impl Translation {
    pub fn new(info: LanguageInfo) -> Translation {
        Translation {
            info,
            entries: HashMap::new(),
        }
    }

    /// Reads a language file: lines of `id`, the translation and optionally the fingerprint of the English. A line
    /// with no translation counts as not yet done. Comment lines begin with `#`.
    pub fn parse(info: LanguageInfo, text: &str) -> Translation {
        let mut translation = Translation::new(info);
        for line in text.lines() {
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let mut fields = line.split('\t');
            let (Some(id), Some(text)) = (fields.next(), fields.next()) else {
                continue;
            };
            let text = unescape(text);
            if text.trim().is_empty() {
                continue;
            }
            let from = fields
                .next()
                .map(str::trim)
                .filter(|hash| !hash.is_empty())
                .map(str::to_owned);
            translation
                .entries
                .insert(id.trim().to_owned(), Entry { text, from });
        }
        translation
    }

    /// Sets a phrase's translation, as made from the English `english`.
    pub fn set(&mut self, id: &str, text: &str, english: &str) {
        self.entries.insert(
            id.to_owned(),
            Entry {
                text: text.to_owned(),
                from: Some(fingerprint(english)),
            },
        );
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The ids in the file that the registry does not have: left over from a phrase that was removed or renamed.
    pub fn orphans<'a>(&'a self, registry: &Registry) -> Vec<&'a str> {
        let mut orphans: Vec<&str> = self
            .entries
            .keys()
            .map(String::as_str)
            .filter(|id| !self.is_known(registry, id))
            .collect();
        orphans.sort_unstable();
        orphans
    }

    /// Whether an id is one of the registry's, or a plural form of one that this language adds (`.few`, `.many`).
    fn is_known(&self, registry: &Registry, id: &str) -> bool {
        if registry.get(id).is_some() {
            return true;
        }
        id.rsplit_once('.').is_some_and(|(base, form)| {
            ["one", "few", "many", "other"].contains(&form)
                && registry.get(&format!("{base}.other")).is_some()
        })
    }

    /// What this language has made of a phrase.
    pub fn state(&self, registry: &Registry, id: &str) -> State {
        let (Some(entry), Some(english)) = (self.entries.get(id), self.english_for(registry, id))
        else {
            return State::Missing;
        };
        if !same_placeholders(&entry.text, english) {
            return State::Invalid;
        }
        match &entry.from {
            Some(from) if *from != fingerprint(english) => State::Outdated,
            _ => State::Translated,
        }
    }

    /// The English a plural form such as `x.few` is made from: that of `x.other`.
    fn english_for<'r>(&self, registry: &'r Registry, id: &str) -> Option<&'r str> {
        if let Some(phrase) = registry.get(id) {
            return Some(&phrase.english);
        }
        let (base, _) = id.rsplit_once('.')?;
        registry
            .get(&format!("{base}.other"))
            .map(|p| p.english.as_str())
    }

    /// The translation of a piece of text from a data file, for which the registry holds no copy in the program: it can be
    /// used if it holds the same `{placeholders}` as the English that was passed in.
    pub fn data_text(&self, id: &str, english: &str) -> Option<&str> {
        let entry = self.entries.get(id)?;
        same_placeholders(&entry.text, english).then_some(entry.text.as_str())
    }

    /// The text to show for a phrase, if this language has one that can be used.
    pub fn text(&self, id: &str) -> Option<&str> {
        self.entries.get(id).map(|entry| entry.text.as_str())
    }

    /// The ids this language must have for every phrase to be done: the registry's, except that a plural phrase
    /// (`x.one`, `x.other`) is wanted in the forms this language has.
    pub fn required(&self, registry: &Registry) -> Vec<String> {
        let forms = self.info.plural.forms();
        let mut ids = Vec::new();
        let mut done_bases: Vec<&str> = Vec::new();
        for phrase in registry.phrases() {
            let plural_base = phrase
                .id
                .strip_suffix(".other")
                .or_else(|| phrase.id.strip_suffix(".one"));
            match plural_base {
                Some(base) if registry.get(&format!("{base}.other")).is_some() => {
                    if !done_bases.contains(&base) {
                        done_bases.push(base);
                        for form in forms {
                            ids.push(format!("{base}.{}", form.key()));
                        }
                    }
                }
                _ => ids.push(phrase.id.clone()),
            }
        }
        ids
    }

    /// How much of the registry this language has done.
    pub fn coverage(&self, registry: &Registry) -> Coverage {
        self.coverage_of(registry, |_| true)
    }

    fn coverage_of(&self, registry: &Registry, keep: impl Fn(&str) -> bool) -> Coverage {
        let mut coverage = Coverage::default();
        for id in self.required(registry) {
            if !keep(&id) {
                continue;
            }
            coverage.total += 1;
            match self.state(registry, &id) {
                State::Translated => coverage.translated += 1,
                State::Outdated => coverage.outdated += 1,
                State::Invalid => coverage.invalid += 1,
                State::Missing => coverage.missing += 1,
            }
        }
        coverage
    }

    /// Coverage by area of the game, in alphabetical order of the areas.
    pub fn coverage_by_area(&self, registry: &Registry) -> Vec<(String, Coverage)> {
        let mut areas: BTreeMap<String, ()> = BTreeMap::new();
        for id in self.required(registry) {
            areas.insert(area_of(&id).to_owned(), ());
        }
        areas
            .into_keys()
            .map(|area| {
                let coverage = self.coverage_of(registry, |id| area_of(id) == area);
                (area, coverage)
            })
            .collect()
    }

    /// A file for a translator to fill in: every phrase this language needs, with its context and its English above
    /// it, what is translated already kept, and the rest left empty.
    pub fn template(&self, registry: &Registry) -> String {
        let mut out = format!(
            "# {} ({}). One line to a phrase: id, the translation, then the fingerprint of the English it was\n\
             # made from (leave it as it is). Keep every {{placeholder}} exactly as in the English. An empty\n\
             # translation counts as not done. Lines beginning with # are notes.\n",
            self.info.name, self.info.code
        );
        for id in self.required(registry) {
            let Some(english) = self.english_for(registry, &id) else {
                continue;
            };
            let context = registry
                .get(&id)
                .or_else(|| {
                    id.rsplit_once('.')
                        .and_then(|(b, _)| registry.get(&format!("{b}.other")))
                })
                .map_or("", |phrase| phrase.context.as_str());
            out.push_str(&format!(
                "\n# {id}: {context}\n# English: {}\n",
                escape(english)
            ));
            let current = self.entries.get(&id);
            out.push_str(&format!(
                "{id}\t{}\t{}\n",
                current.map_or(String::new(), |entry| escape(&entry.text)),
                current
                    .and_then(|entry| entry.from.clone())
                    .unwrap_or_else(|| fingerprint(english)),
            ));
        }
        out
    }
}

/// How much of the phrases a language has done.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Coverage {
    pub total: usize,
    pub translated: usize,
    pub outdated: usize,
    pub invalid: usize,
    pub missing: usize,
}

impl Coverage {
    /// How much is done and current, from 0 to 1.
    pub fn fraction(&self) -> f32 {
        if self.total == 0 {
            1.0
        } else {
            self.translated as f32 / self.total as f32
        }
    }

    /// The same as a whole percentage, for showing.
    pub fn percent(&self) -> u32 {
        (self.fraction() * 100.0).floor() as u32
    }
}

/// The languages the game has: English, and each one that has a file.
#[derive(Debug, Clone, Default)]
pub struct Catalogue {
    languages: Vec<Translation>,
}

impl Catalogue {
    /// Reads `languages.tsv` and each language's file from `folder`, and any further ones from `extra` (a folder
    /// players can put their own in). A language with no file is listed, with nothing translated.
    pub fn load(folder: &Path, extra: Option<&Path>) -> Catalogue {
        let mut catalogue = Catalogue::default();
        let mut infos = std::fs::read_to_string(folder.join("languages.tsv"))
            .map(|text| parse_languages(&text))
            .unwrap_or_default();
        if let Some(extra) = extra {
            if let Ok(text) = std::fs::read_to_string(extra.join("languages.tsv")) {
                infos.extend(parse_languages(&text));
            }
        }
        for info in infos {
            if info.code == ENGLISH || info.code == PSEUDO {
                continue;
            }
            let read =
                |dir: &Path| std::fs::read_to_string(dir.join(format!("{}.tsv", info.code))).ok();
            let mut translation = Translation::new(info.clone());
            for text in [read(folder), extra.and_then(read)].into_iter().flatten() {
                for (id, entry) in Translation::parse(info.clone(), &text).entries {
                    translation.entries.insert(id, entry);
                }
            }
            catalogue.languages.push(translation);
        }
        catalogue
    }

    pub fn languages(&self) -> &[Translation] {
        &self.languages
    }

    pub fn get(&self, code: &str) -> Option<&Translation> {
        self.languages.iter().find(|t| t.info.code == code)
    }

    pub fn add(&mut self, translation: Translation) {
        self.languages.push(translation);
    }
}

/// What the game is being shown in.
#[derive(Debug, Clone, Default)]
enum Active {
    #[default]
    English,
    Pseudo,
    Language(Translation),
}

fn active() -> &'static RwLock<Active> {
    static ACTIVE: OnceLock<RwLock<Active>> = OnceLock::new();
    ACTIVE.get_or_init(|| RwLock::new(Active::English))
}

/// Shows the game in English.
pub fn use_english() {
    *active().write().unwrap_or_else(|e| e.into_inner()) = Active::English;
}

/// Shows the game in the pseudo-language: English with every letter marked.
pub fn use_pseudo() {
    *active().write().unwrap_or_else(|e| e.into_inner()) = Active::Pseudo;
}

/// Shows the game in a language. Phrases it has not got are shown in English.
pub fn use_language(translation: Translation) {
    *active().write().unwrap_or_else(|e| e.into_inner()) = Active::Language(translation);
}

/// The code of the language in use.
pub fn current_code() -> String {
    match &*active().read().unwrap_or_else(|e| e.into_inner()) {
        Active::English => ENGLISH.to_owned(),
        Active::Pseudo => PSEUDO.to_owned(),
        Active::Language(translation) => translation.info.code.clone(),
    }
}

/// The plural rule of the language in use.
pub fn current_plural() -> Plural {
    match &*active().read().unwrap_or_else(|e| e.into_inner()) {
        Active::English | Active::Pseudo => Plural::OneOther,
        Active::Language(translation) => translation.info.plural,
    }
}

/// English with every letter marked and the words stretched, keeping `{placeholders}` as they are: a language to try
/// the game in, to see at a glance which text has not gone through the registry and which layouts break when words
/// get longer.
pub fn pseudo(english: &str) -> String {
    let mut out = String::from("[");
    let mut in_placeholder = false;
    let mut letters = 0;
    for c in english.chars() {
        match c {
            '{' => {
                in_placeholder = true;
                out.push(c);
            }
            '}' => {
                in_placeholder = false;
                out.push(c);
            }
            _ if in_placeholder => out.push(c),
            _ => {
                let marked = match c {
                    'a' => 'á',
                    'e' => 'é',
                    'i' => 'í',
                    'o' => 'ó',
                    'u' => 'ú',
                    'c' => 'ç',
                    'n' => 'ñ',
                    'y' => 'ý',
                    'A' => 'Å',
                    'E' => 'É',
                    'I' => 'Í',
                    'O' => 'Ó',
                    'U' => 'Ú',
                    other => other,
                };
                if c.is_alphabetic() {
                    letters += 1;
                }
                out.push(marked);
            }
        }
    }
    // Words in other languages are often longer: about a third more.
    out.extend(std::iter::repeat_n('~', letters / 3));
    out.push(']');
    out
}

/// The decimal separator and the digit grouping of the language in use.
fn separators() -> (String, String) {
    match &*active().read().unwrap_or_else(|e| e.into_inner()) {
        Active::English | Active::Pseudo => (".".to_owned(), ",".to_owned()),
        Active::Language(translation) => (
            translation.info.decimal.clone(),
            translation.info.group.clone(),
        ),
    }
}

/// A number with `decimals` places after the point, written as the language in use writes it: the digits of a large
/// one grouped in threes, and the point as that language has it (`1,234.5` in English, `1.234,5` in German).
pub fn number(value: f64, decimals: usize) -> String {
    let (decimal, group) = separators();
    format_number(value, decimals, &decimal, &group)
}

/// A whole number, written as the language in use writes it.
pub fn integer(value: i64) -> String {
    number(value as f64, 0)
}

/// A whole number that is never negative, written as the language in use writes it.
pub fn count(value: u64) -> String {
    let (_, group) = separators();
    group_digits(&value.to_string(), &group)
}

/// [`number`] with a sign in front of anything above nothing: `+3.5`, `0.0`, `-2.0`.
pub fn signed(value: f64, decimals: usize) -> String {
    let text = number(value, decimals);
    if value.is_finite()
        && !text.starts_with('-')
        && text.chars().any(|c| c.is_ascii_digit() && c != '0')
    {
        format!("+{text}")
    } else {
        text
    }
}

/// A share written as a percentage: `percent(12.5, 1)` is `12.5%` in English. How the sign is set against the number
/// is the phrase `number.percent`'s to say.
pub fn percent(value: f64, decimals: usize) -> String {
    tr_args("number.percent", &[("n", &number(value, decimals))])
}

fn group_digits(digits: &str, group: &str) -> String {
    if group.is_empty() {
        return digits.to_owned();
    }
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 * group.len());
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push_str(group);
        }
        out.push(digit);
    }
    out
}

/// [`number`] with the separators given.
pub fn format_number(value: f64, decimals: usize, decimal: &str, group: &str) -> String {
    if !value.is_finite() {
        return "\u{2014}".to_owned();
    }
    let text = format!("{:.*}", decimals, value.abs());
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let mut out = String::new();
    // A number that rounds to nothing has no sign.
    if value < 0.0 && text.chars().any(|c| c.is_ascii_digit() && c != '0') {
        out.push('-');
    }
    out.push_str(&group_digits(whole, group));
    if !fraction.is_empty() {
        out.push_str(decimal);
        out.push_str(fraction);
    }
    out
}

/// A date written out as the language in use writes it: `1 January 1836` in English. The order of day, month and year
/// and the names of the months are phrases (`date.long`, `date.month.1` to `date.month.12`).
pub fn date_long(date: crate::date::Date) -> String {
    let (year, month, day) = date.ymd_parts();
    let month_name = tr(&format!("date.month.{month}"));
    tr_args(
        "date.long",
        &[
            ("day", &day.to_string()),
            ("month", &month_name),
            ("year", &year.to_string()),
        ],
    )
}

/// The text of a phrase in the language in use: its translation, or the English when that language has none, or the
/// id itself if no such phrase is in the registry (which a test catches).
pub fn tr(id: &str) -> String {
    let english = || {
        registry()
            .get(id)
            .map_or_else(|| id.to_owned(), |phrase| phrase.english.clone())
    };
    match &*active().read().unwrap_or_else(|e| e.into_inner()) {
        Active::English => english(),
        Active::Pseudo => pseudo(&english()),
        Active::Language(translation) => {
            let registry = registry();
            match translation.state(registry, id) {
                State::Translated | State::Outdated => {
                    translation.text(id).map_or_else(english, str::to_owned)
                }
                State::Invalid | State::Missing => english(),
            }
        }
    }
}

/// A piece of text that comes from a data file (the name of a good, the description of a technology): its translation in
/// the language in use, or `english`, which is what the file says. `id` is made of the kind of thing and its key, as
/// the data registry has it (`good.wheat.name`); [`slug`] makes the key. The data is read once, so this is asked when
/// it is loaded, and a language chosen later shows in what is loaded after.
pub fn data(id: &str, english: &str) -> String {
    match &*active().read().unwrap_or_else(|e| e.into_inner()) {
        Active::English => english.to_owned(),
        Active::Pseudo => pseudo(english),
        Active::Language(translation) => translation
            .data_text(id, english)
            .map_or_else(|| english.to_owned(), str::to_owned),
    }
}

/// [`tr`] with the `{placeholders}` filled in.
pub fn tr_args(id: &str, args: &[(&str, &str)]) -> String {
    fill(&tr(id), args)
}

/// A plural phrase: `base.one`, `base.other` and so on, whichever goes with `n` in the language in use. `{n}` is
/// filled in with the number.
pub fn tr_plural(base: &str, n: i64, args: &[(&str, &str)]) -> String {
    let form = current_plural().form(n);
    let registry = registry();
    let id = [format!("{base}.{}", form.key()), format!("{base}.other")]
        .into_iter()
        .find(|id| {
            registry.get(id).is_some() || {
                // A form the English does not have (`.few`) can be in the language alone.
                match &*active().read().unwrap_or_else(|e| e.into_inner()) {
                    Active::Language(translation) => translation.text(id).is_some(),
                    _ => false,
                }
            }
        })
        .unwrap_or_else(|| format!("{base}.other"));
    let number = n.to_string();
    let text = match &*active().read().unwrap_or_else(|e| e.into_inner()) {
        Active::Language(translation) if registry.get(&id).is_none() => translation
            .text(&id)
            .map_or_else(|| tr(&format!("{base}.other")), str::to_owned),
        _ => tr(&id),
    };
    let mut all: Vec<(&str, &str)> = vec![("n", number.as_str())];
    all.extend_from_slice(args);
    fill(&text, &all)
}

/// The text of a phrase: `tr!("menu.new_game")`, or with values for its placeholders,
/// `tr!("save.slot", number = 3, name = "Rome")`.
#[macro_export]
macro_rules! tr {
    ($id:literal) => {
        $crate::i18n::tr($id)
    };
    ($id:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::i18n::tr_args($id, &[$((stringify!($name), &($value).to_string())),+])
    };
}

/// A plural phrase: `tr_plural!("people.count", n)` picks `people.count.one` or `.other` (and the rest) by the number,
/// in the language in use, and fills in `{n}`. More values can follow: `tr_plural!("x", n, who = "Ann")`.
#[macro_export]
macro_rules! tr_plural {
    ($base:literal, $n:expr) => {
        $crate::i18n::tr_plural($base, ($n) as i64, &[])
    };
    ($base:literal, $n:expr, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::i18n::tr_plural($base, ($n) as i64, &[$((stringify!($name), &($value).to_string())),+])
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn english_registry() -> Registry {
        Registry::parse(
            "# id\tcontext\tEnglish\n\
             menu.new\tMain menu: starts a campaign\tNew Game\n\
             menu.quit\tMain menu: leaves the game\tQuit\n\
             save.slot\tSave list: the name of a slot\tSlot {number}: {name}\n\
             people.one\tA count of people\t{n} person\n\
             people.other\tA count of people\t{n} people\n\
             settings.title\tSettings window heading\tSettings\n",
        )
        .0
    }

    fn german() -> LanguageInfo {
        LanguageInfo {
            code: "de".into(),
            name: "Deutsch".into(),
            plural: Plural::OneOther,
            decimal: ",".into(),
            group: ".".into(),
            fonts: Vec::new(),
        }
    }

    #[test]
    fn the_bundled_registry_reads_without_a_problem() {
        let (registry, problems) = Registry::parse(ENGLISH_REGISTRY);
        assert!(problems.is_empty(), "{problems:?}");
        assert!(!registry.is_empty());
        for phrase in registry.phrases() {
            assert!(
                !phrase.context.trim().is_empty(),
                "`{}` has no context for the translator",
                phrase.id
            );
        }
    }

    #[test]
    fn bad_lines_in_a_registry_are_reported_and_good_ones_kept() {
        let (registry, problems) = Registry::parse(
            "a.b\tctx\tText\n\
             a.b\tctx\tAgain\n\
             Bad Id\tctx\tText\n\
             only.two\tctx\n\
             a.empty\tctx\t\n\
             a.c\tctx\tFine\n",
        );
        assert_eq!(registry.len(), 2);
        assert_eq!(problems.len(), 4, "{problems:?}");
    }

    #[test]
    fn tabs_and_line_ends_survive_the_file() {
        let text = "first\tsecond\nthird \\ fourth";
        assert_eq!(unescape(&escape(text)), text);
        assert!(!escape(text).contains('\t') && !escape(text).contains('\n'));
    }

    #[test]
    fn placeholders_are_found_and_filled() {
        assert_eq!(
            placeholders("Slot {number}: {name} {number}"),
            ["number", "name"]
        );
        assert!(placeholders("no braces, {not closed").is_empty());
        assert_eq!(
            fill(
                "Slot {number}: {name}",
                &[("number", "3"), ("name", "Rome")]
            ),
            "Slot 3: Rome"
        );
        assert_eq!(
            fill("{missing} stays", &[("other", "x")]),
            "{missing} stays"
        );
    }

    #[test]
    fn a_translation_is_judged_phrase_by_phrase() {
        let registry = english_registry();
        let mut de = Translation::new(german());
        de.set("menu.new", "Neues Spiel", "New Game");
        de.set("menu.quit", "Beenden", "Quit (an older wording)");
        de.set("save.slot", "Platz {number}", "Slot {number}: {name}");
        assert_eq!(de.state(&registry, "menu.new"), State::Translated);
        assert_eq!(
            de.state(&registry, "menu.quit"),
            State::Outdated,
            "the English changed since"
        );
        assert_eq!(
            de.state(&registry, "save.slot"),
            State::Invalid,
            "the {{name}} is missing"
        );
        assert_eq!(de.state(&registry, "settings.title"), State::Missing);
        let coverage = de.coverage(&registry);
        assert_eq!(coverage.total, 6, "the two plural forms are two phrases");
        assert_eq!(
            (
                coverage.translated,
                coverage.outdated,
                coverage.invalid,
                coverage.missing
            ),
            (1, 1, 1, 3)
        );
        assert_eq!(coverage.percent(), 16);
    }

    #[test]
    fn coverage_is_counted_by_area_too() {
        let registry = english_registry();
        let mut de = Translation::new(german());
        de.set("menu.new", "Neues Spiel", "New Game");
        de.set("menu.quit", "Beenden", "Quit");
        let by_area = de.coverage_by_area(&registry);
        let area = |name: &str| by_area.iter().find(|(a, _)| a == name).unwrap().1;
        assert_eq!(area("menu").percent(), 100);
        assert_eq!(area("settings").translated, 0);
        assert_eq!(area("people").total, 2);
    }

    #[test]
    fn a_language_with_other_plural_forms_needs_them_all() {
        let registry = english_registry();
        let japanese = Translation::new(LanguageInfo {
            code: "ja".into(),
            name: "日本語".into(),
            plural: Plural::Other,
            decimal: ".".into(),
            group: ",".into(),
            fonts: Vec::new(),
        });
        let russian = Translation::new(LanguageInfo {
            code: "ru".into(),
            name: "Русский".into(),
            plural: Plural::Slavic,
            decimal: ",".into(),
            group: "\u{a0}".into(),
            fonts: Vec::new(),
        });
        let people = |t: &Translation| {
            t.required(&registry)
                .iter()
                .filter(|id| id.starts_with("people."))
                .count()
        };
        assert_eq!(people(&japanese), 1);
        assert_eq!(people(&russian), 4);
        let mut ru = russian;
        ru.set("people.few", "{n} человека", "{n} people");
        assert!(
            ru.orphans(&registry).is_empty(),
            "a form the English lacks is not an orphan"
        );
        ru.set("people.gone", "x", "x");
        assert_eq!(ru.orphans(&registry), ["people.gone"]);
    }

    #[test]
    fn plural_rules_pick_the_right_form() {
        assert_eq!(Plural::OneOther.form(1), Form::One);
        assert_eq!(Plural::OneOther.form(0), Form::Other);
        assert_eq!(Plural::French.form(0), Form::One);
        assert_eq!(Plural::French.form(2), Form::Other);
        assert_eq!(Plural::Other.form(1), Form::Other);
        let russian: Vec<_> = [1, 2, 4, 5, 11, 12, 21, 22, 25, 100, 101]
            .into_iter()
            .map(|n| Plural::Slavic.form(n))
            .collect();
        use Form::*;
        assert_eq!(
            russian,
            [One, Few, Few, Many, Many, Many, One, Few, Many, Many, One]
        );
    }

    #[test]
    fn a_file_is_read_and_a_template_keeps_what_is_done() {
        let registry = english_registry();
        let file = format!(
            "# a note\nmenu.new\tNeues Spiel\t{}\nmenu.quit\t\t\nunknown.id\tx\n",
            fingerprint("New Game")
        );
        let de = Translation::parse(german(), &file);
        assert_eq!(de.len(), 2, "an empty translation is not one");
        assert_eq!(de.state(&registry, "menu.new"), State::Translated);
        assert_eq!(de.orphans(&registry), ["unknown.id"]);
        let template = de.template(&registry);
        assert!(template.contains("# menu.new: Main menu: starts a campaign"));
        assert!(template.contains("# English: Slot {number}: {name}"));
        assert!(template.contains("menu.new\tNeues Spiel\t"));
        // The template reads back as the same translation, plus lines still to do.
        let again = Translation::parse(german(), &template);
        assert_eq!(again.state(&registry, "menu.new"), State::Translated);
        assert_eq!(again.state(&registry, "menu.quit"), State::Missing);
    }

    #[test]
    fn numbers_are_grouped_and_pointed_as_the_language_writes_them() {
        assert_eq!(format_number(1234567.891, 1, ".", ","), "1,234,567.9");
        assert_eq!(format_number(1234567.891, 2, ",", "."), "1.234.567,89");
        assert_eq!(format_number(1234.0, 0, ",", "\u{a0}"), "1\u{a0}234");
        assert_eq!(format_number(999.0, 0, ".", ","), "999");
        assert_eq!(format_number(1000.0, 0, ".", ""), "1000");
        assert_eq!(format_number(-12.5, 1, ".", ","), "-12.5");
        assert_eq!(
            format_number(-0.04, 1, ".", ","),
            "0.0",
            "no minus on nothing"
        );
        assert_eq!(format_number(f64::NAN, 1, ".", ","), "\u{2014}");
        assert_eq!(group_digits("1234567", ","), "1,234,567");
    }

    #[test]
    fn language_files_may_say_how_they_write_numbers() {
        let list = parse_languages(
            "de\tDeutsch\tone_other\t,\t.\nfr\tFran\u{e7}ais\tfrench\t,\t\u{202f}\nja\t\u{65e5}\u{672c}\u{8a9e}\tother\n",
        );
        assert_eq!(
            (list[0].decimal.as_str(), list[0].group.as_str()),
            (",", ".")
        );
        assert_eq!(list[1].group, "\u{202f}");
        assert_eq!(
            (list[2].decimal.as_str(), list[2].group.as_str()),
            (".", ",")
        );
    }

    #[test]
    fn data_text_is_translated_by_id_and_falls_back_to_the_file() {
        assert_eq!(slug("Cooking oil"), "cooking_oil");
        assert_eq!(slug("meat:pigs"), "meat_pigs");
        assert_eq!(slug("  A -- B  "), "a_b");
        let mut de = Translation::new(german());
        de.set("good.wheat.name", "Weizen", "Wheat");
        assert_eq!(de.data_text("good.wheat.name", "Wheat"), Some("Weizen"));
        assert_eq!(de.data_text("good.rye.name", "Rye"), None);
        de.set("good.oats.name", "Hafer {x}", "Oats");
        assert_eq!(
            de.data_text("good.oats.name", "Oats"),
            None,
            "other placeholders: not used"
        );
    }

    #[test]
    fn the_pseudo_language_marks_words_and_keeps_placeholders() {
        let text = pseudo("Slot {number}: save now");
        assert!(text.starts_with('[') && text.ends_with(']'));
        assert!(text.contains("{number}"));
        assert!(text.contains("sávé"), "{text}");
        assert!(text.len() > "Slot {number}: save now".len());
    }

    #[test]
    fn languages_are_listed_in_a_file() {
        let list = parse_languages(
            "# code\tname\tplural\nde\tDeutsch\tone_other\nja\t日本語\tother\nbroken\tx\tnonsense\n",
        );
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].plural, Plural::Other);
    }

    #[test]
    fn a_language_names_the_scripts_it_is_written_in() {
        let list = parse_languages(
            "ur\tاردو\tone_other\t.\t,\taran, arab\nde\tDeutsch\tone_other\t,\t.\nja\t日本語\tother\t.\t,\tjpan\n",
        );
        assert_eq!(list[0].fonts, ["aran", "arab"]);
        assert!(list[1].fonts.is_empty(), "German needs no extra font");
        assert_eq!(list[2].fonts, ["jpan"]);
    }

    /// The language in use is global, so everything that changes it is in one test.
    #[test]
    fn the_language_in_use_decides_what_tr_gives() {
        // A phrase the compiled-in registry has.
        let registry = registry();
        let phrase = registry
            .phrases()
            .first()
            .expect("the registry has a phrase");
        use_english();
        assert_eq!(tr(&phrase.id), phrase.english);
        assert_eq!(tr("no.such.phrase"), "no.such.phrase");
        use_pseudo();
        assert_eq!(current_code(), PSEUDO);
        assert_eq!(tr(&phrase.id), pseudo(&phrase.english));
        let mut de = Translation::new(german());
        de.set(&phrase.id, "ÜBERSETZT", &phrase.english);
        use_language(de);
        assert_eq!(current_code(), "de");
        assert_eq!(tr(&phrase.id), "ÜBERSETZT");
        let other = registry.phrases().get(1).map(|p| p.id.clone());
        if let Some(other) = other {
            assert_eq!(
                tr(&other),
                registry.get(&other).unwrap().english,
                "falls back to English"
            );
        }
        use_english();
        assert_eq!(current_code(), ENGLISH);
    }
}
