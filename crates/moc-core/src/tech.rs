//! The technology tree, and where each nation starts on it.
//!
//! One tree spans every scenario. A campaign starting in 2016 does not get a
//! different tree from one starting in 1836 — it starts further along the same
//! one, which is why Victorian technology is already researched in the modern
//! start and why a 2016 nation can still be missing things a 1936 nation had.
//!
//! Two files, both in `assets/tech`:
//!
//! ```text
//! technologies.csv   key,name,category,year,months,requires,description
//! tech_levels.csv    country,tech_1836,tech_2016
//! ```
//!
//! A technology's `year` is the year it arrived in our history, and it is used
//! for exactly two things: deciding what a nation has already researched when a
//! scenario opens, and grouping the tree into eras for display. It is
//! deliberately *not* a gate on research. Prerequisites are the only gate, so a
//! nation that pours everything into one branch can reach it early — which is
//! the entire point of playing.
//!
//! That freedom is what makes one invariant load-bearing: **a prerequisite may
//! never be dated later than the technology that needs it.** Without it, a start
//! date could hand a nation a technology while withholding its foundation, and
//! the researched set would no longer be closed under prerequisites.
//! [`TechTree::load`] rejects a file that violates it.

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::tr;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Where the technology files live inside the assets directory.
pub const TECH_DIRECTORY: &str = "tech";
pub const TECHNOLOGIES_FILE: &str = "technologies.csv";
pub const TECH_LEVELS_FILE: &str = "tech_levels.csv";

/// Column prefix in `tech_levels.csv`; the rest of the name is the scenario's
/// start year.
const LEVEL_COLUMN_PREFIX: &str = "tech_";

/// The row key that supplies a value for nations the file does not name.
const DEFAULT_COUNTRY: &str = "*";

/// A dense index into the tree's technology table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TechId(pub u16);

impl TechId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

impl fmt::Display for TechId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "technology #{}", self.0)
    }
}

/// Which part of a nation's life a technology belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TechCategory {
    Industry,
    Military,
    Society,
    Science,
}

impl TechCategory {
    pub const ALL: [TechCategory; 4] = [
        TechCategory::Industry,
        TechCategory::Military,
        TechCategory::Society,
        TechCategory::Science,
    ];

    /// Stable key used in the definition file.
    pub fn key(self) -> &'static str {
        match self {
            TechCategory::Industry => "industry",
            TechCategory::Military => "military",
            TechCategory::Society => "society",
            TechCategory::Science => "science",
        }
    }

    pub fn name(self) -> String {
        match self {
            TechCategory::Industry => tr!("tech.category.industry"),
            TechCategory::Military => tr!("tech.category.military"),
            TechCategory::Society => tr!("tech.category.society"),
            TechCategory::Science => tr!("tech.category.science"),
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.key() == key)
    }
}

/// A block of the tree, derived from a technology's year rather than stored.
///
/// Derived because an era is nothing but a range of years: storing it in the
/// file as well would create a second source of truth that could disagree with
/// the first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Era {
    /// Everything the industrialising world already had in 1836.
    Foundations,
    IndustrialDawn,
    AgeOfSteel,
    MachineAge,
    AtomicAge,
    InformationAge,
    DigitalAge,
    /// Past the modern start date; projections rather than history.
    NearFuture,
}

impl Era {
    pub const ALL: [Era; 8] = [
        Era::Foundations,
        Era::IndustrialDawn,
        Era::AgeOfSteel,
        Era::MachineAge,
        Era::AtomicAge,
        Era::InformationAge,
        Era::DigitalAge,
        Era::NearFuture,
    ];

    /// The era a year falls in.
    pub fn of_year(year: i32) -> Self {
        match year {
            ..1836 => Era::Foundations,
            1836..1870 => Era::IndustrialDawn,
            1870..1900 => Era::AgeOfSteel,
            1900..1930 => Era::MachineAge,
            1930..1960 => Era::AtomicAge,
            1960..1990 => Era::InformationAge,
            1990..2016 => Era::DigitalAge,
            _ => Era::NearFuture,
        }
    }

    pub fn name(self) -> String {
        match self {
            Era::Foundations => tr!("tech.era.foundations"),
            Era::IndustrialDawn => tr!("tech.era.industrial_dawn"),
            Era::AgeOfSteel => tr!("tech.era.age_of_steel"),
            Era::MachineAge => tr!("tech.era.machine_age"),
            Era::AtomicAge => tr!("tech.era.atomic_age"),
            Era::InformationAge => tr!("tech.era.information_age"),
            Era::DigitalAge => tr!("tech.era.digital_age"),
            Era::NearFuture => tr!("tech.era.near_future"),
        }
    }

