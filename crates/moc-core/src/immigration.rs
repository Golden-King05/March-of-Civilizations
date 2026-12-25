//! People moving between countries.
//!
//! Inside a country people move for work and for school (see [`crate::migration`]). Between countries
//! they move for the same reasons and one more: they go where their own people already are. This module
//! decides how many leave each country, which countries they go to, and which provinces they settle in.
//! It is a pure function of what it is given; the game state does the moving.
//!
//! **How many.** Each country starts at its real net migration in 2016 (`demography_countries.csv`), plus a
//! little traffic both ways everywhere, and the two are made to balance across the world, because everyone
//! who leaves one country arrives in another. After that a country whose jobless share has risen since the
//! start loses more people and draws fewer, and one whose share has fallen, the other way about.
//!
//! **Which country.** A table from every country to every other, made to add up to those totals with
//! [iterative proportional fitting](plan). A destination counts for the people in it, and for a good many
//! more for each of its people who are kin to the leavers or speak what they speak, and for much more
//! again if it shares a border.
//!
//! **Which province.** Inside the country chosen a province counts for as many people as live in it, plus
//! more for every kin person and every speaker of the leavers' language, plus a share of the same for its
//! neighbours. So where a people has settled draws more of that people, and the provinces next to it,
//! and anywhere else in the country gets some too.
//!
//! "Kin" is a culture and its diaspora: the Russians of Russia are `russian` and those of New York are
//! `russian_american`, one people at home and abroad (`assets/culture/diaspora.csv`).
//!
//! STAND-IN(migrant-speech): the people who arrive speak what their people speak at home, and what
//! they pass on to children is not told apart from the culture of those already there: a province's
//! peoples change by who settles and nobody takes up another's culture, or marries into it.
//!
//! STAND-IN(migrant-profile): who leaves is chosen by age only (`immigration.csv`), the same in every
//! country; the schooling of those who go is the schooling of the people they leave, and they arrive with
//! no homestead. Real migrants are more schooled than those they leave, or less, depending on where.
//!
//! STAND-IN(migration-reasons): how many leave and where they go follow the real net migration of 2016,
//! which stands for all the reasons the game does not have, and from there the country's jobless share and
//! what its earners are paid, against the start. The gap between one country's pay and another's, war,
//! famine, visas and borders that close are not in it, so nobody is a refugee and no wall holds.
//!
//! STAND-IN(net-migration-data): the 2016 net figure is the United Nations' for 2013-17, a five-year mean,
//! and countries too small to have one are zero. Where ownership has changed since the start it is still
//! the figure for the country that was named then.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use crate::country::CountryTag;
use crate::economy::{EconomyError, csv_reader, field};
use crate::vitals::BANDS;

pub const IMMIGRATION_FILE: &str = "immigration.csv";
pub const DIASPORA_FILE: &str = "diaspora.csv";

/// How the weeks of migration are worked out: `immigration.csv`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// The share of a country's people who go, and who come, in a year, whatever its net figure.
    pub gross_rate: f64,
    /// How much more a country counts as a destination from one it borders (a multiple added on).
    pub border_pull: f64,
    /// In choosing a country: how many people each kin person counts for.
    pub country_kin_pull: f64,
    /// In choosing a country: how many people each other speaker of the leavers' language counts for.
    pub country_language_pull: f64,
    /// In choosing a province: how many people each kin person counts for.
    pub province_kin_pull: f64,
    /// In choosing a province: how many people each other speaker of the leavers' language counts for.
    pub province_language_pull: f64,
    /// The share of its neighbours' pull a province also gets.
    pub adjacent_pull: f64,
    /// How strongly a country's jobless share, against what it started at, moves departures and arrivals,
    /// as a power.
    pub jobs_response: f64,
    /// How strongly pay, against what it was, moves departures and arrivals.
    pub wage_response: f64,
    /// The most of a province's jobless people without a homestead who may leave in a week.
    pub jobless_leave: f64,
    /// The most of its people with jobs who may leave in a week.
    pub employed_leave: f64,
    /// How likely each age band is to leave, against the people of the province in general.
    pub leaving: [f64; BANDS],
}

impl Settings {
    /// Reads `immigration.csv` from the economy folder, if it is there.
    pub fn load(directory: &Path) -> Result<Option<Settings>, EconomyError> {
        let path = directory.join(IMMIGRATION_FILE);
        if !path.exists() {
            return Ok(None);
        }
        let mut values: HashMap<String, f64> = HashMap::new();
        let mut reader = csv_reader(&path)?;
        for (index, record) in reader.records().enumerate() {
            let line = index as u64 + 2;
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.clone(),
                source,
            })?;
            let key = field(&record, 0);
            if key.is_empty() {
                continue;
            }
            let value = field(&record, 1)
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite() && *value >= 0.0)
                .ok_or_else(|| malformed(&path, line, "a setting is a number, zero or more"))?;
            values.insert(key.to_owned(), value);
        }
        let need = |key: &str| {
            values
                .get(key)
                .copied()
                .ok_or_else(|| malformed(&path, 0, &format!("`{key}` is needed")))
        };
        let mut leaving = [0.0; BANDS];
        for (band, slot) in leaving.iter_mut().enumerate() {
            *slot = need(&format!("leaving_age_{:02}", band * 5))?;
        }
        Ok(Some(Settings {
            gross_rate: need("gross_rate")?,
            border_pull: need("border_pull")?,
            country_kin_pull: need("country_kin_pull")?,
            country_language_pull: need("country_language_pull")?,
            province_kin_pull: need("province_kin_pull")?,
            province_language_pull: need("province_language_pull")?,
            adjacent_pull: need("adjacent_pull")?,
            jobs_response: need("jobs_response")?,
            wage_response: need("wage_response")?,
            jobless_leave: need("jobless_leave")?,
            employed_leave: need("employed_leave")?,
            leaving,
        }))
    }
}

fn malformed(path: &Path, line: u64, problem: &str) -> EconomyError {
    EconomyError::Malformed {
        path: path.to_owned(),
        line,
        problem: problem.to_owned(),
    }
}

/// Which peoples are one people at home and abroad: a diaspora's key against the key of its origin.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Diaspora {
    origin: HashMap<String, String>,
}

