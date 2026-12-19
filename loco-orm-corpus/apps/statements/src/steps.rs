//! Statements steps ST01..ST07. Every step is portable. Each runs on its own one-connection session, so the statement
//! registry and `pg_prepared_statements` are that session's.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;
use serde_json::{json, Value};

use crate::schema::Widget;

pub static URL: OnceLock<String> = OnceLock::new();

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("ST01", |db| Box::pin(st01(db))),
    ("ST02", |db| Box::pin(st02(db))),
    ("ST03", |db| Box::pin(st03(db))),
    ("ST04", |db| Box::pin(st04(db))),
    ("ST05", |db| Box::pin(st05(db))),
    ("ST06", |db| Box::pin(st06(db))),
    ("ST07", |db| Box::pin(st07(db))),
];

pub fn install(_db: &Db) {}

/// A one-connection session on the same database, with a statement hook that keeps the executed text.
async fn session(prepared: bool, limit: Option<usize>) -> (Db, Arc<Mutex<Vec<String>>>) {
    let mut opts = loco_orm::ConnectOptions::new(URL.get().unwrap().clone())
        .max_connections(1)
        .prepared_statements(prepared)
        .clock(loco_orm::FixedClock(
            "2026-12-10T12:00:00Z".parse().unwrap(),
        ));
    if let Some(n) = limit {
        opts = opts.statement_cache_capacity(n);
    }
    let db = Db::connect_with(opts).await.unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    db.on_statement(move |e| {
        let sql = e.sql();
        if sql.starts_with("SELECT ")
            || sql.starts_with("INSERT ")
            || sql.starts_with("UPDATE ")
            || sql.starts_with("DELETE ")
        {
            sink.lock().unwrap().push(sql.to_owned());
        }
    });
    (db, seen)
}

/// Where Loco lists the columns Rails writes `"t".*`: compare from the first ` FROM ` of a SELECT.
fn tail(sql: &str) -> String {
    let sql = sql.split(" RETURNING ").next().unwrap_or(sql);
    if sql.starts_with("SELECT ") {
        sql.find(" FROM ")
            .map_or_else(|| sql.to_owned(), |at| sql[at..].to_owned())
    } else {
        sql.to_owned()
    }
}

fn taken(seen: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
    std::mem::take(&mut *seen.lock().unwrap())
        .iter()
        .map(|s| tail(s))
        .collect()
}

/// The widget statements this session has prepared (PostgreSQL), else `null`.
async fn pg_count(db: &Db) -> Value {
    if db.dialect() != Dialect::Postgres {
        return Value::Null;
    }
    let (n,): (i64,) = raw::query(
        // `VALUES (..)`, not `SELECT`: a read is cached, and the count must not take a slot of the statement cache.
        "VALUES ((SELECT count(*) FROM pg_prepared_statements WHERE statement LIKE '%\"widgets\"%' AND statement NOT LIKE '%pg_prepared%'))",
    )
    .one().on(db)
    .await
    .unwrap();
    json!(n)
}

fn registry(db: &Db) -> Value {
    let all: Vec<String> = db.prepared_statements().iter().map(|s| tail(s)).collect();
    json!({"len": all.len(), "entries": all})
}

async fn by_name(db: &Db, name: &str) -> usize {
    Widget::filter(Widget::name.eq(name))
        .all()
        .on(db)
        .await
        .unwrap()
        .len()
}

/// ST01: one query shape reused: one prepare.
async fn st01(_db: &Db) -> Value {
    let (db, seen) = session(true, None).await;
    let mut found = 0;
    for name in ["w1", "w2", "w3", "w4", "o'brien"] {
        found += by_name(&db, name).await;
    }
    let ran = taken(&seen);
    json!({"found": found, "executed": ran, "registry": registry(&db), "pg": pg_count(&db).await})
}

/// ST02: `prepared_statements: false`: the values are written into the SQL; nothing is remembered.
async fn st02(_db: &Db) -> Value {
    let (db, seen) = session(false, None).await;
    let mut found = 0;
    for name in ["w1", "o'brien"] {
        found += by_name(&db, name).await;
    }
    found += Widget::filter(Widget::qty.ge(2))
        .all()
        .on(&db)
        .await
        .unwrap()
        .len();
    json!({"found": found, "enabled": db.prepared_statements_enabled(), "executed": taken(&seen), "registry": registry(&db), "pg": pg_count(&db).await})
}

