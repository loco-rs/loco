//! KPI 12 (D931): the filter, order and page features executed under the contexts of the
//! maturity space. One read battery (comparison, set, null, pattern and boolean filters,
//! ordering with null placement and reversal, limit, offset, `paginate` and `distinct`)
//! runs on the pool, in a transaction, at savepoint depths 1, 2 and 5, on a one-connection
//! pool, on a current-thread runtime, through a reader, in-memory and WAL SQLite and a
//! non-default PostgreSQL schema, on both dialects (PostgreSQL when `ORM_PG_URL` is set).

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;
use super::scratch;

use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

#[model(table_name = "kq_rows")]
pub struct Row {
    pub id: Id<Row>,
    pub name: String,
    pub qty: i32,
    pub note: Option<String>,
}

const SQLITE_DDL: &str = "CREATE TABLE kq_rows (id INTEGER PRIMARY KEY AUTOINCREMENT, \
    name TEXT NOT NULL, qty INTEGER NOT NULL, note TEXT)";
const PG_DDL: &str = "CREATE TABLE kq_rows (id bigserial PRIMARY KEY, \
    name text NOT NULL, qty integer NOT NULL, note text)";

async fn seed(db: &Db) {
    for (name, qty, note) in [
        ("alpha", 1, Some("x")),
        ("Bravo", 2, None),
        ("charlie", 3, Some("y")),
        ("delta", 4, None),
        ("echo", 5, Some("z")),
        ("echo", 5, None),
    ] {
        let mut r = Row::new().set(Row::name, name).set(Row::qty, qty);
        if let Some(n) = note {
            r = r.set(Row::note, n);
        }
        r.create().on(db).await.unwrap();
    }
}

async fn names(q: Query<Row, Row>, ex: &impl Executor) -> Result<Vec<String>> {
    Ok(q.order(Row::id)
        .all()
        .on(ex)
        .await?
        .into_iter()
        .map(|r| r.name)
        .collect())
}

