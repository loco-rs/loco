//! Eager loading and preload statement shape (EP, D248): a preload of a relation whose scope
//! reads the owner (`scope_with = |q, owner| ..`, Rails `->(author) { .. }`) sends one
//! statement per owner; `eager_load` of it is a `Configuration` error (Rails `ArgumentError`).
//! SQLite always, PostgreSQL when `ORM_PG_URL` is set. Guide §136 is `guide_owner_scope_preload`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table = "ep_shops")]
#[has_many(items: Item, foreign_key = shop_id)]
#[has_many(own_items: Item, foreign_key = shop_id,
    scope_with = |q, shop| q.filter(Item::name.like(format!("{}%", shop.name))))]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
}

#[model(table = "ep_items")]
#[belongs_to(shop: Shop)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
    pub name: String,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE ep_shops (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE ep_items (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     shop_id INTEGER NOT NULL REFERENCES ep_shops(id), name TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS ep_items",
    "DROP TABLE IF EXISTS ep_shops",
    "CREATE TABLE ep_shops (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE ep_items (id bigserial PRIMARY KEY, \
     shop_id bigint NOT NULL REFERENCES ep_shops(id), name text NOT NULL)",
];

async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    let north = Shop::new().name("North").create(db).await?;
    let south = Shop::new().name("South").create(db).await?;
    for (shop, name) in [
        (north.id, "North Tea"),
        (north.id, "Coffee"),
        (south.id, "South Mug"),
        (south.id, "North Mug"),
    ] {
        Item::new().shop_id(shop).name(name).create(db).await?;
    }
    Ok(())
}

/// Rails `Author.preload(:posts_with_signature)`: each owner's rows, read with that owner.
async fn guide_owner_scope_preload(db: &Db) -> Result<()> {
    let shops = Shop::query()
        .with(Shop::own_items)
        .order_by(Shop::id)
        .all(db)
        .await?;
    let names: Vec<Vec<&str>> = shops
        .iter()
        .map(|s| s.own_items().iter().map(|i| i.name.as_str()).collect())
        .collect();
    assert_eq!(names, [vec!["North Tea"], vec!["South Mug"]]);
    // `eager_load` joins every owner at once, so a scope that reads one owner is refused.
    let refused = Shop::query().eager_load(Shop::own_items).all(db).await;
    let message = refused.unwrap_err().to_string();
    assert!(message.contains("association scope 'own_items' is instance dependent"), "{message}");
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    seed(&db, &SQLITE_DDL).await?;
    guide_owner_scope_preload(&db).await?;
    statement_count(&db).await?;
    limited_order(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("ep_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    seed(&db, &POSTGRES_DDL).await?;
    guide_owner_scope_preload(&db).await?;
    statement_count(&db).await?;
    limited_order(&db).await?;
    for statement in ["DROP TABLE ep_items", "DROP TABLE ep_shops"] {
        raw::execute(statement).run(&db).await?;
    }
    Ok(())
}

/// A limit over `eager_load` of a collection windows the parents under the order's joined column
/// (Rails `limited_ids_for`: `DISTINCT` key and order columns), then reads the parents' rows.
async fn limited_order(db: &Db) -> Result<()> {
    let shops = Shop::query()
        .eager_load(Shop::items)
        .order_by(Item::name.asc())
        .limit(1)
        .all(db)
        .await?;
    assert_eq!(shops.len(), 1);
    assert_eq!(shops[0].name, "North");
    assert_eq!(shops[0].items().len(), 2);
    Ok(())
}

/// One statement for the owners and one per owner: three for two shops, on both dialects.
async fn statement_count(db: &Db) -> Result<()> {
    let log: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e| {
        if !e.is_transaction_control() {
            sink.lock().unwrap().push(e.sql().to_owned());
        }
    });
    Shop::query().with(Shop::own_items).all(db).await?;
    let sent = std::mem::take(&mut *log.lock().unwrap());
    assert_eq!(sent.len(), 3, "{sent:?}");
    Ok(())
}
