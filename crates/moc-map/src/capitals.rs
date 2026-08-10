//! Where countries and states are run from.
//!
//! Loaded from `capitals.csv`, which is deliberately short. The default is the
//! most populous province in a holding that carries a real city name, and that
//! is right far more often than not: Indianapolis is both the capital of
//! Indiana and its largest place, and so are most capitals in the world. The
//! file exists for the cases where history and size disagree — Albany over New
//! York, Sacramento over Los Angeles — and for country capitals, which cannot
//! be derived from anything at all.
//!
//! Capitals move. Brazil was run from Rio de Janeiro in 1836 and from Brasília
//! in 2016; Russia from Saint Petersburg and then Moscow; Turkey from Istanbul
//! and then Ankara. So a row carries the year it takes effect from, and a
//! scenario takes the latest row at or before its own start date. That is the
//! only reason this file is not a plain map from place to place.
//!
//! Nothing here is a *decision*, only a starting position. A player may move
//! either capital at any time and at no cost, and where they have, the campaign
//! remembers rather than this file.
//!
//! The largest-place rule underneath is not a substitute for any of this. It is
//! what answers when a war splits a state and the real seat is on the other
//! side of the line — a question no authored table can be asked.

use std::collections::HashMap;
use std::path::Path;

use crate::hierarchy::{Hierarchy, ProvinceId, StateId};

pub const CAPITALS_FILE: &str = "capitals.csv";

/// The authored starting capitals, each with the year it takes effect from.
#[derive(Debug, Clone, Default)]
pub struct Capitals {
    /// By three-letter country tag, uppercased.
    countries: HashMap<String, Vec<(i32, ProvinceId)>>,
    /// By state, for the states where size is the wrong answer.
    states: HashMap<StateId, Vec<(i32, ProvinceId)>>,
}

/// The latest entry at or before `year`.
fn as_of(entries: &[(i32, ProvinceId)], year: i32) -> Option<ProvinceId> {
    entries
        .iter()
        .filter(|(from, _)| *from <= year)
        .max_by_key(|(from, _)| *from)
        .map(|(_, province)| *province)
}

impl Capitals {
    /// The authored capital of a country in a given year, if this file names
    /// one that early.
    pub fn country(&self, tag: &str, year: i32) -> Option<ProvinceId> {
        self.countries
            .get(&tag.to_uppercase())
            .and_then(|entries| as_of(entries, year))
    }

    /// The authored capital of a state in a given year.
    pub fn state(&self, state: StateId, year: i32) -> Option<ProvinceId> {
        self.states
            .get(&state)
            .and_then(|entries| as_of(entries, year))
    }

    pub fn is_empty(&self) -> bool {
        self.countries.is_empty() && self.states.is_empty()
    }

    /// Reads the file, warning about anything it cannot resolve.
    ///
    /// A name that no longer matches a province is skipped rather than
    /// rejected. The map is regenerated from time to time and names drift; a
    /// campaign that will not start because a city was renamed is worse than
    /// one that falls back to the largest town.
    pub fn load(directory: &Path, hierarchy: &Hierarchy) -> Self {
        let path = directory.join(CAPITALS_FILE);
        let mut capitals = Capitals::default();
        let mut reader = match csv::ReaderBuilder::new()
            .trim(csv::Trim::All)
            .comment(Some(b'#'))
            .flexible(true)
            .from_path(&path)
        {
            Ok(reader) => reader,
            Err(error) => {
                log::warn!("no capitals table: {error}");
                return capitals;
            }
        };

        // Province names repeat across the world, so a name is only meaningful
        // inside the country or state that claims it — and where a name repeats
        // even inside one country the map disambiguates it in brackets, so
        // "Albany" is painted "Albany (New York)". This file names cities the
        // way people do, and the lookup below closes the gap.
        let mut by_state: HashMap<(StateId, &str), ProvinceId> = HashMap::new();
        let mut by_country: HashMap<(String, &str), ProvinceId> = HashMap::new();
        for province in hierarchy.provinces() {
            by_state.insert((province.state, province.name.as_str()), province.id);
            if let Some(state) = hierarchy.state(province.state)
                && let Some(country) = &state.country
            {
                by_country
                    .entry((country.to_uppercase(), province.name.as_str()))
                    .or_insert(province.id);
            }
        }
        let states: HashMap<&str, StateId> = hierarchy
            .states()
            .iter()
            .map(|state| (state.key.as_str(), state.id))
            .collect();

        let mut unresolved = 0usize;
        for record in reader.records().flatten() {
            let scope = record.get(0).unwrap_or_default().trim();
            let key = record.get(1).unwrap_or_default().trim();
            let name = record.get(2).unwrap_or_default().trim();
            if scope.is_empty() || key.is_empty() || name.is_empty() {
                continue;
            }
            // Blank means "as far back as this game goes", so a row with no
            // year applies to every scenario until a later row supersedes it.
            let from = record
                .get(3)
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .and_then(|text| text.parse::<i32>().ok())
                .unwrap_or(i32::MIN);
            match scope {
                "country" => {
                    let tag = key.to_uppercase();
                    let found = by_country.get(&(tag.clone(), name)).copied().or_else(|| {
                        by_country
                            .iter()
                            .find(|((owner, painted), _)| {
                                *owner == tag && disambiguated(painted, name)
                            })
                            .map(|(_, &id)| id)
                    });
                    match found {
                        Some(province) => {
                            capitals
                                .countries
                                .entry(tag)
                                .or_default()
                                .push((from, province));
                        }
                        None => {
                            log::warn!("no province `{name}` in {key}; falling back");
                            unresolved += 1;
                        }
                    }
                }
                "state" => {
                    let Some(&state) = states.get(key) else {
                        log::warn!("no state `{key}`; skipping its capital");
                        unresolved += 1;
                        continue;
                    };
                    let found = by_state.get(&(state, name)).copied().or_else(|| {
                        by_state
                            .iter()
                            .find(|((owner, painted), _)| {
                                *owner == state && disambiguated(painted, name)
                            })
                            .map(|(_, &id)| id)
                    });
                    match found {
                        Some(province) => {
                            capitals
                                .states
                                .entry(state)
                                .or_default()
                                .push((from, province));
                        }
                        None => {
                            log::warn!("no province `{name}` in {key}; falling back");
                            unresolved += 1;
                        }
                    }
                }
                other => log::warn!("`{other}` is neither a country nor a state"),
            }
        }
        log::info!(
            "capitals: {} countries, {} states, {unresolved} unresolved",
            capitals.countries.len(),
            capitals.states.len()
        );
        capitals
    }
}

