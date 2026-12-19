//! `Query::preload_onto` (A6, D185): the relations a query names with `includes(..)` are loaded for rows
//! already in hand (Rails `Preloader.new(records: rows, associations: ..).call`). One statement
//! per relation, no read of the query's own table. Guide §87.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "d185_shops")]
#[has_many(items: Item)]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
}

#[model(table_name = "d185_items")]
#[belongs_to(shop: Shop)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
    pub name: String,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE d185_shops (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE d185_items (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     shop_id INTEGER NOT NULL REFERENCES d185_shops(id), name TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS d185_items",
    "DROP TABLE IF EXISTS d185_shops",
    "CREATE TABLE d185_shops (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE d185_items (id bigserial PRIMARY KEY, \
     shop_id bigint NOT NULL REFERENCES d185_shops(id), name text NOT NULL)",
];

type Log = Arc<Mutex<Vec<String>>>;

/// Every non-control statement the database sends from now on.
fn record(db: &Db) -> Log {
    let log: Log = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e| {
        if !e.is_transaction_control() {
            sink.lock().unwrap().push(e.sql().to_owned());
        }
    });
    log
}

fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.lock().unwrap())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let north = Shop::new().set(Shop::name, "North").create().on(db).await?;
    let south = Shop::new().set(Shop::name, "South").create().on(db).await?;
    let mut items = Vec::new();
    for (shop, name) in [(north.id, "Tea"), (north.id, "Coffee"), (south.id, "Mug")] {
        items.push(
            Item::new()
                .set(Item::shop_id, shop)
                .set(Item::name, name)
                .create()
                .on(db)
                .await?,
        );
    }
    let log = record(db);
    take(&log);

    // The rows come back in the order given, each with its own items; one statement.
    let held = vec![north.clone(), south.clone()];
    let loaded = Shop::query()
        .includes(Shop::items)
        .preload_onto(held)
        .on(db)
        .await?;
    assert_eq!(take(&log).len(), 1);
    assert_eq!(loaded.len(), 2);
    assert_eq!(loaded[0].name, "North");
    assert_eq!(loaded[0].items().len(), 2);
    assert_eq!(loaded[1].name, "South");
    assert_eq!(loaded[1].items().len(), 1);

    // No rows: nothing is sent.
    let none = Shop::query()
        .includes(Shop::items)
        .preload_onto(Vec::new())
        .on(db)
        .await?;
    assert!(none.is_empty());
    assert!(take(&log).is_empty());

    // A filter on the query is not run against the held rows: only the include's filter is.
    let filtered = Shop::query()
        .filter(Shop::name.eq("nobody"))
        .includes(Shop::items.filter(Item::name.eq("Mug")))
        .preload_onto(vec![north.clone(), south.clone()])
        .on(db)
        .await?;
    assert_eq!(filtered.len(), 2);
    assert_eq!(filtered[0].items().len(), 0);
    assert_eq!(filtered[1].items().len(), 1);
    take(&log);

    // The same row twice: each copy gets the items once.
    let twice = Shop::query()
        .includes(Shop::items)
        .preload_onto(vec![north.clone(), north.clone()])
        .on(db)
        .await?;
    assert_eq!(twice[0].items().len(), 2);
    assert_eq!(twice[1].items().len(), 2);
    assert_eq!(take(&log).len(), 1);

    // A belongs_to: one statement, each item with its shop.
    let with_shop = Item::query()
        .includes(Item::shop)
        .preload_onto(items.clone())
        .on(db)
        .await?;
    assert_eq!(take(&log).len(), 1);
    let names: Vec<&str> = with_shop.iter().map(|i| i.shop().name.as_str()).collect();
    assert_eq!(names, ["North", "North", "South"]);

    // A nested `includes`: one statement per relation.
    let nested = Shop::query()
        .includes(Shop::items.includes(Item::shop))
        .preload_onto(vec![south.clone()])
        .on(db)
        .await?;
    assert_eq!(take(&log).len(), 2);
    assert_eq!(nested[0].items()[0].shop().name, "South");
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d185_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE d185_items", "DROP TABLE d185_shops"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
