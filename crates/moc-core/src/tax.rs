//! Taxes.
//!
//! A country takes a share of every wage and of every building's profit. For now
//! the share is one stagnant number, the same for every country
//! ([`STANDARD_RATE`]), because there are no tax laws yet to say otherwise: when
//! there are, a law sets a country's [`Taxes`] and nothing else here changes.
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

/// What a week's taxes raised, in GSC.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Raised {
    /// From wages.
    pub wages: f64,
    /// From the profit of buildings.
    pub profits: f64,
}

impl Raised {
    /// Everything raised.
    pub fn total(&self) -> f64 {
        self.wages + self.profits
    }

    /// Everything raised, as money for the treasury.
    pub fn money(&self) -> Money {
        Money(self.total().round() as i64)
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
            profits: 5.3,
        };
        assert_eq!(raised.money(), Money(16));
    }
}