    /// First and last year of the era, for headings.
    pub fn years(self) -> (i32, i32) {
        match self {
            Era::Foundations => (1700, 1835),
            Era::IndustrialDawn => (1836, 1869),
            Era::AgeOfSteel => (1870, 1899),
            Era::MachineAge => (1900, 1929),
            Era::AtomicAge => (1930, 1959),
            Era::InformationAge => (1960, 1989),
            Era::DigitalAge => (1990, 2015),
            Era::NearFuture => (2016, 2040),
        }
    }
}

/// One technology.
#[derive(Debug, Clone, PartialEq)]
pub struct Technology {
    pub id: TechId,
    /// Stable identifier, referenced by prerequisites and by nothing else.
    pub key: String,
    pub name: String,
    pub category: TechCategory,
    /// The year this arrived in our history. See the module docs: it seeds
    /// scenarios and groups eras, and does not gate research.
    pub year: i32,
    /// Research time in months. Six is the standard.
    pub months: u32,
    pub requires: Vec<TechId>,
    pub description: String,
}

impl Technology {
    pub fn era(&self) -> Era {
        Era::of_year(self.year)
    }

    /// Research time in days, at the calendar's thirty-day month.
    ///
    /// Months rather than days in the file because "six months" is the unit the
    /// tree was designed in, and a day count would invite fiddling with figures
    /// that were never meant to be that precise.
    pub fn research_days(&self) -> u32 {
        self.months * DAYS_PER_RESEARCH_MONTH
    }
}

/// The month length research is costed in.
pub const DAYS_PER_RESEARCH_MONTH: u32 = 30;

#[derive(Debug, thiserror::Error)]
pub enum TechError {
    #[error("could not read `{path}`: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("`{path}` line {line}: {problem}")]
    Malformed {
        path: PathBuf,
        line: u64,
        problem: String,
    },
    #[error("`{path}` has no `{column}` column")]
    MissingColumn { path: PathBuf, column: String },
    #[error("`{path}`: technology `{key}` requires `{missing}`, which is not defined")]
    UnknownPrerequisite {
        path: PathBuf,
        key: String,
        missing: String,
    },
    #[error(
        "`{path}`: `{key}` is dated {year} but requires `{prerequisite}` from {prerequisite_year}. \
         A prerequisite dated later than what needs it would let a start date grant a technology \
         without its foundation."
    )]
    PrerequisiteFromTheFuture {
        path: PathBuf,
        key: String,
        year: i32,
        prerequisite: String,
        prerequisite_year: i32,
    },
    #[error("`{path}`: `{key}` is defined twice")]
    DuplicateKey { path: PathBuf, key: String },
    #[error("`{path}`: the tree has a cycle through `{key}`")]
    Cycle { path: PathBuf, key: String },
    #[error("`{path}` holds {count} technologies, more than the {limit} a tree can index")]
    TooManyTechnologies {
        path: PathBuf,
        count: usize,
        limit: usize,
    },
}

type Result<T> = std::result::Result<T, TechError>;

/// The loaded tree.
#[derive(Debug, Clone, Default)]
pub struct TechTree {
    technologies: Vec<Technology>,
    by_key: HashMap<String, TechId>,
    /// Ids in ascending year then key order, which is the order a nation
    /// naturally works through the tree.
    chronological: Vec<TechId>,
}

impl TechTree {
    pub fn technologies(&self) -> &[Technology] {
        &self.technologies
    }

    pub fn len(&self) -> usize {
        self.technologies.len()
    }

    pub fn is_empty(&self) -> bool {
        self.technologies.is_empty()
    }

    pub fn get(&self, id: TechId) -> Option<&Technology> {
        self.technologies.get(id.index())
    }

    pub fn by_key(&self, key: &str) -> Option<TechId> {
        self.by_key.get(key).copied()
    }

    /// Every technology in ascending year order.
    pub fn chronological(&self) -> &[TechId] {
        &self.chronological
    }

    /// Every technology of an era, in chronological order.
    pub fn in_era(&self, era: Era) -> Vec<TechId> {
        self.chronological
            .iter()
            .copied()
            .filter(|id| self.technologies[id.index()].era() == era)
            .collect()
    }

    /// Loads the tree from an assets directory.
    pub fn load(assets: &Path) -> Result<Self> {
        Self::read(&assets.join(TECH_DIRECTORY).join(TECHNOLOGIES_FILE))
    }

