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
/// How much of each culture is out of contact. Optional.
pub const CONTACT_FILE: &str = "contact.csv";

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
    /// The colour the language map mode draws it in. Not authored: the
    /// big languages have fixed colours so they read at a glance, and the rest
    /// take a colour from their family (languages of one family are
    /// neighbours on the colour wheel) varied a little by name.
    pub color: crate::Color,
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

/// How much of a culture's people are in contact with the outside.
///
/// Not every person of a culture is in the same position. Some tribal peoples have
/// a part who live in the forest and have never seen an outsider, a part who trade
/// at the edge of it, and a part who live in the towns beside everyone else. So
/// contact is a split of a culture's people, read from `contact.csv`, and not a
/// property of the culture: the part left over is simply the culture's ordinary
/// people.
///
/// The **uncontacted** are permanently self-sufficient, and that is all: they feed
/// themselves and have children, make nothing for the market, hold no job, buy
/// nothing, and do not move. The **semi-contacted** are permanently self-sufficient
/// too, but they trade: they work their land and sell what it yields to the market,
/// and buy a little back. They hold no job and do not move.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Contact {
    /// The share of the culture's people who are uncontacted.
    pub uncontacted: f32,
    /// The share who are semi-contacted.
    pub semicontacted: f32,
}

impl Contact {
    /// How many of `people` of this culture fall in each group, as
    /// `(uncontacted, semi-contacted)`. Never more than `people` between them.
    pub fn split(&self, people: u64) -> (u64, u64) {
        let uncontacted =
            ((people as f64 * f64::from(self.uncontacted)).round() as u64).min(people);
        let semicontacted = ((people as f64 * f64::from(self.semicontacted)).round() as u64)
            .min(people - uncontacted);
        (uncontacted, semicontacted)
    }
}

impl Culture {
    /// What this culture speaks at home, and in what proportions, as the default
    /// for a place that says nothing more.
    ///
    /// Only the primary languages: the secondary list is what a people speaks to
    /// everyone else or is losing, not what is said at its own table. The first
    /// primary language counts for most, so a people written `english cherokee`
    /// is two-thirds English and one-third Cherokee ("some speak Cherokee, a
    /// lot speak English"), and one with three primary languages splits four,
    /// two and one. A province can say otherwise: the same culture speaks
    /// something else in another place.
    pub fn at_home(&self) -> Vec<(LanguageId, f32)> {
        let n = self.primary.len();
        if n == 0 {
            return Vec::new();
        }
        let weights: Vec<f32> = (0..n).map(|i| (1u32 << (n - 1 - i)) as f32).collect();
        let total: f32 = weights.iter().sum();
        self.primary
            .iter()
            .zip(weights)
            .map(|(&id, weight)| (id, weight / total))
            .collect()
    }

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
    /// The cultures with people out of contact, by key.
    contact: HashMap<String, Contact>,
    /// How far through school each people and place is when a campaign begins.
    attainment: crate::attainment::Attainment,
    /// Which peoples are one people at home and abroad.
    diaspora: crate::immigration::Diaspora,
    /// What peoples and faiths will not buy, and what they cannot get enough of.
    tastes: crate::taste::Tastes,
}

impl Cultures {
    /// Which peoples are one people at home and abroad: what migrants are drawn to.
    pub fn diaspora(&self) -> &crate::immigration::Diaspora {
        &self.diaspora
    }

    /// What peoples and faiths will not buy, and what they cannot get enough of.
    pub fn tastes(&self) -> &crate::taste::Tastes {
        &self.tastes
    }

    /// How far through school each people and place is when a campaign begins.
    pub fn attainment(&self) -> &crate::attainment::Attainment {
        &self.attainment
    }

    pub fn languages(&self) -> &[Language] {
        &self.languages
    }

    pub fn cultures(&self) -> &[Culture] {
        &self.cultures
    }

    pub fn is_empty(&self) -> bool {
        self.cultures.is_empty()
    }

