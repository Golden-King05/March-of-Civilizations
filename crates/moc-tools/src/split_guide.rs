//! Which provinces should be split, and why.
//!
//! The hand-drawn map is a first version: some provinces are rural squares that
//! are fine as they are, and others are lumps that hide real differences, like a
//! whole metropolitan area as one province or an entire state as one. This module
//! decides which are which, so the map editor can show them as a guide layer and
//! whoever is drawing the next version knows where to cut first.
//!
//! A province is flagged for one or more reasons:
//!
//! - **Curated.** A hand-written note for a province whose problem is known: the
//!   lumped New York metro, Los Angeles and its dozen different peoples, the
//!   province that holds both Lancaster's Amish and the state capital, or the
//!   one province that is all of Quảng Bình and hides the Rục in its north-west.
//! - **Lumped metro.** A very large population in one province: a metro area of
//!   several different towns, suburbs and neighbourhoods. This works for the whole
//!   world, because it needs only the population table.
//! - **A whole state.** One province that is most of its state (or country), so
//!   the state has no internal structure at all.
//! - **Large and mixed.** A big province in which four or more peoples each hold a
//!   tenth or more, or whose leading culture has no real majority: wherever the
//!   people change inside a province, the province boundary cannot follow them.
//!   Only provinces whose peoples have been written can be judged this way, which
//!   today is the United States in 2016; the rest of the world is flagged on
//!   population and size alone until its peoples are written.
//!
//! Priority 1 is a curated province or one of ten million people or more. Priority 2
//! is five million or more, a whole state, or large with four or more peoples.
//! Priority 3 is two and a half million or more, or large with no clear majority.
//! The thresholds are public so the generator and its tests agree on them.

/// A province with 2016 population at least this large is a lumped metro.
pub const LUMPED_METRO_POPULATION: u64 = 2_500_000;

/// A lumped metro this large is more urgent.
pub const BIG_METRO_POPULATION: u64 = 5_000_000;

/// And this large, the most urgent. About sixty provinces in the world.
pub const HUGE_METRO_POPULATION: u64 = 10_000_000;

/// A province whose written peoples add up to less than this is one the world
/// has not been written for yet, however much `other` it has.
pub const WRITTEN: f32 = 0.5;

/// A province at least this large, in square degrees, is big enough that a mix of
/// peoples inside it matters. Provinces run from nothing to about 2.7, the median
/// is 0.55, and the rural squares sit around 1.2, so this keeps the bigger half
/// of the map's provinces and leaves the cities' tight cells alone.
pub const LARGE_AREA: f32 = 1.0;

/// A culture counts as present in a province at this share.
pub const PRESENT: f32 = 0.10;

/// How many peoples must be present for a large province to be "mixed".
pub const MIXED_PEOPLES: usize = 4;

/// A leading culture with less than this share has no real majority.
pub const NO_MAJORITY: f32 = 0.35;

/// A province this large a part of its state is "a whole state".
pub const WHOLE_STATE_SHARE: f32 = 0.6;

/// A state at least this large, in square degrees, is worth more than one province.
pub const STATE_WORTH_SPLITTING: f32 = 2.0;

