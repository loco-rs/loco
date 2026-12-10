//! Rails' `inspect` text of a record (`ActiveRecord::Core#inspect`, `attribute_for_inspect`):
//! `#<Topic id: 1, title: "The First Topic", last_read: "2004-04-15", important: nil>`.
//!
//! Values are written as Ruby writes them: `String#inspect` escapes, `nil`, `BigDecimal` as
//! `0.3415e2`, a time as `"2003-07-16 14:28:11.223300000 +0000"` (`to_fs(:inspect)`), a date as
//! `"2004-04-15"`. A string longer than 50 characters is cut to 50 and `...` (`format_for_inspect`);
//! a column a `filter_attributes` entry matches reads `[FILTERED]`.

use std::fmt::Write as _;

use crate::filter::Active;
use crate::model::Model;
use crate::types::Bind;

/// Ruby's `String#inspect` of `text`.
#[must_use]
pub fn string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\u{1b}' => out.push_str("\\e"),
            '\u{7}' => out.push_str("\\a"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\u{b}' => out.push_str("\\v"),
            '#' if matches!(chars.peek(), Some('{' | '$' | '@')) => out.push_str("\\#"),
            '\u{7f}' => out.push_str("\\x7F"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04X}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Ruby's `Float#inspect`.
#[must_use]
pub fn float(v: f64) -> String {
    if v.is_nan() {
        return "NaN".to_owned();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    let a = v.abs();
    if a == 0.0 || (1e-4..1e16).contains(&a) {
        let s = format!("{v}");
        return if s.contains('.') { s } else { format!("{s}.0") };
    }
    let s = format!("{v:e}");
    let (mantissa, exp) = s.split_once('e').unwrap_or((&s, "0"));
    let mantissa = if mantissa.contains('.') {
        mantissa.to_owned()
    } else {
        format!("{mantissa}.0")
    };
    let exp: i32 = exp.parse().unwrap_or(0);
    format!(
        "{mantissa}e{}{:02}",
        if exp < 0 { '-' } else { '+' },
        exp.abs()
    )
}

/// Ruby's `BigDecimal#inspect` of a decimal written as text (`34.15` is `0.3415e2`).
#[must_use]
pub fn big_decimal(text: &str) -> String {
    let (neg, body) = text.strip_prefix('-').map_or((false, text), |b| (true, b));
    let (int, frac) = body.split_once('.').unwrap_or((body, ""));
    let digits: String = format!("{int}{frac}");
    let lead = digits.len() - digits.trim_start_matches('0').len();
    let significant = digits.trim_start_matches('0').trim_end_matches('0');
    if significant.is_empty() {
        return if neg { "-0.0" } else { "0.0" }.to_owned();
    }
    let exp = i64::try_from(int.len()).unwrap_or(0) - i64::try_from(lead).unwrap_or(0);
    format!("{}0.{significant}e{exp}", if neg { "-" } else { "" })
}

fn bytes(b: &[u8]) -> String {
    let mut out = String::from("\"");
    for &x in b {
        match x {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\t' => out.push_str("\\t"),
            b'\r' => out.push_str("\\r"),
            0x20..=0x7e => out.push(char::from(x)),
            _ => {
                let _ = write!(out, "\\x{x:02X}");
            }
        }
    }
    out.push('"');
    out
}

fn json(v: &serde_json::Value) -> String {
    use serde_json::Value;
    match v {
        Value::Null => "nil".to_owned(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => string(s),
        Value::Array(a) => format!("[{}]", a.iter().map(json).collect::<Vec<_>>().join(", ")),
        Value::Object(o) if o.is_empty() => "{}".to_owned(),
        Value::Object(o) => format!(
            "{{{}}}",
            o.iter()
                .map(|(k, v)| format!("{} => {}", string(k), json(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// `value.inspect` as Ruby writes the attribute: dates and times are the quoted `to_fs(:inspect)`
/// text.
#[must_use]
pub fn literal(bind: &Bind) -> String {
    match bind {
        Bind::Null(_) => "nil".to_owned(),
        Bind::Bool(b) => b.to_string(),
        Bind::I16(n) => n.to_string(),
        Bind::I32(n) => n.to_string(),
        Bind::I64(n) => n.to_string(),
        Bind::F32(f) => float(f.to_string().parse().unwrap_or_else(|_| f64::from(*f))),
        Bind::F64(f) => float(*f),
        Bind::Text(t) => string(t),
        Bind::Bytes(b) => bytes(b),
        Bind::Timestamp(t) => format!("\"{}\"", t.format("%Y-%m-%d %H:%M:%S%.9f +0000")),
        Bind::NaiveDateTime(t) => format!("\"{}\"", t.format("%Y-%m-%d %H:%M:%S%.9f +0000")),
        Bind::Date(d) => format!("\"{}\"", d.format("%Y-%m-%d")),
        Bind::Time(t) => format!("\"2000-01-01 {} +0000\"", t.format("%H:%M:%S%.9f")),
        Bind::Uuid(u) => string(&u.to_string()),
        Bind::Decimal(d) => big_decimal(&d.to_string()),
        Bind::Numeric(n) => big_decimal(n),
        Bind::Json(v) => json(v),
        Bind::Array(_, items) => {
            format!(
                "[{}]",
                items.iter().map(literal).collect::<Vec<_>>().join(", ")
            )
        }
        Bind::Pg(_, held) => string(held.message()),
        Bind::Enum(_, label) => string(label),
        other => format!("{other:?}"),
    }
}

/// Rails' `format_for_inspect`: a string longer than 50 characters is cut to 50 and `...`; a
/// NULL is `nil`; a filtered column is `[FILTERED]`.
#[must_use]
pub fn attribute<M: Model>(field: &str, bind: &Bind) -> String {
    if matches!(bind, Bind::Null(_)) {
        return "nil".to_owned();
    }
    if Active::<M>::of().shown(field, &()).is_some() {
        return "[FILTERED]".to_owned();
    }
    match bind {
        Bind::Text(t) if t.chars().count() > 50 => {
            let cut: String = t.chars().take(50).collect();
            string(&format!("{cut}..."))
        }
        other => literal(other),
    }
}

/// Rails' `inspect` of a record: `#<Topic id: 1, title: "..">`, every column in table order.
#[must_use]
pub fn record<M: Model>(binds: &[Bind]) -> String {
    let list: Vec<String> = M::COLUMNS
        .iter()
        .zip(binds)
        .map(|(c, b)| format!("{}: {}", c.name, attribute::<M>(c.field, b)))
        .collect();
    format!("#<{} {}>", M::NAME, list.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ruby_literals() {
        assert_eq!(
            string("a\nb \"q\" #{x} \u{1}"),
            "\"a\\nb \\\"q\\\" \\#{x} \\u0001\""
        );
        assert_eq!(float(1.0), "1.0");
        assert_eq!(float(1.5), "1.5");
        assert_eq!(float(1e20), "1.0e+20");
        assert_eq!(float(0.00001), "1.0e-05");
        assert_eq!(big_decimal("34.15"), "0.3415e2");
        assert_eq!(big_decimal("0.05"), "0.5e-1");
        assert_eq!(big_decimal("-100"), "-0.1e3");
        assert_eq!(big_decimal("0.00"), "0.0");
    }
}
