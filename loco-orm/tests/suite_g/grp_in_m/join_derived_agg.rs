//! A `LEFT JOIN` against an aggregated subquery with an ON condition (D942, commerce.02): the
//! variants with their available stock `Σ(on_hand − reserved)` over the levels of active
//! warehouses, 0 when none. SQLite always; Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` "Left join a subquery" is `guide_left_join_subquery`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::{coalesce, coalesce_joined, sum};

#[model(table_name = "jda_variants")]
pub struct Variant {
    pub id: Id<Variant>,
    pub sku: String,
}

#[model(table_name = "jda_warehouses")]
pub struct Warehouse {
    pub id: Id<Warehouse>,
    pub active: bool,
}

#[model(table_name = "jda_levels")]
#[belongs_to(warehouse: Warehouse)]
pub struct Level {
    pub id: Id<Level>,
    pub variant_id: Id<Variant>,
    pub warehouse_id: Id<Warehouse>,
    pub on_hand: i64,
    pub reserved: i64,
}

/// The derived table: stock per variant.
#[model(table_name = "jda_stock")]
pub struct Stock {
    #[primary_key]
    pub variant: Id<Variant>,
    pub available: i64,
}

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE jda_variants (id INTEGER PRIMARY KEY AUTOINCREMENT, sku TEXT NOT NULL)",
    "CREATE TABLE jda_warehouses (id INTEGER PRIMARY KEY AUTOINCREMENT, active INTEGER NOT NULL)",
    "CREATE TABLE jda_levels (id INTEGER PRIMARY KEY AUTOINCREMENT, variant_id INTEGER NOT NULL, \
     warehouse_id INTEGER NOT NULL, on_hand INTEGER NOT NULL, reserved INTEGER NOT NULL)",
];
const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS jda_levels",
    "DROP TABLE IF EXISTS jda_warehouses",
    "DROP TABLE IF EXISTS jda_variants",
    "CREATE TABLE jda_variants (id bigserial PRIMARY KEY, sku text NOT NULL)",
    "CREATE TABLE jda_warehouses (id bigserial PRIMARY KEY, active boolean NOT NULL)",
    "CREATE TABLE jda_levels (id bigserial PRIMARY KEY, variant_id bigint NOT NULL, \
     warehouse_id bigint NOT NULL, on_hand bigint NOT NULL, reserved bigint NOT NULL)",
];

/// `Variant.left_joins("LEFT OUTER JOIN (SELECT .. GROUP BY variant_id) stock ON ..")
///         .select("sku, COALESCE(stock.available, 0)")`, typed.
async fn guide_left_join_subquery(db: &Db) -> Result<Vec<(String, i64)>> {
    let stock = Level::query()
        .joins(Level::warehouse)
        .filter(Warehouse::active.eq(true))
        .group(Level::variant_id)
        .select((
            Level::variant_id.as_(Stock::variant),
            coalesce(sum(Level::on_hand - Level::reserved), 0).as_(Stock::available),
        ));
    Variant::query()
        .left_join_derived::<Stock, _, _, _>(stock, Stock::variant.eq(Variant::id))
        .order(Variant::id.asc())
        .select((Variant::sku, coalesce_joined(Stock::available, 0)))
        .all()
        .on(db)
        .await
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for sql in [
        "INSERT INTO jda_variants (sku) VALUES ('a'), ('b'), ('c')",
        "INSERT INTO jda_warehouses (active) VALUES (1), (0)",
        "INSERT INTO jda_levels (variant_id, warehouse_id, on_hand, reserved) VALUES \
         (1, 1, 10, 3), (1, 1, 5, 0), (1, 2, 99, 0), (2, 2, 7, 1)",
    ] {
        let sql = if db.dialect() == loco_orm::Dialect::Postgres {
            sql.replace("(1), (0)", "(true), (false)")
        } else {
            sql.to_owned()
        };
        raw::execute(&sql).run().on(db).await?;
    }
    let rows = guide_left_join_subquery(db).await?;
    // `a`: 7 + 5 over the active warehouse only; `b` only has a level in the inactive one; `c` none.
    assert_eq!(
        rows,
        vec![
            ("a".to_owned(), 12),
            ("b".to_owned(), 0),
            ("c".to_owned(), 0)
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
        eprintln!("join_derived_agg: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for t in ["levels", "warehouses", "variants"] {
        raw::execute(&format!("DROP TABLE jda_{t}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
