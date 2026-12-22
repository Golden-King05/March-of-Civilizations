//! What imports do to the industries a country lives by.
//!
//! A country's **main industries** are the goods that make up a good part of what it produces. When another country's
//! goods come into its market in numbers, they are extra supply on the shelves, the price falls and its own makers
//! earn less. [`harms`] says, for one country, which others' goods are doing that and how badly (the **pain**), from
//! last week's trade by origin. The pain sours the importer's opinion of the exporter a little every week (see
//! [`Diplomacy::friction`](crate::diplomacy::Diplomacy::friction)) and, in the country AI, can end in an embargo.

use crate::country::{Country, CountryTag};
use crate::economy::{Catalogue, GoodId};
use crate::trade::PairFlow;

/// The share of a country's output that makes a good one of its main industries.
pub const MAIN_WEIGHT: f32 = 0.05;
/// The most a good's weight is counted at, in main industries: past three a good is no more its country's living.
const MOST_MAINS: f32 = 3.0;

/// One country's goods coming into another's market and hurting a main industry there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Harm {
    pub exporter: CountryTag,
    pub good: GoodId,
    /// Units a week that came in from the exporter.
    pub units: f32,
    /// The share of everything on the shelves (made at home and brought in) that came from the exporter.
    pub share: f32,
    /// The share of what the country produces, by value, that is this good.
    pub weight: f32,
    /// How much of what the country wants of the good its own makers cover: 1 or more, it could do without imports.
    pub cover: f32,
}

impl Harm {
    /// How much it hurts: the share of the market taken, as much again for each main industry the good is, up to
    /// three. A tenth of the market of a good that is a twentieth of the output is a tenth; a third of a market that
    /// is a sixth of the output is a full one.
    pub fn pain(&self) -> f32 {
        self.share * (self.weight / MAIN_WEIGHT).min(MOST_MAINS)
    }
}

/// The goods of other countries that are hurting `country`'s main industries, worst first, from last week's trade.
/// Only goods the country's own makers supply to a fair part of what it wants are counted: a good it has to import
/// anyway is no industry to be hurt.
pub fn harms(country: &Country, catalogue: &Catalogue, pairs: &[PairFlow]) -> Vec<Harm> {
    let tag = country.tag;
    let mine: Vec<&PairFlow> = pairs.iter().filter(|pair| pair.importer == tag).collect();
    if mine.is_empty() {
        return Vec::new();
    }
    let market = &country.market;
    // What the country makes, by value: what is on the shelves less what was brought in.
    let mut value = 0.0f32;
    for good in catalogue.goods() {
        if !good.is_traded() || catalogue.is_hidden(good.id) || catalogue.is_local(good.id) {
            continue;
        }
        let quote = market.quote(good.id);
        let made = (quote.supply - market.imported(good.id)).max(0.0);
        value += made * quote.price;
    }
    if value <= 0.0 {
        return Vec::new();
    }
    let mut found: Vec<Harm> = Vec::new();
    for pair in mine {
        let quote = market.quote(pair.good);
        if quote.price <= 0.0 || quote.supply <= 0.0 {
            continue;
        }
        let made = (quote.supply - market.imported(pair.good)).max(0.0);
        let weight = made * quote.price / value;
        let harm = Harm {
            exporter: pair.exporter,
            good: pair.good,
            units: pair.units,
            share: (pair.units / quote.supply).clamp(0.0, 1.0),
            weight,
            cover: if quote.demand > 0.0 {
                made / quote.demand
            } else {
                1.0
            },
        };
        if weight >= MAIN_WEIGHT * 0.2 && harm.pain() > 0.0 {
            found.push(harm);
        }
    }
    found.sort_by(|a, b| b.pain().total_cmp(&a.pain()));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pain_is_the_share_taken_times_how_much_of_a_living_the_good_is() {
        let tag = CountryTag::new("FRA").unwrap();
        let harm = |share: f32, weight: f32| Harm {
            exporter: tag,
            good: GoodId(1),
            units: 10.0,
            share,
            weight,
            cover: 1.0,
        };
        // A tenth of the market of something that is only a twentieth of the output.
        assert!((harm(0.1, 0.05).pain() - 0.1).abs() < 1e-6);
        // The same share of something that is a sixth of it is three times as bad, and no worse past that.
        assert!((harm(0.1, 0.15).pain() - 0.3).abs() < 1e-6);
        assert!((harm(0.1, 0.9).pain() - 0.3).abs() < 1e-6);
        // Nothing taken, nothing hurt.
        assert_eq!(harm(0.0, 0.5).pain(), 0.0);
    }
}
