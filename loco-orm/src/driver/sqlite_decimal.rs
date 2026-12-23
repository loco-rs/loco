//! What a `SQLite` decimal column keeps: a whole number as an integer, anything else as a float.

use rust_decimal::Decimal;

/// Below this many units of its last digit a decimal always comes back from a float unchanged.
const SURE: u128 = 1_000_000_000_000_000;

/// Whether `v` reads back equal from a decimal column.
pub(super) fn is_exact(v: &Decimal) -> bool {
    v.mantissa().unsigned_abs() < SURE || whole(v).is_some() || as_real(v).is_some()
}

/// [`is_exact`] for a decimal in text; one too long for [`Decimal`] is not.
pub(super) fn is_exact_text(text: &str) -> bool {
    Decimal::from_str_exact(text).is_ok_and(|v| is_exact(&v))
}

/// `v` as an integer column value, when it is a whole number that fits.
pub(super) fn whole(v: &Decimal) -> Option<i64> {
    v.is_integer()
        .then(|| i64::try_from(v.normalize().mantissa()).ok())
        .flatten()
        .filter(|_| v.normalize().scale() == 0)
}

/// `v` as a float that reads back as the same decimal. Bound as a number, it also compares
/// correctly against a numeric expression such as `SUM(..)`; a text bind is only coerced by a
/// column's affinity, never against an aggregate.
pub(super) fn as_real(v: &Decimal) -> Option<f64> {
    let same = |f: &f64| from_real(*f).is_some_and(|back| back == *v);
    f64::try_from(*v)
        .ok()
        .filter(same)
        // The conversion above can be off by one in the last place; parsing the text is not.
        .or_else(|| v.to_string().parse().ok().filter(same))
}

/// The decimal a stored float reads as: Ruby's `Float#to_d` keeps 16 significant digits
/// (`Float::DIG + 1`), truncating, so a double whose shortest text has 17 loses the last one.
pub(super) fn from_real(f: f64) -> Option<Decimal> {
    truncate_16_digits(f)
        .and_then(|cut| Decimal::from_scientific(&cut).ok())
        .map(|d| d.normalize())
}

/// The shortest scientific text of `f`, cut to 16 significant digits (no rounding).
fn truncate_16_digits(f: f64) -> Option<String> {
    let text = format!("{f:e}");
    let (mantissa, exp) = text.split_once('e')?;
    let (sign, digits) = mantissa
        .strip_prefix('-')
        .map_or(("", mantissa), |m| ("-", m));
    let mut kept = 0;
    let mut out = String::new();
    for c in digits.chars() {
        if c.is_ascii_digit() {
            if kept == 16 {
                continue;
            }
            kept += 1;
        }
        out.push(c);
    }
    Some(format!("{sign}{out}e{exp}"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;
    use std::str::FromStr as _;

    #[test]
    fn exact_is_what_reads_back() {
        for (text, exact) in [
            ("0", true),
            ("-0.1", true),
            ("9223372036854775807", true),
            ("9223372036854775807.000", true),
            ("9223372036854775808", false),
            ("79228162514264337593543950335", false),
            ("123456789012345.6", true),
            ("123456789012345.67", false),
            ("1234567.1234567891", false),
            ("0.0000000000000000000000000001", true),
            ("1.10000000000000000000000000", true),
        ] {
            assert_eq!(is_exact_text(text), exact, "{text}");
            let v = Decimal::from_str(text).unwrap();
            if exact && whole(&v).is_none() {
                assert_eq!(
                    from_real(as_real(&v).unwrap()),
                    Some(v.normalize()),
                    "{text}"
                );
            }
        }
        assert!(!is_exact_text("1e400"));
    }
}
