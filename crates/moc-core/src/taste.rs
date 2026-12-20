//! What peoples and faiths will not buy, cannot get enough of, and are taken with for a while.
//!
//! Four kinds of taste, which are two pairs:
//!
//! |               | lasts            | against a good      | for a good   |
//! |---------------|------------------|---------------------|--------------|
//! | **permanent** | for good         | **taboo**           | **fixation** |
//! | **temporary** | for a few months | **disfavour**       | **fad**      |
//!
//! * A **taboo** is something a group will never consume. It belongs to a culture or to a
//!   religion and never goes away: the Old Order Amish will not have electricity, and that is a
//!   tenet of the faith rather than a habit of the people, so it is written against the religion.
//! * A **fixation** is a good a group cannot get enough of: they buy more of it than their
//!   neighbours do, always.
//! * A **fad** is a fixation that comes and goes. Over a few months a craze grows, holds and fades;
//!   while it lasts, even groups who would never eat a thing, or eat only a little, buy more and more.
//! * A **disfavour** is a taboo that comes and goes: a good that has fallen out of fashion, and is
//!   bought less while it lasts.
//!
//! A taste belongs to a [`Group`]: a culture, a religion, or everybody. A person's religion is not
//! stored; it follows from their culture, through `culture_religions.csv`, which says what share of
//! each culture belongs to which faith. Everything here is arithmetic on the shares of people.
//!
//! # Files
//!
//! ```text
//! religions.csv          key,name,description
//! culture_religions.csv  culture,religion,share
//! tastes.csv             kind,scope,group,good,strength,start,rise_weeks,hold_weeks,fall_weeks,note
//! ```
//!
//! `tastes.csv` has a row per taste. `kind` is `taboo`, `fixation`, `fad` or `disfavour`; `scope` is
//! `culture`, `religion` or `everyone` (then `group` is blank). `strength` is how much more is bought
//! (`0.5` is half as much again), or how much less (`0.5` is half as much), at the height of a
//! fad or disfavour; a taboo has none. A fad or disfavour also has a `start` date and how long it takes
//! to build, hold and fade, in weeks. Trends that start later in the campaign wait until then.
//!
//! # How it is applied
//!
//! Each week, for each country, the shares of its people a taste touches are worked out from the
//! peoples of its provinces and become [`Appetites`]: for every good, a multiplier on what the
//! country's households would otherwise ask for (a taboo takes its group's share off; a fad adds
//! to it) and a craving, a number of servings added on top, which is what lets a fad make people
//! buy something that was never on their table. The market applies them where it works out what
//! people want (see `Market::add_population_demand`).

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::date::Date;
use crate::economy::{Catalogue, GoodId};
use crate::immigration::MigrationMap;

pub const RELIGIONS_FILE: &str = "religions.csv";
pub const CULTURE_RELIGIONS_FILE: &str = "culture_religions.csv";
pub const TASTES_FILE: &str = "tastes.csv";

/// How long a fad takes to build, hold and fade when nobody says.
pub const DEFAULT_RISE_WEEKS: u32 = 8;
pub const DEFAULT_HOLD_WEEKS: u32 = 26;
pub const DEFAULT_FALL_WEEKS: u32 = 26;

/// One serving of a food, as a share of a person's weekly food energy.
pub const SERVING_OF_ENERGY: f32 = 0.04;
/// One serving of anything else that households buy, as a share of what the need it answers asks for.
pub const SERVING_OF_NEED: f32 = 0.25;

/// What sort of taste it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    /// Never consumed, by a culture or a faith, for good.
    Taboo,
    /// Consumed more than anyone else does, for good.
    Fixation,
    /// A craze: consumed more, for a while.
    Fad,
    /// Out of fashion: consumed less, for a while.
    Disfavour,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Taboo, Kind::Fixation, Kind::Fad, Kind::Disfavour];

    /// The word the files and the console use.
    pub fn key(self) -> &'static str {
        match self {
            Kind::Taboo => "taboo",
            Kind::Fixation => "fixation",
            Kind::Fad => "fad",
            Kind::Disfavour => "disfavour",
        }
    }

    pub fn from_key(key: &str) -> Option<Kind> {
        Kind::ALL
            .into_iter()
            .find(|kind| kind.key().eq_ignore_ascii_case(key))
    }

    /// Whether it lasts for good rather than for a while.
    pub fn is_permanent(self) -> bool {
        matches!(self, Kind::Taboo | Kind::Fixation)
    }

    /// Whether it makes people buy more rather than less.
    pub fn is_liking(self) -> bool {
        matches!(self, Kind::Fixation | Kind::Fad)
    }
}

