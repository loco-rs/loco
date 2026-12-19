//! KPI 12 (D1706): `page.distinct_on` (PostgreSQL; `Unsupported` on SQLite) in the pool,
//! transaction, savepoint and pool-size-1 contexts, with a join-free typed query.
#![allow(clippy::unwrap_used, clippy::panic)]

use super::scratch;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

#[model(table_name = "kdo_posts")]
pub struct DoPost {
    pub id: Id<DoPost>,
    pub author: i32,
    pub score: i32,
}

async fn battery(ex: &impl Writes<DoPost>) -> Result<()> {
    for (a, s) in [(1, 5), (1, 9), (2, 3), (2, 1), (3, 7)] {
        DoPost::new()
            .set(DoPost::author, a)
            .set(DoPost::score, s)
            .create()
            .on(ex)
            .await?;
    }
    let rows = DoPost::query()
        .distinct_on(DoPost::author)
        .all()
        .on(ex)
        .await?;
    assert_eq!(rows.iter().map(|r| r.author).collect::<Vec<_>>(), [1, 2, 3]);
    let best = DoPost::query()
        .distinct_on(DoPost::author)
        .order(DoPost::score.desc())
        .all()
        .on(ex)
        .await?;
    assert_eq!(best.iter().map(|r| r.score).collect::<Vec<_>>(), [9, 3, 7]);
    let filtered = DoPost::filter(DoPost::score.gt(2))
        .distinct_on(DoPost::author)
        .order(DoPost::score.asc())
        .all()
        .on(ex)
        .await?;
    assert_eq!(
        filtered.iter().map(|r| r.score).collect::<Vec<_>>(),
        [5, 3, 7]
    );
    Ok(())
}

async fn unsupported(ex: &impl Writes<DoPost>) {
    let err = DoPost::query()
        .distinct_on(DoPost::author)
        .all()
        .on(ex)
        .await
        .unwrap_err();
    assert!(
        matches!(err, loco_orm::error::Error::Unsupported { .. }),
        "{err:?}"
    );
}

async fn each_db(
    name: &str,
    opts: impl Fn(ConnectOptions) -> ConnectOptions,
) -> scratch::Held<Vec<(&'static str, Db)>> {
    let mut out = Vec::new();
    let dir = scratch::path(format!("kpi12do_{name}_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&dir);
    let url = format!("sqlite://{}?mode=rwc", dir.display());
    let db = Db::connect_with(opts(ConnectOptions::new(&url)))
        .await
        .unwrap();
    raw::execute(
        "CREATE TABLE kdo_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, author INTEGER NOT NULL, \
         score INTEGER NOT NULL)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    out.push(("sqlite", db));
    if let Ok(pg_url) = crate::common::pg_server_url() {
        let admin = Db::connect(&pg_url).await.unwrap();
        let schema = format!("kdo_{name}");
        for sql in [
            format!("DROP SCHEMA IF EXISTS {schema} CASCADE"),
            format!("CREATE SCHEMA {schema}"),
        ] {
            raw::execute(&sql).run().on(&admin).await.unwrap();
        }
        let db = Db::connect_with(opts(
            ConnectOptions::new(&pg_url)
                .session_variable("search_path", loco_orm::SessionValue::Text(schema)),
        ))
        .await
        .unwrap();
        raw::execute(
            "CREATE TABLE kdo_posts (id bigserial PRIMARY KEY, author integer NOT NULL, \
             score integer NOT NULL)",
        )
        .run()
        .on(&db)
        .await
        .unwrap();
        out.push(("postgres", db));
    }
    scratch::Held::new(out, [dir])
}

#[tokio::test]
async fn do_pool() {
    for (d, db) in each_db("pool", |o| o).await {
        if d == "postgres" {
            battery(&db).await.unwrap();
        } else {
            unsupported(&db).await;
        }
    }
}
#[tokio::test]
async fn do_tx() {
    for (d, db) in each_db("tx", |o| o).await {
        if d == "postgres" {
            db.transaction(async |t| -> Result<()> { battery(t).await })
                .await
                .unwrap();
        } else {
            db.transaction(async |t| -> Result<()> {
                unsupported(t).await;
                Ok(())
            })
            .await
            .unwrap();
        }
    }
}
#[tokio::test]
async fn do_savepoint_d1() {
    for (d, db) in each_db("sp", |o| o).await {
        if d == "postgres" {
            db.transaction(async |t| -> Result<()> {
                t.transaction(async |s| -> Result<()> { battery(s).await })
                    .await
            })
            .await
            .unwrap();
        }
    }
}
#[tokio::test]
async fn do_pool_size_1() {
    for (d, db) in each_db("p1", |o| o.max_connections(1)).await {
        if d == "postgres" {
            battery(&db).await.unwrap();
        }
    }
}
