//! The flour mill, the spinning mill and the textile mill: each is set to one of the goods it makes, and each of those has
//! ways of working of its own.

use moc_core::{Building, Catalogue};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn id(catalogue: &Catalogue, key: &str) -> moc_core::GoodId {
    catalogue
        .id_of(key)
        .unwrap_or_else(|| panic!("no good `{key}`"))
}

/// Every mill, with what it makes and what it makes it from.
const MILLS: [(Building, &[(&str, &str)]); 3] = [
    (
        Building::FlourMill,
        &[
            ("wheat_flour", "wheat"),
            ("rye_flour", "rye"),
            ("barley_flour", "barley"),
            ("oatmeal", "oats"),
            ("corn_flour", "corn"),
            ("rice_flour", "rice"),
            ("millet_flour", "millet"),
            ("cassava_flour", "cassava"),
            ("soy_flour", "soybeans"),
            ("potato_flour", "potatoes"),
        ],
    ),
    (
        Building::SpinningMill,
        &[
            ("wool_yarn", "wool"),
            ("cotton_yarn", "cotton"),
            ("linen_thread", "flax"),
            ("silk_thread", "silk"),
            ("hemp_yarn", "hemp"),
            ("sisal_twine", "agave"),
        ],
    ),
    (
        Building::TextileMill,
        &[
            ("wool_cloth", "wool_yarn"),
            ("cotton_cloth", "cotton_yarn"),
            ("linen_cloth", "linen_thread"),
            ("silk_cloth", "silk_thread"),
            ("hemp_canvas", "hemp_yarn"),
        ],
    ),
];

#[test]
fn each_mill_makes_each_of_its_goods_from_the_one_it_is_made_of() {
    let catalogue = catalogue();
    for (mill, goods) in MILLS {
        assert!(catalogue.cost(mill) > moc_core::Money::ZERO, "{mill:?}");
        assert_eq!(catalogue.requires(mill), None, "anyone can build a mill");
        for (made, from) in goods {
            let good = id(&catalogue, made);
            let recipe = catalogue
                .recipe_for(mill, good)
                .unwrap_or_else(|| panic!("{mill:?} does not make {made}"));
            assert_eq!(
                recipe.input,
                id(&catalogue, from),
                "{made} comes from {from}"
            );
            assert!(recipe.per_unit > 0.0 && recipe.per_unit < 1.0, "{made}");
            assert!(
                catalogue.get(good).unwrap().yield_from(mill).is_some(),
                "{made} can be set on a {mill:?}"
            );
        }
    }
}

#[test]
fn every_good_a_mill_makes_has_a_plain_way_a_power_ladder_and_ways_of_its_own() {
    let catalogue = catalogue();
    for (mill, goods) in MILLS {
        for (made, _) in goods {
            let modes = catalogue.modes_for(mill, id(&catalogue, made));
            // The plain way of each of its two choices, then the ladder of power, then what is its own.
            let own = modes
                .iter()
                .filter(|mode| mode.good == Some(id(&catalogue, made)))
                .count();
            let ladder = modes
                .iter()
                .filter(|mode| mode.good.is_none() && mode.axis.is_empty())
                .count();
            assert!(own >= 2, "{mill:?} {made}: only {own} ways of its own");
            assert_eq!(
                ladder, 6,
                "{mill:?} {made}: a plain way and five better ones"
            );
            assert!(
                modes
                    .iter()
                    .filter(|mode| mode.good.is_none() && !mode.axis.is_empty())
                    .count()
                    == 1,
                "{mill:?} {made}: one plain way for the second choice"
            );
            // And none of another good's ways are offered.
            assert!(
                modes
                    .iter()
                    .all(|mode| mode.good.is_none_or(|good| good == id(&catalogue, made)))
            );
        }
    }
}

#[test]
fn people_wear_the_cloth_and_eat_the_flour() {
    let catalogue = catalogue();
    let clothing = catalogue
        .needs()
        .iter()
        .find(|need| need.key == "clothing")
        .expect("a clothing need");
    for cloth in [
        "wool_cloth",
        "cotton_cloth",
        "linen_cloth",
        "silk_cloth",
        "hemp_canvas",
    ] {
        assert!(
            clothing.goods.contains(&id(&catalogue, cloth)),
            "{cloth} is worn"
        );
    }
    // Yarn is not worn: it is woven.
    assert!(!clothing.goods.contains(&id(&catalogue, "cotton_yarn")));
    for (flour, _) in MILLS[0].1 {
        let food = catalogue
            .get(id(&catalogue, flour))
            .unwrap()
            .food
            .unwrap_or_else(|| panic!("{flour} is eaten"));
        assert!(food.calories >= 10.0, "{flour}");
    }
}
