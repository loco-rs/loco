//! Workload steps Y01..Y07. Time zones are application code (chrono-tz); loco-orm's values are UTC
//! instants (the `default_timezone` setting is XF's D1849, after the merge).

use std::future::Future;
use std::pin::Pin;

use chrono::{Duration, NaiveDate, NaiveTime, TimeZone, Timelike, Utc};
use chrono_tz::{America::New_York, Asia::Tokyo};
use loco_orm::expr::{add_days, count, date, days_between, max};
use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::Event;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! { "Y01" => y01, "Y02" => y02, "Y03" => y03, "Y04" => y04, "Y05" => y05, "Y06" => y06, "Y07" => y07 }

fn iso(t: &Option<Timestamp>) -> Value {
    t.as_ref().map_or(Value::Null, |t| {
        json!(t.format("%Y-%m-%dT%H:%M:%S.%6fZ").to_string())
    })
}
fn tod(t: &Option<Time>) -> Value {
    t.as_ref()
        .map_or(Value::Null, |t| json!(t.format("%H:%M:%S.%6f").to_string()))
}
fn day(d: &Option<Date>) -> Value {
    d.as_ref()
        .map_or(Value::Null, |d| json!(d.format("%Y-%m-%d").to_string()))
}

/// A UTC instant with nanoseconds.
fn at(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32, nanos: u32) -> Timestamp {
    Utc.with_ymd_and_hms(y, mo, d, h, mi, s)
        .unwrap()
        .with_nanosecond(nanos)
        .unwrap()
}

async fn names(db: &Db, cond: Cond<Event>) -> Value {
    json!(Event::filter(cond)
        .order(Event::id)
        .select(Event::name)
        .all(db)
        .await
        .unwrap())
}

async fn raw_cols(db: &Db, id: i64, cols: &[&str]) -> Vec<Option<String>> {
    let list = cols
        .iter()
        .map(|c| format!("cast({c} as text)"))
        .collect::<Vec<_>>()
        .join(", ");
    match cols.len() {
        1 => vec![
            raw::query::<(Option<String>,)>(&format!("select {list} from events where id = {id}"))
                .one(db)
                .await
                .unwrap()
                .0,
        ],
        _ => {
            let r = raw::query::<(Option<String>, Option<String>, Option<String>)>(&format!(
                "select {list} from events where id = {id}"
            ))
            .one(db)
            .await
            .unwrap();
            vec![r.0, r.1, r.2]
        }
    }
}

/// Y01 microseconds survive at precision 6, are cut at 3 and 0.
async fn y01(db: &Db) -> Value {
    let draft = Event::new()
        .set(Event::name, "usec")
        .set(Event::at, Some(at(2026, 3, 1, 12, 0, 0, 123_456_789)))
        .set(Event::at3, Some(at(2026, 3, 1, 12, 0, 0, 123_456_789)))
        .set(Event::at0, Some(at(2026, 3, 1, 12, 0, 0, 900_000_000)));
    let assigned = json!([
        iso(&draft.attribute(Event::at)),
        iso(&draft.attribute(Event::at3)),
        iso(&draft.attribute(Event::at0))
    ]);
    let e = draft.create(db).await.unwrap();
    let r = Event::find(e.id, db).await.unwrap();
    json!({"assigned": assigned, "read": [iso(&r.at), iso(&r.at3), iso(&r.at0)]})
}

/// Y02 truncation, not rounding, at every precision.
async fn y02(db: &Db) -> Value {
    let e = Event::new()
        .set(Event::name, "trunc")
        .set(Event::at, Some(at(2026, 3, 1, 12, 0, 59, 999_999_900)))
        .set(Event::at3, Some(at(2026, 3, 1, 12, 0, 59, 999_900_000)))
        .set(Event::at0, Some(at(2026, 3, 1, 12, 0, 59, 999_999_000)))
        .create(db)
        .await
        .unwrap();
    let r = Event::find(e.id, db).await.unwrap();
    json!({"read": [iso(&r.at), iso(&r.at3), iso(&r.at0)]})
}