    /// Reads a technologies file.
    pub fn read(path: &Path) -> Result<Self> {
        let text = read_to_string(path)?;
        let rows = parse_rows(&text, path, 7)?;

        if rows.len() > usize::from(u16::MAX) {
            return Err(TechError::TooManyTechnologies {
                path: path.to_owned(),
                count: rows.len(),
                limit: usize::from(u16::MAX),
            });
        }

        // Two passes: keys first, so a technology may name a prerequisite that
        // appears further down the file. The file is meant to be edited by
        // hand, and requiring a topological order would be a trap.
        let mut by_key: HashMap<String, TechId> = HashMap::with_capacity(rows.len());
        for (index, row) in rows.iter().enumerate() {
            let id = TechId(index as u16);
            if by_key.insert(row.fields[0].clone(), id).is_some() {
                return Err(TechError::DuplicateKey {
                    path: path.to_owned(),
                    key: row.fields[0].clone(),
                });
            }
        }

        let mut technologies = Vec::with_capacity(rows.len());
        for (index, row) in rows.iter().enumerate() {
            let key = &row.fields[0];
            let category = TechCategory::from_key(&row.fields[2]).ok_or_else(|| {
                TechError::Malformed {
                    path: path.to_owned(),
                    line: row.line,
                    problem: format!(
                        "`{}` is not a category; expected one of industry, military, society, science",
                        row.fields[2]
                    ),
                }
            })?;
            let year: i32 = row.fields[3].parse().map_err(|_| TechError::Malformed {
                path: path.to_owned(),
                line: row.line,
                problem: format!("`{}` is not a year", row.fields[3]),
            })?;
            let months: u32 = row.fields[4].parse().map_err(|_| TechError::Malformed {
                path: path.to_owned(),
                line: row.line,
                problem: format!("`{}` is not a number of months", row.fields[4]),
            })?;
            if months == 0 {
                return Err(TechError::Malformed {
                    path: path.to_owned(),
                    line: row.line,
                    problem: "a technology that takes no time to research is not a technology"
                        .to_owned(),
                });
            }

            let mut requires = Vec::new();
            for name in row.fields[5].split_whitespace() {
                let prerequisite =
                    *by_key
                        .get(name)
                        .ok_or_else(|| TechError::UnknownPrerequisite {
                            path: path.to_owned(),
                            key: key.clone(),
                            missing: name.to_owned(),
                        })?;
                requires.push(prerequisite);
            }

            technologies.push(Technology {
                id: TechId(index as u16),
                key: key.clone(),
                name: crate::i18n::data(
                    &format!("tech.{}.name", crate::i18n::slug(&key)),
                    &row.fields[1],
                ),
                category,
                year,
                months,
                requires,
                description: crate::i18n::data(
                    &format!("tech.{}.description", crate::i18n::slug(&key)),
                    &row.fields[6],
                ),
            });
        }

        // The invariant the whole seeding scheme rests on.
        for technology in &technologies {
            for &prerequisite in &technology.requires {
                let earlier = &technologies[prerequisite.index()];
                if earlier.year > technology.year {
                    return Err(TechError::PrerequisiteFromTheFuture {
                        path: path.to_owned(),
                        key: technology.key.clone(),
                        year: technology.year,
                        prerequisite: earlier.key.clone(),
                        prerequisite_year: earlier.year,
                    });
                }
            }
        }

        detect_cycles(&technologies, path)?;

        let mut chronological: Vec<TechId> = technologies.iter().map(|t| t.id).collect();
        chronological.sort_by(|a, b| {
            let (a, b) = (&technologies[a.index()], &technologies[b.index()]);
            a.year.cmp(&b.year).then_with(|| a.key.cmp(&b.key))
        });

        Ok(Self {
            technologies,
            by_key,
            chronological,
        })
    }

    /// Everything a nation at a given frontier year has already researched.
    ///
    /// Closed under prerequisites by construction, because the loader has
    /// already rejected any tree where a prerequisite is dated later than the
    /// technology needing it.
    pub fn researched_by(&self, frontier_year: i32) -> TechSet {
        let mut set = TechSet::with_capacity(self.technologies.len());
        for technology in &self.technologies {
            if technology.year <= frontier_year {
                set.insert(technology.id);
            }
        }
        set
    }

    /// Every technology in the tree, regardless of year.
    ///
    /// What a debug "give this nation everything" command wants — no scenario
    /// grants this by the normal path, since [`TechTree::researched_by`] is
    /// always bounded by a real year.
    pub fn all(&self) -> TechSet {
        self.technologies.iter().map(|t| t.id).collect()
    }

    /// Whether every prerequisite of a technology is in a set.
    pub fn prerequisites_met(&self, id: TechId, researched: &TechSet) -> bool {
        self.get(id).is_some_and(|technology| {
            technology
                .requires
                .iter()
                .all(|&prerequisite| researched.contains(prerequisite))
        })
    }

    /// Every technology a nation could begin researching now: not yet held, and
    /// with all prerequisites met.
    pub fn available(&self, researched: &TechSet) -> Vec<TechId> {
        self.chronological
            .iter()
            .copied()
            .filter(|&id| !researched.contains(id) && self.prerequisites_met(id, researched))
            .collect()
    }

    /// What a nation with no instructions would research next.
    ///
    /// The earliest available technology, ties broken by key. Deterministic on
    /// purpose: two runs of the same save must pick the same thing, or the
    /// campaign stops being reproducible.
    pub fn next_for(&self, researched: &TechSet) -> Option<TechId> {
        self.chronological
            .iter()
            .copied()
            .find(|&id| !researched.contains(id) && self.prerequisites_met(id, researched))
    }
}

