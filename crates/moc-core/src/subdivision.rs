//! Sharing out a province when a sub-province is split off it.
//!
//! A province can be drawn as several sub-provinces (`moc_map::subprovinces`), which are only a map until the
//! game needs one of them to be a place of its own: a city that becomes independent, say, without the map
//! having had a province for it. Then the new province has to be given its part of everything the old one
//! has, and the rule is this: **every sub-province of a province counts the same, so one split off from a
//! province of `n` takes one `n`th of it** — of its people, its buildings, its land and deposits, and what it
//! makes. Split one off a province of five and it takes a fifth. Split another off what is left, which is
//! four, and it takes a quarter of that, which is the same fifth of what there was at first. Split every one
//! off and each has had an equal part, and the last takes all that is left.
//!
//! Whole things do not divide: a fifth of three buildings is not a number. The share is worked out with a
//! running carry, so that what is left over from one thing is counted towards the next, and the parts always
//! add up to the whole: nothing is made and nothing is lost.
//!
//! This module is the rule on its own. Putting it into effect in a game, with a new province and a country to
//! hold it, is the game state's business ([`crate::GameState::split_province`]).

use crate::industry::Pools;

/// The part of a province that one sub-province takes when it is one of `subs`.
pub fn fraction(subs: usize) -> f64 {
    1.0 / subs.max(1) as f64
}

/// Takes the share of a whole number of things, and what is left. The two add up to `amount`, and a share
/// of a half or more of a thing rounds up to it.
pub fn take(amount: u32, subs: usize) -> (u32, u32) {
    let taken = ((f64::from(amount) * fraction(subs)) + 0.5).floor() as u32;
    let taken = taken.min(amount);
    (taken, amount - taken)
}

/// A share worked out thing by thing, carrying what is left over from one to the next, so that many small
/// things (a building of each of twenty kinds) still come to about their fraction between them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Share {
    fraction: f64,
    carry: f64,
}

impl Share {
    /// The share one sub-province of `subs` takes.
    pub fn new(subs: usize) -> Self {
        Self {
            fraction: fraction(subs),
            carry: 0.0,
        }
    }

    /// How many of `amount` things this share takes, and carries the rest on.
    pub fn of(&mut self, amount: u32) -> u32 {
        let exact = f64::from(amount) * self.fraction + self.carry;
        let taken = (exact + 1e-9).floor().clamp(0.0, f64::from(amount));
        self.carry = exact - taken;
        taken as u32
    }
}

/// How the land and deposits of a province are shared out: what the sub-province takes, and what is left.
pub fn split_pools(pools: Pools, subs: usize) -> (Pools, Pools) {
    let mut taken = Pools::default();
    let mut left = pools;
    let share = |amount: u32, into: &mut u32, from: &mut u32| {
        let (part, rest) = take(amount, subs);
        *into = part;
        *from = rest;
    };
    share(
        pools.productive_land,
        &mut taken.productive_land,
        &mut left.productive_land,
    );
    share(
        pools.marine_space,
        &mut taken.marine_space,
        &mut left.marine_space,
    );
    share(
        pools.wilderness,
        &mut taken.wilderness,
        &mut left.wilderness,
    );
    share(pools.forest, &mut taken.forest, &mut left.forest);
    share(
        pools.surface_mine,
        &mut taken.surface_mine,
        &mut left.surface_mine,
    );
    share(pools.mineshaft, &mut taken.mineshaft, &mut left.mineshaft);
    share(pools.bore_well, &mut taken.bore_well, &mut left.bore_well);
    share(pools.oil_well, &mut taken.oil_well, &mut left.oil_well);
    share(pools.quarry, &mut taken.quarry, &mut left.quarry);
    (taken, left)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_of_five_takes_a_fifth() {
        assert_eq!(take(100, 5), (20, 80));
        assert!((fraction(5) - 0.2).abs() < 1e-12);
        // A province nobody has cut up is one piece, which is all of it.
        assert_eq!(take(100, 1), (100, 0));
        assert_eq!(take(100, 0), (100, 0));
    }

    #[test]
    fn splitting_them_off_one_by_one_gives_each_an_equal_part() {
        // A province of 5 subs with 1,000 people: each of the five takes a fifth of the original.
        let mut left = 1000u32;
        let mut parts = Vec::new();
        for subs in (1..=5).rev() {
            let (taken, rest) = take(left, subs);
            parts.push(taken);
            left = rest;
        }
        assert_eq!(parts, vec![200, 200, 200, 200, 200]);
        assert_eq!(left, 0);
    }

    #[test]
    fn the_parts_always_add_up_to_the_whole() {
        for amount in [0u32, 1, 2, 3, 7, 99, 1001, 123_457] {
            for subs in 1..=9 {
                let (taken, left) = take(amount, subs);
                assert_eq!(taken + left, amount, "{amount} among {subs}");
            }
            // And splitting every one off, whatever the rounding, leaves none behind and makes none.
            let mut left = amount;
            let mut total = 0;
            for subs in (1..=6).rev() {
                let (taken, rest) = take(left, subs);
                total += taken;
                left = rest;
            }
            assert_eq!(total, amount);
        }
    }

    #[test]
    fn many_small_things_still_come_to_about_their_fraction() {
        // Twenty kinds of building, one of each, to a fifth: none of them is a fifth of a building, but
        // between them four go, not none.
        let mut share = Share::new(5);
        let taken: u32 = (0..20).map(|_| share.of(1)).sum();
        assert_eq!(taken, 4);
        // And it never takes more than there is.
        let mut share = Share::new(2);
        assert_eq!(share.of(0), 0);
        assert_eq!(share.of(1) + share.of(1), 1);
    }

    #[test]
    fn land_and_deposits_are_shared_the_same_way() {
        let pools = Pools {
            productive_land: 10,
            forest: 5,
            mineshaft: 7,
            oil_well: 1,
            ..Pools::default()
        };
        let (taken, left) = split_pools(pools, 5);
        assert_eq!(
            (
                taken.productive_land,
                taken.forest,
                taken.mineshaft,
                taken.oil_well
            ),
            (2, 1, 1, 0)
        );
        assert_eq!(taken.productive_land + left.productive_land, 10);
        assert_eq!(taken.forest + left.forest, 5);
        assert_eq!(taken.mineshaft + left.mineshaft, 7);
        assert_eq!(taken.oil_well + left.oil_well, 1);
    }
}
