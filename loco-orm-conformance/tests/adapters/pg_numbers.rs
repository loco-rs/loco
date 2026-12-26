//! `adapters/postgresql/numbers_test.rb`, the four `deferred(oracle-trace)` rows (D3006): REAL and
//! DOUBLE PRECISION columns hold finite, infinite and NaN values, and reassigning an infinity
//! or NaN after a reload is no change.
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

#[model(table_name = "postgresql_numbers")]
pub struct PostgresqlNumber {
    pub id: Id<PostgresqlNumber>,
    pub single: f32,
    pub double: f64,
}

async fn setup(cx: &Cx) {
    raw::execute("CREATE TABLE postgresql_numbers (id bigserial PRIMARY KEY, single real, double double precision)")
        .run().on(cx.db())
        .await
        .unwrap();
}

#[tokio::test]
async fn adapters__postgresql__numbers__test_values() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    for sql in [
        "INSERT INTO postgresql_numbers (id, single, double) VALUES (1, 123.456, 123456.789)",
        "INSERT INTO postgresql_numbers (id, single, double) VALUES (2, '-Infinity', 'Infinity')",
        "INSERT INTO postgresql_numbers (id, single, double) VALUES (3, 123.456, 'NaN')",
    ] {
        raw::execute(sql).run().on(cx.db()).await.unwrap();
    }
    let first = PostgresqlNumber::find(Id::new(1))
        .on(cx.db())
        .await
        .unwrap();
    let second = PostgresqlNumber::find(Id::new(2))
        .on(cx.db())
        .await
        .unwrap();
    let third = PostgresqlNumber::find(Id::new(3))
        .on(cx.db())
        .await
        .unwrap();
    check("L32", &first.single);
    check("L33", &first.double);
    check("L34", &second.single);
    check("L35", &second.double);
    check("L36", &third.double.is_nan());
}

#[tokio::test]
async fn adapters__postgresql__numbers__test_update() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let record = PostgresqlNumber::new()
        .set(PostgresqlNumber::single, 123.456)
        .set(PostgresqlNumber::double, 123_456.789)
        .create()
        .on(cx.db())
        .await
        .unwrap();
    record
        .change()
        .set(PostgresqlNumber::single, 789.012)
        .set(PostgresqlNumber::double, 789_012.345)
        .update()
        .on(cx.db())
        .await
        .unwrap();
    let record = PostgresqlNumber::find(Id::new(1))
        .on(cx.db())
        .await
        .unwrap();
    check("L48", &record.single);
    check("L49", &record.double);
}

#[tokio::test]
async fn adapters__postgresql__numbers__test_reassigning_infinity_does_not_mark_record_as_changed()
{
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let record = PostgresqlNumber::new()
        .set(PostgresqlNumber::single, f32::INFINITY)
        .set(PostgresqlNumber::double, f64::NEG_INFINITY)
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let record = PostgresqlNumber::find(record.id).on(cx.db()).await.unwrap();
    let same = record
        .change()
        .set(PostgresqlNumber::single, f32::INFINITY)
        .set(PostgresqlNumber::double, f64::NEG_INFINITY);
    check("L57", &!same.has_changes_to_save());
}

#[tokio::test]
async fn adapters__postgresql__numbers__test_reassigning_nan_does_not_mark_record_as_changed() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let record = PostgresqlNumber::new()
        .set(PostgresqlNumber::single, f32::NAN)
        .set(PostgresqlNumber::double, f64::NAN)
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let record = PostgresqlNumber::find(record.id).on(cx.db()).await.unwrap();
    let same = record
        .change()
        .set(PostgresqlNumber::single, f32::NAN)
        .set(PostgresqlNumber::double, f64::NAN);
    check("L65", &!same.has_changes_to_save());
}