/// Detects a cycle in the prerequisite graph by iterative depth-first search.
///
/// Iterative rather than recursive because the tree is loaded from a file a
/// player can edit, and a deep or malicious chain must produce an error rather
/// than a blown stack.
fn detect_cycles(technologies: &[Technology], path: &Path) -> Result<()> {
    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        Unvisited,
        InProgress,
        Done,
    }

    let mut marks = vec![Mark::Unvisited; technologies.len()];
    for start in 0..technologies.len() {
        if marks[start] != Mark::Unvisited {
            continue;
        }
        // Each frame is a node and how many of its prerequisites we have taken.
        let mut stack: Vec<(usize, usize)> = vec![(start, 0)];
        marks[start] = Mark::InProgress;

        while let Some(&mut (node, ref mut next)) = stack.last_mut() {
            if let Some(&prerequisite) = technologies[node].requires.get(*next) {
                *next += 1;
                match marks[prerequisite.index()] {
                    Mark::Done => {}
                    Mark::InProgress => {
                        return Err(TechError::Cycle {
                            path: path.to_owned(),
                            key: technologies[prerequisite.index()].key.clone(),
                        });
                    }
                    Mark::Unvisited => {
                        marks[prerequisite.index()] = Mark::InProgress;
                        stack.push((prerequisite.index(), 0));
                    }
                }
            } else {
                marks[node] = Mark::Done;
                stack.pop();
            }
        }
    }
    Ok(())
}

/// Where each nation starts on the tree, per scenario.
#[derive(Debug, Clone, Default)]
pub struct StartingLevels {
    /// Frontier year per country code, per scenario start year.
    by_year: HashMap<i32, HashMap<String, i32>>,
    /// The `*` row for each scenario start year.
    defaults: HashMap<i32, i32>,
}

impl StartingLevels {
    /// The scenario years this file has a column for.
    pub fn years(&self) -> Vec<i32> {
        let mut years: Vec<i32> = self.by_year.keys().copied().collect();
        years.sort_unstable();
        years
    }

    pub fn is_empty(&self) -> bool {
        self.by_year.is_empty()
    }

    /// The frontier year a nation commands at a scenario's start.
    ///
    /// Falls back to the file's `*` row, and then to the scenario's own year —
    /// a nation nobody has an opinion about starts at the frontier, which is
    /// wrong for most nations but is at least a visible kind of wrong rather
    /// than a silently empty one.
    pub fn frontier(&self, scenario_year: i32, country: &str) -> i32 {
        let Some(column) = self.by_year.get(&scenario_year) else {
            return scenario_year;
        };
        column
            .get(country)
            .copied()
            .or_else(|| self.defaults.get(&scenario_year).copied())
            .unwrap_or(scenario_year)
    }

    pub fn load(assets: &Path) -> Result<Self> {
        Self::read(&assets.join(TECH_DIRECTORY).join(TECH_LEVELS_FILE))
    }

    pub fn read(path: &Path) -> Result<Self> {
        let text = read_to_string(path)?;
        let mut lines = data_lines(&text);

        let (header_line, header) = lines.next().ok_or_else(|| TechError::MissingColumn {
            path: path.to_owned(),
            column: "country".to_owned(),
        })?;
        let header: Vec<&str> = header.split(',').map(str::trim).collect();
        if header.first() != Some(&"country") {
            return Err(TechError::MissingColumn {
                path: path.to_owned(),
                column: "country".to_owned(),
            });
        }

        // Every `tech_<year>` column is a scenario this file has an opinion on.
        let mut columns: Vec<(i32, usize)> = Vec::new();
        for (index, name) in header.iter().enumerate() {
            let Some(year) = name.strip_prefix(LEVEL_COLUMN_PREFIX) else {
                continue;
            };
            let year: i32 = year.parse().map_err(|_| TechError::Malformed {
                path: path.to_owned(),
                line: header_line,
                problem: format!("`{name}` does not name a scenario year"),
            })?;
            columns.push((year, index));
        }
        if columns.is_empty() {
            return Err(TechError::MissingColumn {
                path: path.to_owned(),
                column: "tech_<year>".to_owned(),
            });
        }

        let mut by_year: HashMap<i32, HashMap<String, i32>> = HashMap::new();
        let mut defaults = HashMap::new();
        for (line, text) in lines {
            let fields: Vec<&str> = text.split(',').map(str::trim).collect();
            let country = fields.first().copied().unwrap_or_default();
            if country.is_empty() {
                continue;
            }
            for &(year, index) in &columns {
                let value = fields.get(index).copied().unwrap_or_default();
                if value.is_empty() {
                    continue;
                }
                let frontier: i32 = value.parse().map_err(|_| TechError::Malformed {
                    path: path.to_owned(),
                    line,
                    problem: format!("`{value}` is not a year"),
                })?;
                if country == DEFAULT_COUNTRY {
                    defaults.insert(year, frontier);
                } else {
                    by_year
                        .entry(year)
                        .or_default()
                        .insert(country.to_owned(), frontier);
                }
            }
        }

        // A column with only a `*` row still counts as a column the file covers.
        for &(year, _) in &columns {
            by_year.entry(year).or_default();
        }

        Ok(Self { by_year, defaults })
    }
}