impl Diaspora {
    /// Reads `diaspora.csv` from the culture folder. A missing file is no diaspora.
    pub fn load(culture_directory: &Path) -> Result<Diaspora, EconomyError> {
        let path = culture_directory.join(DIASPORA_FILE);
        let mut origin = HashMap::new();
        if !path.exists() {
            return Ok(Diaspora { origin });
        }
        let mut reader = csv_reader(&path)?;
        for record in reader.records() {
            let record = record.map_err(|source| EconomyError::Csv {
                path: path.clone(),
                source,
            })?;
            let (diaspora, home) = (field(&record, 0), field(&record, 1));
            if !diaspora.is_empty() && !home.is_empty() {
                origin.insert(diaspora.to_owned(), home.to_owned());
            }
        }
        Ok(Diaspora { origin })
    }

    /// A diaspora from pairs of (diaspora, origin), for tests.
    pub fn from_pairs(pairs: &[(&str, &str)]) -> Diaspora {
        Diaspora {
            origin: pairs
                .iter()
                .map(|(diaspora, home)| ((*diaspora).to_owned(), (*home).to_owned()))
                .collect(),
        }
    }

    /// Every pair of (diaspora, origin), in no particular order.
    pub fn pairs(&self) -> impl Iterator<Item = (&str, &str)> {
        self.origin
            .iter()
            .map(|(diaspora, origin)| (diaspora.as_str(), origin.as_str()))
    }

    /// The people a culture is at home: itself, unless it is a diaspora.
    pub fn root<'a>(&'a self, culture: &'a str) -> &'a str {
        self.origin.get(culture).map_or(culture, String::as_str)
    }
}

/// What the map holds that migration needs: the peoples and languages of every province, which
/// provinces touch, and what each country's own people are.
///
/// Built from the map when a game begins or is loaded. The peoples in it then change as migrants arrive
/// (see [`MigrationMap::add_people`]), and the provinces that have changed are the ones the game state
/// saves.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MigrationMap {
    /// The provinces beside each province, by index.
    neighbours: Vec<Vec<u32>>,
    /// The keys of every people, and their ids; the root of each is the people it is at home.
    cultures: Vec<String>,
    culture_ids: HashMap<String, u16>,
    root: Vec<u16>,
    /// Peoples that stand for nobody in particular, and are nobody's kin.
    placeholder: Vec<bool>,
    /// What each people speaks at home, as (language, share).
    culture_speech: Vec<Vec<(u16, f32)>>,
    /// The keys of every language, and their ids.
    languages: Vec<String>,
    language_ids: HashMap<String, u16>,
    /// Each province's peoples as (people, share), and its languages as (language, share).
    mix: Vec<Vec<(u16, f32)>>,
    speech: Vec<Vec<(u16, f32)>>,
    /// Each country's own people at the start, as (root people, share) and (language, share), for the
    /// country-to-country table.
    homes: BTreeMap<CountryTag, Home>,
    /// Pairs of countries that share a border.
    borders: BTreeSet<(CountryTag, CountryTag)>,
    /// How much of each country's people is kin to each other's, and speaks what they speak: indexed by
    /// the countries' place in `homes`, rows the leavers.
    kinship: Vec<(f32, f32)>,
    /// The provinces whose peoples have changed since the game state last took them.
    changed: BTreeSet<u32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Home {
    kin: Vec<(u16, f32)>,
    speech: Vec<(u16, f32)>,
}

/// How many of `people` belong to each people, where the peoples are shared out as in `mix`.
fn heads_of(mix: &[(u16, f32)], people: f64, heads: &mut Vec<(u16, f64)>) {
    heads.clear();
    heads.extend(
        mix.iter()
            .map(|&(id, share)| (id, f64::from(share) * people))
            .filter(|&(_, heads)| heads > 0.0),
    );
}

/// Room to add up a province's peoples and languages in, kept from one move to the next: there are well over a
/// hundred thousand moves in a week.
#[derive(Default)]
struct Scratch {
    mix: Vec<(u16, f64)>,
    speech: Vec<(u16, f64)>,
}

/// Adds the peoples `heads` to a province of `before` people, whose peoples are `mix` and languages `speech`,
/// each as (id, share) in id order.
fn settle(
    mix: &mut Vec<(u16, f32)>,
    speech: &mut Vec<(u16, f32)>,
    culture_speech: &[Vec<(u16, f32)>],
    before: f64,
    heads: &[(u16, f64)],
    scratch: &mut Scratch,
) {
    let total = before + heads.iter().map(|&(_, count)| count).sum::<f64>();
    let weigh = |shares: &[(u16, f32)], table: &mut Vec<(u16, f64)>| {
        table.clear();
        for &(id, share) in shares {
            let weight = f64::from(share) * before;
            match table.binary_search_by_key(&id, |&(at, _)| at) {
                Ok(found) => table[found].1 = weight,
                Err(place) => table.insert(place, (id, weight)),
            }
        }
    };
    let add = |table: &mut Vec<(u16, f64)>, id: u16, weight: f64| match table
        .binary_search_by_key(&id, |&(at, _)| at)
    {
        Ok(found) => table[found].1 += weight,
        Err(place) => table.insert(place, (id, weight)),
    };
    weigh(mix, &mut scratch.mix);
    weigh(speech, &mut scratch.speech);
    for &(id, count) in heads {
        add(&mut scratch.mix, id, count);
        for &(language, share) in &culture_speech[id as usize] {
            add(&mut scratch.speech, language, count * f64::from(share));
        }
    }
    let normal = |shares: &mut Vec<(u16, f32)>, table: &[(u16, f64)]| {
        shares.clear();
        shares.extend(
            table
                .iter()
                .map(|&(id, weight)| (id, (weight / total) as f32))
                .filter(|&(_, share)| share > 1e-6),
        );
    };
    normal(mix, &scratch.mix);
    normal(speech, &scratch.speech);
}

/// A province's peoples and languages, each as (id, share).
struct Peoples {
    mix: Vec<(u16, f32)>,
    speech: Vec<(u16, f32)>,
}

/// The provinces [`Moves`] changed, to be put back into the map.
pub struct Settled(BTreeMap<u32, Peoples>);

