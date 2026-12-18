//! Telemetry steps T01..T14 (KPI 16 round, D1036): bulk insert, upserts on the latest state,
//! time-bucket aggregates, JSON payload reads, retention deletes. Written from the guide alone.

use std::future::Future;
use std::pin::Pin;

use chrono::{Duration, TimeZone, Utc};
use loco_orm::excluded;
use loco_orm::prelude::*;
use loco_orm::sql::*;
use rust_decimal::{Decimal, RoundingStrategy};
use serde_json::{json, Value};

use crate::schema::{Device, DeviceState, Reading};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("T01", |db| Box::pin(t01(db))),
    ("T02", |db| Box::pin(t02(db))),
    ("T03", |db| Box::pin(t03(db))),
    ("T04", |db| Box::pin(t04(db))),
    ("T05", |db| Box::pin(t05(db))),
    ("T06", |db| Box::pin(t06(db))),
    ("T07", |db| Box::pin(t07(db))),
    ("T08", |db| Box::pin(t08(db))),
    ("T09", |db| Box::pin(t09(db))),
    ("T10", |db| Box::pin(t10(db))),
    ("T11", |db| Box::pin(t11(db))),
    ("T12", |db| Box::pin(t12(db))),
    ("T13", |db| Box::pin(t13(db))),
    ("T14", |db| Box::pin(t14(db))),
];

fn dev_id(n: i64) -> Id<Device> {
    Id::from(n)
}

fn now() -> Timestamp {
    Utc.with_ymd_and_hms(2025, 1, 1, 0, 30, 0).unwrap()
}

fn ts(t: &Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

fn dec(d: Decimal, scale: u32) -> String {
    format!(
        "{:.*}",
        scale as usize,
        d.round_dp_with_strategy(scale, RoundingStrategy::MidpointAwayFromZero)
    )
}

fn odec(d: Option<Decimal>, scale: u32) -> Value {
    d.map_or(Value::Null, |d| Value::String(dec(d, scale)))
}

fn label(e: &Error) -> &'static str {
    e.label()
}

/// A new reading `n` ten-minute steps after the end of the seeded day (never collides with it).
macro_rules! reading {
    ($device:expr, $metric:expr, $n:expr, $milli:expr) => {{
        let (device, metric, n, milli): (i64, &str, i64, i64) = ($device, $metric, $n, $milli);
        Reading::new()
        .set(Reading::device_id, dev_id(device))
        .set(Reading::metric, metric)
        .set(Reading::value, Decimal::new(milli, 3))
        .set(Reading::recorded_at, now() + Duration::minutes(10 * (n + 1)))
        .set(Reading::payload, Some(Json(json!({"unit": "C", "seq": n}))))
    }};
}

/// telemetry.01 bulk_insert: 500 readings in one statement.
async fn t01(db: &Db) -> Value {
    let rows: Vec<_> = (0..500)
        .map(|n| reading!(1, "temp", n, 20_000 + n * 3))
        .collect();
    Reading::insert_all(rows).run(db).await.unwrap();
    let (n, sum, min, max): (i64, Option<Decimal>, Option<Decimal>, Option<Decimal>) =
        Reading::filter(Reading::recorded_at.gt(now()))
            .select((
                count(),
                sum(Reading::value),
                min(Reading::value),
                max(Reading::value),
            ))
            .one(db)
            .await
            .unwrap();
    json!({"rows": n, "sum": odec(sum, 3), "min": odec(min, 3), "max": odec(max, 3)})
}

/// telemetry.02 bulk_insert_mixed: rows with and without a payload in one list.
async fn t02(db: &Db) -> Value {
    let rows: Vec<_> = (0..40)
        .map(|n| {
            let r = Reading::new()
                .set(Reading::device_id, dev_id(2))
                .set(Reading::metric, "humidity")
                .set(Reading::value, Decimal::new(41_500 + n, 3))
                .set(Reading::recorded_at, now() + Duration::minutes(n + 1));
            // Rails' `insert_all` wants the same keys in every row: the missing payload is an explicit NULL.
            if n % 3 == 0 {
                r.set(Reading::payload, None)
            } else {
                r.set(Reading::payload, Some(Json(json!({"unit": "%", "n": n}))))
            }
        })
        .collect();
    Reading::insert_all(rows).run(db).await.unwrap();
    let with = Reading::filter(Reading::recorded_at.gt(now()))
        .filter(Reading::payload.is_not_null())
        .count(db)
        .await
        .unwrap();
    let without = Reading::filter(Reading::recorded_at.gt(now()))
        .filter(Reading::payload.is_null())
        .count(db)
        .await
        .unwrap();
    json!({"with_payload": with, "without_payload": without})
}

