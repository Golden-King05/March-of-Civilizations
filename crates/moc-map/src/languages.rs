//! What each province speaks.
//!
//! A culture has languages, and by default a province speaks what its cultures
//! speak at home: a province that is half Québécois and half Canadian is half
//! French and half English. But a language belongs to the people in a place, not
//! to the culture, and the two come apart all the time. Most Cherokee speak
//! English; some speak Cherokee, and more of them do in Oklahoma than in North
//! Carolina. Most Mexican Americans speak English at home, except on the border.
//! The Acadians of New Brunswick speak French and those of Nova Scotia mostly
//! English. A culture's own language list is the default, and this file is where a
//! place says otherwise.
//!
//! Read from `province_languages.csv`, one row for each language a culture
//! speaks in a province:
//!
//! ```text
//! hex,year,culture,language,share
//! ```
//!
//! The rows for one province, year and culture are weights for that culture's
//! people in that province, normalised on load, and they replace the culture's
//! default there, so a language outside the culture's own lists is fine: the
//! Cherokee of North Carolina can be written as speaking only English and the
//! Cherokee of Oklahoma as speaking English and Cherokee. A culture the file says
//! nothing about in a province speaks its [`moc_core::Culture::at_home`]
//! languages. The people of the placeholder culture speak nothing known, and are
//! reported as the placeholder, so the language map is visibly unwritten wherever
//! the cultures are.
//!
//! The grain is the province's own people, per culture. That is what a pop
//! will carry once a province is made of pops: a pop has a culture and a language,
//! and this is where the second one comes from.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use crate::cultures::{CultureTable, FALLBACK, Share};
use crate::hierarchy::{Hierarchy, ProvinceId, Rgb};

pub const PROVINCE_LANGUAGES_FILE: &str = "province_languages.csv";

/// The language key of a people nobody has written: reported as the placeholder.
pub const UNKNOWN: &str = FALLBACK;

/// What the people of one culture in one province speak, as weights.
type Speech = Vec<(String, f32)>;

/// Where the file overrides what a culture speaks.
#[derive(Debug, Clone, Default)]
pub struct LanguageTable {
    years: BTreeMap<i32, HashMap<(usize, String), Speech>>,
}

impl LanguageTable {
    pub fn is_empty(&self) -> bool {
        self.years.values().all(HashMap::is_empty)
    }

