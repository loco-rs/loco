//! `Query::preload` (A6, D185): the relations a query names with `with(..)` are loaded for rows
//! already in hand (Rails `Preloader.new(records: rows, associations: ..).call`). One statement
//! per relation, no read of the query's own table. Guide §87.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table = "d185_shops")]
#[has_many(items: Item)]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
}

#[model(table = "d185_items")]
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

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    let north = Shop::new().name("North").create(db).await?;
    let south = Shop::new().name("South").create(db).await?;
    for (shop, name) in [(north.id, "Tea"), (north.id, "Coffee"), (south.id, "Mug")] {
        Item::new().shop_id(shop).name(name).create(db).await?;
    }
    let held = vec![north.clone(), south.clone()];
    // The rows come back in the order given, each with its own items.
    let loaded = Shop::query().with(Shop::items).preload(held, db).await?;
    assert_eq!(loaded.len(), 2);
    assert_eq!(loaded[0].name, "North");
    assert_eq!(loaded[0].items().len(), 2);
    assert_eq!(loaded[1].name, "South");
    assert_eq!(loaded[1].items().len(), 1);
    // A filter on the query is not run against the held rows: only the include's filter is.
    let filtered = Shop::query()
        .filter(Shop::name.eq("nobody"))
        .with(Shop::items.filter(Item::name.eq("Mug")))
        .preload(vec![north, south], db)
        .await?;
    assert_eq!(filtered.len(), 2);
    assert_eq!(filtered[0].items().len(), 0);
    assert_eq!(filtered[1].items().len(), 1);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("d185_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE d185_items", "DROP TABLE d185_shops"] {
        raw::execute(statement).run(&db).await?;
    }
    Ok(())
}