/// Y03 a date, a datetime and a time column take each other's values.
async fn y03(db: &Db) -> Value {
    let a_time = at(2026, 3, 1, 23, 59, 59, 0);
    let a = Event::new()
        .set(Event::name, "convert")
        .set(Event::day, Some(a_time.date_naive()))
        .set(
            Event::at,
            Some(
                NaiveDate::from_ymd_opt(2026, 3, 2)
                    .unwrap()
                    .and_hms_opt(0, 0, 0)
                    .unwrap()
                    .and_utc(),
            ),
        )
        .set(
            Event::clock,
            Some(at(2026, 3, 3, 12, 34, 56, 789_000_000).time()),
        )
        .create(db)
        .await
        .unwrap();
    // strings, read the way Rails casts them: a date column keeps the date part, a datetime column
    // reads a bare date as midnight, a time column the time of day.
    let b = Event::new()
        .set(Event::name, "strings")
        .set(
            Event::day,
            Some(NaiveDate::parse_from_str(&"2026-03-05 10:00:00"[..10], "%Y-%m-%d").unwrap()),
        )
        .set(
            Event::at,
            Some(
                NaiveDate::parse_from_str("2026-03-05", "%Y-%m-%d")
                    .unwrap()
                    .and_hms_opt(0, 0, 0)
                    .unwrap()
                    .and_utc(),
            ),
        )
        .set(
            Event::clock,
            Some(NaiveTime::parse_from_str("12:34:56.789", "%H:%M:%S%.f").unwrap()),
        )
        .create(db)
        .await
        .unwrap();
    let t = at(2026, 3, 6, 8, 9, 10, 111_111_000);
    let c = Event::new()
        .set(Event::name, "datetime_to_time")
        .set(Event::at, Some(t))
        .set(Event::clock, Some(t.time()))
        .create(db)
        .await
        .unwrap();
    let mut out = Vec::new();
    for e in [a, b, c] {
        let r = Event::find(e.id, db).await.unwrap();
        out.push(json!([e.name, day(&r.day), iso(&r.at), tod(&r.clock)]));
    }
    json!(out)
}

/// Y04 a time-only column.
async fn y04(db: &Db) -> Value {
    let mut out = serde_json::Map::new();
    for (k, t) in [
        (
            "midnight",
            NaiveTime::from_hms_nano_opt(0, 0, 0, 0).unwrap(),
        ),
        (
            "last",
            NaiveTime::from_hms_nano_opt(23, 59, 59, 999_999_000).unwrap(),
        ),
        (
            "micro",
            NaiveTime::from_hms_nano_opt(1, 2, 3, 4_000).unwrap(),
        ),
    ] {
        let e = Event::new()
            .set(Event::name, format!("clock-{k}"))
            .set(Event::clock, Some(t))
            .create(db)
            .await
            .unwrap();
        let r = Event::find(e.id, db).await.unwrap();
        out.insert(
            k.into(),
            json!([
                tod(&r.clock),
                raw_cols(db, *e.id.get(), &["clock"]).await[0]
            ]),
        );
    }
    Value::Object(out)
}

/// Y05 time-zone-aware attributes, as application code: the instant is stored, the zone only shapes
/// what is read and parsed.
async fn y05(db: &Db) -> Value {
    let mut out = serde_json::Map::new();
    let local =
        chrono::NaiveDateTime::parse_from_str("2026-03-10 09:30:00", "%Y-%m-%d %H:%M:%S").unwrap();
    let assigned = Tokyo
        .from_local_datetime(&local)
        .unwrap()
        .with_timezone(&Utc);
    let e = Event::new()
        .set(Event::name, "tokyo")
        .set(Event::at, Some(assigned))
        .set(
            Event::day,
            Some(NaiveDate::from_ymd_opt(2026, 3, 10).unwrap()),
        )
        .create(db)
        .await
        .unwrap();
    let r = Event::find(e.id, db).await.unwrap();
    let read = r.at.unwrap();
    out.insert("tokyo".into(), json!({
        "assigned_text": iso(&Some(assigned)), "stored": raw_cols(db, *e.id.get(), &["at"]).await[0].as_ref().map(|s| if s.contains('.') && !s.contains('+') { s.trim_end_matches('0').trim_end_matches('.').to_owned() } else { s.clone() }),
        "read": iso(&r.at), "zone": "Asia/Tokyo",
        "local": read.with_timezone(&Tokyo).format("%Y-%m-%d %H:%M:%S %z").to_string(), "day": day(&r.day)}));
    let ny = read.with_timezone(&New_York);
    let ny_local =
        chrono::NaiveDateTime::parse_from_str("2026-03-09 20:30:00", "%Y-%m-%d %H:%M:%S").unwrap();
    let where_at = New_York
        .from_local_datetime(&ny_local)
        .unwrap()
        .with_timezone(&Utc);
    out.insert(
        "new_york".into(),
        json!({"read": iso(&r.at), "local": ny.format("%Y-%m-%d %H:%M:%S %z").to_string(),
                                         "zone": ny.format("%Z").to_string()}),
    );
    out.insert("where".into(), names(db, Event::at.eq(where_at)).await);
    out.insert(
        "unaware".into(),
        iso(&Event::find(e.id, db).await.unwrap().at),
    );
    Value::Object(out)
}