/// People moving about one country's provinces. Only the provinces people have come to are copied; the rest are
/// read from the map.
pub struct Moves<'a> {
    map: &'a MigrationMap,
    settled: BTreeMap<u32, Peoples>,
    heads: Vec<(u16, f64)>,
    scratch: Scratch,
}

impl Moves<'_> {
    /// `people` of the peoples of `from` go to `to`, which holds `before` people: what
    /// [`MigrationMap::take_mix`] and [`MigrationMap::add_people`] do on the map itself.
    pub fn send(&mut self, from: u32, people: f64, to: u32, before: f64) {
        let mix = self
            .settled
            .get(&from)
            .map_or_else(|| self.map.mix_ids(from), |peoples| peoples.mix.as_slice());
        heads_of(mix, people, &mut self.heads);
        let coming: f64 = self.heads.iter().map(|&(_, count)| count).sum();
        let at = to as usize;
        if coming <= 0.0 || at >= self.map.mix.len() {
            return;
        }
        let there = self.settled.entry(to).or_insert_with(|| Peoples {
            mix: self.map.mix[at].clone(),
            speech: self.map.speech[at].clone(),
        });
        settle(
            &mut there.mix,
            &mut there.speech,
            &self.map.culture_speech,
            before,
            &self.heads,
            &mut self.scratch,
        );
    }

    pub fn into_settled(self) -> Settled {
        Settled(self.settled)
    }
}

/// The people who leave one country, as tables to read a province against.
#[derive(Debug, Clone, PartialEq)]
pub struct Leavers {
    /// Indexed by root people.
    kin: Vec<f32>,
    /// Indexed by language.
    speech: Vec<f32>,
}

/// The raw material of a [`MigrationMap`]: one entry per province, by index.
#[derive(Debug, Clone, Default)]
pub struct MapInput {
    /// The land provinces beside each province.
    pub neighbours: Vec<Vec<u32>>,
    /// Each province's cultures as (key, share of the province).
    pub cultures: Vec<Vec<(String, f32)>>,
    /// Each province's languages as (key, share of the province).
    pub languages: Vec<Vec<(String, f32)>>,
    /// What each people speaks at home: (culture key, languages as (key, share)). Where a people
    /// arrives from elsewhere it speaks this.
    pub culture_speech: Vec<(String, Vec<(String, f32)>)>,
}

fn intern(keys: &mut Vec<String>, ids: &mut HashMap<String, u16>, key: &str) -> u16 {
    if let Some(&id) = ids.get(key) {
        return id;
    }
    let id = keys.len() as u16;
    keys.push(key.to_owned());
    ids.insert(key.to_owned(), id);
    id
}

impl MigrationMap {
    /// Builds the map. `owners` and `people` are by province index: who holds it now, and how many live
    /// there. A country's own people are those of the provinces it holds, weighted by how many live
    /// there.
    /// A map that knows only which provinces touch which: for the parts of the game that need the shape of the
    /// land and nothing about its peoples.
    pub fn from_neighbours(neighbours: Vec<Vec<u32>>) -> MigrationMap {
        MigrationMap {
            neighbours,
            ..MigrationMap::default()
        }
    }

    /// The provinces that touch a province.
    pub fn neighbours_of(&self, province: u32) -> &[u32] {
        self.neighbours
            .get(province as usize)
            .map_or(&[], Vec::as_slice)
    }

    pub fn build(
        input: MapInput,
        diaspora: &Diaspora,
        owners: &[Option<CountryTag>],
        people: &[u32],
    ) -> MigrationMap {
        let mut map = MigrationMap::default();
        // The peoples, with the people each is at home first, so a diaspora's root is a people too.
        for (diaspora, home) in diaspora.pairs() {
            intern(&mut map.cultures, &mut map.culture_ids, home);
            intern(&mut map.cultures, &mut map.culture_ids, diaspora);
        }
        for (key, languages) in &input.culture_speech {
            intern(&mut map.cultures, &mut map.culture_ids, key);
            for (language, _) in languages {
                intern(&mut map.languages, &mut map.language_ids, language);
            }
        }
        let count = input.cultures.len().max(input.languages.len());
        for index in 0..count {
            for (culture, _) in input.cultures.get(index).into_iter().flatten() {
                intern(&mut map.cultures, &mut map.culture_ids, culture);
            }
            for (language, _) in input.languages.get(index).into_iter().flatten() {
                intern(&mut map.languages, &mut map.language_ids, language);
            }
        }
        map.root = map
            .cultures
            .iter()
            .map(|key| map.culture_ids[diaspora.root(key)])
            .collect();
        map.placeholder = map.cultures.iter().map(|key| key == "other").collect();
        map.culture_speech = vec![Vec::new(); map.cultures.len()];
        for (key, languages) in &input.culture_speech {
            let whole: f32 = languages.iter().map(|(_, weight)| weight).sum();
            if whole <= 0.0 {
                continue;
            }
            let id = map.culture_ids[key.as_str()] as usize;
            map.culture_speech[id] = languages
                .iter()
                .map(|(language, weight)| (map.language_ids[language.as_str()], weight / whole))
                .collect();
        }
        for index in 0..count {
            let mut mix: BTreeMap<u16, f32> = BTreeMap::new();
            for (culture, share) in input.cultures.get(index).into_iter().flatten() {
                *mix.entry(map.culture_ids[culture.as_str()]).or_default() += share;
            }
            map.mix.push(mix.into_iter().collect());
            let mut tongues: BTreeMap<u16, f32> = BTreeMap::new();
            for (language, share) in input.languages.get(index).into_iter().flatten() {
                *tongues
                    .entry(map.language_ids[language.as_str()])
                    .or_default() += share;
            }
            map.speech.push(tongues.into_iter().collect());
        }

        // A country's own people: its provinces' mixes, weighted by head-count.
        let mut homes: BTreeMap<CountryTag, (f64, BTreeMap<u16, f64>, BTreeMap<u16, f64>)> =
            BTreeMap::new();
        for (index, owner) in owners.iter().enumerate() {
            let (Some(tag), Some(&heads)) = (owner, people.get(index)) else {
                continue;
            };
            if heads == 0 || index >= count {
                continue;
            }
            let entry = homes.entry(*tag).or_default();
            entry.0 += f64::from(heads);
            for &(id, share) in &map.mix[index] {
                if !map.placeholder[id as usize] {
                    *entry.1.entry(map.root[id as usize]).or_default() +=
                        f64::from(share) * f64::from(heads);
                }
            }
            for &(id, share) in &map.speech[index] {
                *entry.2.entry(id).or_default() += f64::from(share) * f64::from(heads);
            }
        }
        map.homes = homes
            .into_iter()
            .map(|(tag, (heads, kin, speech))| {
                let normal = |table: BTreeMap<u16, f64>| -> Vec<(u16, f32)> {
                    table
                        .into_iter()
                        .map(|(id, weight)| (id, (weight / heads) as f32))
                        .collect()
                };
                (
                    tag,
                    Home {
                        kin: normal(kin),
                        speech: normal(speech),
                    },
                )
            })
            .collect();

        for (index, neighbours) in input.neighbours.iter().enumerate() {
            let Some(Some(here)) = owners.get(index) else {
                continue;
            };
            for &other in neighbours {
                if let Some(Some(there)) = owners.get(other as usize)
                    && there != here
                {
                    map.borders.insert((*here, *there));
                    map.borders.insert((*there, *here));
                }
            }
        }
        map.neighbours = input.neighbours;
        map.kinship = map.work_out_kinship();
        map
    }