/// ST03: `statement_limit: 3`: five shapes; the least recently used go; a shape used again is a hit.
async fn st03(_db: &Db) -> Value {
    let (db, seen) = session(true, Some(3)).await;
    let _ = by_name(&db, "w1").await;
    let _ = Widget::filter(Widget::qty.eq(2))
        .all()
        .on(&db)
        .await
        .unwrap();
    let _ = Widget::filter(Widget::name.eq("w3"))
        .filter(Widget::qty.eq(3))
        .all()
        .on(&db)
        .await
        .unwrap();
    let after_three = registry(&db);
    let _ = Widget::filter(Widget::qty.ge(3))
        .all()
        .on(&db)
        .await
        .unwrap();
    let _ = Widget::query()
        .order(Widget::id)
        .limit(1)
        .all()
        .on(&db)
        .await
        .unwrap();
    let after_five = registry(&db);
    let _ = by_name(&db, "w2").await;
    let again = registry(&db);
    json!({"after_three": after_three, "after_five": after_five, "again": again, "executed": taken(&seen), "pg": pg_count(&db).await})
}

/// ST04: `to_sql` (values written in) against what the query runs with.
async fn st04(_db: &Db) -> Value {
    let (db, seen) = session(true, None).await;
    let d = db.dialect();
    let q1 = Widget::filter(Widget::name.eq("o'brien"));
    let q2 = Widget::filter(Widget::qty.ge(2)).order(Widget::id).limit(2);
    let q3 = Widget::filter(Widget::qty.in_list(vec![1, 3]));
    let inline = json!([
        tail(&q1.to_sql_inline(d).unwrap()),
        tail(&q2.to_sql_inline(d).unwrap()),
        tail(&q3.to_sql_inline(d).unwrap())
    ]);
    let _ = q1.all().on(&db).await.unwrap();
    let _ = q2.all().on(&db).await.unwrap();
    let _ = q3.all().on(&db).await.unwrap();
    json!({"to_sql": inline, "executed": taken(&seen)})
}

/// ST05: writes: placeholders when prepared, literals when not.
async fn st05(_db: &Db) -> Value {
    let (db, seen) = session(true, None).await;
    let w = Widget::new()
        .set(Widget::name, "p1")
        .set(Widget::qty, 7)
        .create()
        .on(&db)
        .await
        .unwrap();
    w.change()
        .set(Widget::qty, 8)
        .update()
        .on(&db)
        .await
        .unwrap();
    let prepared = json!({"executed": taken(&seen).iter().map(|s| scrub(s)).collect::<Vec<_>>(), "registry": registry(&db).get("len")});
    let (db2, seen2) = session(false, None).await;
    let w2 = Widget::new()
        .set(Widget::name, "p2")
        .set(Widget::qty, 7)
        .create()
        .on(&db2)
        .await
        .unwrap();
    w2.change()
        .set(Widget::qty, 9)
        .update()
        .on(&db2)
        .await
        .unwrap();
    let unprepared = json!({"executed": taken(&seen2).iter().map(|s| scrub(s)).collect::<Vec<_>>(), "registry": registry(&db2).get("len")});
    json!({"prepared": prepared, "unprepared": unprepared})
}

/// Timestamps come from the clock: hide them so the statements compare.
fn scrub(sql: &str) -> String {
    let mut out = String::new();
    let mut rest = sql;
    while let Some(at) = rest.find("'20") {
        out.push_str(&rest[..at]);
        match rest[at + 1..].find('\'') {
            Some(end) => {
                out.push_str("'<ts>'");
                rest = &rest[at + 1 + end + 1..];
            }
            None => {
                rest = &rest[at..];
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

/// ST06: `clear_cache!`, then reuse.
async fn st06(_db: &Db) -> Value {
    let (db, seen) = session(true, None).await;
    let _ = by_name(&db, "w1").await;
    let _ = Widget::filter(Widget::qty.eq(2))
        .all()
        .on(&db)
        .await
        .unwrap();
    let before = registry(&db);
    db.clear_statement_cache().await;
    let cleared = registry(&db);
    let _ = by_name(&db, "w2").await;
    json!({"before": before, "cleared": cleared, "reused": registry(&db), "executed": taken(&seen), "pg": pg_count(&db).await})
}

/// ST07: the table.
async fn st07(db: &Db) -> Value {
    let rows = Widget::query()
        .order(Widget::id)
        .all()
        .on(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|w| json!([w.id.into_inner(), w.name, w.qty]))
        .collect::<Vec<_>>())
}
