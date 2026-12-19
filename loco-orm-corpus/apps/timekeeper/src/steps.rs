//! Timekeeper steps TK01..TK16. Every step is portable. NOW is 2026-12-10T12:00:00Z; a step that travels runs on
//! a second connection whose fixed clock is NOW plus an offset.

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use chrono::Duration;
use loco_orm::expr::date;
use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{Comment, Event, Log, Project, Task};

pub static URL: OnceLock<String> = OnceLock::new();

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("TK01", |db| Box::pin(tk01(db))),
    ("TK02", |db| Box::pin(tk02(db))),
    ("TK03", |db| Box::pin(tk03(db))),
    ("TK04", |db| Box::pin(tk04(db))),
    ("TK05", |db| Box::pin(tk05(db))),
    ("TK06", |db| Box::pin(tk06(db))),
    ("TK07", |db| Box::pin(tk07(db))),
    ("TK08", |db| Box::pin(tk08(db))),
    ("TK09", |db| Box::pin(tk09(db))),
    ("TK10", |db| Box::pin(tk10(db))),
    ("TK11", |db| Box::pin(tk11(db))),
    ("TK12", |db| Box::pin(tk12(db))),
    ("TK13", |db| Box::pin(tk13(db))),
    ("TK14", |db| Box::pin(tk14(db))),
    ("TK15", |db| Box::pin(tk15(db))),
    ("TK16", |db| Box::pin(tk16(db))),
    ("TK17", |db| Box::pin(tk17(db))),
    ("TK18", |db| Box::pin(tk18(db))),
];

pub fn base() -> Timestamp {
    "2026-12-10T12:00:00Z".parse().unwrap()
}

