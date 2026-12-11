//! `adapters/postgresql/range_test.rb`, `type_cast_for_schema` (five of the eight R10 rows ported).
//!
//! Rails' `type_cast_for_schema(range)` is a Ruby literal. loco-orm's is
//! `migrate::range_schema_literal`, the Rust expression the schema dumper writes for a range
//! default, so each port states the Ruby text for that Rust literal. Only the shape is translated
//! (bounds, `..` against `...`, infinities). The three rows left out need an `exclude_end` flag an
//! open end of a `PgRange` does not carry, or Ruby syntax checking.
use std::ops::Bound;

use loco_orm::pg::PgRange;
use loco_orm::prelude::*;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

fn span<T>(a: T, b: T) -> PgRange<T> {
    PgRange::new(Bound::Included(a), Bound::Excluded(b))
}

fn between(lo: i32, hi: i32) -> PgRange<i32> {
    PgRange::new(Bound::Included(lo), Bound::Included(hi))
}

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::from_ymd_opt(y, m, d).unwrap_or_default()
}

fn ts(y: i32, mo: u32, d: u32, h: u32, mi: u32, micro: u32) -> NaiveDateTime {
    Date::from_ymd_opt(y, mo, d)
        .and_then(|d| d.and_hms_micro_opt(h, mi, 0, micro))
        .unwrap_or_default()
}

// ---- type_cast_for_schema -----------------------------------------------------------------
//
// Rails' `type_cast_for_schema(range)` is a Ruby literal. loco-orm's is `PgRange::schema_literal`,
// the Rust expression the schema dumper writes for a range default, so each port states the
// Ruby text for that Rust literal. Only the shape is translated (bounds, `..` against `...`,
// infinities); nothing about the values is decided here.

fn ruby_bound(text: &str) -> Option<String> {
    let t = text.trim();
    if let Some(rest) = t.strip_prefix("loco_orm::pg::Infinitable::") {
        return match rest {
            "NegInfinity" => Some("-::Float::INFINITY".to_owned()),
            "Infinity" => Some("::Float::INFINITY".to_owned()),
            _ => ruby_bound(rest.strip_prefix("Finite(")?.strip_suffix(')')?),
        };
    }
    if let Some(n) = t
        .strip_suffix("_i32")
        .or_else(|| t.strip_suffix("_i64"))
        .filter(|n| n.parse::<i64>().is_ok())
    {
        return Some(n.to_owned());
    }
    if let Some(args) = t
        .strip_prefix("loco_orm::Decimal::new(")
        .and_then(|r| r.strip_suffix(')'))
    {
        let (mantissa, scale) = args.split_once(", ")?;
        let d = Decimal::new(
            mantissa.strip_suffix("_i64")?.parse().ok()?,
            scale.parse().ok()?,
        );
        return Some(d.to_string());
    }
    let date = |s: &str| -> Option<(i32, u32, u32)> {
        let args = s.strip_prefix("loco_orm::Date::from_ymd_opt(")?;
        let mut parts = args.split(')').next()?.split(", ");
        Some((
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
        ))
    };
    if t.starts_with("loco_orm::Date::from_ymd_opt(") && t.ends_with(".expect(\"date\")") {
        let (y, m, d) = date(t)?;
        return Some(format!("\"{y:04}-{m:02}-{d:02}\""));
    }
    if t.contains("and_hms_micro_opt(") {
        let (y, m, d) = date(t)?;
        let hms = t.split("and_hms_micro_opt(").nth(1)?.split(')').next()?;
        let mut p = hms.split(", ");
        let (h, mi, s) = (p.next()?, p.next()?, p.next()?);
        return Some(format!(
            "\"{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}\"",
            h.parse::<u32>().ok()?,
            mi.parse::<u32>().ok()?,
            s.parse::<u32>().ok()?
        ));
    }
    None
}

/// The Ruby `type_cast_for_schema` text for a `schema_literal`.
fn ruby_literal(literal: &str) -> String {
    let body = literal
        .split_once("::from(")
        .and_then(|(_, r)| r.strip_suffix(')'));
    let Some(body) = body else {
        return format!("unsupported: {literal}");
    };
    // The top-level `..=` / `..`, outside any parentheses.
    let mut depth = 0_i32;
    let bytes = body.as_bytes();
    let mut at = None;
    for (i, c) in body.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            '.' if depth == 0 && bytes.get(i + 1) == Some(&b'.') && at.is_none() => at = Some(i),
            _ => {}
        }
    }
    let Some(i) = at else {
        return format!("unsupported: {literal}");
    };
    let (lo, rest) = body.split_at(i);
    let (op, hi) = rest
        .strip_prefix("..=")
        .map(|h| ("..", h))
        .or_else(|| rest.strip_prefix("..").map(|h| ("...", h)))
        .unwrap_or(("...", ""));
    let side = |s: &str| {
        if s.is_empty() {
            Some("nil".to_owned())
        } else {
            ruby_bound(s)
        }
    };
    match (side(lo), side(hi)) {
        (Some(a), Some(b)) => format!("{a}{op}{b}"),
        _ => format!("unsupported: {literal}"),
    }
}

fn schema_text<T: loco_orm::pg::RangeBound>(range: &PgRange<T>) -> String {
    ruby_literal(&loco_orm::migrate::range_schema_literal(range).unwrap_or_default())
}

/// `type_cast_for_schema` is not reached through a record: a `Cx` still opens the test.
async fn open() -> Mig {
    Mig::new().await
}

#[tokio::test]
async fn adapters__postgresql__range__test_type_cast_for_schema_with_integer_subtype() {
    if rails_skipped() {
        return;
    }
    let _m = open().await;
    check("L658", &schema_text(&span(1, 10)));
    check("L659", &schema_text(&between(1, 10)));
}

#[tokio::test]
async fn adapters__postgresql__range__test_type_cast_for_schema_with_date_subtype() {
    if rails_skipped() {
        return;
    }
    let _m = open().await;
    check(
        "L666",
        &schema_text(&span(day(2024, 1, 1), day(2025, 1, 1))),
    );
}

#[tokio::test]
async fn adapters__postgresql__range__test_type_cast_for_schema_with_timestamp_subtype() {
    if rails_skipped() {
        return;
    }
    let _m = open().await;
    check(
        "L674",
        &schema_text(&span(ts(2024, 1, 1, 0, 0, 0), ts(2025, 1, 1, 0, 0, 0))),
    );
}

#[tokio::test]
async fn adapters__postgresql__range__test_type_cast_for_schema_with_infinity() {
    if rails_skipped() {
        return;
    }
    let _m = open().await;
    let range = PgRange::new(
        Bound::Included(loco_orm::pg::Infinitable::<Decimal>::NegInfinity),
        Bound::Included(loco_orm::pg::Infinitable::<Decimal>::Infinity),
    );
    check("L682", &schema_text(&range));
}

#[tokio::test]
async fn adapters__postgresql__range__test_type_cast_for_schema_with_infinity_date_range() {
    if rails_skipped() {
        return;
    }
    use loco_orm::pg::Infinitable::{Finite, Infinity, NegInfinity};
    let _m = open().await;
    check(
        "L699",
        &schema_text(&PgRange::new(
            Bound::Included(NegInfinity),
            Bound::Excluded(Finite(day(2025, 1, 1))),
        )),
    );
    check(
        "L701",
        &schema_text(&PgRange::new(
            Bound::Included(Finite(day(2024, 1, 1))),
            Bound::Excluded(Infinity),
        )),
    );
}