/// Who a taste belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Group {
    /// The members of one culture, by key.
    Culture(String),
    /// The followers of one religion, by key.
    Religion(String),
    /// Everybody.
    Everyone,
}

impl Group {
    /// `culture:amish`, `religion:old_order_amish`, or `everyone`.
    pub fn parse(text: &str) -> Option<Group> {
        let text = text.trim();
        if text.eq_ignore_ascii_case("everyone") || text.is_empty() {
            return Some(Group::Everyone);
        }
        let (scope, key) = text.split_once(':')?;
        let key = key.trim().to_owned();
        if key.is_empty() {
            return None;
        }
        match scope.trim().to_ascii_lowercase().as_str() {
            "culture" => Some(Group::Culture(key)),
            "religion" => Some(Group::Religion(key)),
            _ => None,
        }
    }
}

impl std::fmt::Display for Group {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Group::Culture(key) => write!(f, "culture:{key}"),
            Group::Religion(key) => write!(f, "religion:{key}"),
            Group::Everyone => write!(f, "everyone"),
        }
    }
}

/// A taste that lasts for good: a taboo or a fixation.
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub kind: Kind,
    pub group: Group,
    /// The good, by key.
    pub good: String,
    /// For a taboo on only some of a good: the source it is refused from, by key (`pigs` for the
    /// pork in meat). Blank for a taboo on the whole good.
    pub source: Option<String>,
    /// How much more is bought, for a fixation; unused by a taboo.
    pub strength: f32,
    pub note: String,
}

/// A taste that comes and goes: a fad or a disfavour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Trend {
    pub kind: Kind,
    pub group: Group,
    pub good: String,
    /// At its height: how much more (a fad) or less (a disfavour) is bought.
    pub strength: f32,
    /// When it begins to build.
    pub start: Date,
    /// How many weeks it takes to reach its height.
    pub rise_weeks: u32,
    /// How many weeks it stays there.
    pub hold_weeks: u32,
    /// How many weeks it takes to fade.
    pub fall_weeks: u32,
}

impl Trend {
    /// How strong it is on a day, from nothing before it starts through one at its height and back to
    /// nothing once it has faded: a craze grows more and more, holds, and passes.
    pub fn intensity(&self, today: Date) -> f32 {
        let days = self.start.days_until(today);
        if days < 0 {
            return 0.0;
        }
        let weeks = days as f32 / 7.0;
        let rise = self.rise_weeks as f32;
        let hold = self.hold_weeks as f32;
        let fall = self.fall_weeks as f32;
        if weeks < rise {
            weeks / rise
        } else if weeks < rise + hold {
            1.0
        } else if weeks < rise + hold + fall {
            1.0 - (weeks - rise - hold) / fall
        } else {
            0.0
        }
    }

    /// Whether it has come and gone.
    pub fn is_over(&self, today: Date) -> bool {
        let weeks = self.rise_weeks + self.hold_weeks + self.fall_weeks;
        self.start.days_until(today) >= weeks as i32 * 7
    }
}

/// A religion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Religion {
    pub key: String,
    pub name: String,
    pub description: String,
}

#[derive(Debug, thiserror::Error)]
pub enum TasteError {
    #[error("could not read `{path}`: {source}")]
    Csv {
        path: std::path::PathBuf,
        #[source]
        source: csv::Error,
    },
    #[error("`{path}` line {line}: {problem}")]
    Malformed {
        path: std::path::PathBuf,
        line: u64,
        problem: String,
    },
}

type Result<T> = std::result::Result<T, TasteError>;

