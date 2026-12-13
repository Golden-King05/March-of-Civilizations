//! The parts of a country that are not joined by land.
//!
//! A country has one market, but a country is not always in one piece: Alaska, Hawaii, Puerto Rico and Guam are
//! the United States and none of them touch the rest of it. Goods do not walk across a sea. What a separated land
//! makes beyond what it uses has to be carried out of it, and what it lacks carried in, and that is shipping:
//! it takes **trade capacity**, the same trade capacity a country's imports and exports use (`docs/trade-and-ports.md`).
//!
//! # Lands
//!
//! A **land** is a set of one country's provinces that touch one another. A country with one is whole. With
//! several, the one with the most people is the **home** land, which the rest ship to and from.
//!
//! # What a separated land needs shipped
//!
//! For each good, what the land makes less what its buildings use less its share of what the country's households
//! take (by its share of the country's people): positive is surplus to carry out, negative is a want to carry in.
//! Everything that has to cross, added up, is what the land **needs** carried each week. It is carried if it has
//! the capacity: the capacity of its own ports, and the capacity of the home land's, which every separated land
//! shares. A land that needs more carried than its ports can carry gets the share they can, and:
//!
//! - **the surplus it could not send is lost**: the land makes it and nobody has it;
//! - **the want it could not bring in goes unmet**: its households and workplaces there go without, and what they
//!   would have bought is not bought.
//!
//! What is carried uses up the capacity of the ports at both ends, so that much less of the country's capacity is
//! left for its trade with other countries.
//!
//! # Provinces of several islands
//!
//! A province is one colour on the map, and a colour can be several islands: the Michigan Islands, Maui with Molokai and
//! Lanai, the Aaland archipelago. Such a province needs shipping **within itself**, between its main island and the
//! rest, and a country with a single province of many islands is no better off than one with many provinces of one
//! island each. What a province's outlying islands make and use is half again as much (`ISLAND_MIX`) traded with the
//! main island, in proportion to how much of the province they are: that is what its own ports have to carry, and what
//! they cannot is lost or goes without in the same way.

use std::collections::BTreeMap;

use crate::country::CountryTag;
use crate::economy::GoodId;

/// Splits every country's provinces into lands: provinces it holds that touch one another.
///
/// `owners` is who holds each province (by index), and `neighbours` the provinces that touch one.
pub fn lands_of<'a>(
    owners: &[Option<CountryTag>],
    neighbours: impl Fn(u32) -> &'a [u32],
) -> BTreeMap<CountryTag, Vec<Vec<u32>>> {
    let mut parent: Vec<u32> = (0..owners.len() as u32).collect();
    fn find(parent: &mut [u32], mut at: u32) -> u32 {
        while parent[at as usize] != at {
            parent[at as usize] = parent[parent[at as usize] as usize];
            at = parent[at as usize];
        }
        at
    }
    for (province, owner) in owners.iter().enumerate() {
        let Some(owner) = owner else { continue };
        for &other in neighbours(province as u32) {
            if owners.get(other as usize).copied().flatten() == Some(*owner) {
                let (a, b) = (find(&mut parent, province as u32), find(&mut parent, other));
                if a != b {
                    parent[a as usize] = b;
                }
            }
        }
    }
    let mut groups: BTreeMap<(CountryTag, u32), Vec<u32>> = BTreeMap::new();
    for (province, owner) in owners.iter().enumerate() {
        if let Some(owner) = owner {
            let root = find(&mut parent, province as u32);
            groups
                .entry((*owner, root))
                .or_default()
                .push(province as u32);
        }
    }
    let mut lands: BTreeMap<CountryTag, Vec<Vec<u32>>> = BTreeMap::new();
    for ((owner, _), provinces) in groups {
        lands.entry(owner).or_default().push(provinces);
    }
    lands
}

/// What one land of a country makes, uses and has, going into the sums.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LandBooks {
    /// The provinces in it.
    pub provinces: Vec<u32>,
    pub people: f64,
    /// Trade capacity its own ports make.
    pub port: f32,
    /// What its buildings make and use in a week, by good.
    pub made: BTreeMap<GoodId, f32>,
    pub used: BTreeMap<GoodId, f32>,
}

/// What the sums say about one land.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LandReport {
    pub provinces: Vec<u32>,
    pub people: f64,
    pub port: f32,
    /// Whether it is the home land.
    pub home: bool,
    /// Units a week that have to cross to or from the home land.
    pub need: f32,
    /// The share of that which its ports (and the home land's) can carry, 0 to 1.
    pub served: f32,
    /// Surplus it could not send, by good.
    pub lost: BTreeMap<GoodId, f32>,
    /// What it could not bring in, by good.
    pub unmet: BTreeMap<GoodId, f32>,
}

impl LandReport {
    /// The units a week that actually cross.
    pub fn carried(&self) -> f32 {
        self.need * self.served
    }
}

