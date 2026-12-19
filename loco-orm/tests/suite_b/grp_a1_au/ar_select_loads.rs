//! `Query::all_with` (AR, D567): an extra projection read beside each record of an
//! `eager_load` query. SQL snapshots are in the first test; the behaviour runs against
//! SQLite always and Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §168 is
//! `guide_page`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "ar_sl_shops")]
#[has_many(items: Item)]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
    pub rank: i64,
}

#[model(table_name = "ar_sl_items")]
#[belongs_to(shop: Shop)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
    pub name: String,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE ar_sl_shops (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, rank INTEGER NOT NULL)",
    "CREATE TABLE ar_sl_items (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     shop_id INTEGER NOT NULL REFERENCES ar_sl_shops(id), name TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS ar_sl_items",
    "DROP TABLE IF EXISTS ar_sl_shops",
    "CREATE TABLE ar_sl_shops (id bigserial PRIMARY KEY, name text NOT NULL, rank bigint NOT NULL)",
    "CREATE TABLE ar_sl_items (id bigserial PRIMARY KEY, \
     shop_id bigint NOT NULL REFERENCES ar_sl_shops(id), name text NOT NULL)",
];

async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let north = Shop::new()
        .set(Shop::name, "North")
        .set(Shop::rank, 1)
        .create()
        .on(db)
        .await?;
    let south = Shop::new()
        .set(Shop::name, "South")
        .set(Shop::rank, 2)
        .create()
        .on(db)
        .await?;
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

/// `Shop.select("length(name) AS size").eager_load(:items)`: each shop with its items and
/// the extra value, one statement.
async fn guide_page(db: &Db) -> Result<()> {
    let rows = Shop::query()
        .eager_load(Shop::items)
        .order(Shop::id.asc())
        .all_with(Shop::rank * 10_i64)
        .on(db)
        .await?;
    let seen: Vec<(String, usize, i64)> = rows
        .iter()
        .map(|(shop, ten)| (shop.name.clone(), shop.items().len(), *ten))
        .collect();
    assert_eq!(
        seen,
        [("North".to_owned(), 2, 10), ("South".to_owned(), 1, 20)]
    );
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    seed(db, ddl).await?;
    guide_page(db).await?;
    // Under a window the parents are cut, not the joined rows.
    let rows = Shop::query()
        .eager_load(Shop::items)
        .order(Shop::id.asc())
        .limit(1)
        .all_with(Shop::rank * 10_i64)
        .on(db)
        .await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0.items().len(), 2);
    assert_eq!(rows[0].1, 10);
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
        eprintln!("ar_select_loads: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE ar_sl_items", "DROP TABLE ar_sl_shops"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