/// Every religion, which culture follows which, and every taste.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tastes {
    religions: Vec<Religion>,
    /// For each culture, the faiths its people follow and the share of them that follow each.
    culture_religions: BTreeMap<String, Vec<(String, f32)>>,
    rules: Vec<Rule>,
    /// Fads and disfavours the files schedule, for a campaign to begin with.
    scheduled: Vec<Trend>,
}

impl Tastes {
    /// Loads whatever of the three files exists in `directory`, checking each against the cultures
    /// (`is_culture` says whether a key is one). A missing file is an empty table.
    pub fn load(directory: &Path, is_culture: &dyn Fn(&str) -> bool) -> Result<Self> {
        let mut tastes = Tastes::default();
        let path = directory.join(RELIGIONS_FILE);
        if path.exists() {
            tastes.read_religions(&path)?;
        }
        let path = directory.join(CULTURE_RELIGIONS_FILE);
        if path.exists() {
            tastes.read_culture_religions(&path, is_culture)?;
        }
        let path = directory.join(TASTES_FILE);
        if path.exists() {
            tastes.read_tastes(&path, is_culture)?;
        }
        Ok(tastes)
    }

    /// Every religion.
    pub fn religions(&self) -> &[Religion] {
        &self.religions
    }

    pub fn religion(&self, key: &str) -> Option<&Religion> {
        self.religions.iter().find(|religion| religion.key == key)
    }

    /// The taboos and fixations.
    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    /// The fads and disfavours the files schedule.
    pub fn scheduled(&self) -> &[Trend] {
        &self.scheduled
    }

    /// The faiths of a culture's people, as (religion, share).
    pub fn religions_of(&self, culture: &str) -> &[(String, f32)] {
        self.culture_religions
            .get(culture)
            .map_or(&[], |list| list.as_slice())
    }