    /// For every pair of countries with a home: how much of the second's people are kin to the first's,
    /// and how many more speak a language the first speaks. Worked out once, from the people each
    /// country began with.
    fn work_out_kinship(&self) -> Vec<(f32, f32)> {
        let tags: Vec<&Home> = self.homes.values().collect();
        let mut table = Vec::with_capacity(tags.len() * tags.len());
        for leavers in &tags {
            let (kin, speech) = self.dense(leavers);
            for there in &tags {
                let share = |list: &[(u16, f32)], dense: &[f32]| -> f32 {
                    list.iter()
                        .map(|&(id, share)| share * dense[id as usize])
                        .sum()
                };
                let kinship = share(&there.kin, &kin).min(1.0);
                let tongue = (share(&there.speech, &speech) - kinship).clamp(0.0, 1.0);
                table.push((kinship, tongue));
            }
        }
        table
    }

    fn dense(&self, home: &Home) -> (Vec<f32>, Vec<f32>) {
        let mut kin = vec![0.0; self.cultures.len()];
        let mut speech = vec![0.0; self.languages.len()];
        for &(id, share) in &home.kin {
            kin[id as usize] = share;
        }
        for &(id, share) in &home.speech {
            speech[id as usize] = share;
        }
        (kin, speech)
    }

    /// Whether the map knows anything: a map built from nothing moves nobody.
    pub fn is_empty(&self) -> bool {
        self.homes.is_empty()
    }

    /// Whether two countries share a border.
    /// The countries one touches, by land.
    pub fn borders_of(&self, tag: CountryTag) -> Vec<CountryTag> {
        self.borders
            .iter()
            .filter(|(from, _)| *from == tag)
            .map(|(_, to)| *to)
            .collect()
    }

    pub fn borders(&self, a: CountryTag, b: CountryTag) -> bool {
        self.borders.contains(&(a, b))
    }

    /// The people who would leave a country, as it was at the start: for a test, and for a country
    /// nobody has left yet. The game reads those who actually leave, with [`MigrationMap::leavers_of`].
    pub fn leavers_from(&self, tag: CountryTag) -> Option<Leavers> {
        let home = self.homes.get(&tag)?;
        let (kin, speech) = self.dense(home);
        Some(Leavers { kin, speech })
    }

    /// A province's peoples now, by id and share of its people.
    pub fn mix_ids(&self, province: u32) -> &[(u16, f32)] {
        self.mix
            .get(province as usize)
            .map_or(&[], |mix| mix.as_slice())
    }

    /// The id of a people, by key.
    pub fn culture_id(&self, key: &str) -> Option<u16> {
        self.culture_ids.get(key).copied()
    }

    /// A province's peoples now, by key and share of its people, largest first.
    pub fn peoples_of(&self, province: u32) -> Vec<(String, f32)> {
        let mut mix: Vec<(String, f32)> = self
            .mix
            .get(province as usize)
            .into_iter()
            .flatten()
            .map(|&(id, share)| (self.cultures[id as usize].clone(), share))
            .collect();
        mix.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        mix
    }

    /// How many of `people` leaving a province belong to each people: the province's mix, as heads.
    pub fn take_mix(&self, province: u32, people: f64) -> Vec<(u16, f64)> {
        let mut heads = Vec::new();
        heads_of(self.mix_ids(province), people, &mut heads);
        heads
    }

