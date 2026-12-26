//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("K01", |db| Box::pin(k01(db))),
    ("K02", |db| Box::pin(k02(db))),
    ("K03", |db| Box::pin(k03(db))),
    ("K04", |db| Box::pin(k04(db))),
    ("K05", |db| Box::pin(k05(db))),
    ("K06", |db| Box::pin(k06(db))),
    ("K07", |db| Box::pin(k07(db))),
    ("K08", |db| Box::pin(k08(db))),
];

static URL: OnceLock<String> = OnceLock::new();

pub fn set_url(url: String) {
    let _ = URL.set(url);
}

/// K01 the columns of `items`.
async fn k01(db: &Db) -> Value {
    let columns = db.columns_hash("items").await.unwrap();
    let described: Vec<Value> = columns
        .iter()
        .filter(|c| !c.primary_key)
        .map(|c| json!([c.name, c.sql_type, c.null, c.default]))
        .collect();
    json!({"columns": described, "names": db.column_names("items").await.unwrap()})
}

/// K02 a column added behind the cache's back: the names stay the old list.
async fn k02(db: &Db) -> Value {
    raw::execute("ALTER TABLE items ADD COLUMN rating integer")
        .run()
        .await
        .unwrap();
    json!({"names": db.column_names("items").await.unwrap()})
}

/// K03 `reset_column_information`.
async fn k03(db: &Db) -> Value {
    db.reset_column_information("items");
    json!({"names": db.column_names("items").await.unwrap()})
}

/// K04 a second migration (`db:migrate`, which clears the schema cache).
async fn k04(db: &Db) -> Value {
    migrate_extras(db).await;
    json!({"extras": db.column_names("extras").await.unwrap(),
           "items": db.column_names("items").await.unwrap()})
}

/// K05 prime three tables and dump the cache.
async fn k05(db: &Db) -> Value {
    for table in ["items", "extras", "legacies"] {
        db.columns_hash(table).await.unwrap();
    }
    // Rails' `dump_to` runs `add_all` first: the dump holds every table.
    db.add_all_to_schema_cache().await.unwrap();
    let dump: Value = serde_json::from_str(&db.dump_schema_cache().await.unwrap()).unwrap();
    let columns = dump["columns"].as_object().unwrap();
    let mut tables: Vec<&String> = columns.keys().collect();
    tables.sort();
    let named: serde_json::Map<String, Value> = columns
        .iter()
        .map(|(table, cols)| {
            let names: Vec<&str> = cols
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c["name"].as_str().unwrap())
                .collect();
            (table.clone(), json!(names))
        })
        .collect();
    json!({"tables": tables, "columns": named})
}

/// K06 a dump loaded into a fresh pool answers without a statement.
async fn k06(db: &Db) -> Value {
    db.add_all_to_schema_cache().await.unwrap();
    let dump = db.dump_schema_cache().await.unwrap();
    let url = URL.get().expect("url").clone();
    let fresh = Db::connect(&url).await.unwrap();
    let seen = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&seen);
    fresh.on_statement(move |_| {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    fresh.load_schema_cache(&dump).await.unwrap();
    let names = fresh.column_names("items").await.unwrap();
    let loaded = seen.load(Ordering::SeqCst);
    // A table the dump does not hold is read from the database.
    let other = Db::connect(&url).await.unwrap();
    let again = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&again);
    other.on_statement(move |_| {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    other.column_names("items").await.unwrap();
    json!({"statements": loaded, "names": names, "unloaded_reads": again.load(Ordering::SeqCst) > 0})
}

/// K07 `ignored_columns`.
async fn k07(db: &Db) -> Value {
    let names: Vec<&str> = Legacy::COLUMNS.iter().map(|c| c.name).collect();
    let sql = Legacy::query().to_sql_inline(db.dialect()).unwrap();
    let log = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = Arc::clone(&log);
    db.on_statement(move |event| {
        if event
            .sql()
            .trim_start()
            .to_ascii_uppercase()
            .starts_with("INSERT")
        {
            sink.lock().unwrap().push(event.sql().to_owned());
        }
    });
    let made = Legacy::new()
        .set(Legacy::name, "fresh")
        .create()
        .await
        .unwrap();
    let insert = log.lock().unwrap().first().cloned().unwrap_or_default();
    let columns = insert
        .split_once('(')
        .and_then(|(_, rest)| rest.split_once(')'))
        .map(|(cols, _)| cols.replace('"', ""))
        .unwrap_or_default();
    let stored: (Option<String>,) = raw::query(&format!(
        "SELECT secret FROM legacies WHERE id = {}",
        made.id.get()
    ))
    .one()
    .await
    .unwrap();
    json!({"names": names, "ignored": Legacy::IGNORED_COLUMN_NAMES, "sql": sql,
           "insert_columns": columns, "secret_after_create": stored.0})
}

/// K08 `attribute_names`.
async fn k08(_db: &Db) -> Value {
    let new: Vec<&str> = Item::COLUMNS.iter().map(|c| c.name).collect();
    let loaded: Vec<&str> = Item::COLUMNS.iter().map(|c| c.name).collect();
    let narrowed = Item::query()
        .order(Item::id)
        .select_partial((Item::id, Item::name))
        .first()
        .await
        .unwrap()
        .unwrap();
    json!({"new": new, "loaded": loaded, "narrowed": narrowed.attribute_names()})
}