    /// Whether there is nothing to apply.
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty() && self.scheduled.is_empty()
    }

    /// Everything wrong with the goods the tastes name, for a test to report: a good the catalogue
    /// does not have, or one that households never buy and so cannot be taboo or craved.
    pub fn problems(&self, catalogue: &Catalogue) -> Vec<String> {
        let mut problems = Vec::new();
        let goods = self
            .rules
            .iter()
            .map(|rule| &rule.good)
            .chain(self.scheduled.iter().map(|trend| &trend.good));
        for good in goods {
            match catalogue.id_of(good) {
                None => problems.push(format!("`{good}` is not a good")),
                Some(id) => {
                    // A good that was split is wanted by what it became.
                    if !is_bought(id, catalogue) {
                        problems.push(format!("households never buy `{good}`"));
                    }
                }
            }
        }
        for rule in &self.rules {
            let Some(source) = &rule.source else {
                continue;
            };
            match (catalogue.id_of(&rule.good), catalogue.id_of(source)) {
                (_, None) => problems.push(format!("`{source}` is not a good")),
                (Some(good), Some(from)) if !catalogue.yields(from, good) => {
                    problems.push(format!("`{source}` makes no `{}`", rule.good));
                }
                _ => {}
            }
        }
        problems
    }

    fn read_religions(&mut self, path: &Path) -> Result<()> {
        for (index, record) in reader(path)?.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| TasteError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let key = field(&record, 0).to_owned();
            if key.is_empty() {
                continue;
            }
            if self.religion(&key).is_some() {
                return Err(bad(path, line, format!("`{key}` is defined twice")));
            }
            self.religions.push(Religion {
                name: crate::i18n::data(
                    &format!("religion.{}.name", crate::i18n::slug(&key)),
                    field(&record, 1),
                ),
                description: crate::i18n::data(
                    &format!("religion.{}.description", crate::i18n::slug(&key)),
                    field(&record, 2),
                ),
                key,
            });
        }
        Ok(())
    }

    fn read_culture_religions(
        &mut self,
        path: &Path,
        is_culture: &dyn Fn(&str) -> bool,
    ) -> Result<()> {
        for (index, record) in reader(path)?.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| TasteError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let culture = field(&record, 0).to_owned();
            if culture.is_empty() {
                continue;
            }
            let religion = field(&record, 1).to_owned();
            if !is_culture(&culture) {
                return Err(bad(path, line, format!("`{culture}` is not a culture")));
            }
            if self.religion(&religion).is_none() {
                return Err(bad(path, line, format!("`{religion}` is not a religion")));
            }
            let share: f32 = field(&record, 2).parse().map_err(|_| {
                bad(
                    path,
                    line,
                    format!("`{}` is not a share", field(&record, 2)),
                )
            })?;
            if !(0.0..=1.0).contains(&share) || share == 0.0 {
                return Err(bad(
                    path,
                    line,
                    "a share is above 0 and at most 1".to_owned(),
                ));
            }
            let list = self.culture_religions.entry(culture.clone()).or_default();
            if list.iter().any(|(there, _)| *there == religion) {
                return Err(bad(
                    path,
                    line,
                    format!("`{culture}` lists `{religion}` twice"),
                ));
            }
            list.push((religion, share));
            if list.iter().map(|(_, share)| share).sum::<f32>() > 1.0 + 1e-4 {
                return Err(bad(
                    path,
                    line,
                    format!("more than all of `{culture}` follows a religion"),
                ));
            }
        }
        Ok(())
    }

    fn read_tastes(&mut self, path: &Path, is_culture: &dyn Fn(&str) -> bool) -> Result<()> {
        for (index, record) in reader(path)?.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| TasteError::Csv {
                path: path.to_owned(),
                source,
            })?;
            let kind_text = field(&record, 0);
            if kind_text.is_empty() {
                continue;
            }
            let kind = Kind::from_key(kind_text).ok_or_else(|| {
                bad(
                    path,
                    line,
                    format!("`{kind_text}` is not a taste: taboo, fixation, fad or disfavour"),
                )
            })?;
            let scope = field(&record, 1).to_ascii_lowercase();
            let key = field(&record, 2).to_owned();
            let group = match scope.as_str() {
                "culture" if is_culture(&key) => Group::Culture(key),
                "culture" => return Err(bad(path, line, format!("`{key}` is not a culture"))),
                "religion" if self.religion(&key).is_some() => Group::Religion(key),
                "religion" => return Err(bad(path, line, format!("`{key}` is not a religion"))),
                "everyone" => Group::Everyone,
                other => {
                    return Err(bad(
                        path,
                        line,
                        format!("`{other}` is not a scope: culture, religion or everyone"),
                    ));
                }
            };
            let (good, source) = match field(&record, 3).split_once(':') {
                Some((good, source)) => (good.trim().to_owned(), Some(source.trim().to_owned())),
                None => (field(&record, 3).to_owned(), None),
            };
            if good.is_empty() || source.as_deref() == Some("") {
                return Err(bad(path, line, "a taste needs a good".to_owned()));
            }
            if source.is_some() && kind != Kind::Taboo {
                return Err(bad(
                    path,
                    line,
                    "only a taboo can be on one source of a good (`meat:pigs`)".to_owned(),
                ));
            }
            let number = |column: usize, what: &str, default: Option<f32>| -> Result<f32> {
                let raw = field(&record, column);
                if raw.is_empty() {
                    return default.ok_or_else(|| bad(path, line, format!("{what} is missing")));
                }
                raw.parse::<f32>()
                    .ok()
                    .filter(|value| value.is_finite() && *value >= 0.0)
                    .ok_or_else(|| bad(path, line, format!("`{raw}` is not a valid {what}")))
            };
            let note = crate::i18n::data(
                &format!(
                    "taste.{}.{}.{}.{}.note",
                    crate::i18n::slug(field(&record, 0)),
                    crate::i18n::slug(field(&record, 1)),
                    crate::i18n::slug(field(&record, 2)),
                    crate::i18n::slug(field(&record, 3))
                ),
                field(&record, 9),
            );
            if kind == Kind::Taboo {
                self.rules.push(Rule {
                    kind,
                    group,
                    good,
                    source,
                    strength: 0.0,
                    note,
                });
                continue;
            }
            let strength = number(4, "strength", None)?;
            if strength <= 0.0 {
                return Err(bad(path, line, "a strength is above zero".to_owned()));
            }
            if kind.is_permanent() {
                self.rules.push(Rule {
                    kind,
                    group,
                    good,
                    source: None,
                    strength,
                    note,
                });
                continue;
            }
            let start = Date::parse_iso(field(&record, 5)).ok_or_else(|| {
                bad(
                    path,
                    line,
                    format!("`{}` is not a start date (YYYY-MM-DD)", field(&record, 5)),
                )
            })?;
            let weeks = |column: usize, what: &str, default: u32| -> Result<u32> {
                Ok(number(column, what, Some(default as f32))?.round() as u32)
            };
            self.scheduled.push(Trend {
                kind,
                group,
                good,
                strength,
                start,
                rise_weeks: weeks(6, "rise", DEFAULT_RISE_WEEKS)?.max(1),
                hold_weeks: weeks(7, "hold", DEFAULT_HOLD_WEEKS)?,
                fall_weeks: weeks(8, "fall", DEFAULT_FALL_WEEKS)?.max(1),
            });
        }
        Ok(())
    }

    /// What a country's households ask for, this week, given who its people are.
    ///
    /// `provinces` is the country's people by province. Every province's peoples come from `map`. The
    /// rules and the trends under way on `today` are each weighed by the share of the people they
    /// touch (a person in two groups is taken as independent in each).
    pub fn appetites(
        &self,
        trends: &[Trend],
        today: Date,
        provinces: &[(u32, f64)],
        map: &MigrationMap,
        catalogue: &Catalogue,
    ) -> Appetites {
        let mut active: Vec<Active> = Vec::new();
        let mut push = |kind: Kind,
                        group: &Group,
                        good: &str,
                        source: Option<&str>,
                        strength: f32,
                        intensity: f32| {
            let Some(good) = catalogue.id_of(good) else {
                return;
            };
            let source = match source {
                Some(key) => match catalogue.id_of(key) {
                    Some(source) => Some(source),
                    None => return,
                },
                None => None,
            };
            let reach = strength * intensity;
            let (factor, craving) = match kind {
                Kind::Taboo => (0.0, 0.0),
                Kind::Fixation | Kind::Fad => (1.0 + reach, reach),
                Kind::Disfavour => ((1.0 - reach).max(0.0), 0.0),
            };
            for (good, source) in targets(catalogue, good, source) {
                if serving_of(good, catalogue) <= 0.0 {
                    continue;
                }
                active.push(Active {
                    good,
                    group: group.clone(),
                    factor,
                    craving,
                    forbids: kind == Kind::Taboo || (kind == Kind::Disfavour && reach >= 1.0),
                    liking: if kind.is_liking() {
                        intensity.min(1.0)
                    } else {
                        0.0
                    },
                    source,
                });
            }
        };
        for rule in &self.rules {
            push(
                rule.kind,
                &rule.group,
                &rule.good,
                rule.source.as_deref(),
                rule.strength,
                1.0,
            );
        }
        for trend in trends {
            let intensity = trend.intensity(today);
            if intensity > 0.0 {
                push(
                    trend.kind,
                    &trend.group,
                    &trend.good,
                    None,
                    trend.strength,
                    intensity,
                );
            }
        }
        let goods = catalogue.len();
        let mut appetites = Appetites::default();
        let total: f64 = provinces.iter().map(|(_, people)| people).sum();
        if active.is_empty() || total <= 0.0 {
            return appetites;
        }

        // The shares of each religion's followers among the peoples, once.
        let mut followers: HashMap<&str, Vec<(u16, f32)>> = HashMap::new();
        for (culture, religions) in &self.culture_religions {
            let Some(id) = map.culture_id(culture) else {
                continue;
            };
            for (religion, share) in religions {
                followers
                    .entry(religion.as_str())
                    .or_default()
                    .push((id, *share));
            }
        }
        let culture_ids: Vec<Option<u16>> = active
            .iter()
            .map(|item| match &item.group {
                Group::Culture(key) => map.culture_id(key),
                _ => None,
            })
            .collect();

        let electricity = catalogue.electricity();
        let mut scale = vec![0.0_f64; goods];
        let mut craving = vec![0.0_f64; goods];
        let mut priority = vec![0.0_f64; goods];
        let mut touched = vec![false; goods];
        // The people each taboo on one source of a good reaches, in heads.
        let mut sourced = vec![0.0_f64; active.len()];
        for &(province, people) in provinces {
            if people <= 0.0 {
                continue;
            }
            let mix = map.mix_ids(province);
            let mut province_scale: BTreeMap<usize, f64> = BTreeMap::new();
            let mut province_craving: BTreeMap<usize, f64> = BTreeMap::new();
            let mut province_priority: BTreeMap<usize, f64> = BTreeMap::new();
            let mut refusing = 1.0_f64;
            for (index, item) in active.iter().enumerate() {
                let share = match &item.group {
                    Group::Everyone => 1.0,
                    Group::Culture(_) => culture_ids[index].map_or(0.0, |id| {
                        mix.iter()
                            .find(|(there, _)| *there == id)
                            .map_or(0.0, |(_, share)| f64::from(*share))
                    }),
                    Group::Religion(key) => followers.get(key.as_str()).map_or(0.0, |cultures| {
                        cultures
                            .iter()
                            .map(|(id, follows)| {
                                mix.iter()
                                    .find(|(there, _)| there == id)
                                    .map_or(0.0, |(_, share)| f64::from(*share * *follows))
                            })
                            .sum()
                    }),
                };
                if share <= 0.0 {
                    continue;
                }
                if item.source.is_some() {
                    sourced[index] += people * share;
                    continue;
                }
                let at = item.good.index();
                *province_scale.entry(at).or_insert(1.0) *=
                    1.0 - share + share * f64::from(item.factor);
                *province_craving.entry(at).or_insert(0.0) += share * f64::from(item.craving);
                if item.liking > 0.0 {
                    let first = province_priority.entry(at).or_insert(0.0);
                    *first = 1.0 - (1.0 - *first) * (1.0 - share * f64::from(item.liking));
                }
                if item.forbids && electricity == Some(item.good) {
                    refusing *= 1.0 - share;
                }
            }
            for (at, factor) in province_scale {
                scale[at] += people * (factor - 1.0);
                touched[at] = true;
            }
            for (at, extra) in province_craving {
                craving[at] += people * extra;
            }
            for (at, first) in province_priority {
                priority[at] += people * first;
            }
            if refusing < 1.0 {
                appetites
                    .home_power
                    .insert(province, (1.0 - refusing).clamp(0.0, 1.0) as f32);
            }
        }
        if touched.iter().any(|touched| *touched)
            || craving.iter().any(|extra| *extra > 0.0)
            || priority.iter().any(|first| *first > 0.0)
        {
            appetites.priority = priority
                .iter()
                .map(|first| (first / total).clamp(0.0, 1.0) as f32)
                .collect();
            appetites.scale = scale
                .iter()
                .map(|change| (1.0 + change / total).max(0.0) as f32)
                .collect();
            appetites.craving = craving.iter().map(|extra| (extra / total) as f32).collect();
        }
        // A taboo on one source of a good: one segment of the country's people for each group, with
        // everything it refuses of that good.
        for (index, item) in active.iter().enumerate() {
            let Some(source) = item.source else {
                continue;
            };
            let share = (sourced[index] / total).clamp(0.0, 1.0) as f32;
            if share <= 0.0 {
                continue;
            }
            match appetites
                .segments
                .iter_mut()
                .find(|segment| segment.good == item.good && segment.group == item.group)
            {
                Some(segment) => segment.refused.push(source),
                None => appetites.segments.push(Segment {
                    good: item.good,
                    group: item.group.clone(),
                    refused: vec![source],
                    share,
                }),
            }
        }
        appetites
    }
}

