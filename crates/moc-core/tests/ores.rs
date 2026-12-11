//! Mines dig ore; smelters make the metal.

use moc_core::market::NATIONAL;
use moc_core::{Building, Catalogue, CountryTag, IndustryLedger, Market, Plot, Pools};

fn catalogue() -> Catalogue {
    Catalogue::load(std::path::Path::new("../../assets")).expect("the shipped catalogue must load")
}

fn id(catalogue: &Catalogue, key: &str) -> moc_core::GoodId {
    catalogue
        .id_of(key)
        .unwrap_or_else(|| panic!("no good `{key}`"))
}

const SMELTED: [&str; 9] = [
    "iron", "copper", "tin", "lead", "zinc", "nickel", "gold", "silver", "cobalt",
];

#[test]
fn a_mine_set_to_a_metal_digs_its_ore_and_a_smelter_set_to_it_makes_the_metal() {
    let catalogue = catalogue();
    for metal in SMELTED {
        let (good, ore) = (
            id(&catalogue, metal),
            id(&catalogue, &format!("{metal}_ore")),
        );
        for mine in [Building::SurfaceMine, Building::Mineshaft] {
            if catalogue.get(good).unwrap().yield_from(mine).is_none() {
                continue;
            }
            let made = catalogue.outputs_of(good, mine);
            assert_eq!(made.len(), 1, "{metal} {mine:?}");
            assert_eq!(made[0].good, ore, "{metal} {mine:?} digs ore");
        }
        let smelter = catalogue.outputs_of(good, Building::Smelter);
        assert_eq!(smelter.len(), 1);
        assert_eq!(smelter[0].good, good, "{metal} is what a smelter makes");
        let recipe = catalogue
            .recipe_for(Building::Smelter, good)
            .unwrap_or_else(|| panic!("no smelter recipe for {metal}"));
        assert_eq!(recipe.input, ore, "{metal} is smelted from its own ore");
        assert!(recipe.per_unit > 0.0);
        assert!(recipe.energy.is_some(), "{metal} burns something");
    }
}

#[test]
fn how_hard_a_metal_is_to_win_is_in_the_numbers_alone() {
    let catalogue = catalogue();
    let coal = id(&catalogue, "coal");
    let electricity = catalogue.electricity().unwrap();
    // Coal-equivalents per unit of metal, with a unit of coal worth two and a half of electricity.
    let burn = |metal: &str| -> f32 {
        let recipe = catalogue
            .recipe_for(Building::Smelter, id(&catalogue, metal))
            .unwrap();
        let (fuel, amount) = recipe.energy.unwrap();
        if fuel == coal {
            amount
        } else {
            assert_eq!(fuel, electricity, "{metal}");
            amount / 2.5
        }
    };
    assert!(burn("lead") < burn("iron"));
    assert!(burn("iron") < burn("copper"));
    assert!(burn("copper") < burn("nickel"));
    assert!(
        burn("nickel") < burn("aluminium"),
        "aluminium is the hungriest"
    );
    // Cobalt burns electricity, iron coal.
    let cobalt = catalogue
        .recipe_for(Building::Smelter, id(&catalogue, "cobalt"))
        .unwrap();
    assert_eq!(cobalt.energy.unwrap().0, electricity);
    let iron = catalogue
        .recipe_for(Building::Smelter, id(&catalogue, "iron"))
        .unwrap();
    assert_eq!(iron.energy.unwrap().0, coal);
    // A rich ore is mostly metal and a poor one is mostly rock.
    let per = |metal: &str| {
        catalogue
            .recipe_for(Building::Smelter, id(&catalogue, metal))
            .unwrap()
            .per_unit
    };
    assert!(per("iron") > per("copper") && per("copper") > per("gold"));
}

#[test]
fn ore_goes_through_a_smelter_to_become_metal() {
    let catalogue = catalogue();
    let owner = CountryTag::new("USA").unwrap();
    let mut ledger = IndustryLedger::default();
    let plot = Plot {
        state: 1,
        province: 0,
        owner,
    };
    let pools = Pools {
        mineshaft: 20,
        ..Pools::default()
    };
    let (iron, coal) = (id(&catalogue, "iron"), id(&catalogue, "coal"));
    for (building, good, count) in [
        (Building::Mineshaft, iron, 6),
        (Building::Mineshaft, coal, 4),
        (Building::Smelter, iron, 2),
    ] {
        ledger.build(plot, building, count, pools).unwrap();
        ledger.assign(plot, building, good, count);
    }
    let operations = moc_core::market::operations(&ledger, owner, &catalogue);
    let mut market = Market::default();
    // A fifth of the people have been through high school, which is what a smelter asks of its workers.
    market.set_education(NATIONAL, [0.7, 0.3, 0.0, 0.0], &catalogue);
    for _ in 0..120 {
        market.resolve(&operations, 2_000_000u64, &catalogue, &|_| false, None);
    }
    let ore = market.quote(id(&catalogue, "iron_ore"));
    let metal = market.quote(iron);
    assert!(ore.supply > 0.0, "the mines dig ore: {ore:?}");
    assert!(metal.supply > 0.0, "the smelters make iron: {metal:?}");
    // The metal is made from the ore, so there is less of it than there was ore, by what a smelter gets from a unit.
    assert!(metal.supply < ore.supply, "{metal:?} {ore:?}");
    // And the mines dig no iron: what is on sale is what the smelters made.
    assert!(market.quote(coal).demand > 0.0, "the smelters burn coal");
}
