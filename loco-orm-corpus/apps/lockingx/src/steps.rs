//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Mutex, Once};

use loco_orm::prelude::*;
use loco_orm::{Dialect, TxOptions};
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("L01", |db| Box::pin(l01(db))),
    ("L02", |db| Box::pin(l02(db))),
    ("L03", |db| Box::pin(l03(db))),
    ("L04", |db| Box::pin(l04(db))),
    ("L05", |db| Box::pin(l05(db))),
    ("L06", |db| Box::pin(l06(db))),
    ("L07", |db| Box::pin(l07(db))),
    ("L08", |db| Box::pin(l08(db))),
];

fn iid(n: i64) -> Id<Item> {
    Id::new(n)
}

/// The lock clause a statement ends with.
fn clause(sql: &str) -> Option<String> {
    let at = sql.rfind(" FOR ")?;
    let tail = &sql[at + 1..];
    tail.chars()
        .all(|c| c.is_ascii_uppercase() || c == ' ')
        .then(|| tail.to_owned())
}

/// L01 the lock clause per adapter.
async fn l01(db: &Db) -> Value {
    let d = db.dialect();
    let base = || Item::query().filter(Item::id.eq(iid(1)));
    json!({
        "update": clause(&base().lock().to_sql(d).unwrap()),
        "skip_locked": clause(&base().lock().skip_locked().to_sql(d).unwrap()),
        "nowait": clause(&base().lock().nowait().to_sql(d).unwrap()),
        "no_key": clause(&base().for_no_key_update().to_sql(d).unwrap()),
        "key_share": clause(&base().for_key_share().to_sql(d).unwrap()),
        "share": clause(&base().for_share().to_sql(d).unwrap()),
        "off": clause(&base().to_sql(d).unwrap()),
    })
}

/// L02 SKIP LOCKED while another connection holds row 1.
async fn l02(db: &Db) -> Value {
    if db.dialect() == Dialect::Sqlite {
        return json!({"unsupported": true});
    }
    let ids = db
        .transaction(async |tx| {
            Item::query()
                .filter(Item::id.eq(iid(1)))
                .lock()
                .all()
                .on(tx)
                .await?;
            // A separate pool connection, like AR's `Thread` + `with_connection`: `.on(db)`
            // inside the open transaction would run in it and see its own locks.
            let other = db.acquire().await?;
            let rows: Vec<Item> = Item::query()
                .order(Item::id)
                .lock()
                .skip_locked()
                .all()
                .on(&other)
                .await?;
            Ok::<_, Error>(rows.into_iter().map(|r| r.id).collect::<Vec<_>>())
        })
        .await
        .unwrap();
    json!({"skipped": ids.into_iter().map(|i| *i.get()).collect::<Vec<_>>()})
}

/// L03 NOWAIT while another connection holds row 1.
async fn l03(db: &Db) -> Value {
    if db.dialect() == Dialect::Sqlite {
        return json!({"unsupported": true});
    }
    let label = db
        .transaction(async |tx| {
            Item::query()
                .filter(Item::id.eq(iid(1)))
                .lock()
                .all()
                .on(tx)
                .await?;
            // A separate pool connection, like AR's `Thread` + `with_connection`: `db.transaction`
            // inside the open transaction would join it and hold the lock itself.
            let other = db.acquire().await?;
            let held = other
                .transaction(async |inner| {
                    Item::query()
                        .filter(Item::id.eq(iid(1)))
                        .lock()
                        .nowait()
                        .all()
                        .on(inner)
                        .await
                })
                .await;
            Ok::<_, Error>(held.err().map(|e| e.label().to_owned()))
        })
        .await
        .unwrap();
    json!({"label": label})
}

static SQL: Mutex<Vec<String>> = Mutex::new(Vec::new());
static HOOK: Once = Once::new();

