//! Proleptic Gregorian calendar with single-day resolution.
//!
//! The simulation ticks once per day, so a date is stored as a day number and
//! all arithmetic is integer arithmetic. Conversion to and from calendar
//! fields uses Howard Hinnant's `civil_from_days` / `days_from_civil`
//! algorithms, which are exact for the entire range we care about and do not
//! branch on leap-year tables.
//!
//! Day 0 is 1970-01-01 so the epoch matches Unix time, which keeps the numbers
//! small and recognisable when inspecting a decompressed save.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// A calendar day in the proleptic Gregorian calendar.
///
/// Serialises as an ISO-8601 `YYYY-MM-DD` string rather than as the raw day
/// number, so the on-disk format stays stable even if the epoch ever moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    /// Days since 1970-01-01.
    days: i32,
}

impl Date {
    /// Builds a date from calendar fields.
    ///
    /// Returns `None` when the fields do not name a real day, so callers
    /// parsing user or mod data get a diagnosable failure instead of a
    /// silently normalised date.
    pub fn from_ymd(year: i32, month: u32, day: u32) -> Option<Self> {
        if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
            return None;
        }
        Some(Self {
            days: days_from_civil(year, month, day),
        })
    }

    /// Builds a date from calendar fields, panicking on an invalid date.
    ///
    /// Intended for hardcoded dates such as scenario start dates, where an
    /// invalid literal is a bug rather than a runtime condition.
    #[track_caller]
    pub fn ymd(year: i32, month: u32, day: u32) -> Self {
        match Self::from_ymd(year, month, day) {
            Some(date) => date,
            None => panic!("invalid date literal {year:04}-{month:02}-{day:02}"),
        }
    }

    /// Days since the 1970-01-01 epoch. Negative before it.
    pub fn to_days(self) -> i32 {
        self.days
    }

    /// Reconstructs a date from a raw epoch day count.
    pub fn from_days(days: i32) -> Self {
        Self { days }
    }

    pub fn year(self) -> i32 {
        civil_from_days(self.days).0
    }

    pub fn month(self) -> u32 {
        civil_from_days(self.days).1
    }

    pub fn day(self) -> u32 {
        civil_from_days(self.days).2
    }

    /// Year, month and day in one call, avoiding three separate conversions.
    pub fn ymd_parts(self) -> (i32, u32, u32) {
        civil_from_days(self.days)
    }

    pub fn month_name(self) -> &'static str {
        MONTH_NAMES[(self.month() - 1) as usize]
    }

    /// Advances by a signed number of days.
    pub fn add_days(self, days: i32) -> Self {
        Self {
            days: self.days + days,
        }
    }

    /// Number of days from `self` to `other`, negative if `other` is earlier.
    pub fn days_until(self, other: Self) -> i32 {
        other.days - self.days
    }

    /// Formats as `1 January 1836`, the long form used in menus.
    pub fn to_long_string(self) -> String {
        let (y, m, d) = self.ymd_parts();
        format!("{d} {} {y}", MONTH_NAMES[(m - 1) as usize])
    }

    /// Parses an ISO-8601 `YYYY-MM-DD` date.
    pub fn parse_iso(text: &str) -> Option<Self> {
        // Split from the right so negative (BCE) years keep their sign.
        let (year_text, rest) = text.split_at(text.rfind('-')?);
        let (year_text, month_text) = year_text.split_at(year_text.rfind('-')?);
        let year: i32 = year_text.parse().ok()?;
        let month: u32 = month_text.trim_start_matches('-').parse().ok()?;
        let day: u32 = rest.trim_start_matches('-').parse().ok()?;
        Self::from_ymd(year, month, day)
    }
}

impl fmt::Display for Date {
    /// ISO-8601, which is also the serialised form.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (y, m, d) = self.ymd_parts();
        write!(f, "{y:04}-{m:02}-{d:02}")
    }
}

impl Serialize for Date {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Date {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Date::parse_iso(&text)
            .ok_or_else(|| serde::de::Error::custom(format!("invalid date `{text}`")))
    }
}

pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Days from 1970-01-01 to `y-m-d`, per Hinnant's `days_from_civil`.
///
/// The algorithm shifts the year so that March is the first month, which makes
/// the leap day the last day of the year and removes it from the general case.
fn days_from_civil(y: i32, m: u32, d: u32) -> i32 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u32; // [0, 399]
    let m = m as i32;
    let doy = ((153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5) as u32 + d - 1; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
    era * 146_097 + doe as i32 - 719_468
}

/// Inverse of [`days_from_civil`].
fn civil_from_days(z: i32) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i32 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11], March-based
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_is_unix_epoch() {
        assert_eq!(Date::ymd(1970, 1, 1).to_days(), 0);
    }

    #[test]
    fn roundtrips_every_day_across_four_centuries() {
        // Covers both scenario start dates and every leap-year rule, including
        // the 1900 (not leap) and 2000 (leap) century cases.
        let start = Date::ymd(1800, 1, 1).to_days();
        let end = Date::ymd(2200, 1, 1).to_days();
        for days in start..end {
            let date = Date::from_days(days);
            let (y, m, d) = date.ymd_parts();
            assert_eq!(
                Date::ymd(y, m, d).to_days(),
                days,
                "roundtrip failed at {date}"
            );
        }
    }

    #[test]
    fn known_dates_match() {
        assert_eq!(Date::ymd(1836, 1, 1).ymd_parts(), (1836, 1, 1));
        assert_eq!(Date::ymd(2016, 1, 1).ymd_parts(), (2016, 1, 1));
        // 2016 was a leap year, so its 29 February must exist and be day 60.
        let feb29 = Date::ymd(2016, 2, 29);
        assert_eq!(Date::ymd(2016, 1, 1).days_until(feb29), 59);
    }

    #[test]
    fn rejects_impossible_days() {
        assert!(Date::from_ymd(2015, 2, 29).is_none()); // 2015 is not a leap year
        assert!(Date::from_ymd(1900, 2, 29).is_none()); // century, not a leap year
        assert!(Date::from_ymd(2000, 2, 29).is_some()); // 400-year rule
        assert!(Date::from_ymd(1836, 13, 1).is_none());
        assert!(Date::from_ymd(1836, 4, 31).is_none());
    }

    #[test]
    fn day_arithmetic_crosses_month_and_year_ends() {
        assert_eq!(Date::ymd(1836, 1, 31).add_days(1), Date::ymd(1836, 2, 1));
        assert_eq!(Date::ymd(2016, 12, 31).add_days(1), Date::ymd(2017, 1, 1));
        assert_eq!(Date::ymd(2016, 2, 28).add_days(1), Date::ymd(2016, 2, 29));
        assert_eq!(Date::ymd(2015, 2, 28).add_days(1), Date::ymd(2015, 3, 1));
    }

    #[test]
    fn serialises_as_iso_string() {
        let date = Date::ymd(1836, 1, 1);
        let json = serde_json::to_string(&date).unwrap();
        assert_eq!(json, "\"1836-01-01\"");
        assert_eq!(serde_json::from_str::<Date>(&json).unwrap(), date);
    }

    #[test]
    fn rejects_malformed_serialised_dates() {
        assert!(serde_json::from_str::<Date>("\"1836-02-30\"").is_err());
        assert!(serde_json::from_str::<Date>("\"not-a-date\"").is_err());
    }

    #[test]
    fn formats_long_form_for_menus() {
        assert_eq!(Date::ymd(1836, 1, 1).to_long_string(), "1 January 1836");
    }
}