/// Whether households buy a good, or where goods are expanded, anything it became.
pub fn is_bought(good: GoodId, catalogue: &Catalogue) -> bool {
    targets(catalogue, good, None)
        .iter()
        .any(|(made, _)| serving_of(*made, catalogue) > 0.0)
}

/// What a taste on a good reaches: the good, or where goods are expanded the goods it became. A taboo on one
/// source of a good (the pork in meat) is a taboo on the good that source became, if there is one.
fn targets(
    catalogue: &Catalogue,
    good: GoodId,
    source: Option<GoodId>,
) -> Vec<(GoodId, Option<GoodId>)> {
    if let Some(from) = source {
        return match catalogue.expansion_of(good, from) {
            Some(made) => vec![(made, None)],
            None => vec![(good, Some(from))],
        };
    }
    // Olive oil is a good of its own only when goods are expanded; until then it is the cooking oil.
    if !catalogue.is_expanded()
        && let Some(product) = catalogue.product_of_kind(good)
    {
        return vec![(product, None)];
    }
    let split = catalogue.split_of(good);
    if split.is_empty() {
        return vec![(good, None)];
    }
    let mut all: Vec<(GoodId, Option<GoodId>)> = split.iter().map(|made| (*made, None)).collect();
    if !catalogue.is_hidden(good) {
        all.push((good, None));
    }
    all
}