/// The set of technologies one nation has researched.
///
/// A bitset rather than a list because "does this nation have X" is a question
/// the simulation will ask constantly once technologies have effects, and
/// because two hundred nations each holding a few hundred keys as strings would
/// dominate a save file. Serialised as hex so a save stays a text file that
/// `diff` can work on, even though a human cannot read a bit off it.
#[derive(Debug, Clone, Default)]
pub struct TechSet {
    words: Vec<u64>,
}

/// Equality is by membership, not by representation.
///
/// The backing vector grows as ids are inserted, so a set built with capacity
/// reserved and a set grown one insertion at a time can hold exactly the same
/// technologies with different numbers of trailing zero words. Deriving
/// equality would call those two sets different, which would make a save that
/// round-tripped correctly compare unequal to the state it came from.
impl PartialEq for TechSet {
    fn eq(&self, other: &Self) -> bool {
        let common = self.words.len().min(other.words.len());
        self.words[..common] == other.words[..common]
            && self.words[common..].iter().all(|&w| w == 0)
            && other.words[common..].iter().all(|&w| w == 0)
    }
}

impl Eq for TechSet {}

impl std::hash::Hash for TechSet {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        // Hash only the significant prefix, so equal sets hash equally.
        let significant = self
            .words
            .iter()
            .rposition(|&w| w != 0)
            .map_or(0, |last| last + 1);
        self.words[..significant].hash(state);
    }
}

impl TechSet {
    const BITS: usize = 64;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_capacity(technologies: usize) -> Self {
        Self {
            words: vec![0; technologies.div_ceil(Self::BITS)],
        }
    }

    pub fn contains(&self, id: TechId) -> bool {
        let (word, bit) = (id.index() / Self::BITS, id.index() % Self::BITS);
        self.words.get(word).is_some_and(|w| w & (1 << bit) != 0)
    }

    pub fn insert(&mut self, id: TechId) -> bool {
        let (word, bit) = (id.index() / Self::BITS, id.index() % Self::BITS);
        if word >= self.words.len() {
            self.words.resize(word + 1, 0);
        }
        let had = self.words[word] & (1 << bit) != 0;
        self.words[word] |= 1 << bit;
        !had
    }

    pub fn remove(&mut self, id: TechId) -> bool {
        let (word, bit) = (id.index() / Self::BITS, id.index() % Self::BITS);
        match self.words.get_mut(word) {
            Some(w) => {
                let had = *w & (1 << bit) != 0;
                *w &= !(1 << bit);
                had
            }
            None => false,
        }
    }

    /// How many technologies are held.
    pub fn len(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.words.iter().all(|&w| w == 0)
    }

    /// Every technology held, in ascending id order.
    pub fn iter(&self) -> impl Iterator<Item = TechId> + '_ {
        self.words.iter().enumerate().flat_map(|(word, &bits)| {
            (0..Self::BITS)
                .filter(move |bit| bits & (1 << bit) != 0)
                .map(move |bit| TechId((word * Self::BITS + bit) as u16))
        })
    }
}

impl FromIterator<TechId> for TechSet {
    fn from_iter<I: IntoIterator<Item = TechId>>(ids: I) -> Self {
        let mut set = Self::new();
        for id in ids {
            set.insert(id);
        }
        set
    }
}

impl Serialize for TechSet {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        // Trailing empty words carry no information and would make two equal
        // sets serialise differently depending on how they were built.
        let significant = self
            .words
            .iter()
            .rposition(|&w| w != 0)
            .map_or(0, |last| last + 1);
        let mut text = String::with_capacity(significant * 16);
        for word in &self.words[..significant] {
            text.push_str(&format!("{word:016x}"));
        }
        serializer.serialize_str(&text)
    }
}

impl<'de> Deserialize<'de> for TechSet {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        if text.len() % 16 != 0 {
            return Err(serde::de::Error::custom(
                "a technology set is a whole number of 16-digit hex words",
            ));
        }
        let mut words = Vec::with_capacity(text.len() / 16);
        for chunk in text.as_bytes().chunks(16) {
            let chunk = std::str::from_utf8(chunk).map_err(serde::de::Error::custom)?;
            words.push(u64::from_str_radix(chunk, 16).map_err(serde::de::Error::custom)?);
        }
        Ok(Self { words })
    }
}

/// A technology being researched, and how far along it is.
///
/// The number of days needed is copied in when research starts rather than
/// looked up from the tree on every tick. That keeps [`crate::GameState`]'s
/// day tick free of the tree, and it means a save records what the campaign was
/// actually costed at even if the tree is edited afterwards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Research {
    pub tech: TechId,
    pub days_done: u32,
    pub days_required: u32,
}

