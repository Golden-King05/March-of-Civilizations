//! Power grids: how electricity gets from the province that makes it to the
//! province that wants it.
//!
//! Electricity is made and priced where it stands. A **grid** is a set of
//! provinces joined by links, and what lets power cross a link is the substations
//! at its ends: each level of substation in a province lets a fixed amount of
//! electricity through that province each week, *counting what comes in and what
//! goes out together*. A province that sends fifty units away has fifty fewer to
//! take in. A province in the middle of a chain pays twice for what it passes on
//! (it took it in and it sent it out), and a province with no substation lets
//! nothing through at all, so a link to it is no link.
//!
//! What flows is whatever would even the provinces out. If a whole grid makes
//! sixty units for every hundred it wants, each of its provinces is brought as near
//! as the wires allow to having sixty for every hundred it wants, whichever of them
//! has the plants. Where the wires cannot carry that much, the far end goes short
//! and its price says so.
//!
//! This is a pure function of the week's numbers, like [`crate::migration`]; the
//! market decides what it is given and what to do with the answer.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// What the grid did in one week, province by province.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Routed {
    /// Units each province sent away.
    pub sent: BTreeMap<u32, f32>,
    /// Units each province took in.
    pub received: BTreeMap<u32, f32>,
    /// How much of each province's throughput was used, in and out together.
    pub used: BTreeMap<u32, f32>,
}

impl Routed {
    /// What a province has to use once the grid has done its work: what it made,
    /// less what it sent, plus what it took in.
    pub fn available(&self, province: u32, made: f32) -> f32 {
        made - self.sent.get(&province).copied().unwrap_or(0.0)
            + self.received.get(&province).copied().unwrap_or(0.0)
    }

    /// Units sent away by one province.
    pub fn sent_by(&self, province: u32) -> f32 {
        self.sent.get(&province).copied().unwrap_or(0.0)
    }

    /// Units taken in by one province.
    pub fn received_by(&self, province: u32) -> f32 {
        self.received.get(&province).copied().unwrap_or(0.0)
    }
}

/// Moves power along `links` as far as `capacity` lets it.
///
/// `supply` and `demand` are what each province made and wanted; `capacity` is how
/// much each can pass, in and out together, which is zero or absent for a province
/// with no working substation. Links are undirected, and a link only carries
/// anything if both its ends can.
pub fn route(
    supply: &BTreeMap<u32, f32>,
    demand: &BTreeMap<u32, f32>,
    capacity: &BTreeMap<u32, f32>,
    links: &[(u32, u32)],
) -> Routed {
    let mut routed = Routed::default();
    let usable = |province: u32| capacity.get(&province).copied().unwrap_or(0.0) > EPSILON;

    // Who is next to whom, over the links that can carry something.
    let mut next: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    for &(a, b) in links {
        if a != b && usable(a) && usable(b) {
            next.entry(a).or_default().insert(b);
            next.entry(b).or_default().insert(a);
        }
    }

    // Each connected set of provinces is a grid of its own.
    let mut seen: BTreeSet<u32> = BTreeSet::new();
    let provinces: Vec<u32> = next.keys().copied().collect();
    for start in provinces {
        if !seen.insert(start) {
            continue;
        }
        let mut members = vec![start];
        let mut queue = VecDeque::from([start]);
        while let Some(at) = queue.pop_front() {
            for &to in &next[&at] {
                if seen.insert(to) {
                    members.push(to);
                    queue.push_back(to);
                }
            }
        }
        members.sort_unstable();
        settle(&members, &next, supply, demand, capacity, &mut routed);
    }
    routed
}

const EPSILON: f32 = 1e-4;

