//! Unit EA (D710): the `#[cte]` marker. A struct is a common table: keyless, read-only, built
//! with `from(select)` / `recursive(base, step)`. SQLite always; Postgres when `ORM_PG_URL` is set.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::expr::Window;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::{row_number, select, val};
use loco_orm::Dialect;

#[model(table_name = "ea_cte_posts")]
pub struct CtePost {
    pub id: Id<CtePost>,
    pub author: i64,
    pub views: i64,
}

#[cte]
pub struct Ranked {
    pub post_id: Id<CtePost>,
    pub author: i64,
    pub rank: i64,
}

#[cte(name = "series_cte")]
pub struct Series {
    pub n: i64,
}

fn ranked() -> Query<Ranked> {
    Ranked::from(
        CtePost::query().select((
            CtePost::id,
            CtePost::author,
            row_number().over(
                Window::new()
                    .partition_by(CtePost::author)
                    .order(CtePost::views.desc()),
            ),
        )),
    )
}

fn series(to: i64) -> Query<Series> {
    Series::recursive(select(val(1_i64)), |s| {
        s.filter(Series::n.lt(to)).select(Series::n + 1_i64)
    })
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE ea_cte_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, author INTEGER NOT NULL, views INTEGER NOT NULL)",
];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS ea_cte_posts",
    "CREATE TABLE ea_cte_posts (id bigserial PRIMARY KEY, author bigint NOT NULL, views bigint NOT NULL)",
];

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for sql in [
        "INSERT INTO ea_cte_posts (author, views) VALUES (1, 5)",
        "INSERT INTO ea_cte_posts (author, views) VALUES (1, 9)",
        "INSERT INTO ea_cte_posts (author, views) VALUES (2, 7)",
        "INSERT INTO ea_cte_posts (author, views) VALUES (2, 1)",
    ] {
        raw::execute(sql).run().on(db).await?;
    }
    // The top post of each author, read through the common table.
    let top: Vec<Ranked> = ranked()
        .filter(Ranked::rank.eq(1))
        .order(Ranked::author)
        .all()
        .on(db)
        .await?;
    assert_eq!(top.len(), 2);
    assert_eq!((top[0].author, top[0].rank), (1, 1));
    assert_eq!((top[1].author, top[1].rank), (2, 1));
    let best: Vec<i64> = ranked()
        .filter(Ranked::rank.eq(1))
        .order(Ranked::author)
        .select(Ranked::post_id)
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|id: Id<CtePost>| id.into_inner())
        .collect();
    assert_eq!(best, vec![2, 3]);
    // A recursive table.
    let ns: Vec<i64> = series(4)
        .order(Series::n)
        .select(Series::n)
        .all()
        .on(db)
        .await?;
    assert_eq!(ns, vec![1, 2, 3, 4]);
    Ok(())
}

#[test]
fn renders_with_clause_under_its_name() {
    let sql = ranked().to_sql(Dialect::Sqlite).unwrap();
    assert!(sql.starts_with("WITH \"ranked\""), "{sql}");
    let sql = series(3).to_sql(Dialect::Postgres).unwrap();
    assert!(sql.starts_with("WITH RECURSIVE \"series_cte\""), "{sql}");
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("ea_cte_marker: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE ea_cte_posts")
        .run()
        .on(&db)
        .await?;
    Ok(())
}
