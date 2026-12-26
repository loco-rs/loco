//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Once;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("Q01", |db| Box::pin(q01(db))),
    ("Q02", |db| Box::pin(q02(db))),
    ("Q03", |db| Box::pin(q03(db))),
    ("Q04", |db| Box::pin(q04(db))),
    ("Q05", |db| Box::pin(q05(db))),
    ("Q06", |db| Box::pin(q06(db))),
    ("Q07", |db| Box::pin(q07(db))),
    ("Q08", |db| Box::pin(q08(db))),
];

static SELECT_EXECUTED: AtomicU64 = AtomicU64::new(0);
static SELECT_CACHED: AtomicU64 = AtomicU64::new(0);
static WRITES: AtomicU64 = AtomicU64::new(0);
static ALL_STATEMENTS: AtomicU64 = AtomicU64::new(0);
static SELECT_SQL: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
static HOOK: Once = Once::new();

/// Count what Rails' `sql.active_record` subscriber counts: DML statements, cached or not.
fn watch(db: &Db) {
    HOOK.call_once(|| {
        db.on_statement_with_cached(|event| {
            let sql = event.sql().trim_start().to_ascii_uppercase();
            ALL_STATEMENTS.fetch_add(1, Ordering::SeqCst);
            if sql.starts_with("SELECT") {
                if event.cached() {
                    SELECT_CACHED.fetch_add(1, Ordering::SeqCst);
                } else {
                    SELECT_EXECUTED.fetch_add(1, Ordering::SeqCst);
                }
                SELECT_SQL.lock().unwrap().push(event.sql().to_owned());
            } else if sql.starts_with("INSERT")
                || sql.starts_with("UPDATE")
                || sql.starts_with("DELETE")
            {
                WRITES.fetch_add(1, Ordering::SeqCst);
            }
        });
    });
}

fn reset() {
    for c in [&SELECT_EXECUTED, &SELECT_CACHED, &WRITES, &ALL_STATEMENTS] {
        c.store(0, Ordering::SeqCst);
    }
    SELECT_SQL.lock().unwrap().clear();
}

fn counts() -> Value {
    json!({"selects_executed": SELECT_EXECUTED.load(Ordering::SeqCst),
           "selects_cached": SELECT_CACHED.load(Ordering::SeqCst),
           "writes": WRITES.load(Ordering::SeqCst)})
}

/// Q01 hit counts inside `cache { }`.
async fn q01(db: &Db) -> Value {
    watch(db);
    reset();
    db.cached(async |c| {
        Item::query().count().on(c).await.unwrap();
        Item::query().count().on(c).await.unwrap();
        Item::filter(Item::code.eq("a")).all().on(c).await.unwrap();
        Item::filter(Item::code.eq("a")).all().on(c).await.unwrap();
    })
    .await;
    counts()
}

/// Q02 any write empties the cache.
async fn q02(db: &Db) -> Value {
    watch(db);
    reset();
    db.cached(async |c| {
        Item::query().count().on(c).await.unwrap();
        Item::query().count().on(c).await.unwrap();
        Item::filter(Item::code.eq("c"))
            .change()
            .set(Item::qty, 9)
            .update_all()
            .on(c)
            .await
            .unwrap();
        Item::query().count().on(c).await.unwrap();
        Item::query().count().on(c).await.unwrap();
    })
    .await;
    counts()
}

/// Q03 `uncached { }` inside `cache { }`.
async fn q03(db: &Db) -> Value {
    watch(db);
    reset();
    db.cached(async |c| {
        Item::query().count().on(c).await.unwrap();
        c.uncached(async |u| {
            Item::query().count().on(u).await.unwrap();
            Item::query().count().on(u).await.unwrap();
        })
        .await;
        Item::query().count().on(c).await.unwrap();
    })
    .await;
    counts()
}

/// Q04 a dumped and loaded schema cache sends fewer reflection statements.
async fn q04(db: &Db) -> Value {
    watch(db);
    db.clear_schema_cache();
    reset();
    Item::upsert(Item::new().set(Item::code, "q4a").set(Item::qty, 4))
        .on_conflict(Item::code)
        .update_all_columns()
        .run()
        .await
        .unwrap();
    let cold = ALL_STATEMENTS.load(Ordering::SeqCst);
    let dump = db.dump_schema_cache().await.unwrap();
    db.clear_schema_cache();
    db.load_schema_cache(&dump).await.unwrap();
    reset();
    Item::upsert(Item::new().set(Item::code, "q4b").set(Item::qty, 4))
        .on_conflict(Item::code)
        .update_all_columns()
        .run()
        .await
        .unwrap();
    let loaded = ALL_STATEMENTS.load(Ordering::SeqCst);
    json!({"loaded_fewer": loaded < cold})
}

/// Q05 `ignored_columns`: not listed, not selected.
async fn q05(db: &Db) -> Value {
    watch(db);
    reset();
    Item::query().first().await.unwrap();
    let selected = SELECT_SQL
        .lock()
        .unwrap()
        .iter()
        .any(|s| s.contains("secret"));
    let columns: Vec<&str> = Item::COLUMNS.iter().map(|c| c.name).collect();
    json!({"columns": columns, "secret_selected": selected})
}

/// Q06 `attr_readonly`: an update leaves the column. (The typed changeset has no setter for
/// `code`: Rails' silently ignored assignment is a compile error here.)
async fn q06(_db: &Db) -> Value {
    let item = Item::filter(Item::code.eq("b")).sole().await.unwrap();
    item.change().set(Item::qty, 7).update().await.unwrap();
    let after = Item::find(item.id).await.unwrap();
    json!({"code": after.code, "qty": after.qty})
}

/// Q07 readonly relation rows read fine.
async fn q07(_db: &Db) -> Value {
    let rows = Item::query()
        .order(Item::code)
        .readonly()
        .all()
        .await
        .unwrap();
    json!({"count": rows.len(), "readonly": true,
           "codes": rows.iter().map(|r| r.attribute(Item::code)).collect::<Vec<_>>()})
}

/// Q08 totals.
async fn q08(_db: &Db) -> Value {
    let rows: Vec<(String, i32)> = Item::query()
        .order(Item::code)
        .select((Item::code, Item::qty))
        .all()
        .await
        .unwrap();
    json!(rows)
}
