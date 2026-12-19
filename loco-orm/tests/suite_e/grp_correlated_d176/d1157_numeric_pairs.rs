//! Numeric pairs without `cast` (D1157): an integer times a decimal, `eq`/`ne` across integer
//! widths, a decimal against a `f64`. SQLite always; Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §412 is `guide_pairs`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::expr::sum;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;
use rust_decimal::Decimal;

#[model(table_name = "d1157_items")]
pub struct Item {
    pub id: Id<Item>,
    pub kind: String,
    pub qty: i32,
    pub big: i64,
    pub price: Decimal,
    pub ratio: f64,
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE d1157_items (id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, \
     qty INTEGER NOT NULL, big INTEGER NOT NULL, price NUMERIC NOT NULL, ratio REAL NOT NULL)",
];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS d1157_items",
    "CREATE TABLE d1157_items (id bigserial PRIMARY KEY, kind text NOT NULL, qty integer NOT NULL, \
     big bigint NOT NULL, price numeric(10,2) NOT NULL, ratio double precision NOT NULL)",
];

/// The kinds a filter selects, in id order.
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

/// Worth over 30 (an `i32` times a decimal), the rows whose `i32` equals their `i64`, and
/// the rows whose decimal price beats their `f64` ratio.
async fn guide_pairs(db: &Db) -> Result<(Vec<String>, Vec<String>, Vec<String>)> {
    let worth = kinds(db, (Item::qty * Item::price).gt(Decimal::from(30))).await?;
    let same = kinds(db, Item::qty.eq(Item::big)).await?;
    let above = kinds(db, Item::price.gt(Item::ratio)).await?;
    Ok((worth, same, above))
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for (kind, qty, big, price, ratio) in [
        ("a", 3, 3, "10.50", "10.0"),
        ("b", 4, 9, "2.00", "2.5"),
        ("c", 5, 5, "7.25", "7.0"),
    ] {
        raw::execute(&format!(
            "INSERT INTO d1157_items (kind, qty, big, price, ratio) \
             VALUES ('{kind}', {qty}, {big}, {price}, {ratio})"
        ))
        .run()
        .on(db)
        .await?;
    }
    let (worth, same, above) = guide_pairs(db).await?;
    assert_eq!(worth, vec!["a", "c"]); // 31.5, 8.0, 36.25
    assert_eq!(same, vec!["a", "c"]);
    assert_eq!(above, vec!["a", "c"]); // 10.5 > 10, 2 < 2.5, 7.25 > 7
    assert_eq!(kinds(db, Item::qty.ne(Item::big)).await?, vec!["b"]);
    assert_eq!(kinds(db, Item::big.eq(Item::qty)).await?, vec!["a", "c"]);
    assert_eq!(
        kinds(db, Item::ratio.lt(Item::price)).await?,
        vec!["a", "c"]
    );
    assert!(kinds(db, Item::price.eq(Item::ratio)).await?.is_empty());
    // An integer against a decimal, either way round.
    assert_eq!(kinds(db, Item::qty.gt(Item::price)).await?, vec!["b"]);
    assert_eq!(kinds(db, Item::price.lt(Item::qty)).await?, vec!["b"]);
    // The product of an integer and a decimal is a decimal, and sums; decimal times `f64`
    // is a `f64`.
    let total: Option<Decimal> = Item::query()
        .select(sum(Item::qty * Item::price))
        .first()
        .on(db)
        .await?
        .flatten();
    assert_eq!(total, Some(Decimal::new(7575, 2)));
    let wide: Option<Decimal> = Item::query()
        .select(sum(Item::big * Item::price))
        .first()
        .on(db)
        .await?
        .flatten();
    assert_eq!(wide, Some(Decimal::new(8575, 2))); // 31.5 + 18.0 + 36.25
    let scaled: Option<f64> = Item::query()
        .select(sum(Item::price * Item::ratio))
        .first()
        .on(db)
        .await?
        .flatten();
    assert_eq!(scaled, Some(160.75)); // 105 + 5 + 50.75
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
        eprintln!("d1157_numeric_pairs: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE d1157_items").run().on(&db).await?;
    Ok(())
}

/// The SQL is the plain operator: no `CAST`.
#[test]
fn pairs_sql_has_no_cast() {
    macro_rules! sql {
        ($c:expr) => {
            Item::filter($c)
                .select(Item::id)
                .to_sql(Dialect::Postgres)
                .unwrap()
        };
    }
    let head = r#"SELECT "d1157_items"."id" FROM "d1157_items" WHERE "#;
    assert_eq!(
        sql!((Item::qty * Item::price).gt(Decimal::from(30))),
        format!(r#"{head}"d1157_items"."qty" * "d1157_items"."price" > $1"#)
    );
    assert_eq!(
        sql!(Item::qty.eq(Item::big)),
        format!(r#"{head}"d1157_items"."qty" = "d1157_items"."big""#)
    );
    assert_eq!(
        sql!(Item::price.gt(Item::ratio)),
        format!(r#"{head}"d1157_items"."price" > "d1157_items"."ratio""#)
    );
}
