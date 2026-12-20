//! Rails `adapters/postgresql/infinity_test.rb` and `date_test.rb` (bucket pg-infinity, D1163).
//!
//! Rails casts `"infinity"` and `Float::INFINITY` into a datetime or date column dynamically.
//! Here the column type carries it: `Infinitable<Date | NaiveDateTime | Timestamp>`, and a
//! string form goes through `f64::from_str` for float columns.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    non_snake_case
)]

use loco_orm::pg::Infinitable;
use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};

use super::common;

#[model(table_name = "postgresql_infinities")]
pub struct PostgresqlInfinity {
    pub id: Id<PostgresqlInfinity>,
    pub float: Option<f64>,
    pub datetime: Option<Infinitable<NaiveDateTime>>,
    pub date: Option<Infinitable<Date>>,
}

#[model(table_name = "pg_infinity_tz")]
pub struct TzInfinity {
    pub id: Id<TzInfinity>,
    pub datetime: Option<Infinitable<Timestamp>>,
}

async fn setup(name: &str) -> Option<Db> {
    let db = common::pg(name).await?;
    raw::execute(
        "CREATE TABLE postgresql_infinities (id bigserial PRIMARY KEY, \"float\" float8, \
         datetime timestamp, date date)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    raw::execute("CREATE TABLE pg_infinity_tz (id bigserial PRIMARY KEY, datetime timestamptz)")
        .run()
        .on(&db)
        .await
        .unwrap();
    Some(db)
}

const fn d(y: i32, m: u32, day: u32) -> Date {
    Date::from_ymd_opt(y, m, day).unwrap()
}

#[tokio::test]
async fn adapters__postgresql__infinity__test_type_casting_infinity_on_a_float_column() {
    let Some(db) = setup("hp_inf_float").await else {
        return;
    };
    let record = PostgresqlInfinity::new()
        .set(PostgresqlInfinity::float, f64::INFINITY)
        .create()
        .on(&db)
        .await
        .unwrap();
    let record = PostgresqlInfinity::find(record.id).on(&db).await.unwrap();
    assert_eq!(record.float, Some(f64::INFINITY));
    // The string forms Rails casts on assignment: "Infinity", "-Infinity", "NaN".
    assert_eq!("Infinity".parse::<f64>().unwrap(), f64::INFINITY);
    assert_eq!("-Infinity".parse::<f64>().unwrap(), f64::NEG_INFINITY);
    assert!("NaN".parse::<f64>().unwrap().is_nan());
    let neg = PostgresqlInfinity::new()
        .set(
            PostgresqlInfinity::float,
            "-Infinity".parse::<f64>().unwrap(),
        )
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        PostgresqlInfinity::find(neg.id)
            .on(&db)
            .await
            .unwrap()
            .float,
        Some(f64::NEG_INFINITY)
    );
    let nan = PostgresqlInfinity::new()
        .set(PostgresqlInfinity::float, "NaN".parse::<f64>().unwrap())
        .create()
        .on(&db)
        .await
        .unwrap();
    assert!(PostgresqlInfinity::find(nan.id)
        .on(&db)
        .await
        .unwrap()
        .float
        .unwrap()
        .is_nan());
}

#[tokio::test]
async fn adapters__postgresql__infinity__test_update_all_with_infinity_on_a_float_column() {
    let Some(db) = setup("hp_inf_float_ua").await else {
        return;
    };
    let record = PostgresqlInfinity::new().create().on(&db).await.unwrap();
    PostgresqlInfinity::query()
        .all_rows()
        .change()
        .set(PostgresqlInfinity::float, f64::INFINITY)
        .update_all()
        .on(&db)
        .await
        .unwrap();
    let record = PostgresqlInfinity::find(record.id).on(&db).await.unwrap();
    assert_eq!(record.float, Some(f64::INFINITY));
}

#[tokio::test]
async fn adapters__postgresql__infinity__test_type_casting_infinity_on_a_datetime_column() {
    let Some(db) = setup("hp_inf_dt").await else {
        return;
    };
    // `"infinity"` and `Float::INFINITY` are both `Infinitable::Infinity` here.
    for v in [Infinitable::Infinity, Infinitable::NegInfinity] {
        let record = PostgresqlInfinity::new()
            .set(PostgresqlInfinity::datetime, v)
            .create()
            .on(&db)
            .await
            .unwrap();
        let record = PostgresqlInfinity::find(record.id).on(&db).await.unwrap();
        assert_eq!(record.datetime, Some(v));
    }
}

#[tokio::test]
async fn adapters__postgresql__infinity__test_type_casting_infinity_on_a_date_column() {
    let Some(db) = setup("hp_inf_date").await else {
        return;
    };
    for v in [Infinitable::Infinity, Infinitable::NegInfinity] {
        let record = PostgresqlInfinity::new()
            .set(PostgresqlInfinity::date, v)
            .create()
            .on(&db)
            .await
            .unwrap();
        let record = PostgresqlInfinity::find(record.id).on(&db).await.unwrap();
        assert_eq!(record.date, Some(v));
    }
}

