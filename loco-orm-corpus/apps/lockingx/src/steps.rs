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
        "update": clause(&base().for_update().to_sql(d).unwrap()),
        "skip_locked": clause(&base().for_update().skip_locked().to_sql(d).unwrap()),
        "nowait": clause(&base().for_update().nowait().to_sql(d).unwrap()),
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
                .for_update()
                .all(tx)
                .await?;
            let rows: Vec<Item> = Item::query()
                .order_by(Item::id)
                .for_update()
                .skip_locked()
                .all(db)
                .await?;
            Ok::<_, Error>(rows.into_iter().map(|r| r.id).collect::<Vec<_>>())
        })
        .await
        .unwrap();
    json!({"skipped": ids.into_iter().map(|i| i64::from(*i.get())).collect::<Vec<_>>()})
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
                .for_update()
                .all(tx)
                .await?;
            let held = db
                .transaction(async |inner| {
                    Item::query()
                        .filter(Item::id.eq(iid(1)))
                        .for_update()
                        .nowait()
                        .all(inner)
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
    let item = Item::find(2, db).await.unwrap();
    SQL.lock().unwrap().clear();
    db.with_lock(&item, TxOptions::new(), async |tx, outer: Item| {
        tx.with_lock(&outer, TxOptions::new(), async |tx2, inner: Item| {
            let balance = inner.balance + 1;
            inner.change().balance(balance).update(tx2).await?;
            Ok::<_, Error>(())
        })
        .await
    })
    .await
    .unwrap();
    let seen: Vec<String> = std::mem::take(&mut *SQL.lock().unwrap());
    let stored = Item::find(2, db).await.unwrap();
    json!({"statements": seen, "balance": stored.balance})
}

/// L05 a custom locking column.
async fn l05(db: &Db) -> Value {
    let a = Item::find(3, db).await.unwrap();
    let b = a.clone();
    let after = a.change().balance(31).update(db).await.unwrap();
    let stale = b.clone().change().balance(32).update(db).await;
    let del = b.delete(db).await;
    let stored = Item::find(3, db).await.unwrap();
    json!({"rev": after.rev, "update": stale.err().map(|e| e.label().to_owned()),
           "delete": del.err().map(|e| e.label().to_owned()),
           "stored": {"balance": stored.balance, "rev": stored.rev}})
}
