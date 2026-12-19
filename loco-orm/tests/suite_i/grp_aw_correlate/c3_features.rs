//! Unit C3 (D183): a query that eager-loads a `has_many` counts and lists each parent once,
//! and a distinct count is `COUNT(DISTINCT key)`. SQL snapshots for SQLite and Postgres; the
//! behaviour runs against SQLite always and Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §85 is `guide_eager_counts`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "c3_shops")]
#[has_many(items: Item)]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
}

#[model(table_name = "c3_items")]
#[belongs_to(shop: Shop)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
    pub name: String,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE c3_shops (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE c3_items (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     shop_id INTEGER NOT NULL REFERENCES c3_shops(id), name TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS c3_items",
    "DROP TABLE IF EXISTS c3_shops",
    "CREATE TABLE c3_shops (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE c3_items (id bigserial PRIMARY KEY, \
     shop_id bigint NOT NULL REFERENCES c3_shops(id), name text NOT NULL)",
];

/// Two shops, three items: `North` has two, `South` one.
async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let north = Shop::new().set(Shop::name, "North").create().on(db).await?;
    let south = Shop::new().set(Shop::name, "South").create().on(db).await?;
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

/// `Shop.eager_load(:items)`: the join repeats `North`; a count and `ids` see two shops.
async fn guide_eager_counts(db: &Db) -> Result<()> {
    let shops = || Shop::query().eager_load(Shop::items);
    assert_eq!(shops().count().on(db).await?, 2);
    assert_eq!(shops().ids().on(db).await?.len(), 2);
    // A distinct count is `COUNT(DISTINCT key)`; the joined rows are three.
    assert_eq!(
        Shop::query().left_joins(Shop::items).count().on(db).await?,
        3
    );
    assert_eq!(
        Shop::query()
            .left_joins(Shop::items)
            .distinct()
            .count()
            .on(db)
            .await?,
        2
    );
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    seed(db, ddl).await?;
    guide_eager_counts(db).await?;
    distinct_count_statement(db).await
}

/// The statement a distinct count sends: `COUNT(DISTINCT "t"."id")` (Rails), not a derived table.
async fn distinct_count_statement(db: &Db) -> Result<()> {
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let sink = std::sync::Arc::clone(&seen);
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    Shop::query().distinct().count().on(db).await?;
    Shop::query().eager_load(Shop::items).count().on(db).await?;
    let sql = seen.lock().unwrap().clone();
    assert_eq!(
        sql,
        vec![
            r#"SELECT COUNT(DISTINCT "c3_shops"."id") FROM "c3_shops""#.to_owned(),
            r#"SELECT COUNT(DISTINCT "c3_shops"."id") FROM "c3_shops" LEFT OUTER JOIN "c3_items" ON "c3_items"."shop_id" = "c3_shops"."id""#.to_owned(),
        ]
    );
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
        eprintln!("c3_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE c3_items", "DROP TABLE c3_shops"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
