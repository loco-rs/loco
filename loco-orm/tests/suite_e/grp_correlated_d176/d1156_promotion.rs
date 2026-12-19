//! Implicit numeric promotion (D1156): a decimal or `f64` times an integer, and integers of
//! different widths compared, without `cast`. SQLite always; Postgres when `ORM_PG_URL` is
//! set. `docs/guide/querying.md` §411 is `guide_promotion`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::expr::{max, sum};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;
use rust_decimal::Decimal;

#[model(table_name = "d1156_items")]
pub struct Item {
    pub id: Id<Item>,
    pub kind: String,
    pub unit_cost: Decimal,
    pub on_hand: i32,
    pub reorder_point: i32,
    pub big: i64,
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE d1156_items (id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, \
     unit_cost NUMERIC NOT NULL, on_hand INTEGER NOT NULL, reorder_point INTEGER NOT NULL, \
     big INTEGER NOT NULL)",
];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS d1156_items",
    "CREATE TABLE d1156_items (id bigserial PRIMARY KEY, kind text NOT NULL, \
     unit_cost numeric(10,2) NOT NULL, on_hand integer NOT NULL, reorder_point integer NOT NULL, \
     big bigint NOT NULL)",
];

/// Stock worth more than 30 (decimal × integer), and groups whose stock sum (an `i64`)
/// is under their reorder point (an `i32`).
async fn guide_promotion(db: &Db) -> Result<(Vec<String>, Vec<String>)> {
    let worth = Item::filter((Item::unit_cost * Item::on_hand).gt(Decimal::from(30)))
        .order(Item::id)
        .select(Item::kind)
        .all()
        .on(db)
        .await?;
    let low = Item::query()
        .group(Item::kind)
        .having(sum(Item::on_hand).lt(max(Item::reorder_point)))
        .order(Item::kind)
        .select(Item::kind)
        .all()
        .on(db)
        .await?;
    Ok((worth, low))
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for (kind, cost, on_hand, reorder, big) in [
        ("a", "10.50", 3, 2, 5),
        ("b", "2.00", 4, 10, 1),
        ("c", "7.25", 5, 3, 9),
    ] {
        raw::execute(&format!(
            "INSERT INTO d1156_items (kind, unit_cost, on_hand, reorder_point, big) \
             VALUES ('{kind}', {cost}, {on_hand}, {reorder}, {big})"
        ))
        .run()
        .on(db)
        .await?;
    }
    let (worth, low) = guide_promotion(db).await?;
    assert_eq!(worth, vec!["a", "c"]); // 31.5 and 36.25; b is 8.00
    assert_eq!(low, vec!["b"]); // only b stocks fewer than its reorder point
                                // Both widths, both directions, column and expression.
    let wider = Item::filter(Item::on_hand.lt(Item::big))
        .select(Item::kind)
        .order(Item::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(wider, vec!["a", "c"]);
    let narrower = Item::filter(Item::big.gt(Item::on_hand))
        .select(Item::kind)
        .order(Item::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(narrower, vec!["a", "c"]);
    // The product is a decimal, and sums.
    let total: Option<Decimal> = Item::query()
        .select(sum(Item::unit_cost * Item::on_hand))
        .first()
        .on(db)
        .await?
        .flatten();
    assert_eq!(total, Some(Decimal::new(7575, 2))); // 31.50 + 8.00 + 36.25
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
        eprintln!("d1156_promotion: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE d1156_items").run().on(&db).await?;
    Ok(())
}

/// The SQL is the plain operator Rails writes: no `CAST`.
#[test]
fn promotion_sql_has_no_cast() {
    let q = |d| {
        Item::filter((Item::unit_cost * Item::on_hand).gt(Decimal::from(30)))
            .select(Item::id)
            .to_sql(d)
            .unwrap()
    };
    assert_eq!(
        q(Dialect::Postgres),
        r#"SELECT "d1156_items"."id" FROM "d1156_items" WHERE "d1156_items"."unit_cost" * "d1156_items"."on_hand" > $1"#
    );
    let w = Item::filter(Item::on_hand.lt(Item::big))
        .select(Item::id)
        .to_sql(Dialect::Sqlite)
        .unwrap();
    assert_eq!(
        w,
        r#"SELECT "d1156_items"."id" FROM "d1156_items" WHERE "d1156_items"."on_hand" < "d1156_items"."big""#
    );
}
