//! Who the people are, and what they speak.
//!
//! Two files, both in `assets/culture`:
//!
//! ```text
//! languages.csv  key,name,family,description
//! cultures.csv   key,name,primary,secondary,description
//! ```
//!
//! Culture and language are kept apart because they are not the same thing and
//! the difference is most of what makes either worth simulating. A Québécois and
//! a Cajun are two peoples a continent apart with two centuries of separate
//! history, and they share a language; a Cherokee and a Yankee share a language
//! and share nothing else. Folding one into the other would lose both halves of
//! that.
//!
//! Language is also the part that *moves*. A culture does not stop being itself
//! when its grandchildren stop speaking the old tongue at home — the language
//! list changes and the culture does not — so the two lists on a culture are
//! shaped for a later assimilation model to push around. Nothing here assumes
//! they stay put.
//!
//! Where each culture actually lives is not in this crate. That is map data,
//! and it lives in [`moc_map::cultures`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const CULTURE_DIRECTORY: &str = "culture";
pub const LANGUAGES_FILE: &str = "languages.csv";
pub const CULTURES_FILE: &str = "cultures.csv";

/// The most everyday languages one culture may have at once.
///
/// A real ceiling rather than a guess at a maximum: a people with four
/// languages it uses among itself is a people this model should be splitting in
/// two rather than describing with a longer list.
pub const MAX_PRIMARY_LANGUAGES: usize = 3;

/// A dense index into the catalogue's language table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LanguageId(pub u16);

impl LanguageId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// A dense index into the catalogue's culture table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CultureId(pub u16);

impl CultureId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Language {
    pub id: LanguageId,
    pub key: String,
    pub name: String,
    /// The broad grouping, for the UI and for eventual mutual intelligibility.
    pub family: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Culture {
    pub id: CultureId,
    pub key: String,
    pub name: String,
    /// What this culture speaks among itself, at most
    /// [`MAX_PRIMARY_LANGUAGES`].
    pub primary: Vec<LanguageId>,
    /// What it speaks to everyone else, or is losing, or has not finished
    /// learning. Often empty.
    pub secondary: Vec<LanguageId>,
    pub description: String,
    /// The colour this culture is drawn in on the culture map mode.
    pub color: crate::Color,
}

impl Culture {
    /// Every language this culture has, primary first.
    pub fn languages(&self) -> impl Iterator<Item = LanguageId> + '_ {
        self.primary.iter().chain(&self.secondary).copied()
    }

    /// Whether this culture speaks a language at all, either way.
    pub fn speaks(&self, language: LanguageId) -> bool {
        self.primary.contains(&language) || self.secondary.contains(&language)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CultureError {
    #[error("could not read `{path}`: {source}")]
    Csv {
        path: PathBuf,
        #[source]
        source: csv::Error,
    },
    #[error("`{path}` line {line}: {problem}")]
    Malformed {
        path: PathBuf,
        line: u64,
        problem: String,
    },
}

type Result<T> = std::result::Result<T, CultureError>;

/// Every culture and every language.
#[derive(Debug, Clone, Default)]
pub struct Cultures {
    languages: Vec<Language>,
    cultures: Vec<Culture>,
    by_language: HashMap<String, LanguageId>,
    by_culture: HashMap<String, CultureId>,
}

impl Cultures {
    pub fn languages(&self) -> &[Language] {
        &self.languages
    }

    pub fn cultures(&self) -> &[Culture] {
        &self.cultures
    }

    pub fn is_empty(&self) -> bool {
        self.cultures.is_empty()
    }

    pub fn language(&self, id: LanguageId) -> Option<&Language> {
        self.languages.get(id.index())
    }

    pub fn culture(&self, id: CultureId) -> Option<&Culture> {
        self.cultures.get(id.index())
    }

    pub fn language_by_key(&self, key: &str) -> Option<&Language> {
        self.by_language.get(key).and_then(|&id| self.language(id))
    }

    pub fn culture_by_key(&self, key: &str) -> Option<&Culture> {
        self.by_culture.get(key).and_then(|&id| self.culture(id))
    }

    pub fn culture_id(&self, key: &str) -> Option<CultureId> {
        self.by_culture.get(key).copied()
    }

    /// Every culture that speaks a language, either way.
    ///
    /// The question a language-based mechanic actually asks — who can talk to
    /// whom — and the reason languages are their own table.
    pub fn speakers_of(&self, language: LanguageId) -> impl Iterator<Item = &Culture> {
        self.cultures
            .iter()
            .filter(move |culture| culture.speaks(language))
    }

    /// Loads both files from an assets directory.
    pub fn load(assets: &Path) -> Result<Self> {
        let directory = assets.join(CULTURE_DIRECTORY);
        Self::read(
            &directory.join(LANGUAGES_FILE),
            &directory.join(CULTURES_FILE),
        )
    }

    /// Reads and validates both files.
    pub fn read(languages_path: &Path, cultures_path: &Path) -> Result<Self> {
        let mut catalogue = Cultures::default();
        catalogue.read_languages(languages_path)?;
        catalogue.read_cultures(cultures_path)?;
        Ok(catalogue)
    }

    fn read_languages(&mut self, path: &Path) -> Result<()> {
        for (index, record) in csv_reader(path)?.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| CultureError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let key = field(&record, 0).to_owned();
            if key.is_empty() {
                continue;
            }
            if self.by_language.contains_key(&key) {
                return Err(CultureError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!("`{key}` is defined twice"),
                });
            }
            let id = LanguageId(self.languages.len() as u16);
            self.by_language.insert(key.clone(), id);
            self.languages.push(Language {
                id,
                key,
                name: field(&record, 1).to_owned(),
                family: field(&record, 2).to_owned(),
                description: field(&record, 3).to_owned(),
            });
        }
        Ok(())
    }