struct Active {
    good: GoodId,
    group: Group,
    /// What a member's demand is multiplied by.
    factor: f32,
    /// Servings a member is moved to buy on top.
    craving: f32,
    /// Whether a member will buy none at all.
    forbids: bool,
    /// How much of a member's wants is put first, for a fixation or a fad: nothing for the rest.
    /// A fad that is still building is put first less, and a fixation always at one.
    liking: f32,
    /// For a taboo on one source of a good, that source.
    source: Option<GoodId>,
}

/// What a country's households want this week, as changes to what they would ask for.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Appetites {
    /// For each good, by index: what the demand of the country's people is multiplied by. One is
    /// untouched, nothing is a good nobody there will buy. Empty when no taste applies.
    scale: Vec<f32>,
    /// For each good, by index: servings per person per week added on top by cravings.
    craving: Vec<f32>,
    /// For each good, by index: the share of the people who put it first, ahead of everything but food:
    /// those with a fixation or a fad for it. Empty when no one does.
    priority: Vec<f32>,
    /// The share of each province's people who will not have electricity in their homes.
    home_power: BTreeMap<u32, f32>,
    /// The peoples who will not take some of what is made of a good.
    segments: Vec<Segment>,
}

/// A share of a country's people who will not take a good from some of its sources: Muslims do not eat
/// the pork in meat, though they eat the beef.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    /// The good.
    pub good: GoodId,
    /// Who refuses.
    pub group: Group,
    /// The sources they will not take it from, as goods (`pigs`).
    pub refused: Vec<GoodId>,
    /// Their share of the country's people.
    pub share: f32,
}

