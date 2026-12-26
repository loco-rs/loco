//! `adapters/sqlite3/quoting_test.rb`, the six rows whose value loco-orm can show: `type_cast`
//! of a bool and a decimal, `quote` of a string and of a time of day (`dialects = ["sqlite"]`).
use loco_orm::raw::quoting;
use loco_orm::types::Bind;
use loco_orm::{Decimal, Dialect};
use loco_orm_conformance::oracle::{rails_skipped, unchecked};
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

const fn half_past_noon() -> Bind {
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

/// `Time.utc(2018, 3, 11, 12, 30, 0, 999999)`: the Time type keeps only the time of day, which
/// is what a `time` column takes of a dated value, and the literal is dated `2000-01-01`.
#[tokio::test]
async fn adapters__sqlite3__quoting__test_quoted_time_normalizes_date_qualified_time() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let value = chrono::NaiveDate::from_ymd_opt(2018, 3, 11)
        .unwrap()
        .and_hms_micro_opt(12, 30, 0, 999_999)
        .unwrap();
    let time = loco_orm::types::cast::time(&value.to_string()).unwrap();
    check(
        "L70",
        &quoting::quote(&Bind::Time(time), Dialect::Sqlite).unwrap(),
    );
}

// The rows that were `na(R04)` (unit XN, D3302).

#[tokio::test]
async fn adapters__sqlite3__quoting__test_quote_numeric_infinity() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L100",
        &quoting::quote(&Bind::F64(f64::INFINITY), Dialect::Sqlite).unwrap(),
    );
    check(
        "L101",
        &quoting::quote(&Bind::F64(f64::NEG_INFINITY), Dialect::Sqlite).unwrap(),
    );
    let why = "a `Decimal` is always finite";
    unchecked("L102", &["assert_equal"], why);
    unchecked("L103", &["assert_equal"], why);
}

#[tokio::test]
async fn adapters__sqlite3__quoting__test_quote_float_nan() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L107",
        &quoting::quote(&Bind::F64(f64::NAN), Dialect::Sqlite).unwrap(),
    );
    unchecked("L108", &["assert_equal"], "a `Decimal` is always a number");
}

/// `Time.new(2000, 7, 1, 0, 0, 0, "+04:30")`, as a `time` column takes it: the day is dropped and the
/// offset is applied on `2000-01-01`, so the daylight saving time of July plays no part.
fn offset_time() -> chrono::DateTime<chrono::Utc> {
    loco_orm::types::cast::time_on_day_one("2000-07-01 00:00:00 +04:30")
        .unwrap()
        .and_utc()
}

#[tokio::test]
async fn adapters__sqlite3__quoting__test_quoted_time_dst_utc() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let time_of_day = offset_time().time();
    let quoted = quoting::quote(&Bind::Time(time_of_day), Dialect::Sqlite).unwrap();
    check("L81", &quoted.trim_matches('\''));
}

#[tokio::test]
async fn adapters__sqlite3__quoting__test_quoted_time_dst_local() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let zone = loco_orm::rails_time::Zone::named("America/New_York").unwrap();
    let time_of_day = zone.local(offset_time()).time();
    let quoted = quoting::quote(&Bind::Time(time_of_day), Dialect::Sqlite).unwrap();
    check("L94", &quoted.trim_matches('\''));
}

#[tokio::test]
async fn adapters__sqlite3__quoting__test_type_cast_binary_encoding_without_logger() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // A text bind goes to the driver as it is (no re-encoding step exists to log about).
    let hex = "188e035910fdc0e683f80ebc61a82bb6".to_owned();
    let cast = quoting::type_cast(Bind::Text(hex.clone()), Dialect::Sqlite);
    // `assert_equal expected, @conn.type_cast(binary)`: Rails records the random hex as volatile.
    check_held(
        "L36",
        &["assert_equal"],
        matches!(&cast, Bind::Text(text) if *text == hex),
    );
}

#[tokio::test]
async fn adapters__sqlite3__quoting__test_quote_string() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L14", &quoting::quote_string("'"));
}

/// `[@conn, @conn.class].each`: one function serves the instance and the class.
#[tokio::test]
async fn adapters__sqlite3__quoting__test_quote_column_name() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    for _ in 0..2 {
        check("L19", &quoting::quote_column_name("foo"));
        check("L20", &quoting::quote_column_name("hel\"lo"));
    }
}

#[tokio::test]
async fn adapters__sqlite3__quoting__test_quote_table_name() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    for _ in 0..2 {
        check("L26", &quoting::quote_table_name("foo"));
        check("L27", &quoting::quote_table_name("foo.bar"));
        check("L28", &quoting::quote_column_name("hel\"lo.wol\\d"));
    }
}