/// Provinces whose problem is known, as `(state key, province name, note)`.
pub const CURATED: &[(&str, &str, &str)] = &[
    (
        "vnm_qu_ng_binh",
        "Đồng Hới",
        "All of Quảng Bình in one province. Minh Hóa district in its north-west, on the Lao border, holds the Rục, a few hundred people who are in the game at their true size and cannot be seen until Minh Hóa is cut out of the province.",
    ),
    (
        "usa_new_york",
        "Manhattan (New York)",
        "The whole New York metro in one province: Manhattan, the Bronx, Brooklyn and Queens, Long Island and the New Jersey side. Italian, Jewish, Puerto Rican, Dominican, Chinese, Haitian and Black New York are all different neighbourhoods.",
    ),
    (
        "usa_california",
        "Los Angeles",
        "The whole LA basin: Koreatown, the San Gabriel Valley's Chinese Americans, South LA, the San Fernando Valley, Little Saigon's neighbours and the Armenians of Glendale are one province.",
    ),
    (
        "usa_illinois",
        "Chicago",
        "Chicago's South Side, Pilsen's Mexican Americans, the Polish northwest side, the Irish southwest side and the suburbs in one province.",
    ),
    (
        "usa_massachusetts",
        "Boston",
        "Boston, the Irish South Shore, Lowell and Lawrence's Dominicans and Franco-Americans, and Worcester in one province.",
    ),
    (
        "usa_michigan",
        "Detroit",
        "Detroit itself, Dearborn's Arab Americans, Hamtramck's Poles, Oakland County and the Appalachian migrants' towns are one province, and Detroit is a Black hub inside a mostly white metro.",
    ),
    (
        "usa_pennsylvania",
        "Harrisburg",
        "Lancaster County's Amish, the Susquehanna capital and the Dutch Country: three different peoples in one province.",
    ),
    (
        "usa_pennsylvania",
        "Philadelphia",
        "Philadelphia's Black, Italian, Irish and Puerto Rican neighbourhoods and Delaware County's Irish suburbs in one province.",
    ),
    (
        "usa_texas",
        "San Antonio",
        "San Antonio's Tejanos, the Hill Country Germans and the Rio Grande corridor share one province.",
    ),
    (
        "usa_texas",
        "Houston",
        "Houston, the Golden Triangle's Cajuns, Sugar Land's Chinese and Indian Americans and the Gulf coast's Vietnamese fishermen in one province.",
    ),
    (
        "usa_texas",
        "Dallas",
        "Dallas, Fort Worth's cowtown, Irving's Mexican Americans and Plano's Indian and Korean Americans in one province.",
    ),
    (
        "usa_florida",
        "Miami",
        "Miami-Dade's Cubans, Little Haiti, Miami Beach's retirees and Broward's Jewish and Caribbean suburbs in one province.",
    ),
    (
        "usa_georgia",
        "Atlanta",
        "Atlanta's Black core, Gwinnett's Korean and Indian Americans, and the Appalachian foothills north of the city in one province.",
    ),
    (
        "usa_california",
        "San Francisco (California)",
        "San Francisco's Chinatown, Oakland's Black hub, Daly City's Filipinos and the Peninsula's suburbs in one province.",
    ),
    (
        "usa_california",
        "San Jose (California)",
        "San Jose's Vietnamese and Indian Americans, the Peninsula and the Santa Cruz coast in one province.",
    ),
    (
        "usa_maryland",
        "Washington,  D.C.",
        "Washington, Baltimore, Prince George's County's Black suburbs, the Salvadorans of Langley Park and rural Maryland are all one province: the whole state.",
    ),
    (
        "usa_new_jersey",
        "Trenton",
        "The whole of New Jersey in one province: Newark's Portuguese, Jersey City's Indians and Egyptians, Union City's Cubans, the Italian shore and Lakewood's Hasidim.",
    ),
    (
        "usa_connecticut",
        "Bridgeport",
        "The whole of Connecticut in one province: Hartford's Puerto Ricans, New Haven's Italians, Fairfield County's commuters and the eastern farm towns.",
    ),
    (
        "usa_hawaii",
        "Honolulu",
        "Oahu's Japanese, Filipino, Native Hawaiian, Samoan and Chinese communities and the military bases in one province.",
    ),
    (
        "usa_alaska",
        "Anchorage",
        "Anchorage, the Mat-Su valley, the Kenai and the Dena'ina and Alutiiq villages of Cook Inlet in one province.",
    ),
    (
        "usa_ohio",
        "Mansfield",
        "Holmes County's Amish, Mansfield and the Appalachian foothills in one province.",
    ),
    (
        "usa_minnesota",
        "Minneapolis",
        "Minneapolis, St. Paul's Hmong, the Somali and Swedish neighbourhoods and the suburbs in one province.",
    ),
    (
        "usa_louisiana",
        "New Orleans",
        "New Orleans, its Vietnamese east, the Irish Channel, the river parishes and the Florida parishes in one province.",
    ),
    (
        "usa_arizona",
        "Phoenix",
        "Phoenix, Mesa's Latter-day Saints, Scottsdale and the Gila River reservation in one province.",
    ),
    (
        "usa_colorado",
        "Denver",
        "Denver, Boulder, the Front Range suburbs and the Greeley meatpacking towns in one province.",
    ),
    (
        "usa_new_mexico",
        "Albuquerque",
        "Albuquerque, the Rio Grande Pueblos, the Hispano villages of the north and the Navajo border country in one province.",
    ),
];

/// What the generator knows about one province.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub name: String,
    pub state: String,
    /// Three-letter country tag, or empty.
    pub country: String,
    pub hex: String,
    /// 2016 population.
    pub population: u64,
    /// Area in square degrees.
    pub area: f32,
    /// This province's share of its whole state's area, 0 to 1.
    pub state_share: f32,
    /// The whole state's area in square degrees.
    pub state_area: f32,
    /// Who lives here in 2016, largest first, as fractions of one.
    pub shares: Vec<(String, f32)>,
}

