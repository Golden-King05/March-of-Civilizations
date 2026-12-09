//! The buildings a 2016 campaign begins with, as the table of real industry says.

use moc_core::{Building, Catalogue};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

#[test]
fn the_table_loads_and_checks_out_against_the_goods_and_ways_of_working() {
    let catalogue = catalogue();
    let rows = catalogue.start_industry();
    assert!(rows.len() > 2000, "{}", rows.len());
    let total = |building: Building, good: &str| -> u32 {
        let id = catalogue.id_of(good).unwrap();
        rows.iter()
            .filter(|row| row.building == building && row.good == id)
            .map(|row| row.count)
            .sum()
    };
    // The world's dams, wind farms, solar parks, geothermal fields and logging camps, in about the
    // proportions of the real thing (hydropower is about 16% of the world's electricity, wind 4%, solar 1%).
    let hydro = total(Building::RenewablePowerPlant, "hydropower");
    let wind = total(Building::RenewablePowerPlant, "wind");
    let solar = total(Building::RenewablePowerPlant, "solar");
    assert!((1000..1800).contains(&hydro), "hydro {hydro}");
    assert!(wind > 300 && wind < hydro, "wind {wind}");
    assert!(solar > 100 && solar < wind, "solar {solar}");
    assert!(total(Building::RenewablePowerPlant, "geothermal") > 10);
    assert!(total(Building::LumberCamp, "wood") > 1000);
    // The rest of the real world's industry: farms and fisheries, mines, wells and quarries, and the plants
    // that burn what they dig.
    assert!(total(Building::Field, "wheat") > 1000 && total(Building::Field, "rice") > 1000);
    assert!(total(Building::Field, "corn") > 1000 && total(Building::Field, "soybeans") > 500);
    assert!(total(Building::Fishery, "fish") > 1500);
    assert!(total(Building::Mineshaft, "coal") > 1000);
    assert!(
        total(Building::OilWell, "oil") > 1500 && total(Building::OilWell, "natural_gas") > 500
    );
    assert!(
        total(Building::SurfaceMine, "iron") > 1000 && total(Building::SurfaceMine, "copper") > 500
    );
    assert!(total(Building::Quarry, "stone") > 1000);
    assert!(total(Building::FossilPowerPlant, "coal_fired") > 30);
    assert!(total(Building::NuclearPowerPlant, "uranium_fuelled") > 5);
    // Every row is a real place: the same province is not written twice for one building and product.
    let mut seen = std::collections::HashSet::new();
    for row in rows {
        assert!(
            seen.insert((row.hex.clone(), row.building, row.good)),
            "{} appears twice",
            row.hex
        );
    }
}

#[test]
fn the_famous_dams_are_in_the_table() {
    // The note on a row names the biggest plants in the province, so the table can be checked against the
    // real world: these are among the largest hydroelectric stations there are.
    let text = std::fs::read_to_string("../../assets/economy/start_industry_2016.csv")
        .expect("the table is there");
    for dam in [
        "Three Gorges",
        "Itaipu",
        "Grand Coulee",
        "Guri",
        "Xiluodu",
        "Tucuru",
        "Bratsk",
        "Krasnoyarsk",
        "Churchill Falls",
    ] {
        let found = text
            .lines()
            .any(|line| line.contains("renewable_power_plant,hydropower") && line.contains(dam));
        assert!(found, "{dam} is not in the table");
    }
}