fn ts(t: &Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

fn ots(t: &Option<Timestamp>) -> Value {
    t.as_ref().map_or(Value::Null, |t| json!(ts(t)))
}

fn at_s(s: &str) -> Timestamp {
    s.parse().unwrap()
}

/// A connection to the same database whose clock reads NOW plus `mins` minutes.
async fn at(mins: i64) -> Db {
    let mut opts = loco_orm::ConnectOptions::new(URL.get().unwrap().clone())
        .max_connections(2)
        .clock(loco_orm::FixedClock(base() + Duration::minutes(mins)));
    // `CORPUS_TZ_LOCAL=1`: Rails' `default_timezone = :local` is process-wide, so every connection has it (D2500).
    if std::env::var("CORPUS_TZ_LOCAL").as_deref() == Ok("1") {
        opts = opts.default_timezone(loco_orm::DefaultTimezone::Local);
    }
    Db::connect_with(opts).await.unwrap()
}

fn ev(e: &Event) -> Value {
    json!({"id": e.id.into_inner(), "name": e.name, "starts_at": ts(&e.starts_at), "starts_at0": ts(&e.starts_at0),
           "seen_at": ots(&e.seen_at), "created_at": ts(&e.created_at), "updated_at": ts(&e.updated_at)})
}

async fn event(db: &Db, id: i64) -> Event {
    Event::find(Id::<Event>::new(id)).on(db).await.unwrap()
}

/// TK01: create at NOW.
async fn tk01(db: &Db) -> Value {
    let e = Event::new()
        .set(Event::name, "launch")
        .set(Event::starts_at, at_s("2026-12-11T10:00:00.123456Z"))
        .set(Event::starts_at0, at_s("2026-12-11T10:00:00Z"))
        .create()
        .await
        .unwrap();
    json!({"created": ev(&e), "reloaded": ev(&event(db, e.id.into_inner()).await)})
}

/// TK02: travel +90 min, update.
async fn tk02(db: &Db) -> Value {
    let later = at(90).await;
    let e = event(db, 4).await;
    let e = e
        .change()
        .set(Event::name, "launch day")
        .update()
        .on(&later)
        .await
        .unwrap();
    json!({"updated": ev(&e), "reloaded": ev(&event(db, 4).await)})
}

/// TK03: a save with nothing changed.
async fn tk03(db: &Db) -> Value {
    let later = at(120).await;
    let e = event(db, 4).await;
    let same = e
        .change()
        .set(Event::name, "launch day")
        .update()
        .on(&later)
        .await
        .unwrap();
    let e2 = event(db, 4).await;
    json!({"same_updated_at": ts(&same.updated_at), "reloaded": ts(&e2.updated_at), "unchanged": same.updated_at == e.updated_at})
}

/// TK04: touch and touch with a named column.
async fn tk04(db: &Db) -> Value {
    let t1 = at(150).await;
    let e = event(db, 1).await;
    let touched = e.touch().on(&t1).await.unwrap();
    let t2 = at(160).await;
    let both = touched.touch_columns(Event::seen_at).on(&t2).await.unwrap();
    json!({"touch": ev(&touched), "touch_seen": ev(&both), "reloaded": ev(&event(db, 1).await)})
}

fn rec(created: &Timestamp, updated: &Timestamp) -> Value {
    json!([ts(created), ts(updated)])
}

async fn chain(db: &Db) -> Value {
    let p = Project::find(Id::<Project>::new(1)).on(db).await.unwrap();
    let t = Task::find(Id::<Task>::new(1)).on(db).await.unwrap();
    json!({"project": rec(&p.created_at, &p.updated_at), "task": rec(&t.created_at, &t.updated_at)})
}

/// TK05: touch chain comment -> task -> project.
async fn tk05(db: &Db) -> Value {
    let before = chain(db).await;
    let d1 = at(180).await;
    let c = Comment::new()
        .set(Comment::task_id, Id::<Task>::new(1))
        .set(Comment::body, "first")
        .create()
        .on(&d1)
        .await
        .unwrap();
    let after_create = chain(db).await;
    let d2 = at(200).await;
    let same = c
        .change()
        .set(Comment::body, "first")
        .update()
        .on(&d2)
        .await
        .unwrap();
    let after_noop = chain(db).await;
    let d3 = at(210).await;
    let changed = same
        .change()
        .set(Comment::body, "second")
        .update()
        .on(&d3)
        .await
        .unwrap();
    let after_change = chain(db).await;
    let d4 = at(240).await;
    changed.destroy().on(&d4).await.unwrap();
    let after_destroy = chain(db).await;
    json!({"before": before, "create": after_create, "noop": after_noop, "change": after_change, "destroy": after_destroy})
}

/// TK06: precision 6 vs 0.
async fn tk06(db: &Db) -> Value {
    let e = Event::new()
        .set(Event::name, "prec")
        .set(Event::starts_at, at_s("2026-12-12T10:00:00.987654Z"))
        .set(Event::starts_at0, at_s("2026-12-12T10:00:00.987654Z"))
        .create()
        .await
        .unwrap();
    let r = event(db, e.id.into_inner()).await;
    let seeded = event(db, 3).await;
    json!({"created": [ts(&e.starts_at), ts(&e.starts_at0)], "reloaded": [ts(&r.starts_at), ts(&r.starts_at0)],
           "seeded": [ts(&seeded.starts_at), ts(&seeded.starts_at0)]})
}

/// TK07: date column.
async fn tk07(_db: &Db) -> Value {
    let d = |s: &str| s.parse::<Date>().unwrap();
    for (n, day) in [
        ("d1", "2026-12-05"),
        ("d2", "2026-12-07"),
        ("d3", "2026-12-07"),
        ("d4", "2026-11-30"),
    ] {
        Event::new()
            .set(Event::name, n)
            .set(Event::starts_at, at_s("2026-12-20T00:00:00Z"))
            .set(Event::starts_at0, at_s("2026-12-20T00:00:00Z"))
            .set(Event::on_date, Some(d(day)))
            .create()
            .await
            .unwrap();
    }
    let between: Vec<(Id<Event>, Option<Date>)> =
        Event::filter(Event::on_date.between(d("2026-12-05"), d("2026-12-07")))
            .order((Event::on_date.asc(), Event::id.asc()))
            .select((Event::id, Event::on_date))
            .all()
            .await
            .unwrap();
    let grouped: Vec<(Option<Date>, i64)> = Event::filter(Event::on_date.is_not_null())
        .group(Event::on_date)
        .select((Event::on_date, count()))
        .order(Event::on_date)
        .all()
        .await
        .unwrap();
    let min = Event::query().minimum(Event::on_date).await.unwrap();
    let max = Event::query().maximum(Event::on_date).await.unwrap();
    json!({"between": between.iter().map(|(i, d)| json!([i.into_inner(), d.map(|d| d.to_string())])).collect::<Vec<_>>(),
           "grouped": grouped.iter().map(|(d, n)| json!([d.map(|d| d.to_string()), n])).collect::<Vec<_>>(),
           "min": min.map(|d| d.to_string()), "max": max.map(|d| d.to_string())})
}

fn tm(t: &Option<Time>) -> Value {
    t.map_or(Value::Null, |t| json!(t.format("%H:%M:%S%.6f").to_string()))
}

/// TK08: time-only column.
async fn tk08(_db: &Db) -> Value {
    let t = |s: &str| s.parse::<Time>().unwrap();
    for (n, s) in [
        ("t1", "23:59:59"),
        ("t2", "00:00:00"),
        ("t3", "12:30:45"),
        ("t4", "08:00:00"),
    ] {
        Event::new()
            .set(Event::name, n)
            .set(Event::starts_at, at_s("2026-12-21T00:00:00Z"))
            .set(Event::starts_at0, at_s("2026-12-21T00:00:00Z"))
            .set(Event::at_time, Some(t(s)))
            .create()
            .await
            .unwrap();
    }
    let ordered: Vec<(Id<Event>, Option<Time>)> = Event::filter(Event::at_time.is_not_null())
        .order((Event::at_time.asc(), Event::id.asc()))
        .select((Event::id, Event::at_time))
        .all()
        .await
        .unwrap();
    let morning: Vec<Id<Event>> =
        Event::filter(Event::at_time.between(t("08:00:00"), t("12:00:00")))
            .order(Event::id)
            .select(Event::id)
            .all()
            .await
            .unwrap();
    let min = Event::query().minimum(Event::at_time).await.unwrap();
    let max = Event::query().maximum(Event::at_time).await.unwrap();
    json!({"ordered": ordered.iter().map(|(i, t)| json!([i.into_inner(), tm(t)])).collect::<Vec<_>>(),
           "morning": morning.iter().map(|i| i.into_inner()).collect::<Vec<_>>(), "min": tm(&min), "max": tm(&max)})
}

async fn ids_in(_db: &Db, c: Cond<Event>) -> Vec<i64> {
    let v: Vec<Id<Event>> = Event::filter(c)
        .order(Event::id)
        .select(Event::id)
        .all()
        .await
        .unwrap();
    v.iter().map(|i| i.into_inner()).collect()
}

/// TK09: where over timestamp ranges.
async fn tk09(db: &Db) -> Value {
    let a = at_s("2026-12-05T08:30:00.250000Z");
    let b = at_s("2026-12-09T17:45:30.999999Z");
    json!({
        "closed": ids_in(db, Event::starts_at.between(a, b)).await,
        "excl_end": ids_in(db, Event::starts_at.ge(a) & Event::starts_at.lt(b)).await,
        "excl_start": ids_in(db, Event::starts_at.gt(a) & Event::starts_at.le(b)).await,
        "beginless": ids_in(db, Event::starts_at.le(b)).await,
        "endless": ids_in(db, Event::starts_at.ge(at_s("2026-12-06T09:00:00.000001Z"))).await,
        "eq_micro": ids_in(db, Event::starts_at.eq(at_s("2026-12-06T09:00:00.000001Z"))).await,
    })
}

/// TK10: microsecond ordering.
async fn tk10(_db: &Db) -> Value {
    let rows: Vec<(Id<Event>, Timestamp)> = Event::filter(Event::id.le(Id::<Event>::new(3)))
        .order((Event::starts_at.desc(), Event::id.asc()))
        .select((Event::id, Event::starts_at))
        .all()
        .await
        .unwrap();
    let newest = Event::query().maximum(Event::starts_at).await.unwrap();
    json!({"desc": rows.iter().map(|(i, t)| json!([i.into_inner(), ts(t)])).collect::<Vec<_>>(), "max": newest.as_ref().map(ts)})
}

/// TK11: touch_all.
async fn tk11(_db: &Db) -> Value {
    let later = at(300).await;
    let n = Event::filter(Event::id.le(Id::<Event>::new(3)))
        .change()
        .touch_all(None)
        .on(&later)
        .await
        .unwrap();
    let rows = Event::filter(Event::id.le(Id::<Event>::new(3)))
        .order(Event::id)
        .all()
        .await
        .unwrap();
    json!({"touched": n, "updated": rows.iter().map(|e| ts(&e.updated_at)).collect::<Vec<_>>()})
}

/// TK12: record_timestamps = false.
async fn tk12(_db: &Db) -> Value {
    let l = Log::new().set(Log::msg, "hello").create().await.unwrap();
    let l = l.change().set(Log::msg, "again").update().await.unwrap();
    let r = Log::find(l.id).await.unwrap();
    json!({"created_at": ots(&r.created_at), "updated_at": ots(&r.updated_at), "msg": r.msg})
}

/// TK13: update_all leaves updated_at alone.
async fn tk13(db: &Db) -> Value {
    let before = event(db, 2).await;
    let later = at(330).await;
    let n = Event::filter(Event::id.eq(Id::<Event>::new(2)))
        .change()
        .set(Event::name, "standup2")
        .update_all()
        .on(&later)
        .await
        .unwrap();
    let after = event(db, 2).await;
    json!({"n": n, "name": after.name, "updated_at_moved": after.updated_at != before.updated_at, "updated_at": ts(&after.updated_at)})
}

/// TK14: explicit created_at kept.
async fn tk14(db: &Db) -> Value {
    let e = Event::new()
        .set(Event::name, "backdated")
        .set(Event::starts_at, at_s("2026-12-22T00:00:00Z"))
        .set(Event::starts_at0, at_s("2026-12-22T00:00:00Z"))
        .set(Event::created_at, at_s("2020-01-02T03:04:05.678901Z"))
        .create()
        .await
        .unwrap();
    json!(ev(&event(db, e.id.into_inner()).await))
}

/// TK15: group by the date of a timestamp.
async fn tk15(_db: &Db) -> Value {
    let rows: Vec<(Date, i64)> = Event::filter(
        Event::starts_at.ge(at_s("2026-12-05T00:00:00Z"))
            & Event::starts_at.lt(at_s("2026-12-12T00:00:00Z")),
    )
    .group(date(Event::starts_at))
    .select((date(Event::starts_at), count()))
    .order(date(Event::starts_at))
    .all()
    .await
    .unwrap();
    json!(rows
        .iter()
        .map(|(d, n)| json!([d.to_string(), n]))
        .collect::<Vec<_>>())
}

/// TK16: final tallies.
async fn tk16(_db: &Db) -> Value {
    json!({"events": Event::query().count().await.unwrap(), "projects": Project::query().count().await.unwrap(),
           "tasks": Task::query().count().await.unwrap(), "comments": Comment::query().count().await.unwrap(),
           "logs": Log::query().count().await.unwrap()})
}

/// TK17 (D2500, runs with `TZ=America/New_York`): a winter and a summer instant, written and read back; on SQLite the
/// stored text is the process zone's wall time under `CORPUS_TZ_LOCAL=1`, UTC otherwise.
async fn tk17(db: &Db) -> Value {
    let winter = Event::new()
        .set(Event::name, "tz-winter")
        .set(Event::starts_at, at_s("2026-01-15T12:00:00Z"))
        .set(Event::starts_at0, at_s("2026-01-15T12:00:00Z"))
        .create()
        .await
        .unwrap();
    let summer = Event::new()
        .set(Event::name, "tz-summer")
        .set(Event::starts_at, at_s("2026-07-15T12:00:00.250000Z"))
        .set(Event::starts_at0, at_s("2026-07-15T12:00:00Z"))
        .create()
        .await
        .unwrap();
    let mut out = Vec::new();
    for e in [&winter, &summer] {
        let back = event(db, e.id.into_inner()).await;
        let text = if db.dialect() == loco_orm::Dialect::Sqlite {
            let (t,): (String,) = loco_orm::raw::query(&format!(
                "SELECT starts_at FROM events WHERE id = {}",
                e.id.into_inner()
            ))
            .one()
            .await
            .unwrap();
            json!(t)
        } else {
            Value::Null
        };
        out.push(json!({"read": ts(&back.starts_at), "stored": text}));
    }
    json!(out)
}

/// TK18: wall times written by hand: an ordinary one, one the clocks skip, one they repeat (SQLite only: PostgreSQL
/// reads such text in its session zone, which Rails leaves at the server's).
async fn tk18(db: &Db) -> Value {
    if db.dialect() != loco_orm::Dialect::Sqlite {
        return json!("sqlite only");
    }
    let mut out = Vec::new();
    for (name, text) in [
        ("tz-plain", "2026-01-15 07:00:00.000000"),
        ("tz-gap", "2026-03-08 02:30:00.000000"),
        ("tz-fold", "2026-11-01 01:30:00.000000"),
    ] {
        let e = Event::new()
            .set(Event::name, name)
            .set(Event::starts_at, at_s("2026-01-01T00:00:00Z"))
            .set(Event::starts_at0, at_s("2026-01-01T00:00:00Z"))
            .create()
            .await
            .unwrap();
        loco_orm::raw::execute(&format!(
            "UPDATE events SET starts_at = '{text}' WHERE id = {}",
            e.id.into_inner()
        ))
        .run()
        .await
        .unwrap();
        out.push(json!([
            name,
            ts(&event(db, e.id.into_inner()).await.starts_at)
        ]));
    }
    json!(out)
}
