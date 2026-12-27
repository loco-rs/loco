//! `adapters/postgresql/datatype_test.rb`, the `interval` and `text` rows (D2913).
use loco_orm::migrate::prelude::*;
use loco_orm::pg::PgInterval;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{check_err, rails_skipped};
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

#[model(table_name = "postgresql_times")]
pub struct PostgresqlTimeRow {
    pub id: Id<PostgresqlTimeRow>,
    pub time_interval: Option<PgInterval>,
    pub scaled_time_interval: Option<PgInterval>,
}

/// `setup`: the `postgresql_times` row `INSERT .. VALUES (1, '1 year 2 days ago', '3 weeks ago')`.
async fn with_row() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("postgresql_times", |t| {
            t.id();
            t.interval("time_interval").null();
            t.interval("scaled_time_interval").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    raw::execute("INSERT INTO postgresql_times (id, time_interval, scaled_time_interval) VALUES (1, '1 year 2 days ago', '3 weeks ago')")
        .run().on(m.db())
        .await
        .unwrap();
    m
}

#[allow(
    clippy::ref_option,
    reason = "the helper is called with `&row.column` at every call site; `Option<&T>` would need `.as_ref()` at each"
)]
fn duration(i: &Option<PgInterval>) -> Value {
    json!({"__duration": i.map(loco_orm::pg::PgInterval::iso8601)})
}

#[tokio::test]
async fn adapters__postgresql__datatype__test_time_values() {
    if rails_skipped() {
        return;
    }
    let m = with_row().await;
    let first = PostgresqlTimeRow::find(Id::new(1))
        .on(m.db())
        .await
        .unwrap();
    check(
        "L43",
        &first.time_interval.map(loco_orm::pg::PgInterval::iso8601),
    );
    check("L44", &duration(&first.scaled_time_interval));
}

#[tokio::test]
async fn adapters__postgresql__datatype__test_update_large_time_in_seconds() {
    if rails_skipped() {
        return;
    }
    let m = with_row().await;
    let first = PostgresqlTimeRow::find(Id::new(1))
        .on(m.db())
        .await
        .unwrap();
    // Rails builds a duration of parts from the seconds of `70.years.to_f` and sends `P70Y`; a
    // `PgInterval` is made of its parts, so the years are given as such.
    let saved = first
        .change()
        .set(
            PostgresqlTimeRow::scaled_time_interval,
            Some(PgInterval::years(70)),
        )
        .update()
        .on(m.db())
        .await;
    check("L49", &saved.is_ok());
    let back = PostgresqlTimeRow::find(Id::new(1))
        .on(m.db())
        .await
        .unwrap();
    check("L51", &duration(&back.scaled_time_interval));
}

#[tokio::test]
async fn adapters__postgresql__datatype__test_text_columns_are_limitless_the_upper_limit_is_one_gb()
{
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    // `type_to_sql(:text, limit: 100_000)` is `text`; a limit past 1 GB is an `ArgumentError`.
    m.apply(|s| {
        s.create_table("text_limits", |t| {
            t.id();
            t.text("body").limit(100_000).null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let c = m
        .db()
        .schema()
        .column("text_limits", "body")
        .await
        .unwrap()
        .unwrap();
    check("L67", &c.sql_type);
    let too_big = m
        .apply(|s| {
            s.create_table("text_limits_big", |t| {
                t.id();
                t.text("body").limit(4_294_967_295).null();
            });
        })
        .await;
    check_err("L68", &too_big.map(|_| ()));
}