    /// A place to move people about one country's provinces apart from the map, so that every country can be
    /// worked at once. [`MigrationMap::apply`] puts what became of it back.
    pub fn moves(&self) -> Moves<'_> {
        Moves {
            map: self,
            settled: BTreeMap::new(),
            heads: Vec::new(),
            scratch: Scratch::default(),
        }
    }

    /// Writes back the provinces that [`Moves`] changed.
    pub fn apply(&mut self, settled: Settled) {
        for (province, peoples) in settled.0 {
            let at = province as usize;
            self.mix[at] = peoples.mix;
            self.speech[at] = peoples.speech;
            self.changed.insert(province);
        }
    }

    /// People of these peoples settle in a province that held `before` people: its mix and its
    /// languages move towards theirs, in proportion to how many came.
    ///
    /// The people who arrive speak what their people speak at home (see `migrant-speech`). A people
    /// already in the province under another speech (the Cherokee of North Carolina speak English) is
    /// not told apart from those who have just come.
    pub fn add_people(&mut self, province: u32, before: f64, heads: &[(u16, f64)]) {
        let coming: f64 = heads.iter().map(|&(_, count)| count).sum();
        let at = province as usize;
        if coming <= 0.0 || at >= self.mix.len() {
            return;
        }
        settle(
            &mut self.mix[at],
            &mut self.speech[at],
            &self.culture_speech,
            before,
            heads,
            &mut Scratch::default(),
        );
        self.changed.insert(province);
    }

    /// Replaces a province's peoples and what they speak, from what was saved. The province is not
    /// counted as changed: it is as it was written.
    pub fn set_peoples(&mut self, province: u32, peoples: &[(String, f32)]) {
        let at = province as usize;
        if at >= self.mix.len() {
            return;
        }
        let mix: Vec<(u16, f32)> = peoples
            .iter()
            .filter_map(|(key, share)| Some((*self.culture_ids.get(key)?, *share)))
            .collect();
        let mut speech: BTreeMap<u16, f32> = BTreeMap::new();
        for &(id, share) in &mix {
            for &(language, part) in &self.culture_speech[id as usize] {
                *speech.entry(language).or_default() += share * part;
            }
        }
        self.mix[at] = mix;
        self.speech[at] = speech.into_iter().collect();
    }

    /// The provinces whose peoples have changed since this was last asked, and so need saving.
    pub fn take_changed(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.changed).into_iter().collect()
    }

    /// The people who leave, as tables to read provinces against: the peoples among them, and what
    /// they speak.
    pub fn leavers_of(&self, heads: &[(u16, f64)]) -> Option<Leavers> {
        let total: f64 = heads.iter().map(|&(_, count)| count).sum();
        if total <= 0.0 {
            return None;
        }
        let mut kin = vec![0.0f32; self.cultures.len()];
        let mut speech = vec![0.0f32; self.languages.len()];
        for &(id, count) in heads {
            let share = (count / total) as f32;
            if !self.placeholder[id as usize] {
                kin[self.root[id as usize] as usize] += share;
            }
            for &(language, part) in &self.culture_speech[id as usize] {
                speech[language as usize] += share * part;
            }
        }
        Some(Leavers { kin, speech })
    }

    /// How much of `to`'s people are kin to `from`'s, and how many more speak its language, as shares.
    pub fn kinship(&self, from: CountryTag, to: CountryTag) -> (f64, f64) {
        self.kinship_at(self.place_of(from), self.place_of(to))
    }

    /// A country's place in the table of kinship, if it is in it. Looking it up is a search, so anything that
    /// reads the whole table finds each country's place once.
    fn place_of(&self, tag: CountryTag) -> Option<usize> {
        self.homes.keys().position(|at| *at == tag)
    }

    /// [`MigrationMap::kinship`] between the countries in two places.
    fn kinship_at(&self, from: Option<usize>, to: Option<usize>) -> (f64, f64) {
        let (Some(row), Some(column)) = (from, to) else {
            return (0.0, 0.0);
        };
        let (kin, speech) = self.kinship[row * self.homes.len() + column];
        (f64::from(kin), f64::from(speech))
    }

    /// How much each of a country's provinces draws the leavers, as a number of people-equivalents:
    /// the people who live there, plus the pull of its kin and language, plus a share of its neighbours'.
    ///
    /// `provinces` are ascending, and `people` the contacted people in each.
    pub fn weights(
        &self,
        settings: &Settings,
        leavers: Option<&Leavers>,
        provinces: &[u32],
        people: &[f64],
    ) -> Vec<f64> {
        let pull: Vec<f64> = provinces
            .iter()
            .zip(people)
            .map(|(&province, &heads)| {
                let Some(leavers) = leavers else { return 0.0 };
                let at = province as usize;
                let (Some(mix), Some(speech)) = (self.mix.get(at), self.speech.get(at)) else {
                    return 0.0;
                };
                let kinship: f64 = mix
                    .iter()
                    .filter(|&&(id, _)| !self.placeholder[id as usize])
                    .map(|&(id, share)| {
                        f64::from(share * leavers.kin[self.root[id as usize] as usize])
                    })
                    .sum::<f64>()
                    .min(1.0);
                let tongue: f64 = speech
                    .iter()
                    .map(|&(id, share)| f64::from(share * leavers.speech[id as usize]))
                    .sum::<f64>()
                    .min(1.0);
                let tongue = (tongue - kinship).max(0.0);
                heads
                    * (kinship * settings.province_kin_pull
                        + tongue * settings.province_language_pull)
            })
            .collect();
        provinces
            .iter()
            .enumerate()
            .map(|(slot, &province)| {
                let beside: f64 = self
                    .neighbours
                    .get(province as usize)
                    .into_iter()
                    .flatten()
                    .filter_map(|other| provinces.binary_search(other).ok())
                    .map(|other| pull[other])
                    .sum();
                people[slot] + pull[slot] + settings.adjacent_pull * beside
            })
            .collect()
    }
}

/// What a country is, for the week's plan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Country {
    pub tag: CountryTag,
    /// The people outside the tribes.
    pub people: f64,
    /// Net migration in 2016, a year per thousand people.
    pub net: f64,
    /// The jobless share against what it was at the start; one is the same.
    pub jobless: f64,
    /// What its earners are paid against what they were at the start; one is the same.
    pub income: f64,
}

/// How many go from each country to each other in a year.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    tags: Vec<CountryTag>,
    leaving: Vec<f64>,
    flows: Vec<f64>,
}

impl Plan {
    /// The countries, in the order the plan indexes them.
    pub fn tags(&self) -> &[CountryTag] {
        &self.tags
    }

    /// People leaving a country in a year.
    pub fn leaving(&self, from: usize) -> f64 {
        self.leaving[from]
    }

    /// People going from one country to another in a year.
    pub fn flow(&self, from: usize, to: usize) -> f64 {
        self.flows[from * self.tags.len() + to]
    }

    /// People arriving in a country in a year.
    pub fn arriving(&self, to: usize) -> f64 {
        (0..self.tags.len()).map(|from| self.flow(from, to)).sum()
    }
}