/// Whether a painted province name is a bracketed form of a plain one.
///
/// The map disambiguates repeated names by appending the thing that tells them
/// apart — "Albany (New York)", "Columbus (Ohio)", "London (Lambeth)" — while
/// this file names cities the way anybody would. Matching the bracketed form
/// means `capitals.csv` stays readable and survives the map being regenerated
/// with different disambiguation.
fn disambiguated(painted: &str, wanted: &str) -> bool {
    painted
        .strip_prefix(wanted)
        .is_some_and(|tail| tail.starts_with(" ("))
}

/// Picks a capital for a set of provinces, by size.
///
/// The rule the design asks for — the largest place — with one refinement that
/// matters. Roughly a fifth of the map's provinces carry a real city name and
/// the rest are numbered filler, so a *named* province is preferred even over a
/// slightly larger unnamed one: "Indiana 7" being the seat of government while
/// Fort Wayne sits next door reads as a bug whatever the head-count says.
///
/// Falls back to raw population where nothing is named, and to the first
/// province where there is no population at all.
pub fn largest(
    provinces: impl IntoIterator<Item = ProvinceId>,
    hierarchy: &Hierarchy,
    population: &[u32],
) -> Option<ProvinceId> {
    let people = |id: ProvinceId| population.get(id.index()).copied().unwrap_or(0);
    let named = |id: ProvinceId| {
        hierarchy
            .province(id)
            .is_some_and(|province| !is_filler(&province.name))
    };
    let mut best: Option<(bool, u32, ProvinceId)> = None;
    for id in provinces {
        let candidate = (named(id), people(id), id);
        // Tuple order does the work: named beats unnamed, then population, then
        // the lowest id so the answer never depends on iteration order.
        if best.is_none_or(|current| {
            (candidate.0, candidate.1) > (current.0, current.1)
                || ((candidate.0, candidate.1) == (current.0, current.1) && candidate.2 < current.2)
        }) {
            best = Some(candidate);
        }
    }
    best.map(|(_, _, id)| id)
}

/// Whether a province name is generated filler rather than a real place.
///
/// The generator names a province after its state and a number when it has no
/// city to name it after, so "Indiana 7" is filler and "Fort Wayne" is not.
fn is_filler(name: &str) -> bool {
    name.rsplit_once(' ')
        .is_some_and(|(_, tail)| tail.parse::<u32>().is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_numbered_name_is_filler_and_a_city_is_not() {
        assert!(is_filler("Indiana 7"));
        assert!(is_filler("Northern Cape 12"));
        assert!(!is_filler("Indianapolis"));
        assert!(!is_filler("Fort Wayne"));
        // A real place that happens to end in a number would be filler by this
        // rule, which is why the check is on the *last word* being a bare
        // integer rather than on any digit anywhere.
        assert!(!is_filler("Lafayette (Indiana)"));
        assert!(!is_filler("Concordia"));
    }
}