impl Appetites {
    /// Nothing changes.
    pub fn is_empty(&self) -> bool {
        self.scale.is_empty()
            && self.craving.is_empty()
            && self.priority.is_empty()
            && self.home_power.is_empty()
            && self.segments.is_empty()
    }

    /// The same, with these peoples who will not take some of what is made of a good added.
    pub fn with_segments(mut self, segments: Vec<Segment>) -> Self {
        self.segments = segments;
        self
    }

    /// The same, with this share of the people buying a good right after their food.
    pub fn with_priority(mut self, good: GoodId, share: f32, goods: usize) -> Self {
        if self.priority.len() < goods {
            self.priority.resize(goods, 0.0);
        }
        self.priority[good.index()] = share.clamp(0.0, 1.0);
        self
    }

    /// The peoples who will not take some of what is made of a good.
    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    /// What the demand for a good is multiplied by.
    pub fn scale_of(&self, good: GoodId) -> f32 {
        self.scale.get(good.index()).copied().unwrap_or(1.0)
    }

    /// Servings per person per week the people crave of a good, on top of what they would buy.
    pub fn craving_of(&self, good: GoodId) -> f32 {
        self.craving.get(good.index()).copied().unwrap_or(0.0)
    }

    /// The share of the people who buy a good right after their food, before anything else they want: the
    /// peoples with a fixation or a fad for it.
    pub fn priority_of(&self, good: GoodId) -> f32 {
        self.priority.get(good.index()).copied().unwrap_or(0.0)
    }

    /// The share of a province's people who will not have electricity at home.
    pub fn home_power_refused(&self, province: u32) -> f32 {
        self.home_power.get(&province).copied().unwrap_or(0.0)
    }
}

