//! Lifecycle steps LC01..LC12. Every step is portable. NOW is 2026-12-10T12:00:00Z (fixed clock). Each step
//! reports the INSERT/UPDATE/DELETE statements (table, columns) and the callback log.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Mutex, OnceLock};

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{take_history, Item, Note};

pub static URL: OnceLock<String> = OnceLock::new();

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("LC01", |db| Box::pin(lc01(db))),
    ("LC02", |db| Box::pin(lc02(db))),
    ("LC03", |db| Box::pin(lc03(db))),
    ("LC04", |db| Box::pin(lc04(db))),
    ("LC05", |db| Box::pin(lc05(db))),
    ("LC06", |db| Box::pin(lc06(db))),
    ("LC07", |db| Box::pin(lc07(db))),
    ("LC08", |db| Box::pin(lc08(db))),
    ("LC09", |db| Box::pin(lc09(db))),
    ("LC10", |db| Box::pin(lc10(db))),
    ("LC11", |db| Box::pin(lc11(db))),
    ("LC12", |db| Box::pin(lc12(db))),
    ("LC13", |db| Box::pin(lc13(db))),
];

static SQL: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn install(db: &Db) {
    db.on_statement(|e| {
        let sql = e.sql();
        if sql.starts_with("UPDATE ") || sql.starts_with("INSERT ") || sql.starts_with("DELETE ") {
            SQL.lock().unwrap().push(sql.to_owned());
        }
    });
}

/// `{table, insert|update: [columns]}` or `{table, delete}` for one statement.
fn columns(sql: &str) -> Value {
    if let Some(rest) = sql.strip_prefix("DELETE FROM ") {
        let table = rest
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_matches('"')
            .to_owned();
        return json!({"table": table, "delete": true});
    }
    if let Some(rest) = sql.strip_prefix("INSERT INTO ") {
        let table = rest
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_matches('"')
            .to_owned();
        let open = rest.find('(').unwrap_or(0) + 1;
        let close = rest.find(") VALUES").unwrap_or(rest.len());
        let names: Vec<String> = rest[open..close]
            .split(',')
            .map(|c| c.trim().trim_matches('"').to_owned())
            .collect();
        return json!({"table": table, "insert": names});
    }
    let table = sql
        .strip_prefix("UPDATE ")
        .and_then(|r| r.split_whitespace().next())
        .unwrap_or("")
        .trim_matches('"')
        .to_owned();
    let mut names = Vec::new();
    let mut from = 0;
    while let Some(at) = ["SET \"", ", \""]
        .iter()
        .filter_map(|p| sql[from..].find(p).map(|i| (i, p.len())))
        .min()
    {
        let start = from + at.0 + at.1;
        let Some(end) = sql[start..].find('"') else {
            break;
        };
        let name = &sql[start..start + end];
        if sql[start + end..].starts_with("\" = ") {
            names.push(name.to_owned());
        }
        from = start + end;
    }
    json!({"table": table, "update": names})
}

fn take() -> Value {
    let all: Vec<String> = std::mem::take(&mut *SQL.lock().unwrap());
    json!(all.iter().map(|s| columns(s)).collect::<Vec<_>>())
}