/// telemetry.03 latest_state_upsert: insert, then upsert again with a counter and the newest value.
async fn t03(db: &Db) -> Value {
    for round in 0..2 {
        for dev in 1..=3i64 {
            DeviceState::upsert(
                DeviceState::new()
                    .set(DeviceState::device_id, dev_id(dev))
                    .set(
                        DeviceState::last_value,
                        Some(Decimal::new(1_000 * (round + 1) + dev, 3)),
                    )
                    .set(DeviceState::last_seen_at, now() + Duration::minutes(round))
                    .set(DeviceState::readings_count, 1),
            )
            .on_conflict(DeviceState::device_id)
            .set(
                DeviceState::readings_count,
                DeviceState::readings_count + excluded(DeviceState::readings_count),
            )
            .set(DeviceState::last_value, excluded(DeviceState::last_value))
            .set(
                DeviceState::last_seen_at,
                greatest(DeviceState::last_seen_at, now() + Duration::minutes(round)),
            )
            .run(db)
            .await
            .unwrap();
        }
    }
    let rows: Vec<DeviceState> = DeviceState::query()
        .order(DeviceState::device_id)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|s| json!({"device": s.device_id.into_inner(), "last": odec(s.last_value, 3), "seen": ts(&s.last_seen_at), "n": s.readings_count, "updated": ts(&s.updated_at)}))
            .collect(),
    )
}

/// telemetry.04 device_upsert_many: new and existing serials in one list, equal serials collapse.
async fn t04(db: &Db) -> Value {
    let mk = |serial: &str, name: &str, fw: Option<&str>| {
        Device::new()
            .set(Device::serial, serial)
            .set(Device::name, name)
            .set(Device::kind, "meter")
            .set(Device::firmware, fw.map(str::to_owned))
            .set(Device::online, true)
    };
    Device::upsert_all([
        mk("M-0001", "Main meter v2", Some("3.0.0")),
        mk("M-0003", "East meter", None),
        mk("M-0003", "East meter (dup)", Some("1.1.1")),
        mk("M-0004", "West meter", Some("1.1.1")),
    ])
    .on_conflict(Device::serial)
    .update_all_columns()
    .run(db)
    .await
    .unwrap();
    let rows: Vec<Device> = Device::query().order(Device::serial).all(db).await.unwrap();
    Value::Array(
        rows.iter()
            .map(|d| json!({"serial": d.serial, "name": d.name, "fw": d.firmware, "online": d.online, "created": ts(&d.created_at), "updated": ts(&d.updated_at)}))
            .collect(),
    )
}

/// telemetry.05 hourly_buckets: avg/min/max/sum per hour per metric for device 1.
async fn t05(db: &Db) -> Value {
    let hour = || date_trunc(TruncUnit::Hour, Reading::recorded_at);
    type HourStats = (
        Timestamp,
        String,
        i64,
        Option<Decimal>,
        Option<Decimal>,
        Option<Decimal>,
    );
    let rows: Vec<HourStats> = Reading::filter(Reading::device_id.eq(dev_id(1)))
        .group((hour(), Reading::metric))
        .select((
            hour(),
            Reading::metric,
            count(),
            min(Reading::value),
            max(Reading::value),
            sum(Reading::value),
        ))
        .order((hour(), Reading::metric))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .take(12)
            .map(|(h, m, n, lo, hi, s)| json!({"hour": ts(h), "metric": m, "n": n, "min": odec(*lo, 3), "max": odec(*hi, 3), "sum": odec(*s, 3)}))
            .collect(),
    )
}

/// telemetry.06 daily_buckets_having: per day and device, only days with more than 70 readings.
async fn t06(db: &Db) -> Value {
    let rows: Vec<(Date, Id<Device>, i64)> = Reading::query()
        .group((date(Reading::recorded_at), Reading::device_id))
        .having(count().gt(70))
        .select((date(Reading::recorded_at), Reading::device_id, count()))
        .order((date(Reading::recorded_at), Reading::device_id))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|(d, dev, n)| json!({"day": d.to_string(), "device": dev.into_inner(), "n": n}))
            .collect(),
    )
}

/// telemetry.07 payload_filter: rows by a JSON key, grouped by that key.
async fn t07(db: &Db) -> Value {
    let celsius = Reading::filter(json_text(Reading::payload, "unit").eq("C"))
        .count(db)
        .await
        .unwrap();
    let per_unit: Vec<(Option<String>, i64)> = Reading::query()
        .group(json_text(Reading::payload, "unit"))
        .select((json_text(Reading::payload, "unit"), count()))
        .order(json_text(Reading::payload, "unit"))
        .all(db)
        .await
        .unwrap();
    json!({"celsius": celsius, "per_unit": per_unit.iter().map(|(u, n)| json!({"unit": u, "n": n})).collect::<Vec<_>>()})
}

/// telemetry.08 retention_delete: drop readings older than 12 hours, report the remainder.
async fn t08(db: &Db) -> Value {
    let cutoff = now() - Duration::hours(12);
    let deleted = Reading::filter(Reading::recorded_at.lt(cutoff))
        .delete_all(db)
        .await
        .unwrap();
    let left = Reading::count(db).await.unwrap();
    let oldest: Option<Timestamp> = Reading::query()
        .select(min(Reading::recorded_at))
        .one(db)
        .await
        .unwrap();
    json!({"deleted": deleted, "left": left, "oldest": oldest.as_ref().map(ts)})
}

