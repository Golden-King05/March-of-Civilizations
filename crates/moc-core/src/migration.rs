//! People moving between the provinces of one country.
//!
//! There are two reasons for it here, both economic:
//!
//! * **Jobs.** Someone with no job, not in school, in a province with no job at
//!   their level of schooling moves to a province that has jobs for them and not
//!   the people to fill them. They qualify for any job that asks their level or
//!   one below it, and are counted against jobs at their own level first.
//! * **Schools.** Someone looking for the next level of schooling in a province
//!   with no school for it moves to a province with a school that has places
//!   free. That is why a province does not need its own university: its people
//!   may go and study elsewhere, and, as graduates, come home if there is work for
//!   them there, by the first rule.
//!
//! Only a share of the people who would move set out each week, so a province is
//! drained over months rather than overnight, and nobody moves further than the
//! openings there are to receive them. Nothing here knows the map: every province
//! of a country is as near as any other. Distance, and the social reasons for
//! moving, are for later.
//!
//! [`plan`] is a pure function of what [`crate::Market::labour`] reports. Applying
//! the moves to the population and to each province's schooling is the game
//! state's business.

use crate::economy::{Education, Level, Migration};
use crate::market::ProvinceLabour;

/// A group of people changing province.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Move {
    pub from: u32,
    pub to: u32,
    /// The schooling of the people moving.
    pub level: Level,
    /// How many. Fractional until the game state rounds them to whole people.
    pub count: f64,
    /// The share of them who are self-sufficient. They go on being so where they
    /// arrive.
    pub self_sufficient: f64,
}

/// Works out who moves this week.
///
/// `labour` is one entry per province of one country.
///
/// `self_sufficient_leaving` is how readily a self-sufficient person leaves against
/// a reliant one: they have a homestead to fall back on, so they are much less
/// likely to go, and they make up a smaller share of those who do than of those
/// who stay.
pub fn plan(
    labour: &[ProvinceLabour],
    education: Option<&Education>,
    rates: &Migration,
    self_sufficient_leaving: f64,
) -> Vec<Move> {
    // How much of a province's would-be leavers go, and what share of them are
    // self-sufficient: reliant people go at the full rate, self-sufficient ones at a
    // fraction of it.
    let readiness = |at: usize| -> (f64, f64) {
        let selfs = labour[at].self_sufficient.clamp(0.0, 1.0);
        let weight = (1.0 - selfs) + selfs * self_sufficient_leaving;
        let among = if weight > 0.0 {
            selfs * self_sufficient_leaving / weight
        } else {
            0.0
        };
        (weight, among)
    };
    let mut moves = Vec::new();
    // The picture is updated as moves are planned, so that one group's move is not
    // counted twice: the people who have left are not stranded any more, and the
    // jobs they are going to are not open any more.
    let mut free: Vec<[f64; 4]> = labour.iter().map(|entry| entry.free).collect();
    // However bad things are, a province loses only so much of its people in a
    // week. What has already been spoken for by one reason is not available to
    // the next.
    let mut allowed: Vec<f64> = labour
        .iter()
        .map(|entry| entry.people * f64::from(rates.max_departure))
        .collect();
    let mut openings: Vec<[f64; 4]> = labour.iter().map(|entry| entry.openings).collect();

    // Jobs, the best educated first, since their jobs are the fewest.
    for level in Level::ALL.into_iter().rev() {
        let k = level.index();
        // A person can take a job at their own level or any below it.
        let eligible = |openings: &[f64; 4]| -> f64 { openings[..=k].iter().sum() };
        let stranded: Vec<f64> = (0..labour.len())
            .map(|at| (free[at][k] - eligible(&openings[at])).max(0.0))
            .collect();
        let room: Vec<f64> = (0..labour.len())
            .map(|at| (eligible(&openings[at]) - free[at][k]).max(0.0))
            .collect();
        let leaving: Vec<f64> = stranded
            .iter()
            .zip(&allowed)
            .enumerate()
            .map(|(at, (count, allowed))| {
                (count * f64::from(rates.jobs) * readiness(at).0).min(*allowed)
            })
            .collect();
        for (from, to, count) in send(&leaving, &room) {
            allowed[from] -= count;
            free[from][k] -= count;
            free[to][k] += count;
            // The jobs they are going to are spoken for: take them from their own
            // level down.
            let mut owed = count;
            for rung in (0..=k).rev() {
                let taken = owed.min(openings[to][rung]);
                openings[to][rung] -= taken;
                owed -= taken;
            }
            moves.push(Move {
                from: labour[from].province,
                to: labour[to].province,
                level,
                count,
                self_sufficient: readiness(from).1,
            });
        }
    }

    // Schools, for each level above uneducated.
    if let Some(education) = education {
        for level in [Level::HighSchool, Level::College, Level::University] {
            let (Some(schooling), Some(below)) = (education.levels[level.index()], level.below())
            else {
                continue;
            };
            let k = below.index();
            let looking: Vec<f64> = (0..labour.len())
                .map(|at| free[at][k] * f64::from(schooling.seeking))
                .collect();
            // Those with no school for it here set out.
            let leaving: Vec<f64> = (0..labour.len())
                .map(|at| {
                    if labour[at].has_school[level.index()] {
                        0.0
                    } else {
                        (looking[at] * f64::from(rates.schools) * readiness(at).0)
                            .min(allowed[at].max(0.0))
                    }
                })
                .collect();
            // Places a school has that its own province cannot fill.
            let room: Vec<f64> = (0..labour.len())
                .map(|at| (labour[at].vacant_seats[level.index()] - looking[at]).max(0.0))
                .collect();
            for (from, to, count) in send(&leaving, &room) {
                allowed[from] -= count;
                free[from][k] -= count;
                free[to][k] += count;
                moves.push(Move {
                    from: labour[from].province,
                    to: labour[to].province,
                    level: below,
                    count,
                    self_sufficient: readiness(from).1,
                });
            }
        }
    }
    moves
}