/// One grid: works out what each member should send or take, then routes it.
fn settle(
    members: &[u32],
    next: &BTreeMap<u32, BTreeSet<u32>>,
    supply: &BTreeMap<u32, f32>,
    demand: &BTreeMap<u32, f32>,
    capacity: &BTreeMap<u32, f32>,
    routed: &mut Routed,
) {
    let made = |province: u32| supply.get(&province).copied().unwrap_or(0.0).max(0.0);
    let wanted = |province: u32| demand.get(&province).copied().unwrap_or(0.0).max(0.0);
    let total_made: f32 = members.iter().map(|&p| made(p)).sum();
    let total_wanted: f32 = members.iter().map(|&p| wanted(p)).sum();
    if total_made <= EPSILON || total_wanted <= EPSILON {
        return;
    }
    // Everyone brought to the same share of what they want. A province that wants
    // nothing is not owed anything, and sends everything it has.
    let share = total_made / total_wanted;
    let mut to_send: BTreeMap<u32, f32> = BTreeMap::new();
    let mut to_take: BTreeMap<u32, f32> = BTreeMap::new();
    for &province in members {
        let surplus = made(province) - wanted(province) * share;
        if surplus > EPSILON {
            to_send.insert(province, surplus);
        } else if surplus < -EPSILON {
            to_take.insert(province, -surplus);
        }
    }
    let mut left: BTreeMap<u32, f32> = members
        .iter()
        .map(|&p| (p, capacity.get(&p).copied().unwrap_or(0.0)))
        .collect();

    // The most short go first, and each takes from whoever is nearest.
    let mut takers: Vec<u32> = to_take.keys().copied().collect();
    takers.sort_by(|a, b| to_take[b].total_cmp(&to_take[a]).then(a.cmp(b)));
    for taker in takers {
        // Every pass moves something or ends; the bound is only a seat belt.
        for _ in 0..members.len() * members.len() + 8 {
            let need = to_take[&taker];
            if need <= EPSILON || left[&taker] <= EPSILON {
                break;
            }
            let Some(path) = nearest_source(taker, next, &to_send, &left) else {
                break;
            };
            let source = path[0];
            // The ends use their throughput once; every province in between takes
            // the power in and sends it on, which is twice.
            let mut most = need
                .min(to_send[&source])
                .min(left[&source])
                .min(left[&taker]);
            for &through in &path[1..path.len() - 1] {
                most = most.min(left[&through] / 2.0);
            }
            if most <= EPSILON {
                break;
            }
            *left.get_mut(&source).unwrap() -= most;
            *left.get_mut(&taker).unwrap() -= most;
            for &through in &path[1..path.len() - 1] {
                *left.get_mut(&through).unwrap() -= 2.0 * most;
                *routed.used.entry(through).or_default() += 2.0 * most;
            }
            *to_send.get_mut(&source).unwrap() -= most;
            *to_take.get_mut(&taker).unwrap() -= most;
            *routed.sent.entry(source).or_default() += most;
            *routed.received.entry(taker).or_default() += most;
            *routed.used.entry(source).or_default() += most;
            *routed.used.entry(taker).or_default() += most;
        }
    }
}