/// telemetry.09 device_cascade: deleting a device removes its readings and its state.
async fn t09(db: &Db) -> Value {
    DeviceState::upsert(
        DeviceState::new()
            .set(DeviceState::device_id, dev_id(2))
            .set(DeviceState::last_seen_at, now())
            .set(DeviceState::readings_count, 3),
    )
    .on_conflict(DeviceState::device_id)
    .update_all_columns()
    .run(db)
    .await
    .unwrap();
    let dev = Device::find(2, db).await.unwrap();
    dev.destroy(db).await.unwrap();
    let readings = Reading::filter(Reading::device_id.eq(dev_id(2)))
        .count(db)
        .await
        .unwrap();
    let states = DeviceState::filter(DeviceState::device_id.eq(dev_id(2)))
        .count(db)
        .await
        .unwrap();
    json!({"readings": readings, "states": states, "devices": Device::count(db).await.unwrap()})
}

/// telemetry.10 chunked_insert: more rows than one statement binds (7 columns each).
async fn t10(db: &Db) -> Value {
    let rows: Vec<_> = (0..6000)
        .map(|n| reading!(3, "power", n, 100_000 + n))
        .collect();
    Reading::insert_all(rows).run(db).await.unwrap();
    let n = Reading::filter(Reading::metric.eq("power"))
        .count(db)
        .await
        .unwrap();
    json!({"rows": n})
}

/// telemetry.11 insert_conflict_rolls_back: one duplicate key anywhere in a list loses the list.
async fn t11(db: &Db) -> Value {
    let before = Reading::count(db).await.unwrap();
    let mut rows: Vec<_> = (0..50)
        .map(|n| reading!(1, "temp", n, 20_000 + n))
        .collect();
    // The seeded reading at NOW - 10 minutes for device 1 is humidity; temp at NOW exists.
    rows.push(
        Reading::new()
            .set(Reading::device_id, dev_id(1))
            .set(Reading::metric, "temp")
            .set(Reading::value, Decimal::new(1, 0))
            .set(Reading::recorded_at, now())
            .set(Reading::payload, None),
    );
    let r = Reading::insert_all(rows).run(db).await;
    let after = Reading::count(db).await.unwrap();
    json!({"error": r.err().map(|e| label(&e)), "before": before, "after": after})
}

/// telemetry.12 upsert_ignore_returning: a conflict keeps the stored row and returns nothing.
async fn t12(db: &Db) -> Value {
    let a = Reading::upsert(
        Reading::new()
            .set(Reading::device_id, dev_id(1))
            .set(Reading::metric, "temp")
            .set(Reading::value, Decimal::new(9, 0))
            .set(Reading::recorded_at, now()),
    )
    .on_conflict((Reading::device_id, Reading::metric, Reading::recorded_at))
    .ignore()
    .returning(db)
    .await
    .unwrap();
    let b = Reading::upsert(
        Reading::new()
            .set(Reading::device_id, dev_id(1))
            .set(Reading::metric, "temp")
            .set(Reading::value, Decimal::new(9, 0))
            .set(Reading::recorded_at, now() + Duration::days(1)),
    )
    .on_conflict((Reading::device_id, Reading::metric, Reading::recorded_at))
    .ignore()
    .returning(db)
    .await
    .unwrap();
    let stored = Reading::filter(Reading::device_id.eq(dev_id(1)))
        .filter(Reading::metric.eq("temp"))
        .filter(Reading::recorded_at.eq(now()))
        .first(db)
        .await
        .unwrap();
    json!({"conflict_returned": a.is_some(), "fresh_returned": b.map(|r| ts(&r.recorded_at)), "stored_value": stored.map(|r| dec(r.value, 3))})
}

/// telemetry.13 deltas: the change from the previous reading of the same device and metric.
async fn t13(db: &Db) -> Value {
    let w = Window::new()
        .partition_by((Reading::device_id, Reading::metric))
        .order(Reading::recorded_at);
    type Lagged = (Id<Device>, String, Timestamp, Decimal, Option<Decimal>);
    let rows: Vec<Lagged> = Reading::filter(Reading::device_id.eq(dev_id(3)))
        .filter(Reading::metric.eq("temp"))
        .select((
            Reading::device_id,
            Reading::metric,
            Reading::recorded_at,
            Reading::value,
            lag(Reading::value).over(w),
        ))
        .order(Reading::recorded_at)
        .limit(6)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|(d, m, at, v, prev)| json!({"device": d.into_inner(), "metric": m, "at": ts(at), "value": dec(*v, 3), "delta": odec(prev.map(|p| *v - p), 3)}))
            .collect(),
    )
}

/// telemetry.14 offline_devices: devices with no reading in the last hour, by left join count.
async fn t14(db: &Db) -> Value {
    let since = now() - Duration::hours(1);
    let rows: Vec<(String, i64)> = Device::query()
        .left_joins(Device::readings)
        .filter(Reading::recorded_at.ge(since) | Reading::id.is_null())
        .group(Device::serial)
        .select((Device::serial, count_of(Reading::id)))
        .order(Device::serial)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|(s, n)| json!({"serial": s, "recent": n}))
            .collect(),
    )
}