    /// The years the file has rows for, earliest first.
    pub fn years(&self) -> impl Iterator<Item = i32> + '_ {
        self.years.keys().copied()
    }

    /// What one culture's people speak in one province, when the file says.
    pub fn spoken_by(
        &self,
        province: ProvinceId,
        year: i32,
        culture: &str,
    ) -> Option<&[(String, f32)]> {
        self.years
            .get(&year)?
            .get(&(province.index(), culture.to_owned()))
            .map(Vec::as_slice)
    }

    /// The languages of one province, largest share first, as fractions of its
    /// people.
    ///
    /// Each culture's share of the province is split among the languages its
    /// people speak there: what the file says for that province, or the
    /// culture's own home languages. Shares of the placeholder, and of a culture
    /// the catalogue does not know, count as [`UNKNOWN`]. Never empty.
    pub fn of(
        &self,
        province: ProvinceId,
        year: i32,
        cultures: &CultureTable,
        catalogue: &moc_core::Cultures,
    ) -> Vec<Share> {
        self.of_shares(province, year, &cultures.of(province, year), catalogue)
    }

    /// The languages of one province whose peoples are the given shares, which are not the map's own:
    /// where migrants have changed who lives there. Everything else is as in [`LanguageTable::of`].
    pub fn of_shares(
        &self,
        province: ProvinceId,
        year: i32,
        peoples: &[crate::cultures::Share],
        catalogue: &moc_core::Cultures,
    ) -> Vec<Share> {
        let mut totals: BTreeMap<String, f32> = BTreeMap::new();
        for people in peoples {
            let speech: Speech = if people.culture == FALLBACK {
                vec![(UNKNOWN.to_owned(), 1.0)]
            } else if let Some(written) = self.spoken_by(province, year, &people.culture) {
                written.to_vec()
            } else if let Some(culture) = catalogue.culture_by_key(&people.culture) {
                culture
                    .at_home()
                    .into_iter()
                    .filter_map(|(id, weight)| {
                        catalogue
                            .language(id)
                            .map(|language| (language.key.clone(), weight))
                    })
                    .collect()
            } else {
                vec![(UNKNOWN.to_owned(), 1.0)]
            };
            // Weights, whatever they add up to.
            let whole: f32 = speech.iter().map(|(_, weight)| weight).sum();
            if whole <= 0.0 {
                continue;
            }
            for (language, weight) in speech {
                *totals.entry(language).or_default() += people.share * weight / whole;
            }
        }
        let mut shares: Vec<Share> = totals
            .into_iter()
            .filter(|(_, share)| *share > 0.0)
            .map(|(language, share)| Share {
                culture: language,
                share,
            })
            .collect();
        if shares.is_empty() {
            shares.push(Share {
                culture: UNKNOWN.to_owned(),
                share: 1.0,
            });
        }
        shares.sort_by(|a, b| {
            b.share
                .partial_cmp(&a.share)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.culture.cmp(&b.culture))
        });
        shares
    }

    /// How many people of a province of this size speak each language, rounded to
    /// whole people and never floored to zero for a small share.
    pub fn people(
        &self,
        province: ProvinceId,
        year: i32,
        population: u64,
        cultures: &CultureTable,
        catalogue: &moc_core::Cultures,
    ) -> Vec<(String, u64)> {
        self.of(province, year, cultures, catalogue)
            .into_iter()
            .map(|share| {
                let people = (f64::from(share.share) * population as f64).round() as u64;
                (share.culture, people)
            })
            .collect()
    }

    /// Reads the file. A missing file is an empty table, which leaves every
    /// province speaking what its cultures speak at home.
    pub fn load(directory: &Path, hierarchy: &Hierarchy) -> Self {
        let path = directory.join(PROVINCE_LANGUAGES_FILE);
        let mut table = LanguageTable::default();
        let mut reader = match csv::ReaderBuilder::new()
            .trim(csv::Trim::All)
            .comment(Some(b'#'))
            .flexible(true)
            .from_path(&path)
        {
            Ok(reader) => reader,
            Err(error) => {
                log::info!("no language table: {error}");
                return table;
            }
        };
        let mut skipped = 0usize;
        for record in reader.records().flatten() {
            let Ok(year) = record.get(1).unwrap_or_default().trim().parse::<i32>() else {
                skipped += 1;
                continue;
            };
            let culture = record.get(2).unwrap_or_default().trim();
            let language = record.get(3).unwrap_or_default().trim();
            if culture.is_empty() || language.is_empty() {
                continue;
            }
            let province = Rgb::parse_hex(record.get(0).unwrap_or_default().trim())
                .and_then(|color| hierarchy.province_by_color(color));
            let Some(province) = province else {
                skipped += 1;
                continue;
            };
            let share: f32 = record
                .get(4)
                .unwrap_or_default()
                .trim()
                .parse()
                .unwrap_or(0.0);
            if share <= 0.0 {
                continue;
            }
            table
                .years
                .entry(year)
                .or_default()
                .entry((province.index(), culture.to_owned()))
                .or_default()
                .push((language.to_owned(), share));
        }
        for speeches in table.years.values_mut() {
            for speech in speeches.values_mut() {
                let total: f32 = speech.iter().map(|(_, share)| share).sum();
                if total > 0.0 {
                    for (_, share) in speech.iter_mut() {
                        *share /= total;
                    }
                }
            }
        }
        if skipped > 0 {
            log::info!("languages: {skipped} rows skipped");
        }
        for (year, speeches) in &table.years {
            log::info!("languages {year}: {} province-culture rows", speeches.len());
        }
        table
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalogue() -> moc_core::Cultures {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let directory = std::env::temp_dir().join(format!(
            "moc-lang-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let l = directory.join("languages.csv");
        let c = directory.join("cultures.csv");
        std::fs::write(
            &l,
            "key,name,family,description\nenglish,English,germanic,x\nfrench,French,romance,x\n\
             cherokee,Cherokee,iroquoian,x\nspanish,Spanish,romance,x\n",
        )
        .unwrap();
        std::fs::write(
            &c,
            "key,name,primary,secondary,description\n\
             cherokee,Cherokee,english cherokee,,x\n\
             yankee,Yankee,english,,x\n\
             quebecois,Québécois,french,english,x\n",
        )
        .unwrap();
        let cultures = moc_core::Cultures::read(&l, &c).unwrap();
        std::fs::remove_dir_all(&directory).ok();
        cultures
    }

    fn table(speeches: Vec<(&str, Vec<(&str, f32)>)>) -> LanguageTable {
        let mut map = HashMap::new();
        for (culture, speech) in speeches {
            map.insert(
                (0usize, culture.to_owned()),
                speech
                    .into_iter()
                    .map(|(language, share)| (language.to_owned(), share))
                    .collect(),
            );
        }
        LanguageTable {
            years: BTreeMap::from([(2016, map)]),
        }
    }

    fn cultures_of(shares: &[(&str, f32)]) -> CultureTable {
        CultureTable::from_shares(
            2016,
            vec![
                shares
                    .iter()
                    .map(|(culture, share)| Share {
                        culture: (*culture).to_owned(),
                        share: *share,
                    })
                    .collect(),
            ],
        )
    }

    fn share(shares: &[Share], language: &str) -> f32 {
        shares
            .iter()
            .find(|share| share.culture == language)
            .map_or(0.0, |share| share.share)
    }

    #[test]
    fn with_nothing_written_a_province_speaks_what_its_cultures_speak_at_home() {
        let mix = LanguageTable::default().of(
            ProvinceId(0),
            2016,
            &cultures_of(&[("quebecois", 0.5), ("yankee", 0.5)]),
            &catalogue(),
        );
        assert!((share(&mix, "french") - 0.5).abs() < 1e-6, "{mix:?}");
        assert!(
            (share(&mix, "english") - 0.5).abs() < 1e-6,
            "the secondary list is not at home"
        );
        let total: f32 = mix.iter().map(|s| s.share).sum();
        assert!((total - 1.0).abs() < 1e-5);
    }

    #[test]
    fn a_people_with_two_home_languages_is_mostly_the_first_by_default() {
        // "Some speak Cherokee, a lot speak English".
        let mix = LanguageTable::default().of(
            ProvinceId(0),
            2016,
            &cultures_of(&[("cherokee", 1.0)]),
            &catalogue(),
        );
        assert_eq!(mix[0].culture, "english");
        assert!((share(&mix, "cherokee") - 1.0 / 3.0).abs() < 1e-6);
    }

    #[test]
    fn a_province_can_say_its_cherokee_speak_something_else() {
        // North Carolina's Cherokee speak almost only English; a language outside the
        // culture's own list is fine, and replaces the default there.
        let written = table(vec![(
            "cherokee",
            vec![("english", 97.0), ("cherokee", 3.0)],
        )]);
        let mix = written.of(
            ProvinceId(0),
            2016,
            &cultures_of(&[("cherokee", 1.0)]),
            &catalogue(),
        );
        assert!((share(&mix, "cherokee") - 0.03).abs() < 1e-5, "{mix:?}");

        let spanish = table(vec![("cherokee", vec![("spanish", 1.0)])]);
        let mix = spanish.of(
            ProvinceId(0),
            2016,
            &cultures_of(&[("cherokee", 1.0)]),
            &catalogue(),
        );
        assert_eq!(
            mix[0].culture, "spanish",
            "outside the culture's own languages"
        );
    }

    #[test]
    fn what_a_province_says_replaces_only_that_culture() {
        let written = table(vec![("cherokee", vec![("cherokee", 1.0)])]);
        let mix = written.of(
            ProvinceId(0),
            2016,
            &cultures_of(&[("cherokee", 0.4), ("yankee", 0.6)]),
            &catalogue(),
        );
        assert!((share(&mix, "cherokee") - 0.4).abs() < 1e-5);
        assert!((share(&mix, "english") - 0.6).abs() < 1e-5);
    }

    #[test]
    fn the_placeholder_speaks_nothing_known() {
        let mix = LanguageTable::default().of(
            ProvinceId(0),
            2016,
            &cultures_of(&[("other", 0.9), ("yankee", 0.1)]),
            &catalogue(),
        );
        assert_eq!(mix[0].culture, UNKNOWN);
        assert!((share(&mix, UNKNOWN) - 0.9).abs() < 1e-5);
        // A province nobody has written is entirely unknown, not English.
        let empty = LanguageTable::default().of(
            ProvinceId(0),
            2016,
            &CultureTable::default(),
            &catalogue(),
        );
        assert_eq!(empty.len(), 1);
        assert_eq!(empty[0].culture, UNKNOWN);
    }

    #[test]
    fn people_are_counted_per_language_and_add_up() {
        let people = LanguageTable::default().people(
            ProvinceId(0),
            2016,
            1_000,
            &cultures_of(&[("cherokee", 1.0)]),
            &catalogue(),
        );
        let total: u64 = people.iter().map(|(_, n)| n).sum();
        assert_eq!(total, 1_000);
        assert_eq!(people[0].0, "english");
    }
}
