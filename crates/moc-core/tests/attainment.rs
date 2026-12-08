//! The shipped schooling data must load and say what the design says: a province's
//! schooling follows who lives in it, how big it is, and what is known of its state.

use moc_core::attainment::ProvinceInput;
use moc_core::{CountryTag, Cultures};

fn cultures() -> Cultures {
    Cultures::load(std::path::Path::new("../../assets")).expect("the shipped cultures must load")
}

fn usa() -> CountryTag {
    "USA".parse().unwrap()
}

fn province(
    id: u32,
    state: &str,
    name: &str,
    population: u64,
    who: &[(&str, f32)],
) -> ProvinceInput {
    ProvinceInput {
        province: id,
        country: usa(),
        state: state.to_owned(),
        name: name.to_owned(),
        population,
        cultures: who.iter().map(|(c, s)| ((*c).to_owned(), *s)).collect(),
    }
}

fn degrees(shares: &[f64; 4]) -> f64 {
    shares[2] + shares[3]
}

#[test]
fn every_split_is_a_whole_and_none_is_left_uneducated() {
    let cultures = cultures();
    let inputs = vec![
        province(
            1,
            "usa_new_york",
            "Manhattan (New York)",
            17_000_000,
            &[("yankee", 1.0)],
        ),
        province(
            2,
            "usa_west_virginia",
            "Charleston (West Virginia)",
            570_000,
            &[("appalachian", 1.0)],
        ),
        province(
            3,
            "usa_west_virginia",
            "Nowhere",
            0,
            &[("appalachian", 1.0)],
        ),
    ];
    let shares = cultures.attainment().start_shares(&inputs);
    for id in 1..=3 {
        let split = shares[&id];
        assert!((split.iter().sum::<f64>() - 1.0).abs() < 1e-9, "{split:?}");
        assert!(split[0] < 0.9, "{split:?}");
    }
    // An empty province still gets a split like its neighbours', not the default.
    assert!(shares[&3][0] < 0.5);
}

#[test]
fn a_big_city_is_more_schooled_than_the_hills_of_its_country() {
    let cultures = cultures();
    let inputs = vec![
        province(
            1,
            "usa_new_york",
            "Manhattan (New York)",
            17_000_000,
            &[("yankee", 1.0)],
        ),
        province(
            2,
            "usa_west_virginia",
            "Charleston (West Virginia)",
            570_000,
            &[("yankee", 1.0)],
        ),
    ];
    let shares = cultures.attainment().start_shares(&inputs);
    // The same people, only the place differs.
    assert!(degrees(&shares[&1]) > degrees(&shares[&2]) * 1.4);
}

#[test]
fn the_amish_are_not_highly_schooled_and_asian_americans_are() {
    let cultures = cultures();
    // The same state, the same size, the only difference who lives there.
    let inputs = vec![
        province(1, "usa_washington", "A", 2_000_000, &[("amish", 1.0)]),
        province(2, "usa_washington", "B", 2_000_000, &[("yankee", 1.0)]),
        province(
            3,
            "usa_washington",
            "C",
            2_000_000,
            &[("asian_american", 1.0)],
        ),
    ];
    let shares = cultures.attainment().start_shares(&inputs);
    let (amish, yankee, asian) = (
        degrees(&shares[&1]),
        degrees(&shares[&2]),
        degrees(&shares[&3]),
    );
    assert!(amish < yankee * 0.6, "{amish} v {yankee}");
    assert!(asian > yankee * 1.2, "{asian} v {yankee}");
    // And most of the Amish stop at the eighth grade the way their church teaches.
    assert!(shares[&1][0] > shares[&2][0] + 0.05);
}

#[test]
fn a_mixed_province_lands_between_its_peoples() {
    let cultures = cultures();
    let inputs = vec![
        province(
            1,
            "usa_pennsylvania",
            "Mixed",
            2_000_000,
            &[("amish", 0.5), ("yankee", 0.5)],
        ),
        province(2, "usa_pennsylvania", "Plain", 2_000_000, &[("amish", 1.0)]),
        province(3, "usa_pennsylvania", "Rest", 2_000_000, &[("yankee", 1.0)]),
    ];
    let shares = cultures.attainment().start_shares(&inputs);
    let (mixed, plain, rest) = (
        degrees(&shares[&1]),
        degrees(&shares[&2]),
        degrees(&shares[&3]),
    );
    assert!(plain < mixed && mixed < rest, "{plain} {mixed} {rest}");
}

#[test]
fn a_country_without_a_row_is_schooled_by_how_developed_it_is() {
    let cultures = cultures();
    let rich = cultures.attainment().base_for("NOR".parse().unwrap());
    let poor = cultures.attainment().base_for("NER".parse().unwrap());
    assert!(rich.tertiary > poor.tertiary * 4.0);
    assert!(rich.secondary > poor.secondary * 2.0);
}