/// Every filter, order and page operation once, on one executor over the seeded rows.
async fn battery(ex: &impl Executor) -> Result<()> {
    // filter.eq, ne, gt, gte, lt, lte, between
    assert_eq!(names(Row::filter(Row::qty.eq(2)), ex).await?, ["Bravo"]);
    assert_eq!(Row::filter(Row::qty.ne(5)).count().on(ex).await?, 4);
    assert_eq!(Row::filter(Row::qty.gt(3)).count().on(ex).await?, 3);
    assert_eq!(Row::filter(Row::qty.ge(3)).count().on(ex).await?, 4);
    assert_eq!(Row::filter(Row::qty.lt(3)).count().on(ex).await?, 2);
    assert_eq!(Row::filter(Row::qty.le(3)).count().on(ex).await?, 3);
    assert_eq!(
        names(Row::filter(Row::qty.between(2, 4)), ex).await?,
        ["Bravo", "charlie", "delta"]
    );
    // filter.in, not_in (and the empty lists)
    assert_eq!(
        names(Row::filter(Row::qty.in_list([1, 3])), ex).await?,
        ["alpha", "charlie"]
    );
    assert_eq!(
        Row::filter(Row::qty.not_in_list([1, 3]))
            .count()
            .on(ex)
            .await?,
        4
    );
    assert_eq!(
        Row::filter(Row::qty.in_list(Vec::<i32>::new()))
            .count()
            .on(ex)
            .await?,
        0
    );
    assert_eq!(
        Row::filter(Row::qty.not_in_list(Vec::<i32>::new()))
            .count()
            .on(ex)
            .await?,
        6
    );
    // filter.is_null, is_not_null
    assert_eq!(Row::filter(Row::note.is_null()).count().on(ex).await?, 3);
    assert_eq!(
        Row::filter(Row::note.is_not_null()).count().on(ex).await?,
        3
    );
    // a comparison never matches NULL
    assert_eq!(Row::filter(Row::note.ne("x")).count().on(ex).await?, 2);
    // filter.like, not_like, ilike, starts_with, ends_with, contains
    assert_eq!(Row::filter(Row::name.like("%a")).count().on(ex).await?, 2);
    assert_eq!(
        Row::filter(Row::name.not_like("%a")).count().on(ex).await?,
        4
    );
    assert_eq!(
        Row::filter(Row::name.ilike("BRAVO")).count().on(ex).await?,
        1
    );
    assert_eq!(
        names(Row::filter(Row::name.starts_with("ch")), ex).await?,
        ["charlie"]
    );
    assert_eq!(
        Row::filter(Row::name.ends_with("o")).count().on(ex).await?,
        3
    );
    assert_eq!(
        Row::filter(Row::name.contains("l")).count().on(ex).await?,
        3
    );
    // a literal `%` or `_` in starts_with is not a wildcard
    assert_eq!(
        Row::filter(Row::name.starts_with("%"))
            .count()
            .on(ex)
            .await?,
        0
    );
    // filter.and, or, not
    assert_eq!(
        names(Row::filter(Row::qty.gt(1) & Row::qty.lt(4)), ex).await?,
        ["Bravo", "charlie"]
    );
    assert_eq!(
        names(Row::filter(Row::qty.eq(1) | Row::qty.eq(4)), ex).await?,
        ["alpha", "delta"]
    );
    assert_eq!(Row::filter(!Row::qty.eq(5)).count().on(ex).await?, 4);
    assert_eq!(
        Row::filter(!(Row::qty.eq(5) | Row::note.is_null()))
            .count()
            .on(ex)
            .await?,
        2
    );

    // order.by (asc, desc, two keys), order.reverse, order.nulls
    let asc: Vec<i32> = Row::query()
        .order(Row::qty.asc())
        .order(Row::id.asc())
        .all()
        .on(ex)
        .await?
        .into_iter()
        .map(|r| r.qty)
        .collect();
    assert_eq!(asc, [1, 2, 3, 4, 5, 5]);
    let desc: Vec<i64> = Row::query()
        .order(Row::qty.desc())
        .order(Row::id.desc())
        .ids()
        .on(ex)
        .await?
        .into_iter()
        .map(|i| *i.get())
        .collect();
    assert_eq!(desc, [6, 5, 4, 3, 2, 1]);
    let rev: Vec<i64> = Row::query()
        .order(Row::id)
        .reverse_order()
        .ids()
        .on(ex)
        .await?
        .into_iter()
        .map(|i| *i.get())
        .collect();
    assert_eq!(rev, [6, 5, 4, 3, 2, 1]);
    let first_null = Row::query()
        .order(Row::note.asc().nulls_first())
        .order(Row::id)
        .first()
        .on(ex)
        .await?
        .unwrap();
    assert_eq!(first_null.note, None);
    let last_null = Row::query()
        .order(Row::note.asc().nulls_last())
        .order(Row::id)
        .all()
        .on(ex)
        .await?;
    assert_eq!(last_null[0].note.as_deref(), Some("x"));
    assert_eq!(last_null[5].note, None);
    let desc_nulls_last = Row::query()
        .order(Row::note.desc().nulls_last())
        .order(Row::id)
        .all()
        .on(ex)
        .await?;
    assert_eq!(desc_nulls_last[0].note.as_deref(), Some("z"));
    assert_eq!(desc_nulls_last[5].note, None);

    // page.limit, page.offset
    assert_eq!(
        names(Row::query().order(Row::id).limit(2), ex).await?,
        ["alpha", "Bravo"]
    );
    assert_eq!(
        names(Row::query().order(Row::id).limit(2).offset(4), ex).await?,
        ["echo", "echo"]
    );
    assert!(names(Row::query().order(Row::id).limit(2).offset(9), ex)
        .await?
        .is_empty());
    // page.paginate
    let page = Row::query().order(Row::id).paginate(2, 4).on(ex).await?;
    assert_eq!(
        (
            page.page,
            page.total_items,
            page.total_pages,
            page.items.len()
        ),
        (2, 6, 2, 2)
    );
    let beyond = Row::query().order(Row::id).paginate(9, 4).on(ex).await?;
    assert!(beyond.items.is_empty());
    assert_eq!(beyond.total_items, 6);
    // page.distinct
    let distinct: Vec<i32> = Row::query()
        .select(Row::qty)
        .distinct()
        .order(Row::qty)
        .all()
        .on(ex)
        .await?;
    assert_eq!(distinct, [1, 2, 3, 4, 5]);
    Ok(())
}

