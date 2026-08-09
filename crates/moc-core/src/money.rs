//! Money, in Global Standard Currency.
//!
//! One currency for the whole world, for now. Every country holds it and every
//! building is priced in it, which is what lets the economy work at all before
//! national currencies exist.
//!
//! It is not a placeholder to be thrown away, though. When countries get money
//! of their own, the GSC becomes what those are quoted *against* — a rate to
//! one common unit rather than a separate price list per nation. Pricing
//! everything in it first means that change is a conversion layer laid on top,
//! not a rewrite of every cost in the game.
//!
//! Stored as a whole number of units rather than a float. Money is counted, not
//! measured: a treasury that drifts by a fraction every time it is touched is a
//! bug that takes months to notice and is impossible to reconcile afterwards.

use std::fmt;
use std::iter::Sum;
use std::ops::{Add, AddAssign, Mul, Neg, Sub, SubAssign};

use serde::{Deserialize, Serialize};

/// An amount of Global Standard Currency.
///
/// Signed, because a treasury can go into deficit and a balance sheet has to be
/// able to say so rather than saturating at zero and quietly lying.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Money(pub i64);

impl Money {
    pub const ZERO: Money = Money(0);

    /// The three-letter code, for tables and tooltips where a symbol would be
    /// ambiguous.
    pub const CODE: &'static str = "GSC";

    pub fn is_zero(self) -> bool {
        self.0 == 0
    }

    pub fn is_negative(self) -> bool {
        self.0 < 0
    }

    /// Whether this much would cover a price.
    pub fn covers(self, price: Money) -> bool {
        self >= price
    }

    /// The amount grouped in threes, without a currency code — for a column
    /// that has said "GSC" in its heading already.
    pub fn digits(self) -> String {
        let negative = self.0 < 0;
        let mut out = String::new();
        for (index, character) in self.0.unsigned_abs().to_string().chars().rev().enumerate() {
            if index > 0 && index % 3 == 0 {
                out.push(',');
            }
            out.push(character);
        }
        if negative {
            out.push('-');
        }
        out.chars().rev().collect()
    }
}

impl fmt::Display for Money {
    /// Grouped in threes and suffixed with the code: `1,250 GSC`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.digits(), Money::CODE)
    }
}

impl Add for Money {
    type Output = Money;
    fn add(self, other: Money) -> Money {
        Money(self.0.saturating_add(other.0))
    }
}

impl Sub for Money {
    type Output = Money;
    fn sub(self, other: Money) -> Money {
        Money(self.0.saturating_sub(other.0))
    }
}

impl Neg for Money {
    type Output = Money;
    fn neg(self) -> Money {
        Money(-self.0)
    }
}

impl AddAssign for Money {
    fn add_assign(&mut self, other: Money) {
        *self = *self + other;
    }
}

impl SubAssign for Money {
    fn sub_assign(&mut self, other: Money) {
        *self = *self - other;
    }
}

/// Multiplying by a count, for "twelve of these at this price".
impl Mul<u32> for Money {
    type Output = Money;
    fn mul(self, count: u32) -> Money {
        Money(self.0.saturating_mul(i64::from(count)))
    }
}

impl Sum for Money {
    fn sum<I: Iterator<Item = Money>>(iter: I) -> Money {
        iter.fold(Money::ZERO, |total, next| total + next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_are_grouped_in_threes() {
        assert_eq!(Money(0).digits(), "0");
        assert_eq!(Money(999).digits(), "999");
        assert_eq!(Money(1_000).digits(), "1,000");
        assert_eq!(Money(1_250).digits(), "1,250");
        assert_eq!(Money(1_234_567).digits(), "1,234,567");
    }

    #[test]
    fn a_deficit_keeps_its_sign() {
        // A treasury has to be able to say it is in the red rather than
        // saturating at zero and quietly lying about it.
        assert_eq!(Money(-4_500).digits(), "-4,500");
        assert!(Money(-1).is_negative());
        assert!(!Money(0).is_negative());
    }

    #[test]
    fn display_carries_the_currency_code() {
        assert_eq!(Money(1_250).to_string(), "1,250 GSC");
    }

    #[test]
    fn arithmetic_behaves() {
        assert_eq!(Money(100) + Money(50), Money(150));
        assert_eq!(Money(100) - Money(150), Money(-50));
        assert_eq!(Money(100) * 12, Money(1_200));
        assert_eq!([Money(10), Money(20)].into_iter().sum::<Money>(), Money(30));
    }

    #[test]
    fn covering_a_price_is_inclusive() {
        // Exactly enough is enough: a price of 100 with 100 in hand must buy.
        assert!(Money(100).covers(Money(100)));
        assert!(Money(101).covers(Money(100)));
        assert!(!Money(99).covers(Money(100)));
    }

    #[test]
    fn overflow_saturates_rather_than_wrapping() {
        // Wrapping would turn an enormous treasury into an enormous debt, which
        // is the least helpful failure available.
        assert_eq!(Money(i64::MAX) + Money(1), Money(i64::MAX));
        assert_eq!(Money(i64::MIN) - Money(1), Money(i64::MIN));
    }
}
