//! `loco_orm::sql::cast::<Decimal, _>` (D943): an integer column read as a decimal, so it
//! compares with a decimal column. `CAST(x AS NUMERIC)` on PostgreSQL, `CAST(x AS REAL)` on
//! SQLite (a double: about 15-17 significant digits). SQLite always; Postgres when `ORM_PG_URL`
//! is set. `docs/guide/querying.md` "Cast to a decimal" is `guide_cast_decimal`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::cast;
use rust_decimal::Decimal;

#[model(table_name = "cd_products")]
pub struct Product {
    pub id: Id<Product>,
    pub handle: String,
    pub price: Decimal,
    pub compare_at_price_cents: i64,
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE cd_products (id INTEGER PRIMARY KEY AUTOINCREMENT, handle TEXT NOT NULL, \
     price NUMERIC NOT NULL, compare_at_price_cents INTEGER NOT NULL)",
];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS cd_products",
    "CREATE TABLE cd_products (id bigserial PRIMARY KEY, handle text NOT NULL, \
     price numeric(10,2) NOT NULL, compare_at_price_cents bigint NOT NULL)",
];

/// Products whose legacy `compare_at_price_cents` is greater than `price * 100`.
async fn guide_cast_decimal(db: &Db) -> Result<Vec<String>> {
    Product::filter(
        cast::<Decimal, _>(Product::compare_at_price_cents).gt(Product::price * Decimal::from(100)),
    )
    .order(Product::handle)
    .select(Product::handle)
    .all()
    .on(db)
    .await
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for (handle, price, cents) in [
        ("a", "19.99", 2500),
        ("b", "19.50", 1950),
        ("c", "0.10", 11),
        ("d", "5.00", 400),
    ] {
        raw::execute(&format!(
            "INSERT INTO cd_products (handle, price, compare_at_price_cents) \
             VALUES ('{handle}', {price}, {cents})"
        ))
        .run()
        .on(db)
        .await?;
    }
    assert_eq!(guide_cast_decimal(db).await?, vec!["a", "c"]);
    // The cast value also projects as a Decimal.
    let cents: Vec<Decimal> = Product::query()
        .select(cast::<Decimal, _>(Product::compare_at_price_cents))
        .order(Product::handle)
        .all()
        .on(db)
        .await?;
    assert_eq!(cents[0], Decimal::from(2500));
    assert_eq!(cents[2], Decimal::from(11));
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
        eprintln!("cast_decimal: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE cd_products").run().on(&db).await?;
    Ok(())
}
