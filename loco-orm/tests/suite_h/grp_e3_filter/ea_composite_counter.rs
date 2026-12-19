//! Unit EA (D711): `counter_cache` over a composite foreign key is kept by create, re-parent and destroy.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "ea_cc_orders", primary_key = (shop_id, id))]
#[has_many(lines: CcLine, foreign_key = (shop_id, order_id))]
pub struct CcOrder {
    pub shop_id: i32,
    pub id: i32,
    pub cc_lines_count: i32,
}

#[model(table_name = "ea_cc_lines")]
#[belongs_to(order: CcOrder, foreign_key = (shop_id, order_id), counter_cache = cc_lines_count)]
pub struct CcLine {
    pub id: Id<CcLine>,
    pub shop_id: i32,
    pub order_id: i32,
    pub name: String,
}

async fn count(db: &Db, shop: i32, id: i32) -> i32 {
    CcOrder::find((shop, id))
        .on(db)
        .await
        .unwrap()
        .cc_lines_count
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for s in ddl {
        raw::execute(s).run().on(db).await?;
    }
    raw::execute("INSERT INTO ea_cc_orders (shop_id, id, cc_lines_count) VALUES (1, 1, 0), (1, 2, 0), (2, 1, 0)")
        .run().on(db)
        .await?;
    let a = CcLine::new()
        .set(CcLine::shop_id, 1)
        .set(CcLine::order_id, 1)
        .set(CcLine::name, "a")
        .create()
        .on(db)
        .await?;
    let _b = CcLine::new()
        .set(CcLine::shop_id, 1)
        .set(CcLine::order_id, 1)
        .set(CcLine::name, "b")
        .create()
        .on(db)
        .await?;
    // The shop is part of the link: (2, 1) is another order.
    let _c = CcLine::new()
        .set(CcLine::shop_id, 2)
        .set(CcLine::order_id, 1)
        .set(CcLine::name, "c")
        .create()
        .on(db)
        .await?;
    assert_eq!(
        (
            count(db, 1, 1).await,
            count(db, 1, 2).await,
            count(db, 2, 1).await
        ),
        (2, 0, 1)
    );
    // Re-parenting moves one off the old order and onto the new.
    let a = a.change().set(CcLine::order_id, 2).update().on(db).await?;
    assert_eq!(
        (
            count(db, 1, 1).await,
            count(db, 1, 2).await,
            count(db, 2, 1).await
        ),
        (1, 1, 1)
    );
    a.destroy().on(db).await?;
    assert_eq!(
        (
            count(db, 1, 1).await,
            count(db, 1, 2).await,
            count(db, 2, 1).await
        ),
        (1, 0, 1)
    );
    Ok(())
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE ea_cc_orders (shop_id INTEGER NOT NULL, id INTEGER NOT NULL, cc_lines_count INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (shop_id, id))",
    "CREATE TABLE ea_cc_lines (id INTEGER PRIMARY KEY AUTOINCREMENT, shop_id INTEGER NOT NULL, order_id INTEGER NOT NULL, name TEXT NOT NULL)",
];
const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS ea_cc_lines",
    "DROP TABLE IF EXISTS ea_cc_orders",
    "CREATE TABLE ea_cc_orders (shop_id integer NOT NULL, id integer NOT NULL, cc_lines_count integer NOT NULL DEFAULT 0, PRIMARY KEY (shop_id, id))",
    "CREATE TABLE ea_cc_lines (id bigserial PRIMARY KEY, shop_id integer NOT NULL, order_id integer NOT NULL, name text NOT NULL)",
];

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("ea_composite_counter: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE ea_cc_lines").run().on(&db).await?;
    raw::execute("DROP TABLE ea_cc_orders")
        .run()
        .on(&db)
        .await?;
    Ok(())
}
