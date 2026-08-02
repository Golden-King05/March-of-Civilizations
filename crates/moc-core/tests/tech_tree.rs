//! End-to-end checks against the technology tree the game actually ships.
//!
//! The unit tests work on three-row trees written into a temporary directory.
//! These load the real 328-technology file and its starting levels, which is
//! the only way to catch the failures that only appear at scale: a prerequisite
//! whose key was mistyped, a chain that cannot be completed, or a start date
//! that leaves a nation holding something it has no foundation for.

use std::collections::HashMap;
use std::path::PathBuf;

use moc_core::tech::{StartingLevels, TechSet};
use moc_core::{Era, ScenarioId, TechCategory, TechTree};

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("assets")
}

fn tree() -> TechTree {
    TechTree::load(&assets()).expect("the shipped technology tree must load")
}

fn levels() -> StartingLevels {
    StartingLevels::load(&assets()).expect("the shipped starting levels must load")
}

#[test]
fn the_shipped_tree_loads_and_is_substantial() {
    let tree = tree();
    // Loading at all is most of this test: `TechTree::read` rejects duplicate
    // keys, dangling prerequisites, cycles and prerequisites dated after the
    // technology needing them.
    assert!(
        tree.len() > 250,
        "a tree spanning 1836 to 2040 should be substantial, got {}",
        tree.len()
    );

    let mut per_category: HashMap<TechCategory, usize> = HashMap::new();
    for technology in tree.technologies() {
        *per_category.entry(technology.category).or_default() += 1;
    }
    for category in TechCategory::ALL {
        let count = per_category.get(&category).copied().unwrap_or(0);
        assert!(
            count >= 40,
            "{} has only {count} technologies; the four fields should be comparable",
            category.name()
        );
    }
}

#[test]
fn every_era_between_the_start_dates_is_populated() {
    // A gap would mean a stretch of the campaign with nothing to research.
    let tree = tree();
    for era in Era::ALL {
        let count = tree.in_era(era).len();
        assert!(
            count >= 15,
            "{} holds only {count} technologies",
            era.name()
        );
    }
}

#[test]
fn most_technologies_take_six_months() {
    // The brief: six months is the standard and anything longer is a noted
    // exception. If exceptions ever became the rule the pacing would be wrong.
    let tree = tree();
    let six = tree
        .technologies()
        .iter()
        .filter(|technology| technology.months == 6)
        .count();
    let share = six as f64 / tree.len() as f64;
    assert!(
        share > 0.6,
        "only {:.0}% of technologies take six months",
        share * 100.0
    );

    // And nothing is so long that it swallows a campaign whole.
    for technology in tree.technologies() {
        assert!(
            (6..=36).contains(&technology.months),
            "{} takes {} months",
            technology.key,
            technology.months
        );
    }
}

#[test]
fn the_whole_tree_is_reachable_from_nothing() {
    // Every technology must be obtainable by a nation that starts with none.
    // An unreachable branch would be dead content, and the only way to have one
    // without a dangling prerequisite is a cycle the loader missed.
    let tree = tree();
    let mut held = TechSet::new();
    let mut steps = 0;
    while let Some(next) = tree.next_for(&held) {
        held.insert(next);
        steps += 1;
        assert!(steps <= tree.len(), "research is not making progress");
    }
    assert_eq!(
        held.len(),
        tree.len(),
        "{} technologies could never be researched",
        tree.len() - held.len()
    );
}

#[test]
fn both_start_dates_seed_a_set_closed_under_prerequisites() {
    // The invariant everything rests on, checked against the real data at both
    // dates the game actually starts on.
    let tree = tree();
    for scenario in ScenarioId::ALL {
        let year = scenario.start_date().year();
        let held = tree.researched_by(year);
        for technology in tree.technologies() {
            if !held.contains(technology.id) {
                continue;
            }
            for &prerequisite in &technology.requires {
                assert!(
                    held.contains(prerequisite),
                    "starting in {year}, {} is granted without {}",
                    technology.key,
                    tree.get(prerequisite).unwrap().key
                );
            }
        }
    }
}

#[test]
fn the_modern_start_already_holds_victorian_technology() {
    // The point of one tree across both scenarios: 2016 does not start over.
    let tree = tree();
    let victorian = tree.researched_by(1836);
    let modern = tree.researched_by(2016);

    assert!(victorian.len() > 15, "1836 should not start empty");
    assert!(
        modern.len() > victorian.len() * 5,
        "2016 holds {} against 1836's {}",
        modern.len(),
        victorian.len()
    );
    for id in victorian.iter() {
        assert!(
            modern.contains(id),
            "{} is held in 1836 but not in 2016",
            tree.get(id).unwrap().key
        );
    }

    // And a few by name, because a count would pass on the wrong data.
    for key in ["steam_locomotive", "electric_telegraph", "bessemer_process"] {
        let id = tree.by_key(key).unwrap_or_else(|| panic!("no `{key}`"));
        assert!(modern.contains(id), "2016 should already have {key}");
    }
    // The modern start stops at the modern day: it does not get the future.
    for key in ["fusion_power", "artificial_general_intelligence"] {
        let id = tree.by_key(key).unwrap_or_else(|| panic!("no `{key}`"));
        assert!(!modern.contains(id), "2016 should not start with {key}");
    }
}

#[test]
fn nations_start_at_different_points_on_the_tree() {
    let tree = tree();
    let levels = levels();

    let count = |year: i32, country: &str| tree.researched_by(levels.frontier(year, country)).len();

    // The example that prompted the feature.
    let usa_2016 = count(2016, "USA");
    let somalia_2016 = count(2016, "SOM");
    assert!(
        usa_2016 > somalia_2016,
        "the United States should be ahead of Somalia in 2016: {usa_2016} against {somalia_2016}"
    );
    assert!(
        somalia_2016 > 0,
        "Somalia should be behind, not empty — it has more than nothing in 2016"
    );

    // Britain leads in 1836 and is no longer alone at the front in 2016.
    assert!(count(1836, "GBR") > count(1836, "CHN"));
    assert!(count(1836, "GBR") > count(1836, "SOM"));
    assert!(count(2016, "JPN") > count(2016, "AFG"));

    // Every nation the map knows about resolves to something, whether it is
    // named in the file or falls through to the default row.
    for country in ["USA", "SOM", "GBR", "ZZZ", "XKX"] {
        for year in [1836, 2016] {
            let frontier = levels.frontier(year, country);
            assert!(
                (1600..=year).contains(&frontier),
                "{country} in {year} resolves to {frontier}"
            );
        }
    }
}

#[test]
fn a_frontier_nation_can_finish_the_tree_in_a_long_campaign() {
    // The pacing check. Six months per technology over 180 years should be
    // roughly enough for a nation that never idles — if it were wildly out, the
    // tree would either be exhausted in a decade or never finished at all.
    let tree = tree();
    let mut held = tree.researched_by(1836);
    let mut days = 0u64;
    while let Some(next) = tree.next_for(&held) {
        days += u64::from(tree.get(next).unwrap().research_days());
        held.insert(next);
    }
    let years = days / 365;
    assert!(
        (120..=260).contains(&years),
        "researching everything from 1836 takes {years} years, which is not a campaign's length"
    );
}
