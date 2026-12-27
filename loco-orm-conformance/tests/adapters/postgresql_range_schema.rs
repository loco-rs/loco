//! `adapters/postgresql/range_test.rb`, `type_cast_for_schema`.
//!
//! Rails' `type_cast_for_schema(range)` is a Ruby literal. loco-orm's is
//! `migrate::range_schema_literal`, the Rust expression the schema dumper writes for a range
//! default, so each port states the Ruby text for that Rust literal. Only the shape is translated
//! (bounds, `..` against `...`, infinities).
use std::ops::Bound;

use loco_orm::pg::PgRange;
use loco_orm::prelude::*;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{rails_skipped, unchecked};
use loco_orm_conformance::prelude::*;

const fn span<T>(a: T, b: T) -> PgRange<T> {
    PgRange::new(Bound::Included(a), Bound::Excluded(b))
}

const fn between(lo: i32, hi: i32) -> PgRange<i32> {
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
    // `PgRange::<T>::new(Bound::Unbounded, Bound::Included(10_i32))`: the form with an open end.
    if let Some(args) = literal
        .split_once(">::new(")
        .and_then(|(_, r)| r.strip_suffix(')'))
    {
        let bound = |b: &str| -> Option<(Option<String>, bool)> {
            let b = b.trim().trim_start_matches("std::ops::Bound::");
            if b == "Unbounded" {
                return Some((None, false));
            }
            let (kind, v) = b.split_once('(')?;
            Some((Some(ruby_bound(v.strip_suffix(')')?)?), kind == "Excluded"))
        };
        let Some((lo, hi)) = args.split_once(", std::ops::Bound::") else {
            return format!("unsupported: {literal}");
        };
        let (Some(lo), Some(hi)) = (bound(lo), bound(&format!("std::ops::Bound::{hi}"))) else {
            return format!("unsupported: {literal}");
        };
        let op = if hi.1 { "..." } else { ".." };
        return format!(
            "{}{op}{}",
            lo.0.unwrap_or_else(|| "nil".to_owned()),
            hi.0.unwrap_or_else(|| "nil".to_owned())
        );
    }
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
    // An endless range has no end to exclude: Rails' `Range.new(1, nil)` keeps `exclude_end` false.
    let op = if hi.is_empty() { ".." } else { op };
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

// ---- nil bounds and valid literals (D2735) ----------------------------------------------------------------

const fn open_low<T>(hi: Bound<T>) -> PgRange<T> {
    PgRange::new(Bound::Unbounded, hi)
}

const fn open_high<T>(lo: Bound<T>) -> PgRange<T> {
    PgRange::new(lo, Bound::Unbounded)
}

#[tokio::test]
async fn adapters__postgresql__range__test_type_cast_for_schema_with_nil_bounds() {
    if rails_skipped() {
        return;
    }
    let _m = open().await;
    check("L691", &schema_text(&open_low(Bound::Included(10_i32))));
    check("L692", &schema_text(&open_high(Bound::Included(1_i32))));
}

#[tokio::test]
async fn adapters__postgresql__range__test_type_cast_for_schema_with_nil_date_range() {
    if rails_skipped() {
        return;
    }
    let _m = open().await;
    check(
        "L709",
        &schema_text(&open_low(Bound::Excluded(day(2025, 1, 1)))),
    );
    unchecked(
        "L711",
        &["assert_equal"],
        "`date..nil` and `date...nil` are one PgRange: a side without a bound has nothing to include or exclude",
    );
}

#[tokio::test]
async fn adapters__postgresql__range__test_type_cast_for_schema_returns_valid_ruby() {
    if rails_skipped() {
        return;
    }
    let _m = open().await;
    // Rails compiles each literal as Ruby; loco-orm's literal is a Rust expression, so it must parse as one.
    let literals = [
        loco_orm::migrate::range_schema_literal(&span(1_i32, 10)),
        loco_orm::migrate::range_schema_literal(&PgRange::new(
            Bound::Included(loco_orm::Decimal::new(15, 1)),
            Bound::Included(loco_orm::Decimal::new(25, 1)),
        )),
        loco_orm::migrate::range_schema_literal(&span(day(2024, 1, 1), day(2025, 1, 1))),
        loco_orm::migrate::range_schema_literal(&span(
            ts(2024, 1, 1, 0, 0, 0),
            ts(2025, 1, 1, 0, 0, 0),
        )),
        loco_orm::migrate::range_schema_literal(&span(
            ts(2024, 1, 1, 0, 0, 0).and_utc(),
            ts(2025, 1, 1, 0, 0, 0).and_utc(),
        )),
    ];
    for (i, literal) in literals.iter().enumerate() {
        let parses = literal
            .as_deref()
            .is_some_and(|l| syn::parse_str::<syn::Expr>(l).is_ok());
        loco_orm_conformance::oracle::check_held(&format!("L734#{i}"), &["assert_kind_of"], parses);
    }
}
