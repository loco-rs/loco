//! Rails `adapters/postgresql/interval_test.rb` (bucket pg-interval, D1061).
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    non_snake_case
)]

use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::pg::{IntervalText, PgInterval};
use loco_orm::prelude::*;
use loco_orm::sql::avg_interval;

use super::common;
use common::UpOnly;

#[model(table_name = "interval_data_types")]
pub struct IntervalDataType {
    pub id: Id<IntervalDataType>,
    pub maximum_term: Option<PgInterval>,
    pub minimum_term: Option<PgInterval>,
    pub default_term: Option<PgInterval>,
    pub all_terms: Option<Vec<PgInterval>>,
    pub legacy_term: Option<IntervalText>,
}

async fn setup(name: &str) -> Option<Db> {
    let db = common::pg(name).await?;
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "m",
            UpOnly(|s| {
                s.create_table("interval_data_types", |t| {
                    t.id();
                    t.interval("maximum_term").null();
                    t.interval("minimum_term").precision(3).null();
                    t.interval("default_term")
                        .default_sql("'P3Y'::interval")
                        .null();
                    t.array("all_terms", |e| {
                        e.interval();
                    })
                    .null();
                    t.interval("legacy_term").null();
                });
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    Some(db)
}

const fn d(y: i32, mo: i32, days: i32, micros: i64) -> PgInterval {
    PgInterval::new(y * 12 + mo, days, micros)
}

#[tokio::test]
async fn adapters__postgresql__interval__test_column() {
    let Some(db) = setup("qr_iv_col").await else {
        return;
    };
    let cols = db.schema().columns("interval_data_types").await.unwrap();
    let get = |n: &str| cols.iter().find(|c| c.name == n).unwrap().clone();
    let (max, min) = (get("maximum_term"), get("minimum_term"));
    assert_eq!(max.precision, None);
    assert_eq!(min.precision, Some(3));
    assert_eq!(max.sql_type, "interval");
    assert_eq!(min.sql_type, "interval(3)");
}

#[tokio::test]
async fn adapters__postgresql__interval__test_interval_type() {
    let Some(db) = setup("qr_iv_type").await else {
        return;
    };
    let rec = IntervalDataType::new()
        .set(
            IntervalDataType::maximum_term,
            d(6, 5, 4, 3 * 3_600_000_000 + 2 * 60_000_000 + 1_000_000),
        )
        .set(
            IntervalDataType::minimum_term,
            d(1, 2, 3, 4 * 3_600_000_000 + 5 * 60_000_000 + 6_234_567),
        )
        .set(
            IntervalDataType::all_terms,
            vec![
                PgInterval::months(1),
                PgInterval::years(1),
                PgInterval::hours(1),
            ],
        )
        .set(IntervalDataType::legacy_term, IntervalText::new("33 years"))
        .create()
        .on(&db)
        .await
        .unwrap();
    let i = IntervalDataType::find(rec.id).on(&db).await.unwrap();
    assert_eq!(i.maximum_term.unwrap().iso8601(), "P6Y5M4DT3H2M1S");
    // `interval(3)` rounds the seconds to milliseconds.
    assert_eq!(i.minimum_term.unwrap().iso8601(), "P1Y2M3DT4H5M6.235S");
    assert_eq!(i.default_term.unwrap().iso8601(), "P3Y");
    let all: Vec<String> = i.all_terms.unwrap().iter().map(|t| t.iso8601()).collect();
    assert_eq!(all, ["P1M", "P1Y", "PT1H"]);
    assert_eq!(i.legacy_term, Some(IntervalText::new("P33Y")));
}

#[tokio::test]
async fn adapters__postgresql__interval__test_interval_type_cast_from_invalid_string() {
    // Rails casts a string that is not an ISO 8601 duration to nil.
    assert_eq!(PgInterval::parse_iso8601("1 year 2 minutes"), None);
    let Some(db) = setup("qr_iv_bad").await else {
        return;
    };
    // Cast to nil, the column stays unset.
    let rec = IntervalDataType::new().create().on(&db).await.unwrap();
    assert_eq!(
        IntervalDataType::find(rec.id)
            .on(&db)
            .await
            .unwrap()
            .maximum_term,
        None
    );
}

#[tokio::test]
async fn adapters__postgresql__interval__test_interval_type_cast_from_numeric() {
    let Some(db) = setup("qr_iv_num").await else {
        return;
    };
    // A number is seconds.
    let rec = IntervalDataType::new()
        .set(IntervalDataType::minimum_term, PgInterval::seconds(36000))
        .create()
        .on(&db)
        .await
        .unwrap();
    let i = IntervalDataType::find(rec.id).on(&db).await.unwrap();
    assert_eq!(i.minimum_term.unwrap().iso8601(), "PT10H");
}

#[test]
fn adapters__postgresql__interval__test_interval_type_cast_string_and_numeric_from_user() {
    let max = PgInterval::parse_iso8601("P1YT2M").unwrap();
    let min = PgInterval::parse_iso8601("PT10H").unwrap();
    assert_eq!(max.iso8601(), "P1YT2M");
    assert_eq!(min.iso8601(), "PT10H");
    assert_eq!(
        PgInterval::parse_iso8601("P1DT1H").unwrap().iso8601(),
        "P1DT1H"
    );
}

#[tokio::test]
async fn adapters__postgresql__interval__test_average_interval_type() {
    let Some(db) = setup("qr_iv_avg").await else {
        return;
    };
    for t in [PgInterval::years(6), PgInterval::months(4)] {
        IntervalDataType::new()
            .set(IntervalDataType::maximum_term, t)
            .create()
            .on(&db)
            .await
            .unwrap();
    }
    let avg = IntervalDataType::query()
        .all_rows()
        .select((avg_interval(IntervalDataType::maximum_term),))
        .first()
        .on(&db)
        .await
        .unwrap()
        .and_then(|(v,)| v)
        .unwrap();
    assert_eq!(avg, d(3, 2, 0, 0));
}