    fn read_cultures(&mut self, path: &Path) -> Result<()> {
        for (index, record) in csv_reader(path)?.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| CultureError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let key = field(&record, 0).to_owned();
            if key.is_empty() {
                continue;
            }
            if self.by_culture.contains_key(&key) {
                return Err(CultureError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!("`{key}` is defined twice"),
                });
            }

            let languages = |column: usize, what: &str| -> Result<Vec<LanguageId>> {
                let mut ids = Vec::new();
                for name in field(&record, column).split_whitespace() {
                    let id = self.by_language.get(name).copied().ok_or_else(|| {
                        CultureError::Malformed {
                            path: path.to_owned(),
                            line,
                            problem: format!("`{name}` is not a language ({what} of {key})"),
                        }
                    })?;
                    if ids.contains(&id) {
                        return Err(CultureError::Malformed {
                            path: path.to_owned(),
                            line,
                            problem: format!("`{key}` lists `{name}` twice as {what}"),
                        });
                    }
                    ids.push(id);
                }
                Ok(ids)
            };
            let primary = languages(2, "primary")?;
            let secondary = languages(3, "secondary")?;

            // A culture with no everyday language is not a culture this model
            // can say anything about, and one with four is two cultures.
            if primary.is_empty() {
                return Err(CultureError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!("`{key}` speaks nothing; every culture needs one language"),
                });
            }
            if primary.len() > MAX_PRIMARY_LANGUAGES {
                return Err(CultureError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!(
                        "`{key}` has {} primary languages; {MAX_PRIMARY_LANGUAGES} is the \
                         ceiling, and a people with more than that is two peoples",
                        primary.len()
                    ),
                });
            }
            // Saying a language twice, once each way, says nothing.
            if let Some(both) = primary.iter().find(|id| secondary.contains(id)) {
                let name = self
                    .language(*both)
                    .map(|language| language.key.as_str())
                    .unwrap_or("that");
                return Err(CultureError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!("`{key}` lists `{name}` as both primary and secondary"),
                });
            }

            let id = CultureId(self.cultures.len() as u16);
            let key_text = key.clone();
            self.by_culture.insert(key.clone(), id);
            self.cultures.push(Culture {
                id,
                key,
                name: field(&record, 1).to_owned(),
                primary,
                secondary,
                description: field(&record, 4).to_owned(),
                color: parse_color(field(&record, 5)).unwrap_or_else(|| fallback_color(&key_text)),
            });
        }
        Ok(())
    }
}

/// Parses `RRGGBB` or `#RRGGBB`.
fn parse_color(text: &str) -> Option<crate::Color> {
    let text = text.trim().trim_start_matches('#');
    if text.len() != 6 {
        return None;
    }
    let value = u32::from_str_radix(text, 16).ok()?;
    let [_, r, g, b] = value.to_be_bytes();
    Some(crate::Color([r, g, b]))
}

/// A stable colour for a culture whose row does not give one, so a culture
/// added without a colour is still distinguishable on the map instead of
/// failing the load.
fn fallback_color(key: &str) -> crate::Color {
    // FNV-1a, then three channels out of the hash, kept mid-bright.
    let mut hash: u32 = 0x811c_9dc5;
    for byte in key.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    let [a, b, c, _] = hash.to_be_bytes();
    crate::Color([96 + a % 128, 96 + b % 128, 96 + c % 128])
}

fn csv_reader(path: &Path) -> Result<csv::Reader<std::fs::File>> {
    csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .comment(Some(b'#'))
        .flexible(true)
        .from_path(path)
        .map_err(|source| CultureError::Csv {
            path: path.to_owned(),
            source,
        })
}