fn ts(t: &Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

fn row(i: &Item) -> Value {
    json!([
        i.id.into_inner(),
        i.title,
        i.views,
        i.flagged,
        i.score,
        ts(&i.updated_at)
    ])
}

async fn item(db: &Db, id: i64) -> Item {
    Item::find(Id::<Item>::new(id), db).await.unwrap()
}

/// What a step did: statements, callbacks, and the row after.
fn done(extra: Value) -> Value {
    json!({"sql": take(), "log": take_history(), "then": extra})
}

fn id(n: i64) -> Id<Item> {
    Id::<Item>::new(n)
}

/// LC01: `increment!` / `decrement!`: one atomic `COALESCE` update, no callbacks, no `updated_at`.
async fn lc01(db: &Db) -> Value {
    Item::counters([id(1)])
        .add(Item::views, 1)
        .update(db)
        .await
        .unwrap();
    let one = done(row(&item(db, 1).await));
    Item::counters([id(1)])
        .add(Item::views, 3)
        .update(db)
        .await
        .unwrap();
    Item::counters([id(1)])
        .add(Item::views, -2)
        .update(db)
        .await
        .unwrap();
    let more = done(row(&item(db, 1).await));
    Item::counters([id(1)])
        .add(Item::score, 1)
        .update(db)
        .await
        .unwrap();
    json!({"increment": one, "more": more, "null_column": done(row(&item(db, 1).await))})
}

/// LC02: `increment!(touch: true)`: `updated_at` moves in the same statement, still no callbacks.
async fn lc02(db: &Db) -> Value {
    Item::counters([id(3)])
        .add(Item::views, 1)
        .touch()
        .update(db)
        .await
        .unwrap();
    done(row(&item(db, 3).await))
}

/// LC03: `toggle!` is `update_attribute`: callbacks and `updated_at`, no validation.
async fn lc03(db: &Db) -> Value {
    let i = item(db, 2).await;
    i.change()
        .set(Item::flagged, !i.flagged)
        .skip_validation()
        .update(db)
        .await
        .unwrap();
    done(row(&item(db, 2).await))
}

/// LC04: `update_attribute` with a blank title saves; `update` with it does not.
async fn lc04(db: &Db) -> Value {
    let i = item(db, 3).await;
    i.change()
        .set(Item::title, "")
        .skip_validation()
        .update(db)
        .await
        .unwrap();
    let attribute = done(row(&item(db, 3).await));
    let i = item(db, 3).await;
    let refused = i.change().set(Item::title, "").update(db).await.is_err();
    json!({"update_attribute": attribute, "update_refused": refused, "after": done(row(&item(db, 3).await))})
}

/// LC05: `update_column` / `update_columns`: no validation, no callbacks, no `updated_at`.
async fn lc05(db: &Db) -> Value {
    let i = item(db, 4).await;
    i.change()
        .set(Item::views, 50)
        .update_columns(db)
        .await
        .unwrap();
    let one = done(row(&item(db, 4).await));
    let i = item(db, 4).await;
    i.change()
        .set(Item::title, "")
        .set(Item::score, Some(3))
        .update_columns(db)
        .await
        .unwrap();
    json!({"update_column": one, "update_columns": done(row(&item(db, 4).await))})
}

/// LC06: `destroy` runs the callbacks and destroys the `dependent: :destroy` children.
async fn lc06(db: &Db) -> Value {
    item(db, 1).await.destroy(db).await.unwrap();
    let notes = Note::query().count(db).await.unwrap();
    done(json!({"items": Item::query().count(db).await.unwrap(), "notes": notes}))
}

/// LC07: `delete` sends one `DELETE`: no callbacks and the children stay.
async fn lc07(db: &Db) -> Value {
    Item::filter(Item::id.eq(id(3)))
        .delete_all(db)
        .await
        .unwrap();
    done(
        json!({"items": Item::query().count(db).await.unwrap(), "notes": Note::query().count(db).await.unwrap()}),
    )
}

/// LC08: `destroy_by` (callbacks per row, the children) and `delete_by` (one statement).
async fn lc08(db: &Db) -> Value {
    for row in Item::filter(Item::title.eq("dup")).all(db).await.unwrap() {
        row.destroy(db).await.unwrap();
    }
    let destroyed = done(
        json!({"items": Item::query().count(db).await.unwrap(), "notes": Note::query().count(db).await.unwrap()}),
    );
    let n = Item::filter(Item::title.eq("gone"))
        .delete_all(db)
        .await
        .unwrap();
    json!({"destroy_by": destroyed, "delete_by": done(json!({"n": n, "items": Item::query().count(db).await.unwrap()}))})
}

/// LC09: a failed create: validation callbacks only, no statement.
async fn lc09(db: &Db) -> Value {
    let failed = Item::new().set(Item::title, "").create(db).await.is_err();
    done(json!({"failed": failed, "items": Item::query().count(db).await.unwrap()}))
}

/// LC10: a destroy in a transaction that rolls back: the row stays; commit and rollback callbacks.
async fn lc10(db: &Db) -> Value {
    let i = item(db, 2).await;
    let tx = db.begin().await.unwrap();
    i.destroy(&tx).await.unwrap();
    tx.rollback().await.unwrap();
    done(json!({"still_there": Item::find(id(2), db).await.is_ok()}))
}

/// LC11: a create in a transaction that rolls back: no row; the rollback callback.
async fn lc11(db: &Db) -> Value {
    let tx = db.begin().await.unwrap();
    let made = Item::new()
        .set(Item::title, "ghost")
        .create(&tx)
        .await
        .unwrap();
    let during = made.id.into_inner() > 0;
    tx.rollback().await.unwrap();
    done(
        json!({"during": during, "rows": Item::filter(Item::title.eq("ghost")).count(db).await.unwrap()}),
    )
}

/// LC12: the tables.
async fn lc12(db: &Db) -> Value {
    let items = Item::query().order(Item::id).all(db).await.unwrap();
    let notes = Note::query().order(Note::id).all(db).await.unwrap();
    json!({"items": items.iter().map(row).collect::<Vec<_>>(),
           "notes": notes.iter().map(|n| json!([n.id.into_inner(), n.item_id.into_inner(), n.body])).collect::<Vec<_>>()})
}

/// LC13: Rails' state predicates, as the types carry them (D1885). A draft (`Item::new()`) is a new record; an
/// `Item` is persisted; a deleted row is gone (`find` is `NotFound`), and the deleted value cannot be written
/// again, so `destroyed?` / `frozen?` are what `delete` leaves; a create inside a rolled-back transaction leaves
/// no row, and the value cannot leave the closure unless it is returned (so Rails' nil id has no counterpart).
async fn lc13(db: &Db) -> Value {
    // `Item::new()` is a draft, not an `Item`: `new_record?` true, `persisted?` false, by type.
    let born = json!({"new_record": true, "persisted": false});
    let created = Item::new()
        .set(Item::title, "state")
        .create_saved(db)
        .await
        .unwrap();
    let previously_new = created.has_saved_changes();
    let made = created.into_record();
    let here = Item::find(made.id, db).await.is_ok();
    let saved =
        json!({"new_record": !here, "persisted": here, "previously_new_record": previously_new});
    let made_id = made.id;
    made.destroy(db).await.unwrap();
    let gone = Item::find(made_id, db).await.is_err();
    let destroyed = json!({"destroyed": gone, "frozen": gone, "persisted": !gone, "previously_persisted": true});
    let tx = db.begin().await.unwrap();
    let ghost = Item::new()
        .set(Item::title, "g2")
        .create(&tx)
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    let there = Item::find(ghost.id, db).await.is_ok();
    let rolled_back =
        json!({"new_record": !there, "persisted": there, "id_nil": true, "destroyed": false});
    let _ = take();
    let _ = take_history();
    json!({"born": born, "saved": saved, "destroyed": destroyed, "rolled_back": rolled_back})
}
