//! `base_test.rb` rows of `spec:12.20`: the column defaults of `defaults` on a new record, read
//! under `default_timezone = :local` (`Cx::in_zone` sets the process zone to New York and opens the
//! connection with `DefaultTimezone::Local`) and under `:utc` with a `Time.zone` set (D3026).
//! A `timestamp` default is a wall time; `:local` reads it in the process zone, `:utc` as UTC.
use loco_orm::zone::{with_zone, TimeZone};
use loco_orm::NewRow as _;
use loco_orm_conformance::oracle::check_passes;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

/// `fixtures :topics` is enough: `defaults` is only read for its column defaults.
const FIXTURES: &[&str] = &["topics"];

/// `Default`: the columns of `defaults` with a literal date or time as default.
#[model(table_name = "defaults")]
pub struct Default {
    pub id: Id<Default>,
    pub fixed_date: Option<loco_orm::Date>,
    pub fixed_time: Option<Timestamp>,
}

/// The same with PostgreSQL's `fixed_time_with_time_zone`, which SQLite's table does not have.
#[model(table_name = "defaults")]
pub struct ZonedDefault {
    pub id: Id<ZonedDefault>,
    pub fixed_time_with_time_zone: Option<Timestamp>,
}

/// A new record does not hold the date or time that the table has as default.
fn no_default_instants() -> bool {
    known_gap(OracleDialect::Sqlite, "unsaved-instant-default")
        || known_gap(OracleDialect::Postgres, "unsaved-instant-default")
}

/// `Default.new.fixed_time`.
async fn fixed_time(tx: &Transaction<'_>) -> Option<Timestamp> {
    let default = Default::new().unsaved(tx).await.unwrap();
    default.get(Default::fixed_time)
}

async fn all_three(tx: &Transaction<'_>, keys: [&str; 3]) {
    let default = Default::new().unsaved(tx).await.unwrap();
    check(keys[0], &default.get(Default::fixed_date));
    check(keys[1], &default.get(Default::fixed_time));
    if matches!(OracleDialect::current(), OracleDialect::Postgres) {
        let default = ZonedDefault::new().unsaved(tx).await.unwrap();
        check(
            keys[2],
            &default.get(ZonedDefault::fixed_time_with_time_zone),
        );
    }
}

#[tokio::test]
async fn base__test_default_in_local_time() {
    if no_default_instants() {
        return;
    }
    let cx = Cx::in_zone(FIXTURES, "America/New_York").await;
    let tx = cx.tx().await;
    all_three(&tx, ["L1128", "L1129", "L1132"]).await;
}

#[tokio::test]
async fn base__test_default_in_utc() {
    if no_default_instants() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    all_three(&tx, ["L1142", "L1143", "L1146"]).await;
}

#[tokio::test]
async fn base__test_default_in_utc_with_time_zone() {
    if no_default_instants() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let central = TimeZone::named("Central Time (US & Canada)").unwrap();
    with_zone(central, async {
        all_three(&tx, ["L1156", "L1157", "L1160"]).await;
    })
    .await;
}

#[tokio::test]
async fn base__test_switching_default_time_zone() {
    if no_default_instants() {
        return;
    }
    // `default_timezone` belongs to a pool: the two settings are two pools.
    let cx = Cx::isolated_file(FIXTURES).await;
    let local = cx.local_pool("America/New_York").await;
    for _ in 0..2 {
        check("L1170", &fixed_time(&local.begin().await.unwrap()).await);
        check("L1173", &fixed_time(&cx.db().begin().await.unwrap()).await);
    }
}

#[tokio::test]
async fn base__test_mutating_time_objects() {
    if no_default_instants() {
        return;
    }
    let cx = Cx::in_zone(FIXTURES, "America/New_York").await;
    let tx = cx.tx().await;
    check("L1182", &fixed_time(&tx).await);
    // `.utc` changes the value that was read, in Rails. A read value is the caller's own here, and
    // the next new record has the default again.
    let read = fixed_time(&tx).await.unwrap();
    check("L1183", &Some(read.with_timezone(&chrono::Utc)));
    check("L1184", &fixed_time(&tx).await);
}

#[tokio::test]
async fn base__test_connection_in_local_time() {
    if no_default_instants() {
        return;
    }
    // Rails runs this test with the process zone at UTC, so the local time of the connection is UTC.
    let cx = Cx::in_zone(FIXTURES, "UTC").await;
    let tx = cx.tx().await;
    all_three(&tx, ["L1198", "L1199", "L1202"]).await;
}

#[tokio::test]
async fn base__test_connection_in_utc_time() {
    if no_default_instants() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    all_three(&tx, ["L1218", "L1219", "L1222"]).await;
}

// ---- `preserving_time_objects`: a time written under a zone comes back as the same instant (D3024) ----

use loco_orm::zone::TimeWithZone;
use loco_orm_conformance::ser::Ser;

