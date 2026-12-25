//! Taxes.
//!
//! A country takes a share of every wage, a share of the profit of each building
//! the state owns, and a company tax on what each company makes (see
//! [`crate::company`]). The wage share is one number for every country
//! ([`STANDARD_RATE`]); the other two are each government's to set ([`Policy`]).
//!
//! What is taxed, week by week:
//!
//! * **Wages.** Everything an employed person is paid, managers and teachers
//!   included, is taxed at the wage rate before they spend it, so they take home
//!   `pay × (1 - rate)`. The jobless on subsistence and the self-sufficient on their
//!   homesteads are not paid a wage and pay nothing.
//! * **Profit.** What a building keeps once its staff, its managers and its
//!   materials are paid, taxed at the profit rate. A building that loses money pays
//!   no tax and gets nothing back. A school and a substation are public and keep
//!   no profit.
//!
//! Everything raised in a week goes into the country's treasury.

use serde::{Deserialize, Serialize};

use crate::money::Money;

/// The share taken from every wage and every profit, in every country, until tax
/// laws say otherwise: a fifth.
pub const STANDARD_RATE: f32 = 0.20;

/// What a country takes, as a share of what is earned.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Taxes {
    /// The share of every wage.
    pub wage: f32,
    /// The share of every building's profit.
    pub profit: f32,
}

impl Taxes {
    /// No tax at all: what a market run on its own, with no country behind it, charges.
    pub const NONE: Taxes = Taxes {
        wage: 0.0,
        profit: 0.0,
    };

    /// The same share of wages and profit.
    pub const fn flat(rate: f32) -> Taxes {
        Taxes {
            wage: rate,
            profit: rate,
        }
    }

    /// What every country charges until it has laws: [`STANDARD_RATE`] of both.
    pub const fn standard() -> Taxes {
        Taxes::flat(STANDARD_RATE)
    }

    /// The rate on wages, kept between nothing and everything.
    pub fn wage_rate(&self) -> f32 {
        self.wage.clamp(0.0, 1.0)
    }

    /// The rate on profit, kept between nothing and everything.
    pub fn profit_rate(&self) -> f32 {
        self.profit.clamp(0.0, 1.0)
    }
}

impl Default for Taxes {
    /// No tax. A market made on its own has none; a country starts with
    /// [`Taxes::standard`], which is also what a save from before taxes is given.
    fn default() -> Self {
        Taxes::NONE
    }
}

/// Where some of a week's taxes came from: one workplace.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Source {
    /// The province it stands in.
    pub province: u32,
    /// What kind of building it is.
    pub building: crate::economy::Building,
    /// What it makes.
    pub product: crate::economy::GoodId,
    /// What it made this week before any tax, in GSC, below nothing for a loss. Nothing for a public building.
    pub gross: f64,
    /// The wage tax its workers paid, in GSC.
    pub wages: f64,
    /// The profit tax it paid, in GSC.
    pub profits: f64,
}

/// What a government sets of its taxes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Policy {
    /// The share it takes of the profit of each building the state owns.
    pub state_profit: f32,
    /// The company tax: the share of what a company makes.
    pub company: f32,
    /// The share of every trade in shares.
    #[serde(default = "standard_share_trade")]
    pub share_trade: f32,
}

/// The tax on share trades a government starts with.
pub const SHARE_TRADE_RATE: f32 = 0.01;

fn standard_share_trade() -> f32 {
    SHARE_TRADE_RATE
}

impl Default for Policy {
    fn default() -> Self {
        Policy {
            state_profit: STANDARD_RATE,
            company: STANDARD_RATE,
            share_trade: SHARE_TRADE_RATE,
        }
    }
}

/// What a week's taxes raised, in GSC.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Raised {
    /// From wages.
    pub wages: f64,
    /// From the profit of the state's own buildings.
    pub profits: f64,
    /// From the company tax.
    #[serde(default)]
    pub company: f64,
    /// What the treasury paid in subsidies to the buildings it covers (see [`crate::subsidy`]).
    #[serde(default)]
    pub subsidies: f64,
    /// Which workplaces paid it. Not kept in a save: the next week works it out again.
    #[serde(skip)]
    pub sources: Vec<Source>,
}

impl Raised {
    /// Everything raised.
    pub fn total(&self) -> f64 {
        self.wages + self.profits + self.company
    }

    /// What the treasury gets for the week: everything raised, less the subsidies it paid.
    pub fn money(&self) -> Money {
        Money((self.total() - self.subsidies).round() as i64)
    }

    /// Adds one workplace's taxes.
    pub fn add(&mut self, source: Source) {
        self.wages += source.wages;
        self.profits += source.profits;
        if source.wages + source.profits > 0.0 || source.gross != 0.0 {
            self.sources.push(source);
        }
    }

    /// What each kind of building paid, greatest first.
    pub fn by_building(&self) -> Vec<(crate::economy::Building, f64)> {
        let mut totals = std::collections::BTreeMap::new();
        for source in &self.sources {
            *totals.entry(source.building).or_insert(0.0) += source.wages + source.profits;
        }
        let mut totals: Vec<_> = totals.into_iter().collect();
        totals.sort_by(|a, b| b.1.total_cmp(&a.1));
        totals
    }

    /// What each province paid, greatest first.
    pub fn by_province(&self) -> Vec<(u32, f64)> {
        let mut totals = std::collections::BTreeMap::new();
        for source in &self.sources {
            *totals.entry(source.province).or_insert(0.0) += source.wages + source.profits;
        }
        let mut totals: Vec<_> = totals.into_iter().collect();
        totals.sort_by(|a, b| b.1.total_cmp(&a.1));
        totals
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_standard_tax_is_a_fifth_of_both() {
        assert_eq!(Taxes::standard(), Taxes::flat(0.2));
        assert_eq!(Taxes::default(), Taxes::NONE);
    }

    #[test]
    fn rates_stay_between_nothing_and_everything() {
        assert_eq!(Taxes::flat(1.7).wage_rate(), 1.0);
        assert_eq!(Taxes::flat(-0.3).profit_rate(), 0.0);
    }

    #[test]
    fn a_weeks_taxes_add_up_to_money() {
        let raised = Raised {
            wages: 10.4,
            company: 0.0,
            profits: 5.3,
            subsidies: 0.0,
            sources: Vec::new(),
        };
        assert_eq!(raised.money(), Money(16));
        // What was paid out in subsidies comes off it.
        let paying = Raised {
            subsidies: 6.0,
            ..raised
        };
        assert_eq!(paying.money(), Money(10));
        assert_eq!(paying.total(), 15.7, "what was raised is not what was kept");
    }

    #[test]
    fn taxes_are_traced_to_the_buildings_and_provinces_that_paid_them() {
        use crate::economy::Building;
        let mut raised = Raised::default();
        for (province, building, wages, profits) in [
            (1, Building::Field, 10.0, 5.0),
            (1, Building::SurfaceMine, 30.0, 20.0),
            (2, Building::Field, 4.0, 1.0),
            (3, Building::Field, 0.0, 0.0),
        ] {
            raised.add(Source {
                province,
                building,
                product: crate::economy::GoodId(0),
                gross: 0.0,
                wages,
                profits,
            });
        }
        assert_eq!(raised.total(), 70.0);
        assert_eq!(
            raised.sources.len(),
            3,
            "a workplace that paid nothing is not listed"
        );
        assert_eq!(
            raised.by_building(),
            vec![(Building::SurfaceMine, 50.0), (Building::Field, 20.0)]
        );
        assert_eq!(raised.by_province(), vec![(1, 65.0), (2, 5.0)]);
    }
}
