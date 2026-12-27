//! `distinct.group(..).sum(:col)` and `.average(:col)` are `SUM(DISTINCT col)` / `AVG(DISTINCT col)` in each group, as Rails
//! builds them. The expected values are `ActiveRecord` 8.1's output on the same rows. SQLite always, Postgres when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use rust_decimal::Decimal;

#[model(table_name = "xi_distinct_group_calc")]
pub struct Row {
    pub id: Id<Row>,
    pub g: i64,
    pub n: Option<i64>,
    #[column(decimal(3, 2))]
    pub small: Option<Decimal>,
}

/// `small_sum` is group 1's `SUM(DISTINCT small)`: the SQLite float sum `11.49` is cast to `decimal(3, 2)`, Postgres keeps it.
async fn run(db: &Db, create: &str, small_sum: &str) -> Result<()> {
    raw::execute("DROP TABLE IF EXISTS xi_distinct_group_calc")
        .run()
        .on(db)
        .await?;
    raw::execute(create).run().on(db).await?;
    raw::execute(
        "INSERT INTO xi_distinct_group_calc (g, n, small) VALUES (1, 2, 9.99), (1, 2, 9.99), (1, 3, 1.5), \
         (2, 4, NULL), (2, 4, 2.25), (2, 6, 2.25), (3, NULL, NULL)",
    )
    .run().on(db)
    .await?;
    let by_g = || Row::query().distinct().group(Row::g);
    let n = by_g().sum(Row::n).on(db).await?;
    assert_eq!([n[&1], n[&2], n[&3]], [Some(5), Some(10), Some(0)]);
    let small = by_g().sum(Row::small).on(db).await?;
    let small_sum = Decimal::from_str_exact(small_sum).unwrap();
    assert_eq!(
        [small[&1], small[&2], small[&3]],
        [
            Some(small_sum),
            Some(Decimal::new(225, 2)),
            Some(Decimal::ZERO)
        ]
    );
    let avg = by_g().average(Row::n).on(db).await?;
    assert_eq!([avg[&1], avg[&2], avg[&3]], [Some(2.5), Some(5.0), None]);
    let avg = by_g().average(Row::small).on(db).await?;
    assert_eq!([avg[&1], avg[&2], avg[&3]], [Some(5.745), Some(2.25), None]);
    // Without `distinct` every row counts.
    let n = Row::query().group(Row::g).sum(Row::n).on(db).await?;
    assert_eq!([n[&1], n[&2], n[&3]], [Some(7), Some(14), Some(0)]);
    raw::execute("DROP TABLE xi_distinct_group_calc")
        .run()
        .on(db)
        .await?;
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    let create = "CREATE TABLE xi_distinct_group_calc (id INTEGER PRIMARY KEY AUTOINCREMENT, g INTEGER NOT NULL, n INTEGER, small DECIMAL(3,2))";
    run(&db, create, "11.5").await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    let create = "CREATE TABLE xi_distinct_group_calc (id bigserial PRIMARY KEY, g bigint NOT NULL, n bigint, small numeric(3,2))";
    run(&db, create, "11.49").await
}