/// `Time#to_a`: `[sec, min, hour, day, month, year, wday, yday, isdst, zone]`.
struct BrokenDown(TimeWithZone);

impl Ser for BrokenDown {
    fn ser(&self) -> serde_json::Value {
        let (s, mi, h, d, mo, y, wd, yd, dst, z) = self.0.to_a();
        serde_json::json!([s, mi, h, d, mo, y, wd, yd, dst, z])
    }
}

#[model(table_name = "topics")]
pub struct WrittenTopic {
    pub id: Id<WrittenTopic>,
    pub written_on: Option<Timestamp>,
}

/// `Topic.create("written_on" => time)`, then `Topic.find(id).reload.written_on`.
async fn round_trip(tx: &Transaction<'_>, time: Timestamp) -> Timestamp {
    let topic = WrittenTopic::new()
        .set(WrittenTopic::written_on, time)
        .create()
        .on(tx)
        .await
        .unwrap();
    WrittenTopic::find(topic.id)
        .on(tx)
        .await
        .unwrap()
        .written_on
        .unwrap()
}

#[tokio::test]
async fn base__test_preserving_time_objects_with_local_time_conversion_to_default_timezone_utc() {
    // `with_env_tz eastern`, `default: :utc`: `Time.local(2000)`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let time = TimeZone::named("America/New_York")
        .unwrap()
        .local(2000, 1, 1, 0, 0, 0)
        .unwrap();
    let saved = round_trip(&tx, time.utc()).await;
    check("L277", &(time == saved).then_some(saved));
    check("L278", &BrokenDown(time));
    check("L279", &BrokenDown(TimeZone::utc().show(saved)));
}

#[tokio::test]
async fn base__test_preserving_time_objects_with_time_with_zone_conversion_to_default_timezone_utc()
{
    // `with_env_tz eastern`, `default: :utc`, `Time.use_zone "Central Time (US & Canada)"`.
    let cx = Cx::in_zone(FIXTURES, "America/New_York").await;
    let tx = cx.tx().await;
    let central = TimeZone::named("Central Time (US & Canada)").unwrap();
    let time = central.local(2000, 1, 1, 0, 0, 0).unwrap();
    let saved = round_trip(&tx, time.utc()).await;
    check("L291", &(time == saved).then_some(saved));
    check("L292", &BrokenDown(time));
    check("L293", &BrokenDown(TimeZone::utc().show(saved)));
}

#[tokio::test]
async fn base__test_preserving_time_objects_with_utc_time_conversion_to_default_timezone_local() {
    let cx = Cx::in_zone(FIXTURES, "America/New_York").await;
    let tx = cx.tx().await;
    let time = TimeZone::utc().local(2000, 1, 1, 0, 0, 0).unwrap();
    let saved = round_trip(&tx, time.utc()).await;
    check("L305", &(time == saved).then_some(saved));
    check("L306", &BrokenDown(time));
    // A `:local` read is shown in the process zone.
    check(
        "L307",
        &BrokenDown(TimeZone::named("America/New_York").unwrap().show(saved)),
    );
}

#[tokio::test]
async fn base__test_preserving_time_objects_with_time_with_zone_conversion_to_default_timezone_local(
) {
    let cx = Cx::in_zone(FIXTURES, "America/New_York").await;
    let tx = cx.tx().await;
    let central = TimeZone::named("Central Time (US & Canada)").unwrap();
    let time = central.local(2000, 1, 1, 0, 0, 0).unwrap();
    let saved = round_trip(&tx, time.utc()).await;
    check("L319", &(time == saved).then_some(saved));
    check("L320", &BrokenDown(time));
    check(
        "L321",
        &BrokenDown(TimeZone::named("America/New_York").unwrap().show(saved)),
    );
}

#[model(table_name = "topics")]
pub struct DummyTimeTopic {
    pub id: Id<DummyTimeTopic>,
    pub bonus_time: Option<loco_orm::Time>,
}

/// `topic.attributes = { "bonus_time" => "5:42:00AM" }`: a `time` column takes the string as 2000-01-01 05:42 (here the
/// process zone is read as UTC by the recorder); saved, a lookup by the same value finds the topic.
#[tokio::test]
async fn base__test_attributes_on_dummy_time() {
    let cx = Cx::in_zone(FIXTURES, "UTC").await;
    let tx = cx.tx().await;
    let parsed = TimeZone::utc().parse_time_of_day("5:42:00AM").unwrap();
    check("L914", &parsed.utc());
    let wall = parsed.time().time();
    let topic = DummyTimeTopic::find(Id::new(1)).on(&tx).await.unwrap();
    let saved = topic
        .change()
        .set(DummyTimeTopic::bonus_time, wall)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let found = DummyTimeTopic::find_by(DummyTimeTopic::bonus_time.eq(wall))
        .on(&tx)
        .await
        .unwrap();
    check_passes("L917", found.is_some_and(|f| f.id == saved.id));
}
