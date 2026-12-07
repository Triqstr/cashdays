//! Money is always stored as whole cents in an `i64`. Never `f64`.
//!
//! Floats are only used in one place: reading an *old* (pre-cents) config file,
//! where amounts were written as decimal dollars. See `rules::migrate_legacy_config`.

use std::ops::RangeInclusive;

/// Whole cents. 1850.00 dollars is `185_000`.
pub type Cents = i64;

/// "1234.56" or "-1234.56" (no currency symbol, no sign for positives).
pub fn fmt_cents(c: Cents) -> String {
    let sign = if c < 0 { "-" } else { "" };
    let a = c.unsigned_abs();
    format!("{sign}{}.{:02}", a / 100, a % 100)
}

/// Always signed: "+1234.56", "-1234.56", "+0.00".
pub fn fmt_signed(c: Cents) -> String {
    let sign = if c < 0 { "-" } else { "+" };
    let a = c.unsigned_abs();
    format!("{sign}{}.{:02}", a / 100, a % 100)
}

/// "$1234.56" or "-$1234.56".
pub fn fmt_dollars(c: Cents) -> String {
    let sign = if c < 0 { "-" } else { "" };
    let a = c.unsigned_abs();
    format!("{sign}${}.{:02}", a / 100, a % 100)
}

/// Parses text like "12", "12.5", "$1,234.56", "-$3.07" into cents without using floats.
/// More than two decimal places are rounded half away from zero.
pub fn parse_dollars(input: &str) -> Option<Cents> {
    let mut s = input.trim().replace(',', "");
    let mut negative = false;
    loop {
        if let Some(rest) = s.strip_prefix('-') {
            negative = !negative;
            s = rest.trim_start().to_string();
        } else if let Some(rest) = s.strip_prefix('+') {
            s = rest.trim_start().to_string();
        } else if let Some(rest) = s.strip_prefix('$') {
            s = rest.trim_start().to_string();
        } else {
            break;
        }
    }
    if s.is_empty() {
        return None;
    }
    let (whole, frac) = match s.split_once('.') {
        Some((w, f)) => (w, f),
        None => (s.as_str(), ""),
    };
    if whole.is_empty() && frac.is_empty() {
        return None;
    }
    if !whole.chars().all(|c| c.is_ascii_digit()) || !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let whole_n: i64 = if whole.is_empty() { 0 } else { whole.parse().ok()? };
    let mut cents = whole_n.checked_mul(100)?;
    let f: Vec<u32> = frac.chars().filter_map(|c| c.to_digit(10)).collect();
    let tens = *f.first().unwrap_or(&0) as i64;
    let ones = *f.get(1).unwrap_or(&0) as i64;
    cents = cents.checked_add(tens * 10 + ones)?;
    if f.get(2).copied().unwrap_or(0) >= 5 {
        cents = cents.checked_add(1)?;
    }
    Some(if negative { -cents } else { cents })
}

/// Only for converting amounts found in an OLD config file (decimal dollars) to cents.
pub fn legacy_dollars_to_cents(dollars: f64) -> Cents {
    (dollars * 100.0).round() as i64
}

/// Formatter for egui drag boxes that edit a `Cents` value.
pub fn drag_fmt(value: f64, _decimals: RangeInclusive<usize>) -> String {
    fmt_dollars(value.round() as i64)
}

/// Parser for egui drag boxes that edit a `Cents` value.
pub fn drag_parse(text: &str) -> Option<f64> {
    parse_dollars(text).map(|c| c as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(fmt_cents(185_000), "1850.00");
        assert_eq!(fmt_cents(-5), "-0.05");
        assert_eq!(fmt_cents(0), "0.00");
        assert_eq!(fmt_signed(0), "+0.00");
        assert_eq!(fmt_signed(-14_533), "-145.33");
        assert_eq!(fmt_dollars(-250), "-$2.50");
        assert_eq!(fmt_dollars(i64::MIN).len() > 5, true); // no panic on extreme values
    }

    #[test]
    fn parses() {
        assert_eq!(parse_dollars("12"), Some(1200));
        assert_eq!(parse_dollars("12.5"), Some(1250));
        assert_eq!(parse_dollars("$1,234.56"), Some(123_456));
        assert_eq!(parse_dollars("-$3.07"), Some(-307));
        assert_eq!(parse_dollars("$-3.07"), Some(-307));
        assert_eq!(parse_dollars(".99"), Some(99));
        assert_eq!(parse_dollars("1.005"), Some(101)); // half rounds away from zero
        assert_eq!(parse_dollars("-1.005"), Some(-101));
        assert_eq!(parse_dollars("1.004"), Some(100));
        assert_eq!(parse_dollars(""), None);
        assert_eq!(parse_dollars("abc"), None);
        assert_eq!(parse_dollars("1.2.3"), None);
        assert_eq!(parse_dollars("99999999999999999999"), None);
    }

    #[test]
    fn round_trip() {
        for c in [-123_456_789i64, -1, 0, 1, 99, 100, 101, 987_654_321] {
            assert_eq!(parse_dollars(&fmt_cents(c)), Some(c));
        }
    }

    #[test]
    fn no_float_drift() {
        // Adding ten cents a thousand times is exactly $100.00 with integers.
        let mut total: Cents = 0;
        for _ in 0..1000 {
            total += 10;
        }
        assert_eq!(total, 10_000);
        // The same loop in f64 is NOT exact, which is why we don't use it.
        let mut f = 0.0f64;
        for _ in 0..1000 {
            f += 0.10;
        }
        assert!(f != 100.0);
    }

    #[test]
    fn legacy_conversion() {
        assert_eq!(legacy_dollars_to_cents(145.33), 14_533);
        assert_eq!(legacy_dollars_to_cents(0.1 + 0.2), 30);
        assert_eq!(legacy_dollars_to_cents(-2.5), -250);
    }
}
