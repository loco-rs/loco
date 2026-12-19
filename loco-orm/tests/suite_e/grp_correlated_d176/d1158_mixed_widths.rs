//! Mixed integer widths in arithmetic, and decimal / `f64` literals in comparisons, without
//! `cast` (D1158). SQLite always; Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §413 is `guide_mixed`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::expr::sum;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;
use rust_decimal::Decimal;

#[model(table_name = "d1158_items")]
pub struct Item {
    pub id: Id<Item>,
    pub kind: String,
    pub small: i16,
    pub qty: i32,
    pub big: i64,
    pub price: Decimal,
    pub ratio: f64,
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE d1158_items (id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, \
     small INTEGER NOT NULL, qty INTEGER NOT NULL, big INTEGER NOT NULL, \
     price NUMERIC NOT NULL, ratio REAL NOT NULL)",
];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS d1158_items",
    "CREATE TABLE d1158_items (id bigserial PRIMARY KEY, kind text NOT NULL, small smallint NOT NULL, \
     qty integer NOT NULL, big bigint NOT NULL, price numeric(10,2) NOT NULL, \
     ratio double precision NOT NULL)",
];

async fn kinds<C, I>(db: &Db, filter: C) -> Result<Vec<String>>
where
    C: loco_orm::expr::IntoCond<Item, I>,
{
    Item::filter(filter)
        .order(Item::id)
        .select(Item::kind)
        .all()
        .on(db)
        .await
}

/// Rows where `qty + big` passes 10, and the rows priced above an `f64` literal.
async fn guide_mixed(db: &Db) -> Result<(Vec<String>, Vec<String>, Vec<String>)> {
    let wide = kinds(db, (Item::qty + Item::big).gt(10_i64)).await?;
    let priced = kinds(db, Item::price.gt(5.0_f64)).await?;
    let ratio = kinds(db, Item::ratio.lt(Decimal::new(500, 2))).await?;
    Ok((wide, priced, ratio))
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for (kind, small, qty, big, price, ratio) in [
        ("a", 1, 3, 3, "10.50", "10.0"),
        ("b", 2, 4, 9, "2.00", "2.5"),
        ("c", 3, 5, 5, "7.25", "7.0"),
    ] {
        raw::execute(&format!(
            "INSERT INTO d1158_items (kind, small, qty, big, price, ratio) \
             VALUES ('{kind}', {small}, {qty}, {big}, {price}, {ratio})"
        ))
        .run()
        .on(db)
        .await?;
    }
    let (wide, priced, ratio) = guide_mixed(db).await?;
    assert_eq!(wide, vec!["b"]); // 6, 13, 10: only 13 is over 10
    assert_eq!(priced, vec!["a", "c"]);
    assert_eq!(ratio, vec!["b"]);
    // i32 + i16, either way round, and i64 * i32.
    assert_eq!(
        kinds(db, (Item::small + Item::qty).gt(6_i32)).await?,
        vec!["c"]
    );
    assert!(kinds(db, (Item::qty + Item::small).eq(Item::big))
        .await?
        .is_empty());
    let total: Option<i64> = Item::query()
        .select(sum(Item::big * Item::qty))
        .first()
        .on(db)
        .await?
        .flatten();
    assert_eq!(total, Some(9 + 36 + 25));
    // Decimal and f64 literals on either side's column.
    assert_eq!(kinds(db, Item::price.le(7.25_f64)).await?, vec!["b", "c"]);
    assert_eq!(
        kinds(db, Item::ratio.ge(Decimal::new(700, 2))).await?,
        vec!["a", "c"]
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
        eprintln!("d1158_mixed_widths: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE d1158_items").run().on(&db).await?;
    Ok(())
}

#[test]
fn mixed_sql_has_no_cast() {
    macro_rules! sql {
        ($c:expr) => {
            Item::filter($c)
                .select(Item::id)
                .to_sql(Dialect::Postgres)
                .unwrap()
        };
    }
    let head = r#"SELECT "d1158_items"."id" FROM "d1158_items" WHERE "#;
    assert_eq!(
        sql!((Item::qty + Item::big).gt(10_i64)),
        format!(r#"{head}"d1158_items"."qty" + "d1158_items"."big" > $1"#)
    );
    assert_eq!(
        sql!(Item::price.gt(5.0_f64)),
        format!(r#"{head}"d1158_items"."price" > $1"#)
    );
}