fn field(record: &csv::StringRecord, index: usize) -> &str {
    record.get(index).unwrap_or_default().trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "moc-culture-{label}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn write(directory: &Path, languages: &str, cultures: &str) -> (PathBuf, PathBuf) {
        let l = directory.join(LANGUAGES_FILE);
        let c = directory.join(CULTURES_FILE);
        std::fs::write(&l, languages).unwrap();
        std::fs::write(&c, cultures).unwrap();
        (l, c)
    }

    const LANGUAGES: &str = "key,name,family,description\n\
         english,English,germanic,Spoken\n\
         french,French,romance,Spoken\n\
         cherokee,Cherokee,iroquoian,Spoken\n\
         spanish,Spanish,romance,Spoken\n";

    const HEADER: &str = "key,name,primary,secondary,description\n";

    #[test]
    fn a_culture_carries_both_kinds_of_language() {
        let directory = temp_dir("both");
        let (l, c) = write(
            &directory,
            LANGUAGES,
            &format!("{HEADER}cajun,Cajun,french,english,Bayou\n"),
        );
        let cultures = Cultures::read(&l, &c).unwrap();
        let cajun = cultures.culture_by_key("cajun").unwrap();
        assert_eq!(cajun.primary.len(), 1);
        assert_eq!(cajun.secondary.len(), 1);
        assert!(cajun.speaks(cultures.language_by_key("french").unwrap().id));
        assert!(cajun.speaks(cultures.language_by_key("english").unwrap().id));
        assert!(!cajun.speaks(cultures.language_by_key("spanish").unwrap().id));
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_culture_may_have_three_primary_languages_and_not_four() {
        let directory = temp_dir("three");
        let (l, c) = write(
            &directory,
            LANGUAGES,
            &format!("{HEADER}three,Three,english french cherokee,,Fine\n"),
        );
        assert!(Cultures::read(&l, &c).is_ok());

        let (l, c) = write(
            &directory,
            LANGUAGES,
            &format!("{HEADER}four,Four,english french cherokee spanish,,Too many\n"),
        );
        let error = Cultures::read(&l, &c).unwrap_err();
        assert!(error.to_string().contains("is two peoples"), "{error}");
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_culture_that_speaks_nothing_is_rejected() {
        let directory = temp_dir("mute");
        let (l, c) = write(
            &directory,
            LANGUAGES,
            &format!("{HEADER}mute,Mute,,,Nothing\n"),
        );
        let error = Cultures::read(&l, &c).unwrap_err();
        assert!(error.to_string().contains("speaks nothing"), "{error}");
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_language_listed_both_ways_is_rejected() {
        // It says nothing, and the two lists mean different things.
        let directory = temp_dir("twice");
        let (l, c) = write(
            &directory,
            LANGUAGES,
            &format!("{HEADER}odd,Odd,english,english,Both\n"),
        );
        let error = Cultures::read(&l, &c).unwrap_err();
        assert!(
            error.to_string().contains("both primary and secondary"),
            "{error}"
        );
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn an_unknown_language_names_itself() {
        let directory = temp_dir("unknown");
        let (l, c) = write(
            &directory,
            LANGUAGES,
            &format!("{HEADER}odd,Odd,klingon,,Nope\n"),
        );
        let error = Cultures::read(&l, &c).unwrap_err();
        assert!(error.to_string().contains("klingon"), "{error}");
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn one_language_can_be_shared_by_cultures_with_nothing_else_in_common() {
        // The whole reason the two are separate tables.
        let directory = temp_dir("shared");
        let (l, c) = write(
            &directory,
            LANGUAGES,
            &format!(
                "{HEADER}quebecois,Québécois,french,english,Laurentian\n\
                 cajun,Cajun,french,english,Bayou\n\
                 yankee,Yankee,english,,New England\n"
            ),
        );
        let cultures = Cultures::read(&l, &c).unwrap();
        let french = cultures.language_by_key("french").unwrap().id;
        let speakers: Vec<&str> = cultures
            .speakers_of(french)
            .map(|culture| culture.key.as_str())
            .collect();
        assert_eq!(speakers, ["quebecois", "cajun"]);
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_culture_carries_its_map_colour_or_a_stable_fallback() {
        let directory = temp_dir("colour");
        let (l, c) = write(
            &directory,
            LANGUAGES,
            &format!(
                "key,name,primary,secondary,description,color\n\
                 cajun,Cajun,french,english,Bayou,9CCC3C\n\
                 yankee,Yankee,english,,Old stock,\n"
            ),
        );
        let cultures = Cultures::read(&l, &c).expect("loads");
        assert_eq!(
            cultures.culture_by_key("cajun").unwrap().color,
            crate::Color([0x9C, 0xCC, 0x3C])
        );
        // No colour given: still a colour, and the same one every time.
        let first = cultures.culture_by_key("yankee").unwrap().color;
        let again = Cultures::read(&l, &c).expect("loads");
        assert_eq!(again.culture_by_key("yankee").unwrap().color, first);
    }
}