/// Works out what a country's separated lands need carried, and how much of it its ports can.
///
/// `household` is what the country's households want of each good in a week, which each land takes its share of by
/// its share of the country's people. Returns one report per land, the home land first; a country in one piece
/// gives a single report that needs nothing.
pub fn ship(lands: Vec<LandBooks>, household: &BTreeMap<GoodId, f32>) -> Vec<LandReport> {
    if lands.is_empty() {
        return Vec::new();
    }
    let total: f64 = lands.iter().map(|land| land.people).sum();
    let home = lands
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.people.total_cmp(&b.1.people).then(b.0.cmp(&a.0)))
        .map_or(0, |(index, _)| index);
    let mut reports: Vec<LandReport> = Vec::with_capacity(lands.len());
    let mut nets: Vec<BTreeMap<GoodId, f32>> = Vec::with_capacity(lands.len());
    for (index, land) in lands.into_iter().enumerate() {
        let share = if total > 0.0 {
            (land.people / total) as f32
        } else {
            0.0
        };
        let mut net: BTreeMap<GoodId, f32> = BTreeMap::new();
        if index != home {
            for (good, made) in &land.made {
                *net.entry(*good).or_default() += made;
            }
            for (good, used) in &land.used {
                *net.entry(*good).or_default() -= used;
            }
            for (good, wanted) in household {
                *net.entry(*good).or_default() -= wanted * share;
            }
        }
        let need: f32 = net.values().map(|amount| amount.abs()).sum();
        reports.push(LandReport {
            provinces: land.provinces,
            people: land.people,
            port: land.port,
            home: index == home,
            need,
            served: 1.0,
            lost: BTreeMap::new(),
            unmet: BTreeMap::new(),
        });
        nets.push(net);
    }
    // Each separated land is served as far as its own ports go.
    for report in reports.iter_mut().filter(|report| !report.home) {
        if report.need > 0.0 {
            report.served = (report.port / report.need).clamp(0.0, 1.0);
        }
    }
    // And the home land's ports are shared among them all.
    let carried: f32 = reports
        .iter()
        .filter(|report| !report.home)
        .map(LandReport::carried)
        .sum();
    let home_port = reports[home].port;
    if carried > home_port {
        let squeeze = if carried > 0.0 {
            home_port / carried
        } else {
            0.0
        };
        for report in reports.iter_mut().filter(|report| !report.home) {
            report.served *= squeeze;
        }
    }
    let carried: f32 = reports
        .iter()
        .filter(|report| !report.home)
        .map(LandReport::carried)
        .sum();
    // What was not carried is lost, or goes without.
    for (report, net) in reports.iter_mut().zip(&nets) {
        if report.home {
            report.need = carried;
            report.served = 1.0;
            continue;
        }
        let left = 1.0 - report.served;
        for (good, amount) in net {
            if *amount > 0.0 {
                report.lost.insert(*good, amount * left);
            } else if *amount < 0.0 {
                report.unmet.insert(*good, -amount * left);
            }
        }
    }
    // The home land first.
    reports.sort_by_key(|report| !report.home);
    reports
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOOD: GoodId = GoodId(1);
    const OIL: GoodId = GoodId(2);

    fn tag(code: &str) -> CountryTag {
        CountryTag::new(code).unwrap()
    }

    #[test]
    fn a_country_in_two_pieces_is_two_lands() {
        // 0-1 touch, 1-2 touch, 3 stands alone; 2 is somebody else's, so the American 0-1 and 3 are apart.
        let owners = vec![
            Some(tag("USA")),
            Some(tag("USA")),
            Some(tag("CAN")),
            Some(tag("USA")),
        ];
        let neighbours: Vec<Vec<u32>> = vec![vec![1], vec![0, 2], vec![1, 3], vec![2]];
        let lands = lands_of(&owners, |province| &neighbours[province as usize]);
        assert_eq!(lands[&tag("USA")].len(), 2);
        assert_eq!(lands[&tag("CAN")].len(), 1);
        assert!(lands[&tag("USA")].contains(&vec![0, 1]));
        assert!(lands[&tag("USA")].contains(&vec![3]));
    }

    fn books(people: f64, port: f32, made: f32, used: f32) -> LandBooks {
        LandBooks {
            provinces: vec![],
            people,
            port,
            made: [(FOOD, made)].into_iter().collect(),
            used: [(FOOD, used)].into_iter().collect(),
        }
    }

    #[test]
    fn a_whole_country_needs_nothing_carried() {
        let reports = ship(vec![books(1000.0, 0.0, 10.0, 5.0)], &BTreeMap::new());
        assert_eq!(reports.len(), 1);
        assert!(reports[0].home);
        assert_eq!(reports[0].need, 0.0);
    }

    #[test]
    fn an_island_with_no_port_loses_its_surplus_and_goes_without() {
        let household: BTreeMap<GoodId, f32> = [(FOOD, 100.0), (OIL, 0.0)].into_iter().collect();
        // A home of nine hundred and an island of a hundred that eats ten and grows none.
        let reports = ship(
            vec![books(900.0, 50.0, 90.0, 0.0), books(100.0, 0.0, 0.0, 0.0)],
            &household,
        );
        let island = &reports[1];
        assert!(!island.home);
        assert!((island.need - 10.0).abs() < 1e-3, "{}", island.need);
        assert_eq!(island.served, 0.0);
        assert!((island.unmet[&FOOD] - 10.0).abs() < 1e-3);
    }

    #[test]
    fn a_port_carries_what_it_can_and_the_rest_is_left() {
        let household: BTreeMap<GoodId, f32> = [(FOOD, 100.0)].into_iter().collect();
        // The island makes 30 and eats 10 of its own and its households take 10: 10 surplus to carry out.
        let reports = ship(
            vec![
                books(900.0, 100.0, 90.0, 0.0),
                books(100.0, 4.0, 30.0, 10.0),
            ],
            &household,
        );
        let island = &reports[1];
        assert!((island.need - 10.0).abs() < 1e-3, "{island:?}");
        assert!((island.served - 0.4).abs() < 1e-3);
        assert!((island.lost[&FOOD] - 6.0).abs() < 1e-3);
        assert!(
            (reports[0].need - 4.0).abs() < 1e-3,
            "the home ports carry the 4 as well"
        );
    }

    #[test]
    fn the_home_ports_are_shared_among_the_islands() {
        let household: BTreeMap<GoodId, f32> = [(FOOD, 100.0)].into_iter().collect();
        // Two islands each needing 10, each with ports to carry it all; the home ports carry only 10 together.
        let reports = ship(
            vec![
                books(800.0, 10.0, 80.0, 0.0),
                books(100.0, 20.0, 0.0, 0.0),
                books(100.0, 20.0, 0.0, 0.0),
            ],
            &household,
        );
        let carried: f32 = reports
            .iter()
            .filter(|r| !r.home)
            .map(|r| r.carried())
            .sum();
        assert!((carried - 10.0).abs() < 1e-3, "{carried}");
        for island in reports.iter().filter(|r| !r.home) {
            assert!((island.served - 0.5).abs() < 1e-3, "{island:?}");
        }
    }
    #[test]
    fn a_province_of_one_island_needs_nothing_and_a_scattered_one_needs_ports() {
        let whole = Archipelago {
            pieces: 1,
            main_share: 1.0,
        };
        assert_eq!(ship_island(1, whole, 100.0, 100.0, 0.0).need, 0.0);
        assert_eq!(ship_island(1, whole, 100.0, 100.0, 0.0).served, 1.0);
        // A third of the province is on outlying islands: half of a third of 200 is carried, both ways.
        let scattered = Archipelago {
            pieces: 4,
            main_share: 2.0 / 3.0,
        };
        let none = ship_island(1, scattered, 100.0, 100.0, 0.0);
        assert!((none.need - 200.0 / 6.0).abs() < 1e-3, "{none:?}");
        assert_eq!(none.served, 0.0);
        assert!((none.lost() - (1.0 / 3.0) * 0.5).abs() < 1e-4);
        // Ports for all of it: nothing is lost.
        let ported = ship_island(1, scattered, 100.0, 100.0, 1000.0);
        assert_eq!(ported.served, 1.0);
        assert_eq!(ported.lost(), 0.0);
        // Half the capacity it takes (both ends) serves half.
        let half = ship_island(1, scattered, 100.0, 100.0, none.need);
        assert!((half.served - 0.5).abs() < 1e-3, "{half:?}");
    }
}