/// How many provinces with room a week's movers are shared among. People hear of the best openings
/// first: the provinces with the most room take them, and the rest wait for another week. Sharing among all of
/// them would make a move from every province with leavers to every province with room, which for a country of
/// a thousand provinces is hundreds of thousands of small moves for the same people.
const MOST_DESTINATIONS: usize = 8;

/// Sends people from the provinces that have them to the provinces with the most room, in proportion to the
/// room, and no more than there is room for. Returns `(from, to, how many)` by position.
fn send(leaving: &[f64], room: &[f64]) -> Vec<(usize, usize, f64)> {
    let out: f64 = leaving.iter().sum();
    let mut sent = Vec::new();
    if out <= 0.0 {
        return sent;
    }
    let mut best: Vec<usize> = (0..room.len()).filter(|&at| room[at] > 0.0).collect();
    best.sort_by(|a, b| room[*b].total_cmp(&room[*a]).then(a.cmp(b)));
    best.truncate(MOST_DESTINATIONS);
    let space: f64 = best.iter().map(|&at| room[at]).sum();
    if space <= 0.0 {
        return sent;
    }
    let total = out.min(space);
    for (from, &leaving) in leaving.iter().enumerate() {
        if leaving <= 0.0 {
            continue;
        }
        let going = leaving * total / out;
        for &to in &best {
            if to == from {
                continue;
            }
            let count = going * room[to] / space;
            // The game moves whole people, so a trickle of less than half of one is no move at all.
            if count >= 0.5 {
                sent.push((from, to, count));
            }
        }
    }
    sent
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATES: Migration = Migration {
        jobs: 0.5,
        schools: 0.5,
        max_departure: 1.0,
    };

    fn province(id: u32) -> ProvinceLabour {
        ProvinceLabour {
            province: id,
            people: 1_000_000.0,
            ..ProvinceLabour::default()
        }
    }

    #[test]
    fn the_jobless_move_to_a_province_with_openings_for_them() {
        let mut here = province(1);
        here.free = [1_000.0, 0.0, 0.0, 0.0];
        let mut there = province(2);
        there.openings = [400.0, 0.0, 0.0, 0.0];
        let moves = plan(&[here, there], None, &RATES, 1.0);
        assert_eq!(moves.len(), 1);
        assert_eq!((moves[0].from, moves[0].to), (1, 2));
        assert_eq!(moves[0].level, Level::Uneducated);
        // Half of the stranded set out, and the openings can take it.
        assert!((moves[0].count - 400.0).abs() < 1e-9, "{}", moves[0].count);
    }

    #[test]
    fn nobody_moves_beyond_the_openings_there_are() {
        let mut here = province(1);
        here.free = [1_000.0, 0.0, 0.0, 0.0];
        let mut there = province(2);
        there.openings = [100.0, 0.0, 0.0, 0.0];
        let moves = plan(&[here, there], None, &RATES, 1.0);
        let moving: f64 = moves.iter().map(|m| m.count).sum();
        assert!((moving - 100.0).abs() < 1e-9, "{moving}");
    }

    #[test]
    fn people_with_jobs_at_home_stay() {
        let mut here = province(1);
        here.free = [100.0, 0.0, 0.0, 0.0];
        here.openings = [500.0, 0.0, 0.0, 0.0];
        let mut there = province(2);
        there.openings = [500.0, 0.0, 0.0, 0.0];
        assert!(plan(&[here, there], None, &RATES, 1.0).is_empty());
    }

    #[test]
    fn a_job_that_asks_more_schooling_than_you_have_does_not_draw_you() {
        let mut here = province(1);
        here.free = [1_000.0, 0.0, 0.0, 0.0];
        let mut there = province(2);
        // The only jobs there ask for a college degree.
        there.openings = [0.0, 0.0, 500.0, 0.0];
        assert!(plan(&[here, there], None, &RATES, 1.0).is_empty());
    }

    #[test]
    fn a_graduate_will_take_a_job_at_their_own_level_or_below() {
        let mut here = province(1);
        here.free = [0.0, 0.0, 1_000.0, 0.0];
        let mut there = province(2);
        there.openings = [0.0, 300.0, 0.0, 0.0];
        let moves = plan(&[here, there], None, &RATES, 1.0);
        assert_eq!(moves.len(), 1);
        assert_eq!(moves[0].level, Level::College);
    }

    #[test]
    fn the_better_educated_claim_the_better_jobs_first() {
        let mut here = province(1);
        here.free = [0.0, 0.0, 200.0, 0.0];
        let mut other = province(3);
        other.free = [200.0, 0.0, 0.0, 0.0];
        let mut there = province(2);
        there.openings = [0.0, 0.0, 100.0, 0.0];
        let moves = plan(&[here, other, there], None, &RATES, 1.0);
        // The college jobs go to the college graduates; the uneducated cannot take
        // them at all.
        assert!(moves.iter().all(|m| m.level == Level::College));
    }

    fn education() -> Education {
        let catalogue =
            crate::Catalogue::load(std::path::Path::new("../../assets")).expect("catalogue loads");
        catalogue.education().expect("there is schooling").clone()
    }

    #[test]
    fn movers_are_shared_among_the_provinces_with_the_most_room_and_no_more() {
        let mut provinces = vec![province(0)];
        provinces[0].free = [100_000.0, 0.0, 0.0, 0.0];
        for id in 1..=40 {
            let mut there = province(id);
            there.openings = [f64::from(id) * 10.0, 0.0, 0.0, 0.0];
            provinces.push(there);
        }
        let moves = plan(&provinces, None, &RATES, 1.0);
        // Only the eight with the most room are written to, and none is sent more than it can take.
        let mut sent: std::collections::BTreeMap<u32, f64> = Default::default();
        for step in &moves {
            *sent.entry(step.to).or_default() += step.count;
        }
        assert_eq!(sent.len(), MOST_DESTINATIONS, "{sent:?}");
        assert!(sent.keys().all(|id| *id > 40 - MOST_DESTINATIONS as u32));
        for (id, count) in sent {
            assert!(count <= f64::from(id) * 10.0 + 1e-9, "{id}: {count}");
        }
    }

    #[test]
    fn people_look_for_a_school_in_a_province_that_has_one_with_places() {
        let education = education();
        // North Dakota has none; New York has a university with places.
        let mut dakota = province(1);
        dakota.free = [0.0, 0.0, 1_000.0, 0.0];
        let mut york = province(2);
        york.has_school[Level::University.index()] = true;
        york.vacant_seats[Level::University.index()] = 5_000.0;
        let moves = plan(&[dakota, york], Some(&education), &RATES, 1.0);
        assert_eq!(moves.len(), 1);
        assert_eq!((moves[0].from, moves[0].to), (1, 2));
        // They go as college graduates, to become university ones.
        assert_eq!(moves[0].level, Level::College);
        assert!(moves[0].count > 0.0);
    }

    #[test]
    fn a_province_with_its_own_school_keeps_its_students() {
        let education = education();
        let mut here = province(1);
        here.free = [0.0, 0.0, 1_000.0, 0.0];
        here.has_school[Level::University.index()] = true;
        let mut there = province(2);
        there.has_school[Level::University.index()] = true;
        there.vacant_seats[Level::University.index()] = 5_000.0;
        assert!(plan(&[here, there], Some(&education), &RATES, 1.0).is_empty());
    }

    #[test]
    fn a_school_with_no_places_draws_nobody() {
        let education = education();
        let mut here = province(1);
        here.free = [0.0, 0.0, 1_000.0, 0.0];
        let mut there = province(2);
        there.has_school[Level::University.index()] = true;
        there.vacant_seats[Level::University.index()] = 0.0;
        assert!(plan(&[here, there], Some(&education), &RATES, 1.0).is_empty());
    }

    #[test]
    fn a_province_loses_only_a_small_share_of_its_people_in_a_week_however_bad_it_is() {
        let strict = Migration {
            jobs: 0.5,
            schools: 0.5,
            max_departure: 0.001,
        };
        let mut here = province(1);
        here.people = 100_000.0;
        here.free = [100_000.0, 0.0, 0.0, 0.0];
        let mut there = province(2);
        there.openings = [90_000.0, 0.0, 0.0, 0.0];
        let moving: f64 = plan(&[here, there], None, &strict, 1.0)
            .iter()
            .map(|m| m.count)
            .sum();
        // A thousandth of a hundred thousand, though half were stranded and the
        // jobs were there for nearly all of them.
        assert!((moving - 100.0).abs() < 1e-3, "{moving}");
    }

    #[test]
    fn the_cap_is_shared_between_the_reasons_for_leaving() {
        let education = education();
        let strict = Migration {
            jobs: 0.5,
            schools: 0.5,
            max_departure: 0.001,
        };
        let mut here = province(1);
        here.people = 100_000.0;
        here.free = [50_000.0, 50_000.0, 0.0, 0.0];
        let mut there = province(2);
        there.openings = [50_000.0, 0.0, 0.0, 0.0];
        there.has_school[Level::College.index()] = true;
        there.vacant_seats[Level::College.index()] = 50_000.0;
        let moving: f64 = plan(&[here, there], Some(&education), &strict, 1.0)
            .iter()
            .map(|m| m.count)
            .sum();
        assert!(moving <= 100.0 + 1e-3, "{moving}");
    }
}
