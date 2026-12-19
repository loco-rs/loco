//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;
use std::sync::OnceLock;

use chrono::Duration;
use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::Entry;

pub static PG: AtomicBool = AtomicBool::new(false);
pub static URL: OnceLock<String> = OnceLock::new();
pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("S01", |db| Box::pin(s01(db))),
    ("S02", |db| Box::pin(s02(db))),
    ("S03", |db| Box::pin(s03(db))),
    ("S04", |db| Box::pin(s04(db))),
    ("S05", |db| Box::pin(s05(db))),
    ("S06", |db| Box::pin(s06(db))),
    ("S07", |db| Box::pin(s07(db))),
];

pub fn base() -> Timestamp {
    "2026-03-01T12:00:00Z".parse().unwrap()
}

/// A connection to the same database whose clock reads NOW plus `mins` minutes.
async fn at(mins: i64) -> Db {
    Db::connect_with(
        loco_orm::ConnectOptions::new(URL.get().unwrap().clone())
            .max_connections(2)
            .clock(loco_orm::FixedClock(base() + Duration::minutes(mins))),
    )
    .await
    .unwrap()
}

fn row(e: &Entry) -> Value {
    let t = |t: &Option<Timestamp>| t.map(|t| t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string());
    let d = |d: &Option<Date>| d.map(|d| d.to_string());
    json!([
        e.title,
        e.hits,
        t(&e.created_at),
        t(&e.updated_at),
        d(&e.created_on),
        d(&e.updated_on)
    ])
}

/// A row whose `stamped` columns (0-based among the four managed ones) were written by a bulk write:
/// Rails' `insert_all` / `upsert_all` stamp with the database clock (`CURRENT_TIMESTAMP`,
/// insert_all.rb), Loco with the pool's clock, so the value is "stamped", not an instant. `same` says
/// whether `updated_at` equals `created_at`.
fn bulk_row(e: &Entry, stamped: &[usize]) -> Value {
    let mut v = row(e);
    for i in stamped {
        if !v[2 + i].is_null() {
            v[2 + i] = json!("stamped");
        }
    }
    let same = e.created_at.is_some() && e.created_at == e.updated_at;
    let mut a = v.as_array().unwrap().clone();
    a.push(json!(same));
    json!(a)
}

async fn by_title(db: &Db, title: &str) -> Entry {
    Entry::filter(Entry::title.eq(title))
        .sole()
        .on(db)
        .await
        .unwrap()
}

/// S01 create stamps the four managed columns.
async fn s01(db: &Db) -> Value {
    let e = Entry::new()
        .set(Entry::title, "third")
        .set(Entry::hits, 0)
        .create()
        .await
        .unwrap();
    json!({"created": row(&e), "reloaded": row(&by_title(db, "third").await)})
}

/// S02 an update 25 hours later moves `updated_*` and keeps `created_*`.
async fn s02(_: &Db) -> Value {
    let later = at(1500).await;
    let e = by_title(&later, "third").await;
    let e = e
        .change()
        .set(Entry::title, "third!")
        .update()
        .on(&later)
        .await
        .unwrap();
    json!({"updated": row(&e), "reloaded": row(&by_title(&later, "third!").await)})
}

/// S03 `save(touch: false)` with a change: nothing is stamped.
async fn s03(_: &Db) -> Value {
    let later = at(3000).await;
    let e = by_title(&later, "third!").await;
    let e = e
        .change()
        .set(Entry::hits, 5)
        .no_touch()
        .update()
        .on(&later)
        .await
        .unwrap();
    json!({"saved": row(&e), "reloaded": row(&by_title(&later, "third!").await)})
}

/// S04 `update_columns` writes the column and stamps nothing.
async fn s04(_: &Db) -> Value {
    let later = at(4500).await;
    let id = by_title(&later, "third!").await.id;
    Entry::filter(Entry::id.eq(id))
        .change()
        .set(Entry::hits, 7)
        .update_all()
        .on(&later)
        .await
        .unwrap();
    json!(row(&by_title(&later, "third!").await))
}

/// S05 `insert_all`: stamped by default, `record_timestamps: false` leaves NULL.
async fn s05(_: &Db) -> Value {
    let later = at(6000).await;
    Entry::insert_all([
        Entry::new().set(Entry::title, "a").set(Entry::hits, 1),
        Entry::new().set(Entry::title, "b").set(Entry::hits, 2),
    ])
    .run()
    .on(&later)
    .await
    .unwrap();
    Entry::insert_all([
        Entry::new().set(Entry::title, "c").set(Entry::hits, 3),
        Entry::new().set(Entry::title, "d").set(Entry::hits, 4),
    ])
    .record_timestamps(false)
    .run()
    .on(&later)
    .await
    .unwrap();
    let mut out = Vec::new();
    for t in ["a", "b", "c", "d"] {
        out.push(bulk_row(&by_title(&later, t).await, &[0, 1, 2, 3]));
    }
    json!(out)
}

/// S06 `upsert_all`: a changed row moves `updated_*`, an unchanged one keeps them, a new row is stamped whole.
async fn s06(_: &Db) -> Value {
    let later = at(7500).await;
    Entry::upsert_all([
        Entry::new().set(Entry::title, "first").set(Entry::hits, 9),
        Entry::new().set(Entry::title, "second").set(Entry::hits, 0),
        Entry::new().set(Entry::title, "fifth").set(Entry::hits, 1),
    ])
    .on_conflict(Entry::title)
    .update_all_columns()
    .run()
    .on(&later)
    .await
    .unwrap();
    let mut out = Vec::new();
    for (t, stamped) in [
        ("first", vec![1, 3]),
        ("second", vec![]),
        ("fifth", vec![0, 1, 2, 3]),
    ] {
        out.push(bulk_row(&by_title(&later, t).await, &stamped));
    }
    json!(out)
}

/// S07 every row, in id order.
async fn s07(_db: &Db) -> Value {
    let rows = Entry::query().order(Entry::id.asc()).all().await.unwrap();
    json!(rows
        .iter()
        .map(|e| match e.title.as_str() {
            "a" | "b" | "fifth" => bulk_row(e, &[0, 1, 2, 3]),
            "first" => bulk_row(e, &[1, 3]),
            _ => bulk_row(e, &[]),
        })
        .collect::<Vec<_>>())
}
