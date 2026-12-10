//! `adapters/sqlite3/quoting_test.rb`, the six rows whose value loco-orm can show: `type_cast`
//! of a bool and a decimal, `quote` of a string and of a time of day (`dialects = ["sqlite"]`).
use loco_orm::raw::quoting;
use loco_orm::types::Bind;
use loco_orm::{Decimal, Dialect};
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

fn i64_of(b: &Bind) -> i64 {
    match b {
        Bind::I64(v) => *v,
        other => panic!("not an integer: {other:?}"),
    }
}

fn f64_of(b: &Bind) -> f64 {
    match b {
        Bind::F64(v) => *v,
        other => panic!("not a float: {other:?}"),
    }
}

#[tokio::test]
async fn adapters__sqlite3__quoting__test_type_cast_true() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L40",
        &i64_of(&quoting::type_cast(Bind::Bool(true), Dialect::Sqlite)),
    );
}

#[tokio::test]
async fn adapters__sqlite3__quoting__test_type_cast_false() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L44",
        &i64_of(&quoting::type_cast(Bind::Bool(false), Dialect::Sqlite)),
    );
}

#[tokio::test]
async fn adapters__sqlite3__quoting__test_type_cast_bigdecimal() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let bd = Decimal::new(100, 1);
    check(
        "L49",
        &f64_of(&quoting::type_cast(Bind::Decimal(bd), Dialect::Sqlite)),
    );
}

#[tokio::test]
async fn adapters__sqlite3__quoting__test_quoting_binary_strings() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let quoted = quoting::quote(&Bind::Text("hello".into()), Dialect::Sqlite).unwrap();
    check("L56", &quoted);
}

fn half_past_noon() -> Bind {
    Bind::Time(chrono::NaiveTime::from_hms_micro_opt(12, 30, 0, 999_999).unwrap())
}

#[tokio::test]
async fn adapters__sqlite3__quoting__test_quoted_time_returns_date_qualified_time() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L63",
        &quoting::quote(&half_past_noon(), Dialect::Sqlite).unwrap(),
    );
}

/// `Time.utc(2018, 3, 11, 12, 30, 0, 999999)`: the Time type keeps only the time of day, so the
/// bind is the same one and the literal is dated `2000-01-01`.
#[tokio::test]
async fn adapters__sqlite3__quoting__test_quoted_time_normalizes_date_qualified_time() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L70",
        &quoting::quote(&half_past_noon(), Dialect::Sqlite).unwrap(),
    );
}