/// L04 nested `with_lock`.
async fn l04(db: &Db) -> Value {
    HOOK.call_once(|| {
        db.on_statement(|e| {
            let sql = e.sql();
            // The first word: `BEGIN IMMEDIATE` and `BEGIN` are one statement kind here.
            let head = sql.split_whitespace().next().unwrap_or("").to_owned();
            SQL.lock().unwrap().push(head);
        });
    });
    let item = Item::find(2).await.unwrap();
    SQL.lock().unwrap().clear();
    db.with_lock(&item, TxOptions::new(), async |tx, outer: Item| {
        tx.with_lock(&outer, TxOptions::new(), async |tx2, inner: Item| {
            let balance = inner.balance + 1;
            inner
                .change()
                .set(Item::balance, balance)
                .update()
                .on(tx2)
                .await?;
            Ok::<_, Error>(())
        })
        .await
    })
    .await
    .unwrap();
    let seen: Vec<String> = std::mem::take(&mut *SQL.lock().unwrap());
    let stored = Item::find(2).await.unwrap();
    json!({"statements": seen, "balance": stored.balance})
}

/// L05 a custom locking column.
async fn l05(_db: &Db) -> Value {
    let a = Item::find(3).await.unwrap();
    let b = a.clone();
    let after = a.change().set(Item::balance, 31).update().await.unwrap();
    let stale = b.clone().change().set(Item::balance, 32).update().await;
    let del = b.destroy().await;
    let stored = Item::find(3).await.unwrap();
    json!({"rev": after.rev, "update": stale.err().map(|e| e.label().to_owned()),
           "delete": del.err().map(|e| e.label().to_owned()),
           "stored": {"balance": stored.balance, "rev": stored.rev}})
}

/// L06 the stale-object message text, for an update and a delete.
async fn l06(_db: &Db) -> Value {
    let a = Item::new().set(Item::name, "f").create().await.unwrap();
    let b = a.clone();
    a.clone()
        .change()
        .set(Item::balance, 1)
        .update()
        .await
        .unwrap();
    let update = b.clone().change().set(Item::balance, 2).update().await;
    let delete = b.destroy().await;
    json!({"update": update.err().map(|e| e.to_string()), "delete": delete.err().map(|e| e.to_string())})
}

/// L07 `update_columns` and `update_all` against the locking column: no bump, a stale copy still writes.
async fn l07(_db: &Db) -> Value {
    let a = Item::new().set(Item::name, "g").create().await.unwrap();
    let id = a.id;
    let cols = a
        .clone()
        .change()
        .set(Item::balance, 5)
        .update_columns()
        .await
        .unwrap();
    let after_cols = Item::find(id).await.unwrap();
    // The copy `a` still holds rev 0: `update_columns` did not bump, so the optimistic write is fresh.
    let fresh = a
        .clone()
        .change()
        .set(Item::balance, 6)
        .update()
        .await
        .unwrap();
    let after_update = Item::find(id).await.unwrap();
    let all = Item::filter(Item::id.eq(id))
        .change()
        .set(Item::balance, 7)
        .update_all()
        .await
        .unwrap();
    let after_all = Item::find(id).await.unwrap();
    // `a` is now stale (rev 0 against 1).
    let stale = a.change().set(Item::balance, 8).update().await;
    json!({
        "cols": [cols.balance, cols.rev, after_cols.rev],
        "update": [fresh.rev, after_update.rev],
        "all": [all, after_all.balance, after_all.rev],
        "stale": stale.err().map(|e| e.label().to_owned()),
    })
}

/// L08 locking across `reload`: a reload refreshes the version, the stale copy stays stale.
async fn l08(_db: &Db) -> Value {
    let a = Item::new().set(Item::name, "h").create().await.unwrap();
    let id = a.id;
    let other = Item::find(id).await.unwrap();
    other
        .change()
        .set(Item::balance, 11)
        .update()
        .await
        .unwrap();
    let stale = a
        .clone()
        .change()
        .set(Item::balance, 12)
        .update()
        .await
        .err()
        .map(|e| e.label().to_owned());
    let fresh = a.reload().await.unwrap();
    let now = fresh
        .clone()
        .change()
        .set(Item::balance, 13)
        .update()
        .await
        .unwrap();
    let again = fresh
        .clone()
        .change()
        .set(Item::balance, 14)
        .update()
        .await
        .err()
        .map(|e| e.label().to_owned());
    let stored = Item::find(id).await.unwrap();
    json!({"stale": stale, "reloaded": [fresh_rev(&now), now.balance], "again": again, "stored": [stored.balance, stored.rev]})
}

fn fresh_rev(item: &Item) -> i32 {
    item.rev
}