impl Research {
    pub fn new(technology: &Technology) -> Self {
        Self {
            tech: technology.id,
            days_done: 0,
            days_required: technology.research_days().max(1),
        }
    }

    pub fn is_complete(&self) -> bool {
        self.days_done >= self.days_required
    }

    /// Fraction complete, in `0.0..=1.0`.
    pub fn fraction(&self) -> f32 {
        if self.days_required == 0 {
            return 1.0;
        }
        (self.days_done as f32 / self.days_required as f32).clamp(0.0, 1.0)
    }

    pub fn days_remaining(&self) -> u32 {
        self.days_required.saturating_sub(self.days_done)
    }
}

// --- File plumbing -----------------------------------------------------------

fn read_to_string(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).map_err(|source| TechError::Io {
        path: path.to_owned(),
        source,
    })
}

/// Numbered lines with comments and blank lines dropped.
fn data_lines(text: &str) -> impl Iterator<Item = (u64, &str)> {
    text.lines()
        .enumerate()
        .map(|(index, line)| (index as u64 + 1, line.trim()))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with('#'))
}

struct Row {
    line: u64,
    fields: Vec<String>,
}

/// Splits a comma-separated file into rows of a fixed width.
///
/// Hand-rolled rather than pulled from a CSV crate because `moc-core` is the
/// one crate with no dependency on the content pipeline, and because the tech
/// files are deliberately plain: no quoting, no embedded commas. A description
/// wanting a comma should use a dash, which reads better in a tooltip anyway.
fn parse_rows(text: &str, path: &Path, width: usize) -> Result<Vec<Row>> {
    let mut lines = data_lines(text);
    let (header_line, header) = lines.next().ok_or_else(|| TechError::MissingColumn {
        path: path.to_owned(),
        column: "key".to_owned(),
    })?;
    let header_width = header.split(',').count();
    if header_width != width {
        return Err(TechError::Malformed {
            path: path.to_owned(),
            line: header_line,
            problem: format!("expected {width} columns, found {header_width}"),
        });
    }

    let mut rows = Vec::new();
    for (line, text) in lines {
        let fields: Vec<String> = text.split(',').map(|f| f.trim().to_owned()).collect();
        if fields.len() != width {
            return Err(TechError::Malformed {
                path: path.to_owned(),
                line,
                problem: format!(
                    "expected {width} columns, found {}. Commas are field separators here; \
                     a description needing one should use a dash",
                    fields.len()
                ),
            });
        }
        if fields[0].is_empty() {
            return Err(TechError::Malformed {
                path: path.to_owned(),
                line,
                problem: "the key column is empty".to_owned(),
            });
        }
        rows.push(Row { line, fields });
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "moc-tech-{label}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn write(directory: &Path, name: &str, contents: &str) -> PathBuf {
        let path = directory.join(name);
        std::fs::write(&path, contents).unwrap();
        path
    }

    const SAMPLE: &str = "\
key,name,category,year,months,requires,description
steam,Steam Engine,industry,1800,6,,The prime mover.
rail,Railways,industry,1836,6,steam,Steam that moves itself.
rifle,Rifling,military,1840,12,steam,A spun bullet flies true.
";

    #[test]
    fn a_tree_loads_with_prerequisites_resolved() {
        let directory = temp_dir("load");
        let path = write(&directory, "technologies.csv", SAMPLE);
        let tree = TechTree::read(&path).unwrap();

        assert_eq!(tree.len(), 3);
        let rail = tree.by_key("rail").unwrap();
        let steam = tree.by_key("steam").unwrap();
        assert_eq!(tree.get(rail).unwrap().requires, vec![steam]);
        assert_eq!(tree.get(rail).unwrap().era(), Era::IndustrialDawn);
        assert_eq!(tree.get(steam).unwrap().era(), Era::Foundations);
        // Six months at a thirty-day month.
        assert_eq!(tree.get(rail).unwrap().research_days(), 180);
        assert_eq!(
            tree.get(tree.by_key("rifle").unwrap())
                .unwrap()
                .research_days(),
            360
        );

        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_prerequisite_may_appear_later_in_the_file() {
        // The file is hand-edited, so requiring a topological order would be a
        // trap that only bites when someone inserts a row in the obvious place.
        let directory = temp_dir("forward");
        let path = write(
            &directory,
            "technologies.csv",
            "key,name,category,year,months,requires,description\n\
             rail,Railways,industry,1836,6,steam,Later in the file.\n\
             steam,Steam Engine,industry,1800,6,,Earlier in history.\n",
        );
        let tree = TechTree::read(&path).unwrap();
        let steam = tree.by_key("steam").unwrap();
        assert_eq!(
            tree.get(tree.by_key("rail").unwrap()).unwrap().requires,
            vec![steam]
        );
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_prerequisite_dated_after_its_dependent_is_rejected() {
        // The invariant the whole seeding scheme rests on: without it, starting
        // in 1850 would grant `rail` while withholding `steam`.
        let directory = temp_dir("future");
        let path = write(
            &directory,
            "technologies.csv",
            "key,name,category,year,months,requires,description\n\
             rail,Railways,industry,1836,6,steam,Needs a later technology.\n\
             steam,Steam Engine,industry,1900,6,,From the future.\n",
        );
        let error = TechTree::read(&path).unwrap_err();
        assert!(
            matches!(error, TechError::PrerequisiteFromTheFuture { .. }),
            "got {error}"
        );
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn an_unknown_prerequisite_names_both_ends() {
        let directory = temp_dir("dangling");
        let path = write(
            &directory,
            "technologies.csv",
            "key,name,category,year,months,requires,description\n\
             rail,Railways,industry,1836,6,steam,Nothing defines steam.\n",
        );
        let message = TechTree::read(&path).unwrap_err().to_string();
        assert!(message.contains("rail"), "got `{message}`");
        assert!(message.contains("steam"), "got `{message}`");
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_cycle_is_reported_rather_than_hanging() {
        let directory = temp_dir("cycle");
        let path = write(
            &directory,
            "technologies.csv",
            "key,name,category,year,months,requires,description\n\
             a,A,industry,1900,6,b,Needs B.\n\
             b,B,industry,1900,6,a,Needs A.\n",
        );
        let error = TechTree::read(&path).unwrap_err();
        assert!(matches!(error, TechError::Cycle { .. }), "got {error}");
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_row_with_the_wrong_column_count_names_the_line() {
        let directory = temp_dir("width");
        let path = write(
            &directory,
            "technologies.csv",
            "key,name,category,year,months,requires,description\n\
             steam,Steam Engine,industry,1800,6,,A description, with a comma.\n",
        );
        let message = TechTree::read(&path).unwrap_err().to_string();
        assert!(message.contains("line 2"), "got `{message}`");
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn all_holds_the_entire_tree_regardless_of_year() {
        let directory = temp_dir("all");
        let path = write(&directory, "technologies.csv", SAMPLE);
        let tree = TechTree::read(&path).unwrap();

        let everything = tree.all();
        assert_eq!(everything.len(), tree.len());
        for technology in tree.technologies() {
            assert!(everything.contains(technology.id));
        }
        // Unlike `researched_by`, nothing about the year matters — even a
        // technology dated after every scenario's start is included.
        assert_eq!(everything, tree.researched_by(i32::MAX));

        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn seeding_by_year_gives_a_set_closed_under_prerequisites() {
        let directory = temp_dir("seed");
        let path = write(&directory, "technologies.csv", SAMPLE);
        let tree = TechTree::read(&path).unwrap();

        let early = tree.researched_by(1820);
        assert!(early.contains(tree.by_key("steam").unwrap()));
        assert!(!early.contains(tree.by_key("rail").unwrap()));

        let late = tree.researched_by(1836);
        assert!(late.contains(tree.by_key("rail").unwrap()));
        // The point of the invariant: nothing is ever granted without its base.
        for technology in tree.technologies() {
            if late.contains(technology.id) {
                for &prerequisite in &technology.requires {
                    assert!(
                        late.contains(prerequisite),
                        "{} was granted without {}",
                        technology.key,
                        tree.get(prerequisite).unwrap().key
                    );
                }
            }
        }
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn availability_follows_prerequisites_and_not_dates() {
        // A nation that has steam can research rifling in 1836, even though
        // rifling is dated 1840. Prerequisites gate research; years do not.
        let directory = temp_dir("available");
        let path = write(&directory, "technologies.csv", SAMPLE);
        let tree = TechTree::read(&path).unwrap();

        let researched = tree.researched_by(1800);
        let available = tree.available(&researched);
        assert!(available.contains(&tree.by_key("rifle").unwrap()));
        assert!(available.contains(&tree.by_key("rail").unwrap()));
        assert!(!available.contains(&tree.by_key("steam").unwrap()));

        // With nothing at all, only the roots are open.
        let nothing = TechSet::new();
        assert_eq!(
            tree.available(&nothing),
            vec![tree.by_key("steam").unwrap()]
        );
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn the_next_technology_is_the_earliest_available_and_is_deterministic() {
        let directory = temp_dir("next");
        let path = write(&directory, "technologies.csv", SAMPLE);
        let tree = TechTree::read(&path).unwrap();

        let researched = tree.researched_by(1800);
        assert_eq!(
            tree.next_for(&researched),
            Some(tree.by_key("rail").unwrap())
        );
        // Same input, same answer, every time.
        for _ in 0..8 {
            assert_eq!(
                tree.next_for(&researched),
                Some(tree.by_key("rail").unwrap())
            );
        }

        let everything = tree.researched_by(3000);
        assert_eq!(tree.next_for(&everything), None);
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn tech_sets_round_trip_through_serde() {
        let mut set = TechSet::new();
        for id in [0u16, 1, 63, 64, 65, 200] {
            set.insert(TechId(id));
        }
        assert_eq!(set.len(), 6);

        let json = serde_json::to_string(&set).unwrap();
        let restored: TechSet = serde_json::from_str(&json).unwrap();
        assert_eq!(restored, set);
        assert_eq!(
            restored.iter().collect::<Vec<_>>(),
            [0u16, 1, 63, 64, 65, 200].map(TechId).to_vec()
        );
    }

    #[test]
    fn tech_sets_that_hold_the_same_ids_serialise_identically() {
        // One built with capacity and one grown by insertion must not differ,
        // or two identical campaigns would produce different save files.
        let mut roomy = TechSet::with_capacity(500);
        let mut grown = TechSet::new();
        for id in [3u16, 70] {
            roomy.insert(TechId(id));
            grown.insert(TechId(id));
        }
        assert_eq!(roomy, grown);
        assert_eq!(
            serde_json::to_string(&roomy).unwrap(),
            serde_json::to_string(&grown).unwrap()
        );

        // And equal sets must hash equally, or one in a map would not find the
        // other.
        use std::hash::{BuildHasher, RandomState};
        let hasher = RandomState::new();
        assert_eq!(hasher.hash_one(&roomy), hasher.hash_one(&grown));
    }

    #[test]
    fn an_empty_set_reports_nothing_held() {
        let set = TechSet::new();
        assert!(set.is_empty());
        assert_eq!(set.len(), 0);
        assert!(!set.contains(TechId(0)));
        assert_eq!(set.iter().count(), 0);
        assert_eq!(serde_json::to_string(&set).unwrap(), "\"\"");
    }

    #[test]
    fn removing_and_reinserting_behaves() {
        let mut set = TechSet::new();
        assert!(set.insert(TechId(9)));
        assert!(
            !set.insert(TechId(9)),
            "inserting twice should report no change"
        );
        assert!(set.remove(TechId(9)));
        assert!(!set.remove(TechId(9)));
        assert!(!set.contains(TechId(9)));
        // Removing an id past the end is not an error.
        assert!(!set.remove(TechId(9999)));
    }

    #[test]
    fn eras_partition_the_years_without_a_gap() {
        // Every year from the tree's first to well past its last must land in
        // exactly one era, and consecutive eras must abut.
        for year in 1600..2100 {
            let era = Era::of_year(year);
            let (first, last) = era.years();
            if era != Era::Foundations && era != Era::NearFuture {
                assert!(
                    (first..=last).contains(&year),
                    "{year} maps to {} which claims {first}-{last}",
                    era.name()
                );
            }
        }
        assert_eq!(Era::of_year(1835), Era::Foundations);
        assert_eq!(Era::of_year(1836), Era::IndustrialDawn);
        assert_eq!(Era::of_year(2015), Era::DigitalAge);
        assert_eq!(Era::of_year(2016), Era::NearFuture);
    }

    const LEVELS: &str = "\
country,tech_1836,tech_2016
GBR,1836,2015
SOM,1710,1955
*,1760,1995
";

    #[test]
    fn starting_levels_read_per_scenario_with_a_default() {
        let directory = temp_dir("levels");
        let path = write(&directory, "tech_levels.csv", LEVELS);
        let levels = StartingLevels::read(&path).unwrap();

        assert_eq!(levels.years(), vec![1836, 2016]);
        assert_eq!(levels.frontier(1836, "GBR"), 1836);
        assert_eq!(levels.frontier(2016, "GBR"), 2015);
        assert_eq!(levels.frontier(2016, "SOM"), 1955);
        // Unlisted falls back to the `*` row.
        assert_eq!(levels.frontier(2016, "ZZZ"), 1995);
        assert_eq!(levels.frontier(1836, "ZZZ"), 1760);
        // A scenario the file says nothing about starts at the frontier.
        assert_eq!(levels.frontier(1900, "GBR"), 1900);

        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn research_counts_down_and_reports_progress() {
        let directory = temp_dir("research");
        let path = write(&directory, "technologies.csv", SAMPLE);
        let tree = TechTree::read(&path).unwrap();

        let mut research = Research::new(tree.get(tree.by_key("rail").unwrap()).unwrap());
        assert_eq!(research.days_required, 180);
        assert_eq!(research.fraction(), 0.0);
        assert!(!research.is_complete());

        research.days_done = 90;
        assert!((research.fraction() - 0.5).abs() < 1e-6);
        assert_eq!(research.days_remaining(), 90);

        research.days_done = 180;
        assert!(research.is_complete());
        assert_eq!(research.days_remaining(), 0);
        assert_eq!(research.fraction(), 1.0);

        std::fs::remove_dir_all(&directory).unwrap();
    }
}