/// How much of what the outlying islands of a province make, use and want is exchanged with its main island.
pub const ISLAND_MIX: f32 = 0.5;

/// A province made of several islands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Archipelago {
    /// How many islands.
    pub pieces: u8,
    /// The share of its land on its biggest island.
    pub main_share: f32,
}

impl Archipelago {
    /// The share of the province that is not on its main island.
    pub fn outlying(self) -> f32 {
        (1.0 - self.main_share).clamp(0.0, 1.0)
    }
}

/// What the sums say about one province of several islands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IslandReport {
    pub province: u32,
    pub pieces: u8,
    /// The share of the province that is outlying.
    pub outlying: f32,
    /// Units a week that have to cross between its islands.
    pub need: f32,
    /// What its own ports can carry.
    pub port: f32,
    /// The share of the need that is carried, 0 to 1.
    pub served: f32,
}

impl IslandReport {
    /// The units a week that cross.
    pub fn carried(&self) -> f32 {
        self.need * self.served
    }

    /// The share of the province's output and of its households' wants that is lost for want of ships.
    pub fn lost(&self) -> f32 {
        (1.0 - self.served) * self.outlying * ISLAND_MIX
    }
}

/// Works out what a province of several islands needs carried between them and how much its ports carry. `turnover`
/// is what its buildings make and use in a week, `household` what its people want; both ends of every crossing use the
/// ports' capacity.
pub fn ship_island(
    province: u32,
    archipelago: Archipelago,
    turnover: f32,
    household: f32,
    port: f32,
) -> IslandReport {
    let outlying = archipelago.outlying();
    let need = outlying * ISLAND_MIX * (turnover + household).max(0.0);
    let served = if need <= 0.0 {
        1.0
    } else {
        (port / (2.0 * need)).clamp(0.0, 1.0)
    };
    IslandReport {
        province,
        pieces: archipelago.pieces,
        outlying,
        need,
        port,
        served,
    }
}
