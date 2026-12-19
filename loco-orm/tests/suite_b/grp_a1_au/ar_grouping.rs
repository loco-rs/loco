//! `CUBE`, `ROLLUP` and `GROUPING SETS` (unit AR, D566). SQL snapshots for both dialects
//! (SQLite answers `Unsupported`), and the behaviour against Postgres when `ORM_PG_URL` is
//! set. `docs/guide/querying.md` §167 is `guide_page`.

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
use loco_orm::sql::{count_of, cube, grouping_sets, rollup, together};
use loco_orm::Dialect;

#[model(table_name = "ar_sales")]
pub struct Sale {
    pub id: Id<Sale>,
    pub region: String,
    pub product: String,
}

fn to_sql<F>(build: F, dialect: Dialect) -> String
where
    F: Fn(Dialect) -> Result<String>,
{
    match build(dialect) {
        Ok(text) => text,
        Err(other) => format!("error: {other}"),
    }
}

#[test]
fn snapshots() {
    let rolled = |d| {
        Sale::query()
            .group(rollup((Sale::region, Sale::product)))
            .select(count_of(Sale::id))
            .to_sql(d)
    };
    assert_eq!(
        to_sql(rolled, Dialect::Postgres),
        r#"SELECT COUNT("ar_sales"."id") FROM "ar_sales" GROUP BY ROLLUP ("ar_sales"."region", "ar_sales"."product")"#
    );
    let sqlite = to_sql(rolled, Dialect::Sqlite);
    assert!(
        sqlite.starts_with("error:") && sqlite.contains("ROLLUP"),
        "{sqlite}"
    );

    let cubed = |d| {
        Sale::query()
            .group(cube((
                together((Sale::region,)),
                together((Sale::region, Sale::product)),
            )))
            .select(count_of(Sale::id))
            .to_sql(d)
    };
    assert_eq!(
        to_sql(cubed, Dialect::Postgres),
        r#"SELECT COUNT("ar_sales"."id") FROM "ar_sales" GROUP BY CUBE (("ar_sales"."region"), ("ar_sales"."region", "ar_sales"."product"))"#
    );
    assert!(to_sql(cubed, Dialect::Sqlite).contains("CUBE"));

    let sets = |d| {
        Sale::query()
            .group(grouping_sets((Sale::region, Sale::product)))
            .select(count_of(Sale::id))
            .to_sql(d)
    };
    assert_eq!(
        to_sql(sets, Dialect::Postgres),
        r#"SELECT COUNT("ar_sales"."id") FROM "ar_sales" GROUP BY GROUPING SETS ("ar_sales"."region", "ar_sales"."product")"#
    );
    assert!(to_sql(sets, Dialect::Sqlite).contains("GROUPING SETS"));
}

/// The guide's example: a rollup over two columns has one row per pair, one per region and
/// a grand total.
async fn guide_page(db: &Db) -> Result<()> {
    let counts = Sale::query()
        .group(rollup((Sale::region, Sale::product)))
        .select(count_of(Sale::id))
        .all()
        .on(db)
        .await?;
    // (north, tea) (north, coffee) (south, tea) + north + south + total.
    assert_eq!(counts.len(), 6);
    assert_eq!(counts.iter().max(), Some(&4));
    let cells = Sale::query()
        .group(grouping_sets((Sale::region, Sale::product)))
        .select(count_of(Sale::id))
        .all()
        .on(db)
        .await?;
    // Two regions and two products.
    assert_eq!(cells.len(), 4);
    Ok(())
}

#[tokio::test]
async fn sqlite_is_unsupported() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    raw::execute("CREATE TABLE ar_sales (id INTEGER PRIMARY KEY AUTOINCREMENT, region TEXT NOT NULL, product TEXT NOT NULL)")
        .run().on(&db)
        .await?;
    let outcome = Sale::query()
        .group(cube((Sale::region, Sale::product)))
        .select(count_of(Sale::id))
        .all()
        .on(&db)
        .await;
    assert!(outcome.is_err());
    Ok(())
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ar_grouping: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for statement in [
        "DROP TABLE IF EXISTS ar_sales",
        "CREATE TABLE ar_sales (id bigserial PRIMARY KEY, region text NOT NULL, product text NOT NULL)",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    for (region, product) in [
        ("north", "tea"),
        ("north", "tea"),
        ("north", "coffee"),
        ("south", "tea"),
    ] {
        Sale::new()
            .set(Sale::region, region)
            .set(Sale::product, product)
            .create()
            .on(&db)
            .await?;
    }
    guide_page(&db).await?;
    raw::execute("DROP TABLE ar_sales").run().on(&db).await?;
    Ok(())
}