    /// How much of a culture's people are uncontacted and semi-contacted. All zero
    /// for a culture `contact.csv` does not mention, which is nearly all of them.
    pub fn contact(&self, key: &str) -> Contact {
        self.contact.get(key).copied().unwrap_or_default()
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
        let mut catalogue = Self::read(
            &directory.join(LANGUAGES_FILE),
            &directory.join(CULTURES_FILE),
        )?;
        let contact = directory.join(CONTACT_FILE);
        if contact.exists() {
            catalogue.read_contact(&contact)?;
        }
        catalogue.attainment = crate::attainment::Attainment::load(assets).map_err(|error| {
            CultureError::Malformed {
                path: directory.clone(),
                line: 0,
                problem: error.to_string(),
            }
        })?;
        catalogue.diaspora = crate::immigration::Diaspora::load(&directory).map_err(|error| {
            CultureError::Malformed {
                path: directory.clone(),
                line: 0,
                problem: error.to_string(),
            }
        })?;
        catalogue.tastes =
            crate::taste::Tastes::load(&directory, &|key| catalogue.by_culture.contains_key(key))
                .map_err(|error| CultureError::Malformed {
                path: directory.clone(),
                line: 0,
                problem: error.to_string(),
            })?;
        Ok(catalogue)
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
                name: crate::i18n::data(
                    &format!("language.{}.name", crate::i18n::slug(&key)),
                    field(&record, 1),
                ),
                color: language_color(&key, field(&record, 2)),
                family: field(&record, 2).to_owned(),
                description: crate::i18n::data(
                    &format!("language.{}.description", crate::i18n::slug(&key)),
                    field(&record, 3),
                ),
                key,
            });
        }
        Ok(())
    }

    /// Reads how much of each culture is out of contact.
    pub fn read_contact(&mut self, path: &Path) -> Result<()> {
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
            let bad = |problem: String| CultureError::Malformed {
                path: path.to_owned(),
                line,
                problem,
            };
            if !self.by_culture.contains_key(&key) {
                return Err(bad(format!("`{key}` is not a culture")));
            }
            if self.contact.contains_key(&key) {
                return Err(bad(format!("`{key}` is listed twice")));
            }
            let share = |column: usize, what: &str| -> Result<f32> {
                let raw = field(&record, column);
                let value: f32 = if raw.is_empty() {
                    0.0
                } else {
                    raw.parse()
                        .map_err(|_| bad(format!("`{raw}` is not a number ({what} of {key})")))?
                };
                if !(0.0..=1.0).contains(&value) {
                    return Err(bad(format!("{what} of {key} is a share between 0 and 1")));
                }
                Ok(value)
            };
            let uncontacted = share(1, "uncontacted")?;
            let semicontacted = share(2, "semicontacted")?;
            if uncontacted + semicontacted > 1.0 + 1e-6 {
                return Err(bad(format!(
                    "`{key}` has more than all of its people out of contact"
                )));
            }
            self.contact.insert(
                key,
                Contact {
                    uncontacted,
                    semicontacted,
                },
            );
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
                name: crate::i18n::data(
                    &format!("culture.{}.name", crate::i18n::slug(&key_text)),
                    field(&record, 1),
                ),
                primary,
                secondary,
                description: crate::i18n::data(
                    &format!("culture.{}.description", crate::i18n::slug(&key_text)),
                    field(&record, 4),
                ),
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

/// The colour of a language on the language map.
///
/// The languages that cover continents have colours of their own, so English is
/// always blue and Spanish amber wherever they turn up. Every other language
/// takes its family's hue, so the Romance or the Bantu languages sit near one
/// another on the wheel, and varies in saturation and lightness by name so two
/// neighbours of one family are still two colours.
pub fn language_color(key: &str, family: &str) -> crate::Color {
    const MAJOR: [(&str, [u8; 3]); 11] = [
        ("english", [0x4A, 0x78, 0xC2]),
        ("spanish", [0xE3, 0xA7, 0x2F]),
        ("french", [0x8E, 0x5D, 0xC2]),
        ("portuguese", [0x3A, 0xA6, 0x6B]),
        ("german", [0x7C, 0x8A, 0x96]),
        ("russian", [0xC4, 0x52, 0x4C]),
        ("arabic", [0x2F, 0x9E, 0x8F]),
        ("chinese", [0xD2, 0x69, 0x1E]),
        ("hindi", [0xE0, 0x7B, 0xA0]),
        ("japanese", [0xB0, 0x3A, 0x5B]),
        ("korean", [0x5E, 0x6B, 0xC0]),
    ];
    if let Some((_, rgb)) = MAJOR.iter().find(|(name, _)| *name == key) {
        return crate::Color(*rgb);
    }
    let hash = |text: &str| {
        let mut hash: u32 = 0x811c_9dc5;
        for byte in text.bytes() {
            hash ^= u32::from(byte);
            hash = hash.wrapping_mul(0x0100_0193);
        }
        hash
    };
    let hue = (hash(family) % 360) as f32;
    let h = hash(key);
    let saturation = 0.42 + (h & 0xff) as f32 / 255.0 * 0.28;
    let lightness = 0.44 + ((h >> 8) & 0xff) as f32 / 255.0 * 0.22;
    // HSL to RGB.
    let chroma = (1.0 - (2.0 * lightness - 1.0f32).abs()) * saturation;
    let sector = hue / 60.0;
    let x = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
    let (r, g, b) = match sector as u32 {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = lightness - chroma / 2.0;
    let to_byte = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    crate::Color([to_byte(r), to_byte(g), to_byte(b)])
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
    fn what_a_culture_speaks_at_home_is_weighted_by_the_order_of_its_primary_languages() {
        let directory = temp_dir("home");
        let (l, c) = write(
            &directory,
            LANGUAGES,
            &format!(
                "{HEADER}one,One,french,english,x\n\
                 two,Two,english cherokee,,x\n\
                 three,Three,english french cherokee,spanish,x\n"
            ),
        );
        let cultures = Cultures::read(&l, &c).unwrap();
        let weights = |key: &str| -> Vec<(String, f32)> {
            cultures
                .culture_by_key(key)
                .unwrap()
                .at_home()
                .into_iter()
                .map(|(id, weight)| (cultures.language(id).unwrap().key.clone(), weight))
                .collect()
        };
        assert_eq!(
            weights("one"),
            vec![("french".to_owned(), 1.0)],
            "secondary is not at home"
        );
        let two = weights("two");
        assert_eq!(two[0].0, "english");
        assert!((two[0].1 - 2.0 / 3.0).abs() < 1e-6 && (two[1].1 - 1.0 / 3.0).abs() < 1e-6);
        let three = weights("three");
        assert!((three[0].1 - 4.0 / 7.0).abs() < 1e-6);
        assert!((three.iter().map(|w| w.1).sum::<f32>() - 1.0).abs() < 1e-6);
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn languages_have_colours_the_big_ones_fixed_and_the_rest_by_family() {
        let english = language_color("english", "germanic");
        assert_eq!(
            english,
            language_color("english", "anything"),
            "a major language ignores its family"
        );
        assert_ne!(english, language_color("spanish", "romance"));
        // Two languages of one family are different colours, near one another in hue.
        let a = language_color("tswana", "bantu");
        let b = language_color("zulu", "bantu");
        assert_ne!(a, b);
        assert_eq!(a, language_color("tswana", "bantu"), "stable");
        // A language of a different family is not that colour.
        assert_ne!(a, language_color("tswana", "romance"));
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

    fn contact_file(directory: &Path, text: &str) -> PathBuf {
        let path = directory.join(CONTACT_FILE);
        std::fs::write(&path, text).unwrap();
        path
    }

    const SOME_CULTURES: &str = "key,name,primary,secondary,description,color\n\
         cajun,Cajun,french,english,Bayou,AA0000\n\
         hidden,Hidden,cherokee,,Deep in the forest,00AA00\n";

    #[test]
    fn part_of_a_culture_can_be_out_of_contact() {
        let directory = temp_dir("contact");
        let (l, c) = write(&directory, LANGUAGES, SOME_CULTURES);
        let mut cultures = Cultures::read(&l, &c).unwrap();
        let contact = contact_file(
            &directory,
            "culture,uncontacted,semicontacted\nhidden,0.25,0.5\n",
        );
        cultures.read_contact(&contact).unwrap();
        let hidden = cultures.contact("hidden");
        assert_eq!((hidden.uncontacted, hidden.semicontacted), (0.25, 0.5));
        // A quarter, a half and the rest: a thousand people split 250, 500, 250.
        assert_eq!(hidden.split(1_000), (250, 500));
        // A culture the file does not mention is wholly in contact, and so are
        // keys nobody has.
        assert_eq!(cultures.contact("cajun"), Contact::default());
        assert_eq!(cultures.contact("nobody"), Contact::default());
        assert_eq!(cultures.contact("cajun").split(1_000), (0, 0));
    }

    #[test]
    fn a_whole_culture_can_be_out_of_contact() {
        let contact = Contact {
            uncontacted: 1.0,
            semicontacted: 0.0,
        };
        assert_eq!(contact.split(137), (137, 0));
        let both = Contact {
            uncontacted: 0.6,
            semicontacted: 0.4,
        };
        let (uncontacted, semi) = both.split(7);
        assert!(uncontacted + semi <= 7);
    }

    #[test]
    fn a_contact_file_that_names_no_culture_is_refused() {
        let directory = temp_dir("badculture");
        let (l, c) = write(&directory, LANGUAGES, SOME_CULTURES);
        let mut cultures = Cultures::read(&l, &c).unwrap();
        let contact = contact_file(&directory, "culture,uncontacted,semicontacted\nelves,1,0\n");
        let error = cultures.read_contact(&contact).unwrap_err().to_string();
        assert!(error.contains("elves"), "{error}");
    }

    #[test]
    fn more_than_all_of_a_culture_cannot_be_out_of_contact() {
        let directory = temp_dir("toomuch");
        let (l, c) = write(&directory, LANGUAGES, SOME_CULTURES);
        let mut cultures = Cultures::read(&l, &c).unwrap();
        let contact = contact_file(
            &directory,
            "culture,uncontacted,semicontacted\nhidden,0.7,0.6\n",
        );
        let error = cultures.read_contact(&contact).unwrap_err().to_string();
        assert!(error.contains("hidden"), "{error}");
        let contact = contact_file(
            &directory,
            "culture,uncontacted,semicontacted\nhidden,1.5,0\n",
        );
        assert!(cultures.read_contact(&contact).is_err());
    }
}
