//! KPI 12 aggregate cells (D926): `agg.count_distinct`, `sum`, `avg`, `min`, `max`, `group`
//! and `having`, run over the pool, a transaction, savepoints, a pool of one connection and a
//! current-thread runtime. Rows are scoped by `owner`, so the batteries do not interfere.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::{raw, ConnectOptions};

#[model(table_name = "ka_sales")]
pub struct Sale {
    pub id: Id<Sale>,
    pub owner: String,
    pub region: String,
    pub qty: i32,
}

fn ddl(sqlite: bool) -> Vec<String> {
    let pk = if sqlite {
        "INTEGER PRIMARY KEY AUTOINCREMENT"
    } else {
        "bigserial PRIMARY KEY"
    };
    vec![format!(
        "CREATE TABLE ka_sales (id {pk}, owner TEXT NOT NULL, region TEXT NOT NULL, qty INTEGER NOT NULL)"
    )]
}

async fn battery(ex: &impl Writes<Sale>, owner: &str) -> Result<()> {
    for (region, qty) in [("n", 2), ("n", 4), ("s", 4), ("s", 10), ("w", 5)] {
        Sale::new()
            .set(Sale::owner, owner)
            .set(Sale::region, region)
            .set(Sale::qty, qty)
            .create()
            .on(ex)
            .await?;
    }
    let mine = || Sale::filter(Sale::owner.eq(owner));
    // agg.count_distinct
    let regions = mine()
        .select(count_distinct(Sale::region))
        .first()
        .on(ex)
        .await?;
    assert_eq!(regions, Some(3));
    // agg.sum / agg.min / agg.max / agg.avg
    assert_eq!(mine().sum(Sale::qty).on(ex).await?, Some(25));
    assert_eq!(mine().minimum(Sale::qty).on(ex).await?, Some(2));
    assert_eq!(mine().maximum(Sale::qty).on(ex).await?, Some(10));
    assert_eq!(mine().average(Sale::qty).on(ex).await?, Some(5.0));
    // agg.group with agg.count
    let per: Vec<(String, i64)> = mine()
        .group(Sale::region)
        .select((Sale::region, count()))
        .order(Sale::region)
        .all()
        .on(ex)
        .await?;
    assert_eq!(
        per,
        [
            ("n".to_owned(), 2),
            ("s".to_owned(), 2),
            ("w".to_owned(), 1)
        ]
    );
    // agg.having
    let busy: Vec<(String, i64)> = mine()
        .group(Sale::region)
        .having(count().gt(1))
        .select((Sale::region, count()))
        .order(Sale::region)
        .all()
        .on(ex)
        .await?;
    assert_eq!(busy.len(), 2);
    // an aggregate over no rows
    let none = || Sale::filter(Sale::owner.eq("nobody"));
    assert_eq!(none().sum(Sale::qty).on(ex).await?, Some(0));
    assert_eq!(none().count().on(ex).await?, 0);
    mine().delete_all().on(ex).await?;
    Ok(())
}

async fn each_db(
    name: &str,
    opts: impl Fn(ConnectOptions) -> ConnectOptions,
) -> scratch::Held<Vec<(&'static str, Db)>> {
    let mut out = Vec::new();
    let dir = scratch::path(format!("kpi12a_{name}_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&dir);
    let url = format!("sqlite://{}?mode=rwc", dir.display());
    let db = Db::connect_with(opts(ConnectOptions::new(&url)))
        .await
        .unwrap();
    for s in ddl(true) {
        raw::execute(&s).run().on(&db).await.unwrap();
    }
    out.push(("sqlite", db));
    if let Ok(pg_url) = crate::common::pg_server_url() {
        let admin = Db::connect(&pg_url).await.unwrap();
        let schema = format!("ka_{name}");
        raw::execute(&format!("DROP SCHEMA IF EXISTS {schema} CASCADE"))
            .run()
            .on(&admin)
            .await
            .unwrap();
        raw::execute(&format!("CREATE SCHEMA {schema}"))
            .run()
            .on(&admin)
            .await
            .unwrap();
        let o = opts(
            ConnectOptions::new(&pg_url)
                .session_variable("search_path", loco_orm::SessionValue::Text(schema)),
        );
        let db = Db::connect_with(o).await.unwrap();
        for s in ddl(false) {
            raw::execute(&s).run().on(&db).await.unwrap();
        }
        out.push(("postgres", db));
    }
    scratch::Held::new(out, [dir])
}

macro_rules! nest {
    ($ex:expr, $owner:expr;) => { battery($ex, $owner).await };
    ($ex:expr, $owner:expr; $x:ident $($rest:ident)*) => {
        $ex.transaction(async |$x| -> Result<()> { nest!($x, $owner; $($rest)*) }).await
    };
}

#[tokio::test]
async fn agg_pool() {
    for (d, db) in each_db("pool", |o| o).await {
        battery(&db, d).await.unwrap();
    }
}

#[tokio::test]
async fn agg_tx() {
    for (d, db) in each_db("tx", |o| o).await {
        nest!(&db, d; t).unwrap();
    }
}

#[tokio::test]
async fn agg_savepoint_d1() {
    for (d, db) in each_db("sp1", |o| o).await {
        nest!(&db, d; t s1).unwrap();
    }
}

#[tokio::test]
async fn agg_savepoint_d2() {
    for (d, db) in each_db("sp2", |o| o).await {
        nest!(&db, d; t s1 s2).unwrap();
    }
}

#[tokio::test]
async fn agg_savepoint_d5() {
    for (d, db) in each_db("sp5", |o| o).await {
        nest!(&db, d; t s1 s2 s3 s4 s5).unwrap();
    }
}

#[tokio::test]
async fn agg_pool_size_1() {
    for (d, db) in each_db("p1", |o| o.max_connections(1)).await {
        battery(&db, d).await.unwrap();
        nest!(&db, d; t s1).unwrap();
    }
}

#[tokio::test(flavor = "current_thread")]
async fn agg_rt_current_thread() {
    for (d, db) in each_db("rtc", |o| o).await {
        battery(&db, d).await.unwrap();
        nest!(&db, d; t s1).unwrap();
    }
}