/// Why a province was flagged, and how urgently.
#[derive(Debug, Clone, PartialEq)]
pub struct Flag {
    /// 1 is most urgent.
    pub priority: u8,
    pub reasons: Vec<String>,
}

/// Decides whether a province should be split. `None` for one that is fine.
pub fn assess(candidate: &Candidate) -> Option<Flag> {
    let mut priority = 3u8;
    let mut reasons = Vec::new();

    if let Some((_, _, note)) = CURATED
        .iter()
        .find(|(state, name, _)| *state == candidate.state && *name == candidate.name)
    {
        priority = 1;
        reasons.push((*note).to_owned());
    }

    if candidate.population >= LUMPED_METRO_POPULATION {
        let tier = if candidate.population >= HUGE_METRO_POPULATION {
            1
        } else if candidate.population >= BIG_METRO_POPULATION {
            2
        } else {
            3
        };
        priority = priority.min(tier);
        reasons.push(format!(
            "Lumped metro: {} people in one province.",
            million(candidate.population)
        ));
    }

    if candidate.state_area >= STATE_WORTH_SPLITTING && candidate.state_share >= WHOLE_STATE_SHARE {
        priority = priority.min(2);
        reasons.push(format!(
            "A whole state: this province is {:.0}% of its state (or country), so it has no internal structure.",
            candidate.state_share * 100.0
        ));
    }

    if candidate.area >= LARGE_AREA {
        let present = candidate
            .shares
            .iter()
            .filter(|(_, share)| *share >= PRESENT)
            .count();
        let leader = candidate.shares.first().map_or(0.0, |(_, share)| *share);
        if present >= MIXED_PEOPLES {
            priority = priority.min(2);
            reasons.push(format!(
                "Large and mixed: {present} peoples each hold a tenth or more across {:.0} square degrees.",
                candidate.area
            ));
        } else if leader < NO_MAJORITY && !candidate.shares.is_empty() {
            reasons.push(format!(
                "Large with no clear majority: the biggest people holds {:.0}% across {:.0} square degrees.",
                leader * 100.0,
                candidate.area
            ));
        }
    }

    (!reasons.is_empty()).then_some(Flag { priority, reasons })
}

/// Signed area of a ring; positive when counter-clockwise.
fn signed_area(ring: &[[f32; 2]]) -> f64 {
    let mut sum = 0.0f64;
    for (index, a) in ring.iter().enumerate() {
        let b = ring[(index + 1) % ring.len()];
        sum += f64::from(a[0]) * f64::from(b[1]) - f64::from(b[0]) * f64::from(a[1]);
    }
    sum / 2.0
}

fn ring_contains(ring: &[[f32; 2]], point: [f32; 2]) -> bool {
    let mut inside = false;
    let mut previous = ring[ring.len() - 1];
    for &current in ring {
        let crosses = (current[1] > point[1]) != (previous[1] > point[1]);
        if crosses
            && point[0]
                < (previous[0] - current[0]) * (point[1] - current[1]) / (previous[1] - current[1])
                    + current[0]
        {
            inside = !inside;
        }
        previous = current;
    }
    inside
}

fn closed(ring: &[[f32; 2]]) -> serde_json::Value {
    let mut points: Vec<serde_json::Value> = ring
        .iter()
        .map(|p| serde_json::json!([round(p[0]), round(p[1])]))
        .collect();
    if let Some(first) = points.first().cloned() {
        points.push(first);
    }
    serde_json::Value::Array(points)
}

fn round(value: f32) -> f64 {
    (f64::from(value) * 1000.0).round() / 1000.0
}

/// A province outline as GeoJSON geometry: solid rings are counter-clockwise,
/// holes clockwise, as `moc_map::trace` winds them. A hole goes to the first
/// solid ring that contains it.
pub fn geometry(rings: &[Vec<[f32; 2]>]) -> serde_json::Value {
    let mut polygons: Vec<(Vec<[f32; 2]>, Vec<Vec<[f32; 2]>>)> = Vec::new();
    for ring in rings.iter().filter(|ring| ring.len() >= 3) {
        if signed_area(ring) > 0.0 {
            polygons.push((ring.clone(), Vec::new()));
        }
    }
    for ring in rings.iter().filter(|ring| ring.len() >= 3) {
        if signed_area(ring) <= 0.0
            && let Some((_, holes)) = polygons
                .iter_mut()
                .find(|(outer, _)| ring_contains(outer, ring[0]))
        {
            holes.push(ring.clone());
        }
    }
    let coordinates: Vec<serde_json::Value> = polygons
        .iter()
        .map(|(outer, holes)| {
            let mut all = vec![closed(outer)];
            all.extend(holes.iter().map(|hole| closed(hole)));
            serde_json::Value::Array(all)
        })
        .collect();
    match coordinates.len() {
        1 => serde_json::json!({"type": "Polygon", "coordinates": coordinates[0]}),
        _ => serde_json::json!({"type": "MultiPolygon", "coordinates": coordinates}),
    }
}

