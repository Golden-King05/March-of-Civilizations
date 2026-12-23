//! Oil refining: crude in, one product out, and vehicles that run on what comes out.

use moc_core::{Building, Catalogue};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

#[test]
fn a_refinery_turns_crude_into_whichever_product_it_is_set_to() {
    let catalogue = catalogue();
    let crude = catalogue.id_of("oil").expect("there is crude");
    let products = [
        "gasoline",
        "diesel",
        "jet_fuel",
        "kerosene",
        "lpg",
        "fuel_oil",
        "lubricants",
        "paraffin_wax",
        "petroleum_jelly",
    ];
    for key in products {
        let product = catalogue.id_of(key).unwrap_or_else(|| panic!("no {key}"));
        let recipe = catalogue
            .recipe_for(Building::Refinery, product)
            .unwrap_or_else(|| panic!("no recipe for {key}"));
        assert_eq!(recipe.input, crude, "{key}");
        assert!(
            catalogue
                .outputs_of(product, Building::Refinery)
                .iter()
                .any(|output| output.good == product && output.amount > 0.0),
            "{key} comes out of nothing"
        );
    }
}

#[test]
fn nothing_but_a_refinery_burns_crude_any_more() {
    let catalogue = catalogue();
    let crude = catalogue.id_of("oil").expect("there is crude");
    for recipe in catalogue.recipes() {
        let burns = recipe.input == crude || recipe.also.iter().any(|&(good, _)| good == crude);
        assert!(
            !burns || recipe.building == Building::Refinery,
            "{:?} burns crude",
            recipe.building
        );
    }
}
