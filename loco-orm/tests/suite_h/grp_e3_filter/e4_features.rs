//! Unit E4 (D174): `eager_load(R)`, a LEFT OUTER JOIN that reads the relation from the parent
//! statement itself (Rails' `eager_load`). The statements it sends are snapshotted on SQLite
//! and Postgres; behaviour runs on SQLite always and Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §78 is `guide_eager_load_page`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "e4_shops")]
#[has_many(items: Item)]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
}

#[model(table_name = "e4_items")]
#[belongs_to(shop: Shop)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
    pub name: String,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE e4_shops (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE e4_items (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     shop_id INTEGER NOT NULL REFERENCES e4_shops(id), name TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS e4_items",
    "DROP TABLE IF EXISTS e4_shops",
    "CREATE TABLE e4_shops (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE e4_items (id bigserial PRIMARY KEY, \
     shop_id bigint NOT NULL REFERENCES e4_shops(id), name text NOT NULL)",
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

/// Shops `North` (Tea, Coffee), `South` (Mug) and `Empty` (nothing).
async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let north = Shop::new().set(Shop::name, "North").create().on(db).await?;
    let south = Shop::new().set(Shop::name, "South").create().on(db).await?;
    Shop::new().set(Shop::name, "Empty").create().on(db).await?;
    for (shop, name) in [(north.id, "Tea"), (north.id, "Coffee"), (south.id, "Mug")] {
        Item::new()
            .set(Item::shop_id, shop)
            .set(Item::name, name)
            .create()
            .on(db)
            .await?;
    }
    Ok(())
}

/// `Shop.eager_load(:items)`: one statement; a shop the join repeats is one record and a shop
/// with no items has an empty list. `Item.eager_load(:shop)` reads the owner the same way.
async fn guide_eager_load_page(db: &Db, log: &Log) -> Result<()> {
    take(log);
    let shops = Shop::query()
        .eager_load(Shop::items)
        .order(Shop::id)
        .all()
        .on(db)
        .await?;
    let names: Vec<_> = shops.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["North", "South", "Empty"]);
    let counts: Vec<_> = shops.iter().map(|s| s.items().len()).collect();
    assert_eq!(counts, [2, 1, 0]);
    assert_eq!(take(log).len(), 1);

    // A condition on the joined table reads the same statement.
    let tea = Shop::query()
        .eager_load(Shop::items)
        .filter(Item::name.eq("Tea"))
        .all()
        .on(db)
        .await?;
    assert_eq!(tea.len(), 1);
    assert_eq!(tea[0].items().len(), 1);
    assert_eq!(take(log).len(), 1);

    let items = Item::query()
        .eager_load(Item::shop)
        .order(Item::id)
        .all()
        .on(db)
        .await?;
    let owners: Vec<_> = items.iter().map(|i| i.shop().name.as_str()).collect();
    assert_eq!(owners, ["North", "North", "South"]);
    assert_eq!(take(log).len(), 1);

    // `first` over a `has_many` windows the shops, not the joined rows.
    let first = Shop::query()
        .eager_load(Shop::items)
        .first()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(first.name, "North");
    assert_eq!(first.items().len(), 2);
    let second = Shop::query()
        .eager_load(Shop::items)
        .order(Shop::id)
        .limit(1)
        .offset(1)
        .all()
        .on(db)
        .await?;
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].name, "South");
    // Each window reads the distinct parents first, then their joined rows (Rails `limited_ids_for`).
    assert_eq!(take(log).len(), 4);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    seed(db, ddl).await?;
    let log = record(db);
    guide_eager_load_page(db, &log).await?;
    Ok(())
}

/// The statements `eager_load` sends, written out.
async fn snapshots(db: &Db, log: &Log, expected: &str) -> Result<()> {
    take(log);
    Shop::query()
        .eager_load(Shop::items)
        .filter(Item::name.eq("Tea"))
        .all()
        .on(db)
        .await?;
    let sent = take(log);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0], expected, "{}", sent[0]);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await?;
    let log = record(&db);
    snapshots(
        &db,
        &log,
        r#"SELECT "e4_shops"."id" AS "t0_r0", "e4_shops"."name" AS "t0_r1", "e4_items"."id" AS "t1_r0", "e4_items"."shop_id" AS "t1_r1", "e4_items"."name" AS "t1_r2" FROM "e4_shops" LEFT OUTER JOIN "e4_items" ON "e4_items"."shop_id" = "e4_shops"."id" WHERE "e4_items"."name" = ?"#,
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("e4_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    let log = record(&db);
    snapshots(
        &db,
        &log,
        r#"SELECT "e4_shops"."id" AS "t0_r0", "e4_shops"."name" AS "t0_r1", "e4_items"."id" AS "t1_r0", "e4_items"."shop_id" AS "t1_r1", "e4_items"."name" AS "t1_r2" FROM "e4_shops" LEFT OUTER JOIN "e4_items" ON "e4_items"."shop_id" = "e4_shops"."id" WHERE "e4_items"."name" = $1"#,
    )
    .await?;
    for statement in ["DROP TABLE e4_items", "DROP TABLE e4_shops"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
