//! Which peoples live in which state.
//!
//! Read from `state_cultures.csv`. Who those peoples *are* — what they speak,
//! what they are called — is rules content and lives in [`moc_core::culture`];
//! this is only the distribution.
//!
//! Shares are normalised on load, so the authored file does not have to sum to
//! one and a row can be added or taken out without rebalancing every other row
//! in that state by hand.
//!
//! A state absent from the file is entirely [`FALLBACK`], which is wrong for
//! every state on Earth outside North America and is meant to be visibly so:
//! the placeholder is named "Unwritten" precisely so it cannot be mistaken for
//! a real people while the authoring catches up.

use std::collections::HashMap;
use std::path::Path;

use crate::hierarchy::{Hierarchy, StateId};

pub const STATE_CULTURES_FILE: &str = "state_cultures.csv";

/// The culture every unwritten state is made of.
pub const FALLBACK: &str = "other";

/// One people's share of one state.
#[derive(Debug, Clone, PartialEq)]
pub struct Share {
    /// Key from `assets/culture/cultures.csv`.
    pub culture: String,
    /// Fraction of the state's people, summing to one across the state.
    pub share: f32,
}

/// Who lives where.
#[derive(Debug, Clone, Default)]
pub struct CultureTable {
    /// Indexed by [`StateId`]. Empty for a state the file does not mention.
    states: Vec<Vec<Share>>,
}

impl CultureTable {
    pub fn is_empty(&self) -> bool {
        self.states.iter().all(Vec::is_empty)
    }

    /// The peoples of one state, largest share first.
    ///
    /// Never empty: a state the file does not mention is entirely the
    /// placeholder, so every state in the world has an answer from the first
    /// day rather than a hole to be checked for at every call site.
    pub fn of(&self, state: StateId) -> Vec<Share> {
        match self.states.get(state.index()) {
            Some(shares) if !shares.is_empty() => shares.clone(),
            _ => vec![Share {
                culture: FALLBACK.to_owned(),
                share: 1.0,
            }],
        }
    }

    /// How many people of one culture live in a state of this size.
    ///
    /// Rounded to whole people, and *not* floored to zero for a share that is
    /// merely small: a hundred people in a state of sixteen million is exactly
    /// the scale this was built to represent, and rounding it away would be
    /// deciding the minority does not exist.
    pub fn people(&self, state: StateId, population: u64) -> Vec<(String, u64)> {
        self.of(state)
            .into_iter()
            .map(|share| {
                let people = (share.share as f64 * population as f64).round() as u64;
                (share.culture, people)
            })
            .collect()
    }

    /// Reads the table, warning about anything it cannot resolve.
    ///
    /// A row naming a state the map no longer has is skipped rather than
    /// rejected, for the same reason every other map table does it: the map is
    /// regenerated from time to time and keys drift, and a campaign that will
    /// not start because a state was renamed is worse than one that falls back
    /// to the placeholder.
    pub fn load(directory: &Path, hierarchy: &Hierarchy) -> Self {
        let path = directory.join(STATE_CULTURES_FILE);
        let mut table = CultureTable {
            states: vec![Vec::new(); hierarchy.states().len()],
        };
        let mut reader = match csv::ReaderBuilder::new()
            .trim(csv::Trim::All)
            .comment(Some(b'#'))
            .flexible(true)
            .from_path(&path)
        {
            Ok(reader) => reader,
            Err(error) => {
                log::warn!("no culture table: {error}");
                return table;
            }
        };

        let by_key: HashMap<&str, StateId> = hierarchy
            .states()
            .iter()
            .map(|state| (state.key.as_str(), state.id))
            .collect();

        let mut skipped = 0usize;
        for record in reader.records().flatten() {
            let key = record.get(0).unwrap_or_default().trim();
            let culture = record.get(1).unwrap_or_default().trim();
            if key.is_empty() || culture.is_empty() {
                continue;
            }
            let Some(&state) = by_key.get(key) else {
                skipped += 1;
                continue;
            };
            let share: f32 = record
                .get(2)
                .unwrap_or_default()
                .trim()
                .parse()
                .unwrap_or(0.0);
            if share <= 0.0 {
                continue;
            }
            table.states[state.index()].push(Share {
                culture: culture.to_owned(),
                share,
            });
        }

        // Normalise, so the file can be edited a row at a time without anyone
        // having to rebalance the rest, and sort so the UI has an order.
        let mut written = 0usize;
        for shares in &mut table.states {
            if shares.is_empty() {
                continue;
            }
            written += 1;
            let total: f32 = shares.iter().map(|share| share.share).sum();
            if total > 0.0 {
                for share in shares.iter_mut() {
                    share.share /= total;
                }
            }
            shares.sort_by(|a, b| {
                b.share
                    .partial_cmp(&a.share)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.culture.cmp(&b.culture))
            });
        }
        log::info!(
            "cultures: {written} states written, {} left to the placeholder, {skipped} rows skipped",
            table.states.len().saturating_sub(written)
        );
        table
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unwritten_state_is_entirely_the_placeholder() {
        // Every state in the world has an answer from the first day, so no call
        // site has to check for a hole.
        let table = CultureTable::default();
        let shares = table.of(StateId(0));
        assert_eq!(shares.len(), 1);
        assert_eq!(shares[0].culture, FALLBACK);
        assert_eq!(shares[0].share, 1.0);
    }

    #[test]
    fn a_hundred_people_in_sixteen_million_survives_the_arithmetic() {
        // The scale the whole design was asked for. A share this small is a
        // real minority and must not round to nothing.
        let table = CultureTable {
            states: vec![vec![
                Share {
                    culture: "midwesterner".to_owned(),
                    share: 1.0 - 100.0 / 16_000_000.0,
                },
                Share {
                    culture: "miami".to_owned(),
                    share: 100.0 / 16_000_000.0,
                },
            ]],
        };
        let people = table.people(StateId(0), 16_000_000);
        let miami = people
            .iter()
            .find(|(culture, _)| culture == "miami")
            .expect("the minority is still listed");
        assert!(
            miami.1 > 0,
            "a hundred people must not round away, got {}",
            miami.1
        );
    }

    #[test]
    fn shares_of_one_state_add_up_to_its_whole_population() {
        let table = CultureTable {
            states: vec![vec![
                Share {
                    culture: "dixie".to_owned(),
                    share: 0.55,
                },
                Share {
                    culture: "cajun".to_owned(),
                    share: 0.45,
                },
            ]],
        };
        let total: u64 = table
            .people(StateId(0), 350_000)
            .iter()
            .map(|(_, people)| people)
            .sum();
        assert_eq!(total, 350_000);
    }
}