/// One GeoJSON feature for a flagged province.
pub fn feature(candidate: &Candidate, flag: &Flag, rings: &[Vec<[f32; 2]>]) -> serde_json::Value {
    let peoples: Vec<String> = candidate
        .shares
        .iter()
        .take(5)
        .map(|(culture, share)| format!("{culture} {:.0}%", share * 100.0))
        .collect();
    serde_json::json!({
        "type": "Feature",
        "properties": {
            "name": candidate.name,
            "hex": candidate.hex,
            "state": candidate.state,
            "country": candidate.country,
            "priority": flag.priority,
            "note": flag.reasons.join(" "),
            "population_2016": candidate.population,
            "area_deg2": (f64::from(candidate.area) * 10.0).round() / 10.0,
            "peoples": peoples.join(", "),
        },
        "geometry": geometry(rings),
    })
}

/// The peoples of a province that have actually been written, largest first, with
/// the placeholder removed. A province that is mostly placeholder returns none,
/// since a lone written group of a few hundred people says nothing about whether
/// the province is mixed.
pub fn written_shares(all: Vec<(String, f32)>) -> Vec<(String, f32)> {
    let written: Vec<(String, f32)> = all
        .into_iter()
        .filter(|(culture, _)| culture != "other")
        .collect();
    if written.iter().map(|(_, share)| share).sum::<f32>() < WRITTEN {
        return Vec::new();
    }
    written
}