async fn each_db(
    name: &str,
    opts: impl Fn(ConnectOptions) -> ConnectOptions,
) -> scratch::Held<Vec<(&'static str, Db)>> {
    let mut out = Vec::new();
    let dir = scratch::path(format!("kpi12q_{name}_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&dir);
    let url = format!("sqlite://{}?mode=rwc", dir.display());
    let db = Db::connect_with(opts(ConnectOptions::new(&url)))
        .await
        .unwrap();
    raw::execute(SQLITE_DDL).run().on(&db).await.unwrap();
    seed(&db).await;
    out.push(("sqlite", db));
    if let Ok(pg_url) = crate::common::pg_server_url() {
        let admin = Db::connect(&pg_url).await.unwrap();
        let schema = format!("kq_{name}");
        for sql in [
            format!("DROP SCHEMA IF EXISTS {schema} CASCADE"),
            format!("CREATE SCHEMA {schema}"),
        ] {
            raw::execute(&sql).run().on(&admin).await.unwrap();
        }
        let o = opts(
            ConnectOptions::new(&pg_url)
                .session_variable("search_path", loco_orm::SessionValue::Text(schema)),
        );
        let db = Db::connect_with(o).await.unwrap();
        raw::execute(PG_DDL).run().on(&db).await.unwrap();
        seed(&db).await;
        out.push(("postgres", db));
    }
    scratch::Held::new(out, [dir])
}

macro_rules! nest {
    ($ex:expr;) => { battery($ex).await };
    ($ex:expr; $x:ident $($rest:ident)*) => {
        $ex.transaction(async |$x| -> Result<()> { nest!($x; $($rest)*) }).await
    };
}

#[tokio::test]
async fn q_pool() {
    for (_, db) in each_db("pool", |o| o).await {
        battery(&db).await.unwrap();
    }
}
#[tokio::test]
async fn q_tx() {
    for (_, db) in each_db("tx", |o| o).await {
        nest!(&db; t).unwrap();
    }
}
#[tokio::test]
async fn q_savepoint_d1() {
    for (_, db) in each_db("sp1", |o| o).await {
        nest!(&db; t s1).unwrap();
    }
}
#[tokio::test]
async fn q_savepoint_d2() {
    for (_, db) in each_db("sp2", |o| o).await {
        nest!(&db; t s1 s2).unwrap();
    }
}
#[tokio::test]
async fn q_savepoint_d5() {
    for (_, db) in each_db("sp5", |o| o).await {
        nest!(&db; t s1 s2 s3 s4 s5).unwrap();
    }
}
#[tokio::test]
async fn q_pool_size_1() {
    for (_, db) in each_db("p1", |o| o.max_connections(1)).await {
        battery(&db).await.unwrap();
        nest!(&db; t s1).unwrap();
    }
}
#[tokio::test(flavor = "current_thread")]
async fn q_rt_current_thread() {
    for (_, db) in each_db("rtc", |o| o).await {
        battery(&db).await.unwrap();
        nest!(&db; t s1).unwrap();
    }
}
#[tokio::test]
async fn q_replica() {
    for (_, db) in each_db("rep", |o| o).await {
        battery(&db.replica()).await.unwrap();
    }
}
#[tokio::test]
async fn q_sqlite_wal() {
    for (d, db) in each_db("wal", |o| o).await {
        if d != "sqlite" {
            continue;
        }
        let (mode,) = raw::query::<(String,)>("PRAGMA journal_mode = WAL")
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(mode, "wal");
        battery(&db).await.unwrap();
        nest!(&db; t s1).unwrap();
    }
}
#[tokio::test]
async fn q_sqlite_memory() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute(SQLITE_DDL).run().on(&db).await.unwrap();
    seed(&db).await;
    battery(&db).await.unwrap();
    nest!(&db; t s1).unwrap();
}
#[tokio::test]
async fn q_pg_schema() {
    let Some(db) = common::pg("kq_schema").await else {
        return;
    };
    raw::execute(PG_DDL).run().on(&db).await.unwrap();
    seed(&db).await;
    battery(&db).await.unwrap();
}