/// Works out who goes where in a year, from the state of the world this week.
///
/// The totals are the net migration of 2016 split into the two directions and made to balance, a
/// little ordinary traffic each way, and the jobs response; the table is then fitted to them.
pub fn plan(settings: &Settings, map: &MigrationMap, countries: &[Country]) -> Plan {
    let n = countries.len();
    let tags: Vec<CountryTag> = countries.iter().map(|country| country.tag).collect();

    // The real net figures, made to balance: what the world's net comes to is only the gaps in the data.
    let net: Vec<f64> = countries
        .iter()
        .map(|country| country.people * country.net / 1000.0)
        .collect();
    let gains: f64 = net.iter().filter(|net| **net > 0.0).sum();
    let losses: f64 = -net.iter().filter(|net| **net < 0.0).sum::<f64>();
    let middle = (gains + losses) / 2.0;
    let gain_scale = if gains > 0.0 { middle / gains } else { 0.0 };
    let loss_scale = if losses > 0.0 { middle / losses } else { 0.0 };

    let mut leaving = vec![0.0; n];
    let mut arriving = vec![0.0; n];
    for (index, country) in countries.iter().enumerate() {
        let ordinary = settings.gross_rate * country.people;
        // How hard things are against how they were: above one is worse. People who are paid where
        // they are do not move, so the response is steep and goes a long way down.
        let hardship = country.jobless.max(0.01).powf(settings.jobs_response)
            / country.income.max(0.01).powf(settings.wage_response);
        let push = hardship.clamp(0.05, 4.0);
        let lure = (1.0 / hardship).clamp(0.25, 2.0);
        leaving[index] = (ordinary + (-net[index]).max(0.0) * loss_scale) * push;
        arriving[index] = (ordinary + net[index].max(0.0) * gain_scale) * lure;
    }
    // Whatever the response did, the people who leave are the people who arrive.
    let out: f64 = leaving.iter().sum();
    let inn: f64 = arriving.iter().sum();
    if inn > 0.0 {
        let scale = out / inn;
        arriving.iter_mut().for_each(|arrive| *arrive *= scale);
    }

    // The table before fitting: where a country draws from, by its people, its kin and its border.
    let mut flows = vec![0.0; n * n];
    let places: Vec<Option<usize>> = countries
        .iter()
        .map(|country| map.place_of(country.tag))
        .collect();
    for (from, leaver) in countries.iter().enumerate() {
        for (to, there) in countries.iter().enumerate() {
            if from == to {
                continue;
            }
            let (kin, tongue) = map.kinship_at(places[from], places[to]);
            let mut weight = there.people
                * (1.0 + kin * settings.country_kin_pull + tongue * settings.country_language_pull);
            if map.borders(leaver.tag, there.tag) {
                weight *= 1.0 + settings.border_pull;
            }
            flows[from * n + to] = weight;
        }
    }
    // Iterative proportional fitting: scale the rows to the departures, the columns to the arrivals, and
    // again, until the table agrees with both. Finishing on the rows makes every country's departures
    // exact, which is what the game takes people by.
    // The columns are added up and scaled a row at a time, which is the order the table lies in memory; each
    // column is still added from the first row to the last.
    let mut scales = vec![0.0; n];
    for _ in 0..60 {
        // `-0.0` is what a sum of floats starts from.
        scales.fill(-0.0);
        for row in flows.chunks_exact(n.max(1)) {
            scales
                .iter_mut()
                .zip(row)
                .for_each(|(sum, flow)| *sum += flow);
        }
        for (scale, arrive) in scales.iter_mut().zip(&arriving) {
            *scale = if *scale > 0.0 { arrive / *scale } else { 1.0 };
        }
        for row in flows.chunks_exact_mut(n.max(1)) {
            row.iter_mut()
                .zip(&scales)
                .for_each(|(flow, scale)| *flow *= scale);
        }
        for from in 0..n {
            let sum: f64 = flows[from * n..(from + 1) * n].iter().sum();
            if sum > 0.0 {
                let scale = leaving[from] / sum;
                flows[from * n..(from + 1) * n]
                    .iter_mut()
                    .for_each(|flow| *flow *= scale);
            }
        }
    }
    let leaving: Vec<f64> = (0..n)
        .map(|from| flows[from * n..(from + 1) * n].iter().sum())
        .collect();
    Plan {
        tags,
        leaving,
        flows,
    }
}

/// Splits `total` whole people among places in proportion to `weights`, none more than its cap, so that
/// the parts add up to the total unless the caps do not allow it. The leftovers go to the largest
/// remainders, which is deterministic.
pub fn allocate(total: u32, weights: &[f64], caps: &[u32]) -> Vec<u32> {
    let sum: f64 = weights.iter().sum();
    let mut parts = vec![0u32; weights.len()];
    if total == 0 || sum <= 0.0 {
        return parts;
    }
    let mut remainders: Vec<(usize, f64)> = Vec::with_capacity(weights.len());
    let mut given = 0u32;
    for (index, weight) in weights.iter().enumerate() {
        let exact = f64::from(total) * weight / sum;
        let whole = (exact.floor() as u32).min(caps[index]);
        parts[index] = whole;
        given += whole;
        remainders.push((index, exact - exact.floor()));
    }
    remainders.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut left = total.saturating_sub(given);
    for &(index, _) in &remainders {
        if left == 0 {
            break;
        }
        if parts[index] < caps[index] {
            parts[index] += 1;
            left -= 1;
        }
    }
    // Where the caps bit, the rest goes where there is room, the heaviest first.
    if left > 0 {
        let mut order: Vec<usize> = (0..weights.len()).collect();
        order.sort_by(|a, b| weights[*b].total_cmp(&weights[*a]).then(a.cmp(b)));
        for index in order {
            if left == 0 {
                break;
            }
            let room = caps[index].saturating_sub(parts[index]).min(left);
            parts[index] += room;
            left -= room;
        }
    }
    parts
}