fn million(people: u64) -> String {
    format!("{:.1} million", people as f64 / 1_000_000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(name: &str) -> Candidate {
        Candidate {
            name: name.to_owned(),
            state: "usa_test".to_owned(),
            country: "USA".to_owned(),
            hex: "112233".to_owned(),
            population: 50_000,
            area: 0.3,
            state_share: 0.1,
            state_area: 30.0,
            shares: vec![("midwesterner".to_owned(), 0.9)],
        }
    }

    #[test]
    fn geometry_keeps_holes_with_their_solid_ring() {
        let outer = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let hole = vec![[2.0, 2.0], [2.0, 4.0], [4.0, 4.0], [4.0, 2.0]];
        let island = vec![[20.0, 0.0], [22.0, 0.0], [22.0, 2.0], [20.0, 2.0]];
        let one = geometry(&[outer.clone(), hole.clone()]);
        assert_eq!(one["type"], "Polygon");
        assert_eq!(
            one["coordinates"].as_array().unwrap().len(),
            2,
            "outer and hole"
        );
        // Rings are closed.
        let first = &one["coordinates"][0];
        assert_eq!(first[0], first[first.as_array().unwrap().len() - 1]);
        let many = geometry(&[outer, hole, island]);
        assert_eq!(many["type"], "MultiPolygon");
        assert_eq!(many["coordinates"][0].as_array().unwrap().len(), 2);
        assert_eq!(many["coordinates"][1].as_array().unwrap().len(), 1);
    }

    #[test]
    fn a_feature_carries_what_the_editor_shows() {
        let mut metro = candidate("Bigtown");
        metro.population = 12_000_000;
        metro.shares = vec![("midwesterner".into(), 0.5), ("amish".into(), 0.2)];
        let flag = assess(&metro).unwrap();
        let ring = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
        let value = feature(&metro, &flag, &[ring]);
        assert_eq!(value["properties"]["hex"], "112233");
        assert_eq!(value["properties"]["priority"], 1);
        assert!(
            value["properties"]["peoples"]
                .as_str()
                .unwrap()
                .contains("midwesterner 50%")
        );
    }

    #[test]
    fn the_rest_of_the_world_is_flagged_without_any_peoples() {
        let mut dhaka = candidate("Dhaka");
        dhaka.state = "bgd_dhaka".to_owned();
        dhaka.country = "BGD".to_owned();
        dhaka.population = 14_000_000;
        dhaka.shares = Vec::new();
        assert_eq!(assess(&dhaka).unwrap().priority, 1);
        // A large unwritten province is not "mixed" or "without a majority".
        let mut empty = candidate("Emptyland");
        empty.area = 1.5;
        empty.shares = Vec::new();
        assert_eq!(assess(&empty), None);
    }

    #[test]
    fn the_rucs_province_is_curated_and_a_lone_written_group_does_not_count() {
        let mut quang_binh = candidate("Đồng Hới");
        quang_binh.state = "vnm_qu_ng_binh".to_owned();
        quang_binh.country = "VNM".to_owned();
        quang_binh.area = 1.4;
        quang_binh.state_share = 1.0;
        quang_binh.state_area = 1.4;
        let flag = assess(&quang_binh).expect("Minh Hóa is on the list");
        assert_eq!(flag.priority, 1);
        assert!(flag.reasons[0].contains("Minh Hóa"));
        // 700 Rục and the rest unwritten is not a province with one people in it.
        let shares = written_shares(vec![("other".into(), 0.9994), ("ruc".into(), 0.0006)]);
        assert!(shares.is_empty());
        // A properly written province keeps its peoples, minus the placeholder.
        let kept = written_shares(vec![
            ("a".into(), 0.7),
            ("other".into(), 0.1),
            ("b".into(), 0.2),
        ]);
        assert_eq!(kept.len(), 2);
    }

    #[test]
    fn an_ordinary_province_is_fine() {
        assert_eq!(assess(&candidate("Quiet County")), None);
    }

    #[test]
    fn a_lumped_metro_is_more_urgent_the_bigger_it_is() {
        let mut metro = candidate("Bigtown");
        for (people, priority) in [(2_600_000, 3), (5_100_000, 2), (12_000_000, 1)] {
            metro.population = people;
            let flag = assess(&metro).expect("a metro of millions is flagged");
            assert_eq!(flag.priority, priority, "{people} people");
        }
        metro.population = 2_400_000;
        assert_eq!(assess(&metro), None, "under two and a half million is fine");
        metro.population = 4_200_000;
        let flag = assess(&metro).unwrap();
        assert!(
            flag.reasons[0].contains("4.2 million"),
            "{:?}",
            flag.reasons
        );
    }

    #[test]
    fn a_province_that_is_a_whole_state_is_flagged_but_a_tiny_state_is_not() {
        let mut whole = candidate("Wholestate");
        whole.state_share = 0.9;
        whole.state_area = 5.0;
        assert_eq!(assess(&whole).unwrap().priority, 2);
        // A state too small to split into anything useful is left alone.
        let mut tiny = candidate("Tiny");
        tiny.state_share = 1.0;
        tiny.state_area = 0.5;
        assert_eq!(assess(&tiny), None);
    }

    #[test]
    fn a_large_province_with_many_peoples_is_flagged_second() {
        let mut mixed = candidate("Mixedland");
        mixed.area = 1.5;
        mixed.shares = vec![
            ("a".into(), 0.30),
            ("b".into(), 0.25),
            ("c".into(), 0.20),
            ("d".into(), 0.15),
            ("e".into(), 0.10),
        ];
        let flag = assess(&mixed).expect("a big province of five peoples");
        assert_eq!(flag.priority, 2);
        assert!(flag.reasons[0].contains("5 peoples"));
        // The same mix in a small province is not worth the trouble.
        mixed.area = 0.3;
        assert_eq!(assess(&mixed), None);
    }

    #[test]
    fn a_large_province_with_no_majority_is_flagged_even_with_few_peoples() {
        let mut split = candidate("Splitland");
        split.area = 1.5;
        split.shares = vec![("a".into(), 0.34), ("b".into(), 0.33), ("c".into(), 0.33)];
        let flag = assess(&split).unwrap();
        assert_eq!(flag.priority, 3);
        assert!(flag.reasons[0].contains("no clear majority"));
    }

    #[test]
    fn a_curated_province_carries_its_hand_written_note() {
        let mut curated = candidate("Los Angeles");
        curated.state = "usa_california".to_owned();
        let flag = assess(&curated).expect("Los Angeles is on the curated list");
        assert_eq!(flag.priority, 1);
        assert!(flag.reasons[0].contains("Koreatown"));
        // Same name in a different state is not the curated province.
        curated.state = "usa_elsewhere".to_owned();
        assert_eq!(assess(&curated), None);
    }

    #[test]
    fn reasons_accumulate_and_the_strongest_priority_wins() {
        let mut both = candidate("Everything");
        both.population = 12_000_000;
        both.area = 1.5;
        both.shares = vec![
            ("a".into(), 0.3),
            ("b".into(), 0.3),
            ("c".into(), 0.2),
            ("d".into(), 0.2),
        ];
        let flag = assess(&both).unwrap();
        assert_eq!(flag.priority, 1);
        assert!(flag.reasons.len() >= 2);
    }
}
