//! `adapters/postgresql/timestamp_test.rb`, the `timestamp with zone values` rows (D2924). Rails switches its time-zone
//! settings and reconnects, then reads `PostgresqlTimestampWithZone.find(1).time`. loco-orm's `Timestamp` is always the
//! UTC instant, whatever the session time zone, so the value is what is checked; `assert_instance_of Time` /
//! `TimeWithZone` is the Ruby class of the value (no equivalent: the type is `Timestamp`).
use loco_orm::raw;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::p::PostgresqlTimestampWithZone;

/// `INSERT INTO postgresql_timestamp_with_zones (id, time) VALUES (1, '2010-01-01 10:00:00-1')`, then `reconnect!`.
async fn setup() -> Mig {
    let m = Mig::new().await;
    // The table is `time timestamp with time zone` in Rails' schema whichever `datetime` type the test runs under.
    let column = "timestamp with time zone";
    raw::execute(&format!(
        "CREATE TABLE postgresql_timestamp_with_zones (id serial primary key, time {column})"
    ))
    .run(m.db())
    .await
    .unwrap();
    raw::execute("INSERT INTO postgresql_timestamp_with_zones (id, time) VALUES (1, '2010-01-01 10:00:00-1')")
        .run(m.db())
        .await
        .unwrap();
    m
}

async fn find_time(m: &Mig) -> Option<Timestamp> {
    PostgresqlTimestampWithZone::find(1, m.db())
        .await
        .unwrap()
        .time
}

#[tokio::test]
async fn adapters__postgresql__timestamp__test_timestamp_with_zone_values_with_rails_time_zone_support_and_no_time_zone_set(
) {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    check("L26", &find_time(&m).await);
}

#[tokio::test]
async fn adapters__postgresql__timestamp__test_timestamp_with_zone_values_without_rails_time_zone_support(
) {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    // A non-UTC session time zone changes nothing in the value read.
    raw::execute("SET time zone 'America/Jamaica'")
        .run(m.db())
        .await
        .unwrap();
    check("L40", &find_time(&m).await);
}

#[tokio::test]
async fn adapters__postgresql__timestamp__test_timestamp_with_zone_values_with_rails_time_zone_support_and_time_zone_set(
) {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    check("L67", &find_time(&m).await);
}

#[tokio::test]
async fn adapters__postgresql__timestamp__test_timestamp_with_zone_values_with_rails_time_zone_support_and_timestamptz_and_no_time_zone_set(
) {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    check("L97", &find_time(&m).await);
}

#[tokio::test]
async fn adapters__postgresql__timestamp__test_timestamp_with_zone_values_with_rails_time_zone_support_and_timestamptz_and_time_zone_set(
) {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    check("L111", &find_time(&m).await);
}