/// A fraction of a person made whole, without a bias: the whole part, and one more with the chance of
/// the fraction. The same inputs always give the same answer, so a game replays.
pub fn whole(amount: f64, week: u32, a: u32, b: u32) -> u32 {
    if amount <= 0.0 {
        return 0;
    }
    let base = amount.floor();
    let mut x =
        (u64::from(week) << 40) ^ (u64::from(a) << 20) ^ u64::from(b) ^ 0x9E37_79B9_7F4A_7C15;
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    let chance = (x >> 11) as f64 / (1u64 << 53) as f64;
    base as u32 + u32::from(chance < amount - base)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(code: &str) -> CountryTag {
        CountryTag::new(code).unwrap()
    }

    fn settings() -> Settings {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/economy");
        Settings::load(&assets)
            .expect("the settings must load")
            .expect("the settings file must be there")
    }

    /// Four provinces in a row: 0 and 1 are Russia's, 2 and 3 America's. America's province 2 is full of
    /// Russians and beside 3; 3 is far from them in people but next to 2.
    fn map() -> (MigrationMap, Vec<Option<CountryTag>>) {
        let owners = vec![
            Some(tag("RUS")),
            Some(tag("RUS")),
            Some(tag("USA")),
            Some(tag("USA")),
        ];
        let input = MapInput {
            neighbours: vec![vec![1], vec![0, 2], vec![1, 3], vec![2]],
            cultures: vec![
                vec![("russian".into(), 1.0)],
                vec![("russian".into(), 1.0)],
                vec![("russian_american".into(), 0.5), ("american".into(), 0.5)],
                vec![("american".into(), 1.0)],
            ],
            languages: vec![
                vec![("russian".into(), 1.0)],
                vec![("russian".into(), 1.0)],
                vec![("russian".into(), 0.5), ("english".into(), 0.5)],
                vec![("english".into(), 1.0)],
            ],
            culture_speech: vec![
                ("russian".into(), vec![("russian".into(), 1.0)]),
                (
                    "russian_american".into(),
                    vec![("russian".into(), 1.0), ("english".into(), 1.0)],
                ),
                ("american".into(), vec![("english".into(), 1.0)]),
            ],
        };
        let diaspora = Diaspora::from_pairs(&[("russian_american", "russian")]);
        let map = MigrationMap::build(input, &diaspora, &owners, &[1000, 1000, 1000, 1000]);
        (map, owners)
    }

    #[test]
    fn the_shipped_diaspora_names_real_peoples() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let cultures = crate::Cultures::load(&assets).expect("the cultures must load");
        let mut count = 0;
        for (diaspora, origin) in cultures.diaspora().pairs() {
            count += 1;
            assert!(
                cultures.culture_by_key(diaspora).is_some(),
                "`{diaspora}` is not a culture"
            );
            assert!(
                cultures.culture_by_key(origin).is_some(),
                "`{origin}` (home of `{diaspora}`) is not a culture"
            );
            assert_ne!(diaspora, origin);
            // A diaspora is of a people at home, not of another diaspora.
            assert_eq!(cultures.diaspora().root(origin), origin, "{origin}");
        }
        assert!(count > 40, "{count}");
    }

    #[test]
    fn the_shipped_settings_load() {
        let settings = settings();
        assert!(settings.gross_rate > 0.0 && settings.gross_rate < 0.01);
        // Young adults are the ones who go.
        assert!(settings.leaving[5] > settings.leaving[0]);
        assert!(settings.leaving[5] > settings.leaving[14]);
    }

    #[test]
    fn a_diaspora_is_kin_of_its_home_people() {
        let (map, _) = map();
        let (kin, tongue) = map.kinship(tag("RUS"), tag("USA"));
        // Half of America's people, in two of its provinces, are Russian Americans: a quarter in all.
        assert!((kin - 0.25).abs() < 1e-6, "{kin}");
        // The Russian speakers are the same people, not a second set on top of them.
        assert!(tongue < 1e-6, "{tongue}");
        // Nobody in Russia is kin to the Americans, and nobody there speaks English.
        let (back, _) = map.kinship(tag("USA"), tag("RUS"));
        assert!(
            back > 0.0,
            "the Russians of America are kin to Russians at home too"
        );
    }

    #[test]
    fn borders_come_from_provinces_that_touch() {
        let (map, _) = map();
        assert!(map.borders(tag("RUS"), tag("USA")));
        assert!(map.borders(tag("USA"), tag("RUS")));
        assert!(!map.borders(tag("USA"), tag("USA")));
    }

    #[test]
    fn migrants_gather_where_their_people_are_and_next_to_it() {
        let (map, _) = map();
        let settings = settings();
        let leavers = map.leavers_from(tag("RUS")).unwrap();
        let weights = map.weights(&settings, Some(&leavers), &[2, 3], &[1000.0, 1000.0]);
        // The Russian-American province draws far more than the ordinary one beside it.
        assert!(weights[0] > 2.0 * weights[1], "{weights:?}");
        // The ordinary one beside it still draws more than it would on its own people, and than a
        // province elsewhere that has no Russians near it would.
        assert!(weights[1] > 1000.0, "{weights:?}");
        let far = map.weights(&settings, Some(&leavers), &[3], &[1000.0]);
        assert!((far[0] - 1000.0).abs() < 1e-6, "{far:?}");
    }

    #[test]
    fn a_language_draws_people_who_speak_it_even_without_kin() {
        let owners = vec![Some(tag("ESP")), Some(tag("MEX")), Some(tag("ARG"))];
        let input = MapInput {
            neighbours: vec![vec![], vec![], vec![]],
            cultures: vec![
                vec![("spaniard".into(), 1.0)],
                vec![("mexican".into(), 1.0)],
                vec![("argentine".into(), 1.0)],
            ],
            languages: vec![
                vec![("spanish".into(), 1.0)],
                vec![("spanish".into(), 1.0)],
                vec![("spanish".into(), 0.1), ("english".into(), 0.9)],
            ],
            culture_speech: vec![
                ("spaniard".into(), vec![("spanish".into(), 1.0)]),
                ("mexican".into(), vec![("spanish".into(), 1.0)]),
                ("argentine".into(), vec![("spanish".into(), 1.0)]),
            ],
        };
        let map = MigrationMap::build(input, &Diaspora::default(), &owners, &[1000, 1000, 1000]);
        let settings = settings();
        let leavers = map.leavers_from(tag("MEX")).unwrap();
        let weights = map.weights(&settings, Some(&leavers), &[0, 2], &[1000.0, 1000.0]);
        assert!(weights[0] > weights[1], "{weights:?}");
        assert!(weights[1] > 1000.0, "{weights:?}");
    }

    fn world() -> (MigrationMap, Vec<Country>) {
        let owners = vec![
            Some(tag("AAA")),
            Some(tag("BBB")),
            Some(tag("CCC")),
            Some(tag("DDD")),
        ];
        let input = MapInput {
            neighbours: vec![vec![1], vec![0], vec![3], vec![2]],
            cultures: vec![
                vec![("a".into(), 1.0)],
                vec![("b".into(), 1.0)],
                vec![("c".into(), 1.0)],
                vec![("d".into(), 1.0)],
            ],
            languages: vec![
                vec![("a".into(), 1.0)],
                vec![("b".into(), 1.0)],
                vec![("c".into(), 1.0)],
                vec![("d".into(), 1.0)],
            ],
            culture_speech: vec![
                ("a".into(), vec![("a".into(), 1.0)]),
                ("b".into(), vec![("b".into(), 1.0)]),
                ("c".into(), vec![("c".into(), 1.0)]),
                ("d".into(), vec![("d".into(), 1.0)]),
            ],
        };
        let map = MigrationMap::build(
            input,
            &Diaspora::default(),
            &owners,
            &[50_000_000, 30_000_000, 80_000_000, 10_000_000],
        );
        let country = |code: &str, people: f64, net: f64| Country {
            tag: tag(code),
            people,
            net,
            jobless: 1.0,
            income: 1.0,
        };
        let countries = vec![
            country("AAA", 50_000_000.0, 3.0),
            country("BBB", 30_000_000.0, -2.0),
            country("CCC", 80_000_000.0, -1.5),
            country("DDD", 10_000_000.0, 4.0),
        ];
        (map, countries)
    }

    #[test]
    fn the_people_who_leave_are_the_people_who_arrive() {
        let (map, countries) = world();
        let plan = plan(&settings(), &map, &countries);
        let left: f64 = (0..4).map(|i| plan.leaving(i)).sum();
        let came: f64 = (0..4).map(|i| plan.arriving(i)).sum();
        assert!((left - came).abs() / left < 0.01, "{left} {came}");
        // Nobody goes to their own country.
        for i in 0..4 {
            assert_eq!(plan.flow(i, i), 0.0);
        }
    }

    #[test]
    fn each_country_ends_up_near_its_real_net_migration() {
        let (map, countries) = world();
        let plan = plan(&settings(), &map, &countries);
        // The two sides of the real figures are scaled to meet, so the figure is that, scaled.
        for (index, country) in countries.iter().enumerate() {
            let net = plan.arriving(index) - plan.leaving(index);
            let real = country.people * country.net / 1000.0;
            assert!(
                net.signum() == real.signum(),
                "{}: {net:.0} against {real:.0}",
                country.tag
            );
            assert!(
                (net - real).abs() < real.abs() * 0.5,
                "{}: {net:.0} against {real:.0}",
                country.tag
            );
        }
    }

    #[test]
    fn a_worsening_economy_sends_people_away_and_turns_them_from_the_door() {
        let (map, mut countries) = world();
        let before = plan(&settings(), &map, &countries);
        countries[1].jobless = 1.6;
        let after = plan(&settings(), &map, &countries);
        assert!(after.leaving(1) > before.leaving(1) * 1.1);
        assert!(after.arriving(1) < before.arriving(1));
    }

    #[test]
    fn people_who_are_paid_where_they_are_hardly_go() {
        let (map, mut countries) = world();
        let before = plan(&settings(), &map, &countries);
        // Work fills up and pay rises: about half the jobless, and half again the pay.
        countries[1].jobless = 0.5;
        countries[1].income = 1.5;
        let after = plan(&settings(), &map, &countries);
        assert!(
            after.leaving(1) < before.leaving(1) * 0.15,
            "{:.0} against {:.0}",
            after.leaving(1),
            before.leaving(1)
        );
        // And it draws people in instead.
        assert!(after.arriving(1) > before.arriving(1) * 1.2);
        // Falling pay alone sends people away.
        countries[1].jobless = 1.0;
        countries[1].income = 0.7;
        let poorer = plan(&settings(), &map, &countries);
        assert!(poorer.leaving(1) > before.leaving(1) * 1.5);
    }

    #[test]
    fn migrants_change_the_peoples_and_languages_where_they_settle() {
        let (mut map, _) = map();
        let before = map.peoples_of(3);
        assert_eq!(before, vec![("american".to_owned(), 1.0)]);
        // A thousand Russians settle in the plain province, which held a thousand people.
        let russian = map.culture_ids["russian"];
        map.add_people(3, 1000.0, &[(russian, 1000.0)]);
        let after = map.peoples_of(3);
        let share = |key: &str| {
            after
                .iter()
                .find(|(k, _)| k == key)
                .map_or(0.0, |(_, s)| *s)
        };
        assert!((share("russian") - 0.5).abs() < 1e-6, "{after:?}");
        assert!((share("american") - 0.5).abs() < 1e-6, "{after:?}");
        assert!((after.iter().map(|(_, s)| s).sum::<f32>() - 1.0).abs() < 1e-5);
        assert_eq!(map.take_changed(), vec![3]);
        assert!(map.take_changed().is_empty());
        // They speak Russian, so the province does, and the next Russians are drawn to it.
        let settings = settings();
        let leavers = map.leavers_from(tag("RUS")).unwrap();
        let weights = map.weights(&settings, Some(&leavers), &[3], &[2000.0]);
        assert!(weights[0] > 2000.0 * 5.0, "{weights:?}");
        // What was saved sets it again exactly.
        let (mut again, _) = self::map();
        again.set_peoples(3, &after);
        assert_eq!(again.peoples_of(3), after);
        assert!(again.take_changed().is_empty());
    }

    #[test]
    fn people_are_split_whole_and_add_up() {
        let parts = allocate(10, &[1.0, 2.0, 3.0], &[100, 100, 100]);
        assert_eq!(parts.iter().sum::<u32>(), 10);
        assert!(parts[2] >= parts[1] && parts[1] >= parts[0]);
        // A cap is kept, and what it left over goes elsewhere.
        let capped = allocate(10, &[1.0, 1.0], &[2, 100]);
        assert_eq!(capped, vec![2, 8]);
        // Where nothing has room, people are not made up.
        assert_eq!(allocate(10, &[1.0, 1.0], &[2, 3]).iter().sum::<u32>(), 5);
    }

    #[test]
    fn a_fraction_of_a_person_comes_out_right_on_average() {
        let mut total = 0u64;
        for week in 0..10_000 {
            total += u64::from(whole(0.3, week, 4, 9));
        }
        assert!((2_700..3_300).contains(&total), "{total}");
        // And the same every time.
        assert_eq!(whole(0.3, 12, 4, 9), whole(0.3, 12, 4, 9));
        assert_eq!(whole(2.0, 1, 1, 1), 2);
    }
}