#[tokio::test]
async fn adapters__postgresql__infinity__test_update_all_with_infinity_on_a_datetime_column() {
    let Some(db) = setup("hp_inf_dt_ua").await else {
        return;
    };
    let record = PostgresqlInfinity::new().create().on(&db).await.unwrap();
    PostgresqlInfinity::query()
        .all_rows()
        .change()
        .set(PostgresqlInfinity::datetime, Infinitable::Infinity)
        .update_all()
        .on(&db)
        .await
        .unwrap();
    let record = PostgresqlInfinity::find(record.id).on(&db).await.unwrap();
    assert_eq!(record.datetime, Some(Infinitable::Infinity));
}

/// Rails "assigning 'infinity' on a datetime column with TZ aware attributes" is not a
/// separate test row here (the id has an apostrophe); a `timestamptz` column is the
/// time-zone-aware type, and it keeps infinity through create and reload.
#[tokio::test]
async fn tz_aware_datetime_keeps_infinity() {
    let Some(db) = setup("hp_inf_tz").await else {
        return;
    };
    for v in [Infinitable::Infinity, Infinitable::NegInfinity] {
        let record = TzInfinity::new()
            .set(TzInfinity::datetime, v)
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(record.datetime, Some(v));
        assert_eq!(
            TzInfinity::find(record.id).on(&db).await.unwrap().datetime,
            Some(v)
        );
    }
}

#[tokio::test]
async fn adapters__postgresql__infinity__test_where_clause_with_infinite_range_on_a_datetime_column(
) {
    let Some(db) = setup("hp_inf_dt_range").await else {
        return;
    };
    let now = chrono::Utc::now().naive_utc();
    let record = PostgresqlInfinity::new()
        .set(PostgresqlInfinity::datetime, Infinitable::Finite(now))
        .create()
        .on(&db)
        .await
        .unwrap();
    let q = || {
        PostgresqlInfinity::query().filter(
            PostgresqlInfinity::datetime.between(Infinitable::NegInfinity, Infinitable::Infinity),
        )
    };
    let taken = q().first().on(&db).await.unwrap().unwrap();
    assert_eq!(taken.id, record.id);
    // The range renders the same SQL whichever way it is written.
    let sql = q().to_sql(Dialect::Postgres).unwrap();
    assert!(sql.contains("BETWEEN"), "{sql}");
}

#[tokio::test]
async fn adapters__postgresql__infinity__test_where_clause_with_infinite_range_on_a_date_column() {
    let Some(db) = setup("hp_inf_date_range").await else {
        return;
    };
    let record = PostgresqlInfinity::new()
        .set(
            PostgresqlInfinity::date,
            Infinitable::Finite(d(2026, 12, 10)),
        )
        .create()
        .on(&db)
        .await
        .unwrap();
    let taken = PostgresqlInfinity::query()
        .filter(PostgresqlInfinity::date.between(Infinitable::NegInfinity, Infinitable::Infinity))
        .first()
        .on(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(taken.id, record.id);
}

// ----- date_test.rb ----------------------------------------------------------------------

#[tokio::test]
async fn adapters__postgresql__date__test_load_infinity_and_beyond() {
    let Some(db) = setup("hp_date_load").await else {
        return;
    };
    for (lit, want) in [
        ("infinity", Infinitable::Infinity),
        ("-infinity", Infinitable::NegInfinity),
    ] {
        raw::execute(&format!(
            "INSERT INTO postgresql_infinities (date) VALUES ('{lit}'::date)"
        ))
        .run()
        .on(&db)
        .await
        .unwrap();
        let row = PostgresqlInfinity::query()
            .filter(PostgresqlInfinity::date.eq(want))
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap();
        let v = row.date.unwrap();
        assert!(v.is_infinite(), "{lit} should be infinite");
        // positive infinity sorts after every date, negative before.
        assert_eq!(v > Infinitable::Finite(d(1, 1, 1)), lit == "infinity");
    }
}

#[tokio::test]
async fn adapters__postgresql__date__test_save_infinity_and_beyond() {
    let Some(db) = setup("hp_date_save").await else {
        return;
    };
    for v in [Infinitable::Infinity, Infinitable::NegInfinity] {
        let t = PostgresqlInfinity::new()
            .set(PostgresqlInfinity::date, v)
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(t.date, Some(v));
    }
}

async fn bc_round_trip(name: &str, date: Date) {
    let Some(db) = setup(name).await else {
        return;
    };
    let t = PostgresqlInfinity::new()
        .set(PostgresqlInfinity::date, Infinitable::Finite(date))
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        PostgresqlInfinity::find(t.id).on(&db).await.unwrap().date,
        Some(Infinitable::Finite(date))
    );
}

/// Rails `Date.new(0) - 1.week`: chrono year 0 is 1 BC, so a week before it is `0000-12-25`
/// of the previous year, 2 BC.
#[tokio::test]
async fn adapters__postgresql__date__test_bc_date() {
    bc_round_trip("hp_bc", d(0, 1, 1) - chrono::Duration::weeks(1)).await;
}

#[tokio::test]
async fn adapters__postgresql__date__test_bc_date_leap_year() {
    bc_round_trip("hp_bc_leap", d(-4, 2, 29)).await;
}

#[tokio::test]
async fn adapters__postgresql__date__test_bc_date_year_zero() {
    bc_round_trip("hp_bc_zero", d(0, 4, 7)).await;
}
