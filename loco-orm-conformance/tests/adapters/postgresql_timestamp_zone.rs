//! `adapters/postgresql/timestamp_test.rb`, the `timestamp with zone values` rows (D2924, D2933). Rails switches its
//! time-zone settings and reconnects, then reads `PostgresqlTimestampWithZone.find(1).time`. A plain `Timestamp` column is
//! Ruby's `Time` (an instant, whatever the session time zone); a column typed `Attr<ZonedAttr>` is a time-zone-aware
//! attribute (`aware_types` has the column's type) and reads as `ActiveSupport::TimeWithZone` in `Time.zone`.
use super::postgresql_timestamp::DatetimeAs;
use loco_orm::migrate::DatetimeType;
use loco_orm::raw;
use loco_orm::types::Attr;
use loco_orm::zone::{with_zone, TimeWithZone, TimeZone, ZonedAttr};
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::p::PostgresqlTimestampWithZone;
use loco_orm_conformance::ser::Ser;

/// A Ruby class in the trace: `{"__class": name}`.
struct Class(&'static str);

impl Ser for Class {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__class": self.0 })
    }
}

/// The same table read as a time-zone-aware attribute.
#[model(table_name = "postgresql_timestamp_with_zones")]
pub struct AwareStamp {
    pub id: Id<AwareStamp, i32>,
    pub time: Option<Attr<ZonedAttr>>,
}

/// `assert_instance_of ActiveSupport::TimeWithZone`: the value is one by its type.
const fn time_with_zone_class(_: &TimeWithZone) -> Class {
    Class("ActiveSupport::TimeWithZone")
}

/// `assert_instance_of Time`: a `Timestamp` is an instant.
const fn time_class(_: &Timestamp) -> Class {
    Class("Time")
}

/// `INSERT INTO postgresql_timestamp_with_zones (id, time) VALUES (1, '2010-01-01 10:00:00-1')`, then `reconnect!`.
async fn setup() -> Mig {
    let m = Mig::new().await;
    // The table is `time timestamp with time zone` in Rails' schema whichever `datetime` type the test runs under.
    let column = "timestamp with time zone";
    raw::execute(&format!(
        "CREATE TABLE postgresql_timestamp_with_zones (id serial primary key, time {column})"
    ))
    .run()
    .on(m.db())
    .await
    .unwrap();
    raw::execute("INSERT INTO postgresql_timestamp_with_zones (id, time) VALUES (1, '2010-01-01 10:00:00-1')")
        .run().on(m.db())
        .await
        .unwrap();
    m
}

/// `with_postgresql_datetime_type(:timestamptz)`: the column is a `datetime` under that setting.
async fn setup_timestamptz() -> Mig {
    let mut m = Mig::new().await;
    let as_timestamptz = DatetimeAs::new(DatetimeType::Timestamptz);
    m.apply(|s| {
        s.create_table("postgresql_timestamp_with_zones", |t| {
            t.integer("id").primary_key();
            t.datetime("time").null();
        });
    })
    .await
    .unwrap();
    drop(as_timestamptz);
    m.execute("INSERT INTO postgresql_timestamp_with_zones (id, time) VALUES (1, '2010-01-01 10:00:00-1')")
        .await
        .unwrap();
    m
}

async fn find_time(m: &Mig) -> Option<Timestamp> {
    PostgresqlTimestampWithZone::find(1)
        .on(m.db())
        .await
        .unwrap()
        .time
}

/// `Time.zone = "Pacific Time (US & Canada)"`, the column aware: the instant, read as a `TimeWithZone`.
async fn aware_check(m: &Mig, l_value: &str, l_class: &str) {
    let pacific = TimeZone::named("Pacific Time (US & Canada)").unwrap();
    with_zone(pacific, async {
        let row = AwareStamp::find(1).on(m.db()).await.unwrap();
        let time = row.time.unwrap().0;
        check(l_value, &time.utc());
        check(l_class, &time_with_zone_class(&time));
    })
    .await;
}

#[tokio::test]
async fn adapters__postgresql__timestamp__test_timestamp_with_zone_values_with_rails_time_zone_support_and_no_time_zone_set(
) {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let time = find_time(&m).await;
    check("L26", &time);
    check("L27", &time_class(&time.unwrap()));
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
        .run()
        .on(m.db())
        .await
        .unwrap();
    let time = find_time(&m).await;
    check("L40", &time);
    check("L41", &time_class(&time.unwrap()));
}

#[tokio::test]
async fn adapters__postgresql__timestamp__test_timestamp_with_zone_values_with_rails_time_zone_support_and_time_zone_set(
) {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    aware_check(&m, "L67", "L68").await;
}

#[tokio::test]
async fn adapters__postgresql__timestamp__test_timestamp_with_zone_values_with_rails_time_zone_support_and_timestamptz_and_no_time_zone_set(
) {
    if rails_skipped() {
        return;
    }
    let m = setup_timestamptz().await;
    let time = find_time(&m).await;
    check("L97", &time);
    check("L98", &time_class(&time.unwrap()));
}

#[tokio::test]
async fn adapters__postgresql__timestamp__test_timestamp_with_zone_values_with_rails_time_zone_support_and_timestamptz_and_time_zone_set(
) {
    if rails_skipped() {
        return;
    }
    let m = setup_timestamptz().await;
    aware_check(&m, "L111", "L112").await;
}