/// The shortest way from a province that has power to spare to `taker`, through
/// provinces that can still pass something. The first province in the answer is the
/// source and the last is `taker`. `None` if every source is out of reach.
fn nearest_source(
    taker: u32,
    next: &BTreeMap<u32, BTreeSet<u32>>,
    to_send: &BTreeMap<u32, f32>,
    left: &BTreeMap<u32, f32>,
) -> Option<Vec<u32>> {
    let open = |province: u32| left.get(&province).copied().unwrap_or(0.0) > EPSILON;
    let mut came_from: BTreeMap<u32, u32> = BTreeMap::new();
    let mut queue = VecDeque::from([taker]);
    let mut seen = BTreeSet::from([taker]);
    while let Some(at) = queue.pop_front() {
        if at != taker && to_send.get(&at).copied().unwrap_or(0.0) > EPSILON {
            let mut path = vec![at];
            let mut back = at;
            while let Some(&before) = came_from.get(&back) {
                path.push(before);
                back = before;
            }
            return Some(path);
        }
        for &to in next.get(&at).into_iter().flatten() {
            if open(to) && seen.insert(to) {
                came_from.insert(to, at);
                queue.push_back(to);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(pairs: &[(u32, f32)]) -> BTreeMap<u32, f32> {
        pairs.iter().copied().collect()
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn without_links_nothing_moves() {
        let routed = route(
            &map(&[(1, 100.0)]),
            &map(&[(2, 50.0)]),
            &map(&[(1, 500.0), (2, 500.0)]),
            &[],
        );
        assert_eq!(routed, Routed::default());
    }

    #[test]
    fn a_link_carries_power_from_a_plant_to_a_province_that_wants_it() {
        // Plenty in 1, none in 2, and a wire between them with room for it.
        let routed = route(
            &map(&[(1, 100.0)]),
            &map(&[(1, 20.0), (2, 40.0)]),
            &map(&[(1, 500.0), (2, 500.0)]),
            &[(1, 2)],
        );
        // Sixty wanted, a hundred made: both brought to the same surplus, which
        // moves some of 1's power across.
        let share = 100.0 / 60.0;
        assert!(close(routed.received_by(2), 40.0 * share));
        assert!(close(routed.sent_by(1), 40.0 * share));
        assert!(close(routed.available(2, 0.0), 40.0 * share));
        assert!(close(routed.available(1, 100.0), 20.0 * share));
    }

    #[test]
    fn a_province_without_a_substation_is_not_on_the_grid() {
        let routed = route(
            &map(&[(1, 100.0)]),
            &map(&[(2, 40.0)]),
            &map(&[(1, 500.0)]),
            &[(1, 2)],
        );
        assert_eq!(routed, Routed::default());
    }

    #[test]
    fn what_a_province_sends_and_what_it_takes_in_share_its_capacity() {
        // 1 can pass 30 units in all, and the whole of that goes out.
        let routed = route(
            &map(&[(1, 100.0)]),
            &map(&[(2, 100.0)]),
            &map(&[(1, 30.0), (2, 500.0)]),
            &[(1, 2)],
        );
        assert!(close(routed.sent_by(1), 30.0), "{routed:?}");
        assert!(close(routed.received_by(2), 30.0));
        assert!(close(routed.used[&1], 30.0));
    }

    #[test]
    fn the_receiving_end_is_a_bottleneck_too() {
        let routed = route(
            &map(&[(1, 100.0)]),
            &map(&[(2, 100.0)]),
            &map(&[(1, 500.0), (2, 25.0)]),
            &[(1, 2)],
        );
        assert!(close(routed.received_by(2), 25.0), "{routed:?}");
        // So only that much left the plant.
        assert!(close(routed.sent_by(1), 25.0));
    }

    #[test]
    fn power_passed_through_a_province_costs_it_twice_over() {
        // New York to Ohio through Pennsylvania, and Pennsylvania can pass 60: it
        // takes in and sends out each unit, so only 30 get through.
        let (ny, pa, oh) = (1, 2, 3);
        let routed = route(
            &map(&[(ny, 200.0)]),
            &map(&[(oh, 200.0)]),
            &map(&[(ny, 500.0), (pa, 60.0), (oh, 500.0)]),
            &[(ny, pa), (pa, oh)],
        );
        assert!(close(routed.received_by(oh), 30.0), "{routed:?}");
        assert!(close(routed.used[&pa], 60.0));
        // Give Pennsylvania the room and the lot goes through.
        let routed = route(
            &map(&[(ny, 200.0)]),
            &map(&[(oh, 200.0)]),
            &map(&[(ny, 500.0), (pa, 500.0), (oh, 500.0)]),
            &[(ny, pa), (pa, oh)],
        );
        assert!(close(routed.received_by(oh), 200.0), "{routed:?}");
    }

    #[test]
    fn a_chain_is_only_as_good_as_its_narrowest_province() {
        let routed = route(
            &map(&[(1, 300.0)]),
            &map(&[(4, 300.0)]),
            &map(&[(1, 300.0), (2, 300.0), (3, 80.0), (4, 300.0)]),
            &[(1, 2), (2, 3), (3, 4)],
        );
        // 3 has to take in and send on: 40 units is all it can pass.
        assert!(close(routed.received_by(4), 40.0), "{routed:?}");
    }

    #[test]
    fn a_grid_spreads_a_shortage_evenly_where_the_wires_allow_it() {
        // Two provinces make 90 between them and want 180: each ends up with half
        // of what it wants, however the plants were split.
        let routed = route(
            &map(&[(1, 90.0)]),
            &map(&[(1, 60.0), (2, 120.0)]),
            &map(&[(1, 900.0), (2, 900.0)]),
            &[(1, 2)],
        );
        assert!(close(routed.available(1, 90.0), 30.0), "{routed:?}");
        assert!(close(routed.available(2, 0.0), 60.0));
    }

    #[test]
    fn separate_grids_do_not_share() {
        let routed = route(
            &map(&[(1, 100.0)]),
            &map(&[(1, 10.0), (3, 50.0)]),
            &map(&[(1, 500.0), (2, 500.0), (3, 500.0), (4, 500.0)]),
            &[(1, 2), (3, 4)],
        );
        // 2 and 4 have nothing to want; 3 is on a grid with no power in it.
        assert_eq!(routed.received_by(3), 0.0);
        assert_eq!(routed.received_by(4), 0.0);
    }

    #[test]
    fn a_province_takes_from_the_nearest_plant_first() {
        // 1 and 3 both have power; 2 sits between them wanting some, 2 is next
        // to both. Whichever it takes from, the total sent equals the total taken.
        let routed = route(
            &map(&[(1, 100.0), (3, 100.0)]),
            &map(&[(2, 100.0)]),
            &map(&[(1, 500.0), (2, 500.0), (3, 500.0)]),
            &[(1, 2), (2, 3)],
        );
        let sent: f32 = routed.sent.values().sum();
        let received: f32 = routed.received.values().sum();
        assert!(close(sent, received), "{routed:?}");
        // 200 made and 100 wanted: a province that makes none is brought up to twice
        // what it wants, and each plant sends all it has.
        assert!(close(routed.received_by(2), 200.0));
        assert!(close(routed.sent_by(1), 100.0) && close(routed.sent_by(3), 100.0));
    }

    #[test]
    fn nothing_made_or_nothing_wanted_means_nothing_moves() {
        let capacity = map(&[(1, 500.0), (2, 500.0)]);
        assert_eq!(
            route(&map(&[]), &map(&[(1, 5.0)]), &capacity, &[(1, 2)]),
            Routed::default()
        );
        assert_eq!(
            route(&map(&[(1, 5.0)]), &map(&[]), &capacity, &[(1, 2)]),
            Routed::default()
        );
    }
}