/// One serving of a good households buy, in units of it: zero for a good they do not buy.
///
/// A serving of a food is a small share of a person's weekly energy; of anything else answering a
/// need, a share of what the need asks for. It is what a craving is counted in.
pub fn serving_of(good: GoodId, catalogue: &Catalogue) -> f32 {
    if let (Some(food), Some(diet)) = (
        catalogue.get(good).and_then(|good| good.food.as_ref()),
        catalogue.diet(),
    ) && food.calories > 0.0
    {
        return diet.calories_per_capita * SERVING_OF_ENERGY / food.calories;
    }
    let electric = catalogue.electricity() == Some(good);
    let mut asked = 0.0;
    for need in catalogue.needs() {
        if electric {
            asked += need.electric.unwrap_or(0.0);
        } else if need.goods.contains(&good) {
            // The need is shared between everything that answers it.
            asked += need.per_capita / need.goods.len() as f32;
        }
    }
    asked * SERVING_OF_NEED
}

fn reader(path: &Path) -> Result<csv::Reader<std::fs::File>> {
    csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .comment(Some(b'#'))
        .flexible(true)
        .from_path(path)
        .map_err(|source| TasteError::Csv {
            path: path.to_owned(),
            source,
        })
}

fn field(record: &csv::StringRecord, index: usize) -> &str {
    record.get(index).unwrap_or_default().trim()
}

fn bad(path: &Path, line: u64, problem: String) -> TasteError {
    TasteError::Malformed {
        path: path.to_owned(),
        line,
        problem,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trend(rise: u32, hold: u32, fall: u32) -> Trend {
        Trend {
            kind: Kind::Fad,
            group: Group::Everyone,
            good: "olive_oil".to_owned(),
            strength: 2.0,
            start: Date::ymd(2016, 3, 1),
            rise_weeks: rise,
            hold_weeks: hold,
            fall_weeks: fall,
        }
    }

    #[test]
    fn the_four_tastes_are_two_pairs() {
        assert!(Kind::Taboo.is_permanent() && !Kind::Taboo.is_liking());
        assert!(Kind::Fixation.is_permanent() && Kind::Fixation.is_liking());
        assert!(!Kind::Fad.is_permanent() && Kind::Fad.is_liking());
        assert!(!Kind::Disfavour.is_permanent() && !Kind::Disfavour.is_liking());
        for kind in Kind::ALL {
            assert_eq!(Kind::from_key(kind.key()), Some(kind));
        }
    }

    #[test]
    fn groups_are_written_with_their_scope() {
        assert_eq!(Group::parse("everyone"), Some(Group::Everyone));
        assert_eq!(
            Group::parse("religion:old_order_amish"),
            Some(Group::Religion("old_order_amish".to_owned()))
        );
        assert_eq!(
            Group::parse("culture:amish"),
            Some(Group::Culture("amish".to_owned()))
        );
        assert_eq!(Group::parse("amish"), None);
        assert_eq!(Group::parse("nation:usa"), None);
        assert_eq!(
            Group::Culture("amish".to_owned()).to_string(),
            "culture:amish"
        );
    }

    #[test]
    fn a_fad_grows_holds_and_fades() {
        let fad = trend(8, 26, 26);
        let at = |weeks: i32| fad.intensity(fad.start.add_days(weeks * 7));
        assert_eq!(fad.intensity(fad.start.add_days(-1)), 0.0, "not yet");
        assert_eq!(at(0), 0.0);
        assert!((at(4) - 0.5).abs() < 1e-6, "half way up");
        assert_eq!(at(8), 1.0);
        assert_eq!(at(30), 1.0, "holding");
        assert!((at(47) - 0.5).abs() < 1e-6, "half way down");
        assert_eq!(at(60), 0.0, "over");
        assert!(!fad.is_over(fad.start.add_days(59 * 7)));
        assert!(fad.is_over(fad.start.add_days(60 * 7)));
    }

    #[test]
    fn a_fad_keeps_growing_for_as_long_as_it_rises() {
        let fad = trend(10, 0, 10);
        let mut last = 0.0;
        for week in 0..10 {
            let now = fad.intensity(fad.start.add_days(week * 7 + 3));
            assert!(now > last, "week {week}: {now} after {last}");
            last = now;
        }
    }
}
