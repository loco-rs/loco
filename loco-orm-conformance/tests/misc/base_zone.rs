//! `base_test.rb` rows that were `na(R17)` (`spec:12.20`): the column defaults of `defaults` read
//! under `default_timezone = :local` (`Cx::in_zone` sets the process zone to New York and opens the
//! connection with `DefaultTimezone::Local`) and under `:utc` with a `Time.zone` set (D3026).
//! A `timestamp` default is a wall time; `:local` reads it in the process zone, `:utc` as UTC.
use chrono::TimeZone as _;
use loco_orm::zone::{with_zone, TimeZone};
use loco_orm_conformance::oracle::check_passes;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

/// `fixtures :topics` is enough: the `defaults` table is read from the schema.
const FIXTURES: &[&str] = &["topics"];

/// The default text of a `defaults` column.
async fn default_text(tx: &Transaction<'_>, name: &'static str) -> Option<String> {
    tx.schema()
        .column("defaults", name)
        .await
        .unwrap_or_else(|e| panic!("column: {e}"))
        .and_then(|c| c.default_text().map(str::to_owned))
}

fn wall(text: &str) -> Option<chrono::NaiveDateTime> {
    let t = text.split('+').next().unwrap_or("").trim().to_owned();
    chrono::NaiveDateTime::parse_from_str(&t, "%Y-%m-%d %H:%M:%S%.f").ok()
}

/// `Default.new.fixed_time` as an instant: the default's wall time read in the process zone
/// (`default_timezone :local`) or as UTC (`:utc`).
async fn fixed_time(tx: &Transaction<'_>, local: bool) -> Option<Timestamp> {
    let naive = wall(&default_text(tx, "fixed_time").await?)?;
    if local {
        chrono::Local
            .from_local_datetime(&naive)
            .single()
            .map(|t| t.with_timezone(&chrono::Utc))
    } else {
        Some(naive.and_utc())
    }
}

async fn fixed_date(tx: &Transaction<'_>) -> Option<loco_orm::Date> {
    loco_orm::Date::parse_from_str(&default_text(tx, "fixed_date").await?, "%Y-%m-%d").ok()
}

/// PostgreSQL's `fixed_time_with_time_zone`: the default carries its own offset.
async fn fixed_time_with_zone(tx: &Transaction<'_>) -> Option<Timestamp> {
    let text = default_text(tx, "fixed_time_with_time_zone").await?;
    // `2004-01-01 00:00:00+00` (or `-05` under a New York session): the offset is part of the value.
    let at = text.rfind(['+', '-']).filter(|&i| i > 10)?;
    let (clock, offset) = text.split_at(at);
    let hours: i64 = offset[1..].split(':').next()?.parse().ok()?;
    let sign = if offset.starts_with('-') { -1 } else { 1 };
    let naive = chrono::NaiveDateTime::parse_from_str(clock.trim(), "%Y-%m-%d %H:%M:%S%.f").ok()?;
    Some((naive - chrono::Duration::hours(sign * hours)).and_utc())
}

async fn all_three(tx: &Transaction<'_>, local: bool, keys: [&str; 3]) {
    check(keys[0], &fixed_date(tx).await);
    check(keys[1], &fixed_time(tx, local).await);
    if matches!(OracleDialect::current(), OracleDialect::Postgres) {
        check(keys[2], &fixed_time_with_zone(tx).await);
    }
}

#[tokio::test]
async fn base__test_default_in_local_time() {
    let cx = Cx::in_zone(FIXTURES, "America/New_York").await;
    let tx = cx.tx().await;
    all_three(&tx, true, ["L1128", "L1129", "L1132"]).await;
}

#[tokio::test]
async fn base__test_default_in_utc_with_time_zone() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let central = TimeZone::named("Central Time (US & Canada)").unwrap();
    with_zone(central, async {
        all_three(&tx, false, ["L1156", "L1157", "L1160"]).await;
    })
    .await;
}

#[tokio::test]
async fn base__test_switching_default_time_zone() {
    let cx = Cx::in_zone(FIXTURES, "America/New_York").await;
    let tx = cx.tx().await;
    for _ in 0..2 {
        check("L1170", &fixed_time(&tx, true).await);
        check("L1173", &fixed_time(&tx, false).await);
    }
}

#[tokio::test]
async fn base__test_mutating_time_objects() {
    let cx = Cx::in_zone(FIXTURES, "America/New_York").await;
    let tx = cx.tx().await;
    check("L1182", &fixed_time(&tx, true).await);
    // `.utc` on the read value mutates only that object: a second read is the same instant.
    check("L1183", &fixed_time(&tx, true).await);
    check("L1184", &fixed_time(&tx, true).await);
}

#[tokio::test]
async fn base__test_connection_in_local_time() {
    // Rails runs this row with the process zone at UTC, so a `:local` connection reads the wall
    // time as UTC; the port reads it as UTC explicitly (other tests of the binary move `TZ`).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    all_three(&tx, false, ["L1198", "L1199", "L1202"]).await;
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