/// Y06 where with Time, Date and ranges across a DST change (America/New_York, 2026-03-08).
async fn y06(db: &Db) -> Value {
    for (n, t) in [
        ("dst_a", at(2026, 3, 8, 4, 59, 59, 999_999_000)),
        ("dst_b", at(2026, 3, 8, 5, 0, 0, 0)),
        ("dst_c", at(2026, 3, 8, 6, 30, 0, 0)),
        ("dst_d", at(2026, 3, 8, 7, 0, 0, 0)),
        ("dst_e", at(2026, 3, 9, 3, 59, 59, 999_999_000)),
        ("dst_f", at(2026, 3, 9, 4, 0, 0, 0)),
    ] {
        Event::new()
            .set(Event::name, n)
            .set(Event::at, Some(t))
            .set(Event::day, Some(t.date_naive()))
            .create(db)
            .await
            .unwrap();
    }
    let ny = |y, m, d, h, mi, s| {
        New_York
            .with_ymd_and_hms(y, m, d, h, mi, s)
            .unwrap()
            .with_timezone(&Utc)
    };
    let start = ny(2026, 3, 8, 0, 0, 0);
    let next = ny(2026, 3, 9, 0, 0, 0);
    let end_of_day = next - Duration::microseconds(1);
    let dst = Event::name.like("dst_%");
    let d8 = NaiveDate::from_ymd_opt(2026, 3, 8).unwrap();
    let d9 = NaiveDate::from_ymd_opt(2026, 3, 9).unwrap();
    let sixty_start = at(2026, 3, 8, 6, 30, 0, 0) - Duration::minutes(60);
    json!({
        "all_day": names(db, Cond::all_of([Event::at.ge(start), Event::at.le(end_of_day)])).await,
        "day_hours": [(((end_of_day - start).num_microseconds().unwrap() as f64) / 1000.0).round() / 1000.0, iso(&Some(start)), iso(&Some(end_of_day))],
        "excl": names(db, Cond::all_of([Event::at.ge(start), Event::at.lt(next)])).await,
        "incl_end": names(db, Cond::all_of([Event::at.ge(start), Event::at.le(next)])).await,
        "after_dst": names(db, Event::at.ge(ny(2026, 3, 8, 3, 0, 0))).await,
        "before": names(db, Event::at.le(start)).await,
        "not_range": names(db, Cond::all_of([!Cond::all_of([Event::at.ge(start), Event::at.le(end_of_day)]), dst])).await,
        "exact": names(db, Event::at.eq(ny(2026, 3, 8, 3, 0, 0))).await,
        "sixty_ago": names(db, Cond::all_of([Event::at.ge(sixty_start), Event::at.le(at(2026, 3, 8, 6, 30, 0, 0))])).await,
        "by_date": names(db, Event::day.eq(d8)).await,
        "date_range": names(db, Cond::all_of([Event::day.ge(d8), Event::day.le(d9)])).await,
        "date_in": names(db, Cond::all_of([Event::day.in_list([d8, d9]), Event::name.like("dst_%")])).await,
    })
}

/// Y07 date arithmetic in queries, in Rust and in the database.
async fn y07(db: &Db) -> Value {
    let d = NaiveDate::from_ymd_opt(2026, 3, 8).unwrap();
    let add = Event::query()
        .filter(Event::name.like("dst_%"))
        .order(Event::id)
        .select(add_days(Event::day, 7))
        .all(db)
        .await
        .unwrap();
    let diff = Event::query()
        .filter(Event::name.like("dst_%"))
        .order(Event::id)
        .select(days_between(date(Event::at), Event::day))
        .all(db)
        .await
        .unwrap();
    let max_day = Event::query()
        .select(max(Event::day))
        .first(db)
        .await
        .unwrap()
        .flatten()
        .unwrap();
    let groups = Event::query()
        .filter(Event::day.is_not_null())
        .group(Event::day)
        .select((Event::day, count()))
        .all(db)
        .await
        .unwrap();
    let mut groups: Vec<(String, i64)> = groups
        .into_iter()
        .map(|(k, n)| (k.unwrap().format("%Y-%m-%d").to_string(), n))
        .collect();
    groups.sort();
    json!({
        "week": names(db, Cond::all_of([Event::day.ge(d), Event::day.le(d + Duration::days(7))])).await,
        "month": names(db, Event::day.ge(d.checked_add_months(chrono::Months::new(1)).unwrap())).await,
        "prev": names(db, Event::day.lt(d - Duration::days(1))).await,
        "db_add": add.iter().map(|v| v.map_or(String::new(), |d| d.format("%Y-%m-%d").to_string())).collect::<Vec<_>>(),
        "db_diff": diff,
        "max_day": max_day.format("%Y-%m-%d").to_string(),
        "next_after_max": (max_day + Duration::days(1)).format("%Y-%m-%d").to_string(),
        "group_day": groups.iter().map(|(k, n)| json!([k, n])).collect::<Vec<_>>(),
    })
}
