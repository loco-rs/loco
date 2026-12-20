//! KPI 12 (D1700), S axis (data shape): row counts, bulk sizes, bind-limit lists, page edges,
//! key kinds, relation fan-out, trees, soft-deleted mixes, a 120-column model, schema drift and
//! DDL on a populated table. Every test runs on SQLite (a file database) and on PostgreSQL (a
//! schema per test, `kh_<name>`) when `ORM_PG_URL` is set. Raw SQL is DDL only.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::common;
use super::scratch;

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use common::{snapshot, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{DriftKind, Migrator};
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions, Dialect, SessionValue, StatementEvent};

// ---------------------------------------------------------------------------------------------
// Harness
// ---------------------------------------------------------------------------------------------

/// SQLite file database, then (with `ORM_PG_URL`) a Postgres database in schema `kh_<name>`.
/// `ddl(true)` is the SQLite script, `ddl(false)` the Postgres one.
async fn each_db(
    name: &str,
    ddl: impl Fn(bool) -> Vec<String>,
) -> scratch::Held<Vec<(&'static str, Db)>> {
    let mut out = Vec::new();
    let file = scratch::path(format!("kh_{name}_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let db = Db::connect_with(ConnectOptions::new(format!(
        "sqlite://{}?mode=rwc",
        file.display()
    )))
    .await
    .unwrap();
    for s in ddl(true) {
        raw::execute(&s).run().on(&db).await.unwrap();
    }
    out.push(("sqlite", db));
    if let Ok(url) = crate::common::pg_server_url() {
        let admin = Db::connect(&url).await.unwrap();
        let schema = format!("kh_{name}");
        for sql in [
            format!("DROP SCHEMA IF EXISTS {schema} CASCADE"),
            format!("CREATE SCHEMA {schema}"),
        ] {
            raw::execute(&sql).run().on(&admin).await.unwrap();
        }
        let db = Db::connect_with(
            ConnectOptions::new(&url).session_variable("search_path", SessionValue::Text(schema)),
        )
        .await
        .unwrap();
        for s in ddl(false) {
            raw::execute(&s).run().on(&db).await.unwrap();
        }
        out.push(("postgres", db));
    }
    scratch::Held::new(out, [file])
}

/// The bind limit of one statement (SPEC §13).
fn limit_of(db: &Db) -> usize {
    match db.dialect() {
        Dialect::Postgres => 65_535,
        _ => 32_766,
    }
}

/// The data statements a database runs from now on (no BEGIN / COMMIT).
fn sink(db: &Db) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let out = Arc::clone(&seen);
    db.on_statement(move |event: &StatementEvent<'_>| {
        if !event.is_transaction_control() {
            out.lock().unwrap().push(event.sql().to_string());
        }
    });
    seen
}

fn inserts(seen: &Arc<Mutex<Vec<String>>>) -> usize {
    seen.lock()
        .unwrap()
        .iter()
        .filter(|s| s.starts_with("INSERT"))
        .count()
}

const fn pk(sqlite: bool) -> &'static str {
    if sqlite {
        "INTEGER PRIMARY KEY AUTOINCREMENT"
    } else {
        "bigserial PRIMARY KEY"
    }
}

const fn ints(sqlite: bool) -> &'static str {
    if sqlite {
        "INTEGER"
    } else {
        "bigint"
    }
}

const fn text(sqlite: bool) -> &'static str {
    let _ = sqlite;
    if sqlite {
        "TEXT"
    } else {
        "text"
    }
}

const fn ts(sqlite: bool) -> &'static str {
    if sqlite {
        "TEXT"
    } else {
        "timestamptz"
    }
}

fn rss_kib() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|v| v.split_whitespace().next())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------------------------
// rows.*, in.over_bind_limit, page.boundaries
// ---------------------------------------------------------------------------------------------

#[model(table_name = "kh_rows")]
pub struct Row {
    pub id: Id<Row>,
    pub grp: i64,
    pub label: String,
    pub n: i32,
}

#[model(table_name = "kh_parents")]
#[has_many(kids: Kid)]
pub struct Parent {
    pub id: Id<Parent>,
    pub name: String,
}

#[model(table_name = "kh_kids")]
#[belongs_to(parent: Parent)]
pub struct Kid {
    pub id: Id<Kid>,
    pub parent_id: Id<Parent>,
    pub name: String,
}

fn rows_ddl(sqlite: bool) -> Vec<String> {
    vec![
        format!(
            "CREATE TABLE kh_rows (id {}, grp {} NOT NULL, label {} NOT NULL, n integer NOT NULL)",
            pk(sqlite),
            ints(sqlite),
            text(sqlite)
        ),
        format!(
            "CREATE TABLE kh_parents (id {}, name {} NOT NULL)",
            pk(sqlite),
            text(sqlite)
        ),
        format!(
            "CREATE TABLE kh_kids (id {}, parent_id {} NOT NULL, name {} NOT NULL)",
            pk(sqlite),
            ints(sqlite),
            text(sqlite)
        ),
    ]
}

/// `count` rows with ids 1..=count, inserted in chunks inside one transaction.
async fn seed_rows(db: &Db, count: usize) {
    db.transaction(async |t| -> Result<()> {
        let mut at = 0usize;
        while at < count {
            let to = (at + 20_000).min(count);
            Row::insert_all((at..to).map(|i| {
                Row::new()
                    .set(Row::grp, i64::try_from(i % 10).unwrap())
                    .set(Row::label, format!("r{i}"))
                    .set(Row::n, i32::try_from(i % 1000).unwrap())
            }))
            .run()
            .on(t)
            .await?;
            at = to;
        }
        Ok(())
    })
    .await
    .unwrap();
}

fn ids_of(rows: &[Row]) -> Vec<i64> {
    rows.iter().map(|r| r.id.into_inner()).collect()
}

#[tokio::test]
async fn s_rows_empty() {
    for (d, db) in each_db("rows_empty", rows_ddl).await {
        // 0 rows in the target table.
        assert_eq!(Row::query().count().on(&db).await.unwrap(), 0, "{d}");
        assert!(Row::query().all().on(&db).await.unwrap().is_empty());
        assert!(Row::query().first().on(&db).await.unwrap().is_none());
        assert!(Row::query().last().on(&db).await.unwrap().is_none());
        assert!(!Row::query().exists().on(&db).await.unwrap());
        assert_eq!(Row::query().sum(Row::n).on(&db).await.unwrap(), Some(0));
        assert_eq!(Row::query().minimum(Row::n).on(&db).await.unwrap(), None);
        assert_eq!(Row::query().maximum(Row::n).on(&db).await.unwrap(), None);
        assert_eq!(Row::query().average(Row::n).on(&db).await.unwrap(), None);
        assert!(matches!(
            Row::find(1).on(&db).await,
            Err(Error::NotFound { .. })
        ));
        let page = Row::query().paginate(1, 10).on(&db).await.unwrap();
        assert!(page.items.is_empty());
        assert_eq!((page.total_items, page.total_pages), (0, 0));
        let batches = Row::query()
            .batch_size(10)
            .find_in_batches(async |_| panic!("no batch for no rows"))
            .on(&db)
            .await
            .unwrap();
        assert_eq!(batches, 0);
        let mut stream = Row::query().stream().on(&db).await.unwrap();
        assert!(stream.next().await.unwrap().is_none());

        // 0 rows in a joined / preloaded table while the parent has rows.
        let lone = Parent::new()
            .set(Parent::name, "lone")
            .create()
            .on(&db)
            .await
            .unwrap();
        let loaded = Parent::query()
            .includes(Parent::kids)
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(loaded.len(), 1);
        assert!(loaded[0].kids().is_empty());
        assert_eq!(lone.id, loaded[0].id);
        let inner: Vec<String> = Parent::query()
            .joins(Parent::kids)
            .select(Parent::name)
            .all()
            .on(&db)
            .await
            .unwrap();
        assert!(inner.is_empty(), "inner join drops the childless parent");
        let left: Vec<(String, Option<String>)> = Parent::query()
            .left_joins(Parent::kids)
            .select((Parent::name, Kid::name))
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(left, [("lone".to_string(), None)]);
        assert_eq!(Kid::query().count().on(&db).await.unwrap(), 0);

        // 0 rows matching the filter in a non-empty table.
        seed_rows(&db, 5).await;
        let none = || Row::filter(Row::label.eq("absent"));
        assert_eq!(none().count().on(&db).await.unwrap(), 0);
        assert!(none().all().on(&db).await.unwrap().is_empty());
        assert!(!none().exists().on(&db).await.unwrap());
        assert_eq!(none().sum(Row::n).on(&db).await.unwrap(), Some(0));
        assert_eq!(Row::query().count().on(&db).await.unwrap(), 5);
    }
}

#[tokio::test]
async fn s_rows_single() {
    for (d, db) in each_db("rows_single", rows_ddl).await {
        // 1 row total.
        let only = Row::new()
            .set(Row::grp, 7)
            .set(Row::label, "only")
            .set(Row::n, 42)
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(Row::query().count().on(&db).await.unwrap(), 1, "{d}");
        assert_eq!(
            Row::query().first().on(&db).await.unwrap().unwrap().id,
            only.id
        );
        assert_eq!(
            Row::query().last().on(&db).await.unwrap().unwrap().id,
            only.id
        );
        assert_eq!(Row::query().sole().on(&db).await.unwrap().id, only.id);
        assert_eq!(Row::query().sum(Row::n).on(&db).await.unwrap(), Some(42));
        assert_eq!(
            Row::query().minimum(Row::n).on(&db).await.unwrap(),
            Some(42)
        );
        assert_eq!(
            Row::query().maximum(Row::n).on(&db).await.unwrap(),
            Some(42)
        );
        assert_eq!(
            Row::query().average(Row::n).on(&db).await.unwrap(),
            Some(42.0)
        );
        let page = Row::query().paginate(1, 10).on(&db).await.unwrap();
        assert_eq!(
            (page.items.len(), page.total_items, page.total_pages),
            (1, 1, 1)
        );
        let batches = Row::query()
            .find_in_batches(async |b| {
                assert_eq!(b.len(), 1);
                Ok(())
            })
            .on(&db)
            .await
            .unwrap();
        assert_eq!(batches, 1);

        // 1 row matching among 1,000.
        seed_rows(&db, 999).await;
        assert_eq!(Row::query().count().on(&db).await.unwrap(), 1000);
        let hit = Row::filter(Row::label.eq("only"))
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(ids_of(&hit), [only.id.into_inner()]);
        assert_eq!(
            Row::filter(Row::grp.eq(7)).count().on(&db).await.unwrap(),
            1 + 100
        );
        assert_eq!(
            Row::filter(Row::label.eq("only"))
                .sole()
                .on(&db)
                .await
                .unwrap()
                .n,
            42
        );
    }
}

/// Insert 100,000 rows, read them whole and in batches of 1,000: each row once, in key order.
#[tokio::test]
async fn s_rows_large_1e5() {
    for (d, db) in each_db("rows_1e5", rows_ddl).await {
        let started = std::time::Instant::now();
        seed_rows(&db, 100_000).await;
        eprintln!("{d}: 1e5 seeded in {:?}", started.elapsed());
        assert_eq!(Row::query().count().on(&db).await.unwrap(), 100_000);

        let all = Row::query().order(Row::id).all().on(&db).await.unwrap();
        assert_eq!(all.len(), 100_000);
        assert_eq!(all[0].label, "r0");
        assert_eq!(all[99_999].label, "r99999");
        assert!(all.windows(2).all(|w| w[0].id < w[1].id));
        assert_eq!(
            Row::query().sum(Row::n).on(&db).await.unwrap(),
            Some(all.iter().map(|r| i64::from(r.n)).sum::<i64>())
        );

        let mut seen = 0u64;
        let mut last = 0i64;
        let batches = Row::query()
            .find_in_batches(async |b| {
                assert_eq!(b.len(), 1000);
                for r in &b {
                    assert!(r.id.into_inner() > last, "key order, each row once");
                    last = r.id.into_inner();
                    seen += 1;
                }
                Ok(())
            })
            .on(&db)
            .await
            .unwrap();
        assert_eq!((batches, seen), (100, 100_000));

        let mut streamed = 0u64;
        let mut stream = Row::query().order(Row::id).stream().on(&db).await.unwrap();
        while let Some(r) = stream.next().await.unwrap() {
            streamed += 1;
            assert_eq!(r.id.into_inner(), i64::try_from(streamed).unwrap());
        }
        assert_eq!(streamed, 100_000, "{d}");
    }
}

/// 1,000,000 rows: bulk insert in chunks of 20,000 inside one transaction, then a stream and a
/// batched walk whose resident-set growth stays under 256 MiB.
#[tokio::test]
async fn s_rows_large_1e6() {
    for (d, db) in each_db("rows_1e6", rows_ddl).await {
        let started = std::time::Instant::now();
        seed_rows(&db, 1_000_000).await;
        eprintln!("{d}: 1e6 seeded in {:?}", started.elapsed());
        assert_eq!(Row::query().count().on(&db).await.unwrap(), 1_000_000);
        assert_eq!(
            Row::query().sum(Row::n).on(&db).await.unwrap(),
            Some(1000 * (0..1000i64).sum::<i64>())
        );

        let before = rss_kib();
        let mut peak = before;
        let mut streamed = 0u64;
        let mut stream = Row::query().order(Row::id).stream().on(&db).await.unwrap();
        let started = std::time::Instant::now();
        while let Some(r) = stream.next().await.unwrap() {
            streamed += 1;
            assert_eq!(r.id.into_inner(), i64::try_from(streamed).unwrap());
            if streamed.is_multiple_of(1000) {
                peak = peak.max(rss_kib());
            }
        }
        eprintln!("{d}: 1e6 streamed in {:?}", started.elapsed());
        assert_eq!(streamed, 1_000_000, "{d}");
        drop(stream);
        assert!(
            peak.saturating_sub(before) < 256 * 1024,
            "{d}: rss grew {} KiB while streaming",
            peak.saturating_sub(before)
        );

        let mut seen = 0u64;
        let batches = Row::query()
            .find_in_batches(async |b| {
                seen += u64::try_from(b.len()).unwrap();
                peak = peak.max(rss_kib());
                Ok(())
            })
            .on(&db)
            .await
            .unwrap();
        assert_eq!((batches, seen), (1000, 1_000_000), "{d}");
        assert!(peak.saturating_sub(before) < 256 * 1024, "{d}");
    }
}

#[tokio::test]
async fn s_page_boundaries() {
    for (d, db) in each_db("page", rows_ddl).await {
        seed_rows(&db, 10).await;
        let q = || Row::query().order(Row::id);
        let ids = |rows: Vec<Row>| ids_of(&rows);
        // limit 0, offset 0, offset = row count, past the end, limit past the count, size 1.
        assert!(q().limit(0).all().on(&db).await.unwrap().is_empty(), "{d}");
        assert_eq!(ids(q().offset(0).all().on(&db).await.unwrap()).len(), 10);
        assert!(q().offset(10).all().on(&db).await.unwrap().is_empty());
        assert!(q()
            .limit(3)
            .offset(10)
            .all()
            .on(&db)
            .await
            .unwrap()
            .is_empty());
        assert!(q()
            .limit(3)
            .offset(500)
            .all()
            .on(&db)
            .await
            .unwrap()
            .is_empty());
        assert_eq!(q().limit(500).all().on(&db).await.unwrap().len(), 10);
        assert_eq!(ids(q().limit(1).all().on(&db).await.unwrap()), [1]);
        assert_eq!(
            ids(q().limit(1).offset(9).all().on(&db).await.unwrap()),
            [10]
        );
        assert_eq!(
            ids(q().limit(3).offset(9).all().on(&db).await.unwrap()),
            [10]
        );
        // (No default order here: insertion order happens to equal key order.)
        assert_eq!(
            ids(Row::query().limit(3).offset(2).all().on(&db).await.unwrap()),
            [3, 4, 5]
        );

        // Pages: last page partial, last page exactly full, page 0, beyond the last.
        let p = q().paginate(4, 3).on(&db).await.unwrap();
        assert_eq!((p.items.len(), p.total_items, p.total_pages), (1, 10, 4));
        assert_eq!(ids(p.items), [10]);
        let p = q().paginate(2, 5).on(&db).await.unwrap();
        assert_eq!((p.items.len(), p.total_pages), (5, 2));
        assert_eq!(ids(p.items), [6, 7, 8, 9, 10]);
        let p = q().paginate(0, 4).on(&db).await.unwrap();
        assert_eq!((p.page, ids(p.items)), (1, vec![1, 2, 3, 4]));
        let p = q().paginate(9, 4).on(&db).await.unwrap();
        assert!(p.items.is_empty());
        assert_eq!((p.page, p.total_items, p.total_pages), (9, 10, 3));
        let p = q().paginate(1, 0).on(&db).await.unwrap();
        assert_eq!((p.page_size, ids(p.items)), (1, vec![1]));
        let p = q().paginate(1, 1).on(&db).await.unwrap();
        assert_eq!((p.items.len(), p.total_pages), (1, 10));
        let p = q().paginate(1, 100).on(&db).await.unwrap();
        assert_eq!((p.items.len(), p.total_pages), (10, 1));

        // Batches of 1, of exactly the row count and of more.
        for (size, want) in [(1u64, 10u64), (3, 4), (10, 1), (11, 1), (1000, 1)] {
            let mut got = Vec::new();
            let batches = Row::query()
                .batch_size(size)
                .find_in_batches(async |b| {
                    got.extend(ids_of(&b));
                    Ok(())
                })
                .on(&db)
                .await
                .unwrap();
            assert_eq!(batches, want, "{d}: size {size}");
            assert_eq!(got, (1..=10).collect::<Vec<i64>>());
        }
    }
}

/// Lists at and past the bind limit: the statement is chunked or written with literals; every
/// row comes back once.
#[tokio::test]
async fn s_in_over_bind_limit() {
    for (d, db) in each_db("in_limit", rows_ddl).await {
        let limit = limit_of(&db);
        seed_rows(&db, limit + 2_000).await;
        let ids = |n: usize| (1..=i64::try_from(n).unwrap()).map(Id::<Row>::new);

        // A list of exactly the limit, the limit + 1, and 100,000 values.
        for n in [limit, limit + 1] {
            let rows = Row::filter(Row::id.in_list(ids(n)))
                .order(Row::id)
                .all()
                .on(&db)
                .await
                .unwrap();
            assert_eq!(rows.len(), n, "{d}: in_list of {n}");
            let unique: HashSet<i64> = ids_of(&rows).into_iter().collect();
            assert_eq!(unique.len(), n, "each row once");
            let rest = Row::filter(Row::id.not_in_list(ids(n)))
                .count()
                .on(&db)
                .await
                .unwrap();
            assert_eq!(rest, 2_000 - 1 + i64::from(n == limit), "{d}: not_in {n}");
        }
        let rows = Row::filter(Row::id.in_list(ids(100_000)))
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(rows.len(), limit + 2_000);
        // find many over the limit: in the order given.
        let many = Row::find_many(ids(limit + 1).rev()).on(&db).await.unwrap();
        assert_eq!(many.len(), limit + 1);
        assert_eq!(many[0].id.into_inner(), i64::try_from(limit + 1).unwrap());
        assert_eq!(many[limit].id.into_inner(), 1);
        let keys = Row::query()
            .filter_keys(ids(limit + 1))
            .count()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(keys, i64::try_from(limit + 1).unwrap());
    }
}

/// A preload whose parent-key list exceeds the limit, and a composite `tuple_in` where
/// tuples x arity cross it.
#[tokio::test]
async fn s_in_over_bind_limit_preload_and_tuples() {
    for (d, db) in each_db("in_limit_rel", rel_ddl).await {
        let limit = limit_of(&db);
        let parents = limit + 1;
        db.transaction(async |t| -> Result<()> {
            let mut at = 0usize;
            while at < parents {
                let to = (at + 20_000).min(parents);
                Parent::insert_all(
                    (at..to).map(|i| Parent::new().set(Parent::name, format!("p{i}"))),
                )
                .run()
                .on(t)
                .await?;
                at = to;
            }
            let keys = Parent::query().order(Parent::id).ids().on(t).await?;
            for chunk in keys.chunks(20_000) {
                Kid::insert_all(chunk.iter().map(|k| {
                    Kid::new()
                        .set(Kid::parent_id, *k)
                        .set(Kid::name, "only child")
                }))
                .run()
                .on(t)
                .await?;
            }
            Ok(())
        })
        .await
        .unwrap();
        let loaded = Parent::query()
            .order(Parent::id)
            .includes(Parent::kids)
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(loaded.len(), parents, "{d}");
        assert!(
            loaded.iter().all(|p| p.kids().len() == 1),
            "{d}: every parent got its one kid"
        );
        assert!(
            loaded.iter().all(|p| p.kids()[0].parent_id == p.id),
            "each kid attached to its own parent"
        );

        // Composite keys: pairs x 2 binds past the limit.
        let pairs = limit / 2 + 1;
        db.transaction(async |t| -> Result<()> {
            let mut at = 0usize;
            while at < pairs {
                let to = (at + 10_000).min(pairs);
                Pair::insert_all((at..to).map(|i| {
                    Pair::new()
                        .set(Pair::left, i64::try_from(i % 7).unwrap())
                        .set(Pair::right, i64::try_from(i).unwrap())
                        .set(Pair::note, "x")
                }))
                .run()
                .on(t)
                .await?;
                at = to;
            }
            Ok(())
        })
        .await
        .unwrap();
        let wanted: Vec<(i64, i64)> = (0..pairs)
            .map(|i| (i64::try_from(i % 7).unwrap(), i64::try_from(i).unwrap()))
            .collect();
        let found = Pair::find_many(wanted.clone()).on(&db).await;
        let by_filter = Pair::query().filter_keys(wanted).count().on(&db).await;
        eprintln!(
            "{d}: composite find_many -> {:?}; filter_keys -> {:?}",
            found
                .as_ref()
                .map(Vec::len)
                .map_err(|e| e.to_string().len()),
            by_filter
        );
        // D1711: `find_many` sends a composite list in chunks under the limit. `filter_keys`
        // is one statement in the caller's query, so past the limit it is the driver's error.
        assert_eq!(found.map(|v| v.len()).unwrap(), pairs, "{d}");
        assert!(
            matches!(by_filter, Err(Error::Database(_))),
            "{d}: {by_filter:?}"
        );
    }
}

#[model(table_name = "kh_pairs", primary_key = (left, right))]
pub struct Pair {
    pub left: i64,
    pub right: i64,
    pub note: String,
}

fn rel_ddl(sqlite: bool) -> Vec<String> {
    let mut v = rows_ddl(sqlite);
    v.push(format!(
        "CREATE TABLE kh_pairs (\"left\" {i} NOT NULL, \"right\" {i} NOT NULL, note {t} NOT NULL, \
         PRIMARY KEY (\"left\", \"right\"))",
        i = ints(sqlite),
        t = text(sqlite)
    ));
    v
}

// ---------------------------------------------------------------------------------------------
// bulk.sizes, bulk.dup_in_batch
// ---------------------------------------------------------------------------------------------

#[model(table_name = "kh_bulk")]
pub struct Bulk {
    pub id: Id<Bulk>,
    pub code: String,
    pub n: i32,
}

fn bulk_ddl(sqlite: bool) -> Vec<String> {
    vec![format!(
        "CREATE TABLE kh_bulk (id {}, code {} NOT NULL UNIQUE, n integer NOT NULL)",
        pk(sqlite),
        text(sqlite)
    )]
}

macro_rules! bulk_rows {
    ($range:expr) => {
        $range
            .map(|i: usize| {
                Bulk::new()
                    .set(Bulk::code, format!("c{i}"))
                    .set(Bulk::n, i32::try_from(i).unwrap())
            })
            .collect::<Vec<_>>()
    };
}

#[tokio::test]
async fn s_bulk_sizes() {
    for (d, db) in each_db("bulk_sizes", bulk_ddl).await {
        let seen = sink(&db);
        // 0 rows: Ok(0), no statement.
        let none = bulk_rows!(0..0usize);
        assert_eq!(
            Bulk::insert_all(none).run().on(&db).await.unwrap(),
            0,
            "{d}"
        );
        assert_eq!(inserts(&seen), 0, "{d}: no statement for no rows");
        // 1 row.
        assert_eq!(
            Bulk::insert_all(bulk_rows!(0..1usize))
                .run()
                .on(&db)
                .await
                .unwrap(),
            1
        );
        assert_eq!(inserts(&seen), 1);
        Bulk::filter(Bulk::code.like("%"))
            .delete_all()
            .on(&db)
            .await
            .unwrap();

        // 3 binds per row: rows x 2 binds (code, n) at and past the limit chunk the statement.
        let per = limit_of(&db) / 2;
        for (rows, statements) in [(per, 1usize), (per + 1, 2)] {
            seen.lock().unwrap().clear();
            let n = Bulk::insert_all(bulk_rows!(0..rows))
                .run()
                .on(&db)
                .await
                .unwrap();
            assert_eq!(n, u64::try_from(rows).unwrap(), "{d}");
            assert_eq!(inserts(&seen), statements, "{d}: {rows} rows");
            assert_eq!(
                Bulk::query().count().on(&db).await.unwrap(),
                i64::try_from(rows).unwrap()
            );
            Bulk::filter(Bulk::code.like("%"))
                .delete_all()
                .on(&db)
                .await
                .unwrap();
        }

        // returning: rows come back in input order across chunks.
        let back = Bulk::insert_all(bulk_rows!(0..per + 10))
            .returning()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(back.len(), per + 10);
        assert!(back
            .iter()
            .enumerate()
            .all(|(i, b)| b.code == format!("c{i}")));
        let mut keys: Vec<i64> = back.iter().map(|b| b.id.into_inner()).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), per + 10, "{d}: distinct keys");
        Bulk::filter(Bulk::code.like("%"))
            .delete_all()
            .on(&db)
            .await
            .unwrap();

        // A failure in the last chunk rolls the earlier chunks back.
        let mut rows = bulk_rows!(0..per + 5);
        rows.push(Bulk::new().set(Bulk::code, "c3").set(Bulk::n, -1));
        let err = Bulk::insert_all(rows).run().on(&db).await.unwrap_err();
        assert!(matches!(err, Error::UniqueViolation(_)), "{d}: {err:?}");
        assert_eq!(
            Bulk::query().count().on(&db).await.unwrap(),
            0,
            "{d}: all-or-nothing"
        );
    }
}

#[tokio::test]
async fn s_bulk_dup_in_batch() {
    for (d, db) in each_db("bulk_dup", bulk_ddl).await {
        // The same unique value twice in one statement.
        let err = Bulk::insert_all([
            Bulk::new().set(Bulk::code, "x").set(Bulk::n, 1),
            Bulk::new().set(Bulk::code, "y").set(Bulk::n, 2),
            Bulk::new().set(Bulk::code, "x").set(Bulk::n, 3),
        ])
        .run()
        .on(&db)
        .await
        .unwrap_err();
        assert!(matches!(err, Error::UniqueViolation(_)), "{d}: {err:?}");
        assert_eq!(
            Bulk::query().count().on(&db).await.unwrap(),
            0,
            "{d}: nothing written"
        );

        // The twins split across two chunks: still all-or-nothing.
        let per = limit_of(&db) / 2;
        let mut rows = bulk_rows!(0..=per);
        rows.push(Bulk::new().set(Bulk::code, "c0").set(Bulk::n, -1));
        let err = Bulk::insert_all(rows).run().on(&db).await.unwrap_err();
        assert!(matches!(err, Error::UniqueViolation(_)), "{d}: {err:?}");
        assert_eq!(
            Bulk::query().count().on(&db).await.unwrap(),
            0,
            "{d}: chunks rolled back"
        );

        // on_conflict_ignore: the first twin wins and the batch goes through.
        let written = Bulk::insert_all([
            Bulk::new().set(Bulk::code, "x").set(Bulk::n, 1),
            Bulk::new().set(Bulk::code, "x").set(Bulk::n, 2),
            Bulk::new().set(Bulk::code, "z").set(Bulk::n, 3),
        ])
        .on_conflict_ignore()
        .run()
        .on(&db)
        .await
        .unwrap();
        assert_eq!(written, 2, "{d}");
        assert_eq!(
            Bulk::filter(Bulk::code.eq("x"))
                .sole()
                .on(&db)
                .await
                .unwrap()
                .n,
            1
        );

        // upsert_many with the same conflict key twice: both dialects accept it (the batch is
        // collapsed before PostgreSQL sees it) and the later row wins.
        let res = Bulk::upsert_all([
            Bulk::new().set(Bulk::code, "u").set(Bulk::n, 1),
            Bulk::new().set(Bulk::code, "u").set(Bulk::n, 2),
        ])
        .on_conflict(Bulk::code)
        .update_all_columns()
        .run()
        .on(&db)
        .await;
        eprintln!("{d}: upsert_many twin keys -> {res:?}");
        res.unwrap();
        assert_eq!(
            Bulk::filter(Bulk::code.eq("u"))
                .count()
                .on(&db)
                .await
                .unwrap(),
            1,
            "{d}"
        );
        assert_eq!(
            Bulk::filter(Bulk::code.eq("u"))
                .sole()
                .on(&db)
                .await
                .unwrap()
                .n,
            2,
            "{d}"
        );
        // Distinct keys against an existing row: updated in place.
        Bulk::upsert_all([
            Bulk::new().set(Bulk::code, "x").set(Bulk::n, 10),
            Bulk::new().set(Bulk::code, "w").set(Bulk::n, 11),
        ])
        .on_conflict(Bulk::code)
        .update_all_columns()
        .run()
        .on(&db)
        .await
        .unwrap();
        assert_eq!(
            Bulk::filter(Bulk::code.eq("x"))
                .sole()
                .on(&db)
                .await
                .unwrap()
                .n,
            10
        );
    }
}

// ---------------------------------------------------------------------------------------------
// key.*
// ---------------------------------------------------------------------------------------------

#[model(table_name = "kh_kint")]
pub struct KInt {
    pub id: Id<KInt>,
    pub v: String,
}

#[model(table_name = "kh_kstr")]
#[has_many(kids: KStrKid, foreign_key = owner_code)]
pub struct KStr {
    #[primary_key]
    pub code: String,
    pub v: String,
}

#[model(table_name = "kh_kstr_kids")]
#[belongs_to(owner: KStr, foreign_key = owner_code)]
pub struct KStrKid {
    pub id: Id<KStrKid>,
    pub owner_code: String,
}

#[model(table_name = "kh_kuuid")]
pub struct KUuid {
    #[primary_key]
    pub id: Uuid,
    pub n: i32,
}

fn uuid7(ms: u64, rand: u64) -> Uuid {
    Uuid::from_u128((u128::from(ms) << 80) | (0x7u128 << 76) | (0b10u128 << 62) | u128::from(rand))
}

fn key_ddl(sqlite: bool) -> Vec<String> {
    let uuid = if sqlite { "TEXT" } else { "uuid" };
    vec![
        format!(
            "CREATE TABLE kh_kint (id {}, v {} NOT NULL)",
            pk(sqlite),
            text(sqlite)
        ),
        format!(
            "CREATE TABLE kh_kstr (code {t} PRIMARY KEY, v {t} NOT NULL)",
            t = text(sqlite)
        ),
        format!(
            "CREATE TABLE kh_kstr_kids (id {}, owner_code {} NOT NULL)",
            pk(sqlite),
            text(sqlite)
        ),
        format!("CREATE TABLE kh_kuuid (id {uuid} PRIMARY KEY, n integer NOT NULL)"),
    ]
}

#[tokio::test]
async fn s_key_integer() {
    for (d, db) in each_db("key_int", key_ddl).await {
        // Key 0 and negative keys present, supplied explicitly.
        for k in [0i64, -5, -1, 7] {
            KInt::new()
                .set(KInt::id, Id::new(k))
                .set(KInt::v, format!("k{k}"))
                .create()
                .on(&db)
                .await
                .unwrap();
        }
        let all = KInt::query().order(KInt::id).all().on(&db).await.unwrap();
        let keys: Vec<i64> = all.iter().map(|k| k.id.into_inner()).collect();
        assert_eq!(keys, [-5, -1, 0, 7], "{d}");
        for k in &keys {
            assert_eq!(
                KInt::find(Id::new(*k)).on(&db).await.unwrap().v,
                format!("k{k}")
            );
        }
        let many = KInt::find_many(keys.iter().rev().map(|k| Id::new(*k)))
            .on(&db)
            .await
            .unwrap();
        assert_eq!(many.len(), 4);
        assert_eq!(many[0].id.into_inner(), 7);
        // Duplicate explicit key: typed violation.
        let err = KInt::new()
            .set(KInt::id, Id::new(0))
            .set(KInt::v, "again")
            .create()
            .on(&db)
            .await
            .unwrap_err();
        assert!(matches!(err, Error::UniqueViolation(_)), "{d}: {err:?}");

        // Explicit keys, then the next automatic key does not collide (the sequence is moved
        // on first; SQLite always continues from the largest key).
        KInt::filter(KInt::v.like("%"))
            .delete_all()
            .on(&db)
            .await
            .unwrap();
        for k in [10i64, 20] {
            KInt::new()
                .set(KInt::id, Id::new(k))
                .set(KInt::v, "e")
                .create()
                .on(&db)
                .await
                .unwrap();
        }
        db.reset_key_sequence::<KInt>().await.unwrap();
        let next = KInt::new()
            .set(KInt::v, "auto")
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            next.id.into_inner(),
            21,
            "{d}: next key follows the explicit ones"
        );
        let after = KInt::new()
            .set(KInt::v, "auto2")
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(after.id.into_inner(), 22, "{d}");
        // A key far past the identity, then the next automatic key.
        KInt::new()
            .set(KInt::id, Id::new(4_000_000_000_000))
            .set(KInt::v, "big")
            .create()
            .on(&db)
            .await
            .unwrap();
        db.reset_key_sequence::<KInt>().await.unwrap();
        let big = KInt::new()
            .set(KInt::v, "auto3")
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(big.id.into_inner(), 4_000_000_000_001, "{d}");
    }
}

#[tokio::test]
async fn s_key_string() {
    for (d, db) in each_db("key_str", key_ddl).await {
        let sqlite = matches!(db.dialect(), Dialect::Sqlite);
        // Quote, slash, percent, underscore, backslash, unicode, and the empty string.
        let odd = [
            "o'brien",
            "a/b",
            "50%",
            "a_b",
            "back\\slash",
            "naive-\u{e9}",
            "",
            "with space",
        ];
        for k in odd {
            KStr::new()
                .set(KStr::code, k)
                .set(KStr::v, format!("v:{k}"))
                .create()
                .on(&db)
                .await
                .unwrap();
        }
        for k in odd {
            let row = KStr::find(k.to_string()).on(&db).await.unwrap();
            assert_eq!((row.code.as_str(), row.v), (k, format!("v:{k}")), "{d}");
        }
        assert!(
            KStr::filter(KStr::code.like("50\\%"))
                .count()
                .on(&db)
                .await
                .unwrap()
                <= 1
        );
        assert!(matches!(
            KStr::find("missing".to_string()).on(&db).await,
            Err(Error::NotFound { .. })
        ));

        // Case and trailing space: both dialects compare keys byte for byte by default, so the
        // keys differing only by case or a trailing space are distinct rows.
        for k in ["Key", "key", "key ", " key"] {
            KStr::new()
                .set(KStr::code, k)
                .set(KStr::v, k)
                .create()
                .on(&db)
                .await
                .unwrap();
        }
        for k in ["Key", "key", "key ", " key"] {
            assert_eq!(KStr::find(k.to_string()).on(&db).await.unwrap().v, k, "{d}");
        }
        assert_eq!(
            KStr::filter(KStr::code.eq("key"))
                .count()
                .on(&db)
                .await
                .unwrap(),
            1
        );
        let many = KStr::find_many(["key ", "Key"].map(String::from))
            .on(&db)
            .await
            .unwrap();
        assert_eq!(many[0].code, "key ");
        assert_eq!(many[1].code, "Key");
        let err = KStr::new()
            .set(KStr::code, "key")
            .set(KStr::v, "dup")
            .create()
            .on(&db)
            .await
            .unwrap_err();
        assert!(matches!(err, Error::UniqueViolation(_)), "{d}: {err:?}");

        // Preload matching on string keys uses the database's equality.
        for (i, owner) in ["Key", "key", "key ", ""].into_iter().enumerate() {
            for _ in 0..=i {
                KStrKid::new()
                    .set(KStrKid::owner_code, owner)
                    .create()
                    .on(&db)
                    .await
                    .unwrap();
            }
        }
        let owners = KStr::filter(KStr::code.in_list(["Key", "key", "key ", ""].map(String::from)))
            .order(KStr::code)
            .includes(KStr::kids)
            .all()
            .on(&db)
            .await
            .unwrap();
        let shape: Vec<(String, usize)> = owners
            .iter()
            .map(|o| (o.code.clone(), o.kids().len()))
            .collect();
        assert_eq!(
            shape,
            [("", 4), ("Key", 1), ("key", 2), ("key ", 3)].map(|(c, n)| (c.to_string(), n)),
            "{d} (sqlite={sqlite})"
        );
        let kid = KStrKid::query()
            .includes(KStrKid::owner)
            .all()
            .on(&db)
            .await
            .unwrap();
        assert!(kid.iter().all(|k| k.owner().code == k.owner_code));
    }
}

#[tokio::test]
async fn s_key_uuid() {
    for (d, db) in each_db("key_uuid", key_ddl).await {
        let ids = [
            Uuid::nil(),
            Uuid::from_u128(u128::MAX),
            Uuid::new_v4(),
            Uuid::new_v4(),
            uuid7(1_700_000_000_000, 1),
            uuid7(1_700_000_000_001, 0),
            uuid7(1_700_000_000_000, 2),
        ];
        for (n, id) in ids.iter().enumerate() {
            KUuid::new()
                .set(KUuid::id, *id)
                .set(KUuid::n, i32::try_from(n).unwrap())
                .create()
                .on(&db)
                .await
                .unwrap();
        }
        for (n, id) in ids.iter().enumerate() {
            assert_eq!(
                KUuid::find(*id).on(&db).await.unwrap().n,
                i32::try_from(n).unwrap(),
                "{d}"
            );
        }
        let err = KUuid::new()
            .set(KUuid::id, Uuid::nil())
            .set(KUuid::n, 0)
            .create()
            .on(&db)
            .await
            .unwrap_err();
        assert!(matches!(err, Error::UniqueViolation(_)), "{d}: {err:?}");
        let many = KUuid::find_many(ids.iter().rev().copied())
            .on(&db)
            .await
            .unwrap();
        assert_eq!(many.len(), ids.len());
        assert_eq!(many[0].id, ids[ids.len() - 1]);

        // The order by a uuid key is total and the same for order_by, batches and a stream.
        let mut sorted = ids.to_vec();
        sorted.sort();
        let ordered: Vec<Uuid> = KUuid::query()
            .order(KUuid::id)
            .all()
            .on(&db)
            .await
            .unwrap()
            .iter()
            .map(|k| k.id)
            .collect();
        assert_eq!(ordered, sorted, "{d}: db order equals the byte order");
        let mut batched = Vec::new();
        KUuid::query()
            .batch_size(2)
            .find_in_batches(async |b| {
                batched.extend(b.iter().map(|k| k.id));
                Ok(())
            })
            .on(&db)
            .await
            .unwrap();
        assert_eq!(batched, sorted, "{d}: batches");
        // first, last and paginate apply the key as the default order.
        assert_eq!(
            KUuid::query().first().on(&db).await.unwrap().unwrap().id,
            sorted[0],
            "{d}"
        );
        assert_eq!(
            KUuid::query().last().on(&db).await.unwrap().unwrap().id,
            sorted[6],
            "{d}"
        );
        let page: Vec<Uuid> = KUuid::query()
            .paginate(2, 3)
            .on(&db)
            .await
            .unwrap()
            .items
            .iter()
            .map(|k| k.id)
            .collect();
        assert_eq!(page, sorted[3..6], "{d}: page 2 follows the key");
        assert_eq!(
            KUuid::filter(KUuid::id.eq(ids[2]))
                .count()
                .on(&db)
                .await
                .unwrap(),
            1
        );
    }
}

// ---------------------------------------------------------------------------------------------
// key.composite2, key.composite3, key.none
// ---------------------------------------------------------------------------------------------

/// Key `(b, a)`: the key order differs from the table's column order.
#[model(table_name = "kh_c2", primary_key = (b, a))]
#[has_many(kids: C2Kid, foreign_key = (kb, ka))]
pub struct C2 {
    pub a: i64,
    pub b: i64,
    pub v: String,
}

#[model(table_name = "kh_c2_kids")]
#[belongs_to(parent: C2, foreign_key = (kb, ka))]
pub struct C2Kid {
    pub id: Id<C2Kid>,
    pub ka: Option<i64>,
    pub kb: Option<i64>,
}

#[model(table_name = "kh_c2u", primary_key = (owner, seq))]
pub struct C2u {
    pub owner: Uuid,
    pub seq: i32,
    pub v: String,
}

#[model(table_name = "kh_c3", primary_key = (room, name, day))]
pub struct C3 {
    pub room: i32,
    pub name: String,
    pub day: Date,
    pub v: String,
}

#[model(table_name = "kh_nokey", primary_key = none)]
pub struct NoKey {
    pub grp: i64,
    pub n: i64,
}

/// A database view mapped as a read-only model.
#[model(table_name = "kh_nokey_sums", primary_key = none)]
pub struct NoKeySum {
    pub grp: i64,
    pub total: i64,
}

fn comp_ddl(sqlite: bool) -> Vec<String> {
    let (i, t, uuid, date) = if sqlite {
        ("INTEGER", "TEXT", "TEXT", "TEXT")
    } else {
        ("bigint", "text", "uuid", "date")
    };
    let i4 = if sqlite { "INTEGER" } else { "integer" };
    vec![
        format!("CREATE TABLE kh_c2 (a {i} NOT NULL, b {i} NOT NULL, v {t} NOT NULL, PRIMARY KEY (b, a))"),
        format!("CREATE TABLE kh_c2_kids (id {}, ka {i}, kb {i})", pk(sqlite)),
        format!("CREATE TABLE kh_c2u (owner {uuid} NOT NULL, seq {i4} NOT NULL, v {t} NOT NULL, PRIMARY KEY (owner, seq))"),
        format!("CREATE TABLE kh_c3 (room {i4} NOT NULL, name {t} NOT NULL, day {date} NOT NULL, v {t} NOT NULL, PRIMARY KEY (room, name, day))"),
        format!("CREATE TABLE kh_nokey (grp {i} NOT NULL, n {i} NOT NULL)"),
        "CREATE VIEW kh_nokey_sums AS SELECT grp, CAST(SUM(n) AS bigint) AS total FROM kh_nokey GROUP BY grp".to_string(),
    ]
}

#[tokio::test]
async fn s_key_composite2() {
    for (d, db) in each_db("key_c2", comp_ddl).await {
        // (i64, i64): key (b, a) against table order (a, b).
        for a in 1..=3i64 {
            for b in 1..=3i64 {
                C2::new()
                    .set(C2::a, a)
                    .set(C2::b, b)
                    .set(C2::v, format!("{a}.{b}"))
                    .create()
                    .on(&db)
                    .await
                    .unwrap();
            }
        }
        let row = C2::find((2, 3)).on(&db).await.unwrap();
        assert_eq!(
            (row.a, row.b),
            (3, 2),
            "{d}: the tuple follows the key order (b, a)"
        );
        assert!(matches!(C2::find((3, 2)).on(&db).await, Ok(r) if (r.a, r.b) == (2, 3)));
        assert!(matches!(
            C2::find((9, 9)).on(&db).await,
            Err(Error::NotFound { .. })
        ));
        let many = C2::find_many([(3, 1), (1, 1), (3, 1), (2, 2)])
            .on(&db)
            .await
            .unwrap();
        let got: Vec<(i64, i64)> = many.iter().map(|r| (r.b, r.a)).collect();
        assert_eq!(
            got,
            [(3, 1), (1, 1), (2, 2)],
            "{d}: in the order asked, a repeated key gives its row once (Rails uniq)"
        );
        assert!(matches!(
            C2::find_many([(1, 1), (8, 8)]).on(&db).await,
            Err(Error::NotFound { .. })
        ));
        let some = C2::query()
            .filter_keys([(1, 1), (2, 3)])
            .count()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(some, 2);
        let dup = C2::new()
            .set(C2::a, 1)
            .set(C2::b, 1)
            .set(C2::v, "again")
            .create()
            .on(&db)
            .await
            .unwrap_err();
        assert!(matches!(dup, Error::UniqueViolation(_)), "{d}: {dup:?}");

        // update and delete on the pair, including a change of the key itself.
        let r = C2::find((1, 1)).on(&db).await.unwrap();
        let r = r
            .change()
            .set(C2::v, "changed")
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(C2::find((1, 1)).on(&db).await.unwrap().v, "changed");
        let r = r.change().set(C2::a, 10).update().on(&db).await.unwrap();
        assert_eq!((r.b, r.a), (1, 10));
        assert!(matches!(
            C2::find((1, 1)).on(&db).await,
            Err(Error::NotFound { .. })
        ));
        C2::find((1, 10))
            .on(&db)
            .await
            .unwrap()
            .destroy()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(C2::query().count().on(&db).await.unwrap(), 8);

        // upsert on the pair as the conflict target.
        C2::upsert_all([
            C2::new().set(C2::a, 2).set(C2::b, 2).set(C2::v, "up"),
            C2::new().set(C2::a, 7).set(C2::b, 7).set(C2::v, "new"),
        ])
        .on_conflict((C2::b, C2::a))
        .update_all_columns()
        .run()
        .on(&db)
        .await
        .unwrap();
        assert_eq!(C2::find((2, 2)).on(&db).await.unwrap().v, "up");
        assert_eq!(C2::query().count().on(&db).await.unwrap(), 9);

        // batches and keyset order agree on the pair.
        let mut walked = Vec::new();
        C2::query()
            .batch_size(4)
            .find_in_batches(async |b| {
                walked.extend(b.iter().map(|r| (r.b, r.a)));
                Ok(())
            })
            .on(&db)
            .await
            .unwrap();
        let mut sorted = walked.clone();
        sorted.sort_unstable();
        assert_eq!(
            (walked.len(), &walked),
            (9, &sorted),
            "{d}: batches follow (b, a)"
        );
        let first = C2::query().first().on(&db).await.unwrap().unwrap();
        assert_eq!((first.b, first.a), sorted[0]);

        // preload and belongs_to on the pair; one NULL component means no parent.
        C2Kid::new()
            .set(C2Kid::ka, Some(2))
            .set(C2Kid::kb, Some(3))
            .create()
            .on(&db)
            .await
            .unwrap();
        C2Kid::new()
            .set(C2Kid::ka, Some(2))
            .set(C2Kid::kb, Some(3))
            .create()
            .on(&db)
            .await
            .unwrap();
        C2Kid::new()
            .set(C2Kid::ka, Some(2))
            .set(C2Kid::kb, None)
            .create()
            .on(&db)
            .await
            .unwrap();
        C2Kid::new()
            .set(C2Kid::ka, None)
            .set(C2Kid::kb, Some(3))
            .create()
            .on(&db)
            .await
            .unwrap();
        C2Kid::new()
            .set(C2Kid::ka, Some(99))
            .set(C2Kid::kb, Some(99))
            .create()
            .on(&db)
            .await
            .unwrap();
        let parents = C2::filter(C2::a.eq(2))
            .includes(C2::kids)
            .all()
            .on(&db)
            .await
            .unwrap();
        let counts: Vec<((i64, i64), usize)> = parents
            .iter()
            .map(|p| ((p.b, p.a), p.kids().len()))
            .collect();
        assert_eq!(counts.iter().filter(|(_, n)| *n > 0).count(), 1, "{d}");
        assert!(counts.contains(&((3, 2), 2)), "{d}: {counts:?}");
        let kids = C2Kid::query()
            .order(C2Kid::id)
            .includes(C2Kid::parent)
            .all()
            .on(&db)
            .await
            .unwrap();
        let attached: Vec<bool> = kids.iter().map(|k| k.parent().is_some()).collect();
        assert_eq!(attached, [true, true, false, false, false], "{d}");

        // (uuid, i32).
        let owner = Uuid::new_v4();
        for seq in [3, 1, 2] {
            C2u::new()
                .set(C2u::owner, owner)
                .set(C2u::seq, seq)
                .set(C2u::v, format!("s{seq}"))
                .create()
                .on(&db)
                .await
                .unwrap();
        }
        assert_eq!(C2u::find((owner, 2)).on(&db).await.unwrap().v, "s2");
        let many = C2u::find_many([(owner, 3), (owner, 1)])
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            many.iter().map(|m| m.seq).collect::<Vec<_>>(),
            [3, 1],
            "{d}"
        );
        assert!(matches!(
            C2u::find((Uuid::nil(), 2)).on(&db).await,
            Err(Error::NotFound { .. })
        ));
        C2u::find((owner, 1))
            .on(&db)
            .await
            .unwrap()
            .destroy()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(C2u::query().count().on(&db).await.unwrap(), 2);
    }
}

#[tokio::test]
async fn s_key_composite3() {
    for (d, db) in each_db("key_c3", comp_ddl).await {
        let day = |m, dd| Date::from_ymd_opt(2024, m, dd).unwrap();
        for (room, name, when) in [
            (1, "ann", day(1, 5)),
            (1, "ann", day(1, 6)),
            (1, "bob", day(1, 5)),
            (2, "ann", day(1, 5)),
        ] {
            C3::new()
                .set(C3::room, room)
                .set(C3::name, name)
                .set(C3::day, when)
                .set(C3::v, format!("{room}{name}{when}"))
                .create()
                .on(&db)
                .await
                .unwrap();
        }
        let row = C3::find((1, "ann".to_string(), day(1, 6)))
            .on(&db)
            .await
            .unwrap();
        assert_eq!(row.v, "1ann2024-01-06", "{d}");
        assert!(matches!(
            C3::find((1, "ann".to_string(), day(2, 1))).on(&db).await,
            Err(Error::NotFound { .. })
        ));
        let many = C3::find_many([
            (2, "ann".to_string(), day(1, 5)),
            (1, "bob".to_string(), day(1, 5)),
        ])
        .on(&db)
        .await
        .unwrap();
        assert_eq!(
            many.iter().map(|m| m.room).collect::<Vec<_>>(),
            [2, 1],
            "{d}"
        );
        let dup = C3::new()
            .set(C3::room, 1)
            .set(C3::name, "ann")
            .set(C3::day, day(1, 5))
            .set(C3::v, "x")
            .create()
            .on(&db)
            .await
            .unwrap_err();
        assert!(matches!(dup, Error::UniqueViolation(_)), "{d}: {dup:?}");

        let moved = row
            .change()
            .set(C3::name, "zed")
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(moved.name, "zed");
        moved.destroy().on(&db).await.unwrap();
        assert_eq!(C3::query().count().on(&db).await.unwrap(), 3);
        C3::upsert_all([
            C3::new()
                .set(C3::room, 1)
                .set(C3::name, "bob")
                .set(C3::day, day(1, 5))
                .set(C3::v, "upserted"),
            C3::new()
                .set(C3::room, 3)
                .set(C3::name, "cy")
                .set(C3::day, day(1, 5))
                .set(C3::v, "fresh"),
        ])
        .on_conflict((C3::room, C3::name, C3::day))
        .update_all_columns()
        .run()
        .on(&db)
        .await
        .unwrap();
        assert_eq!(
            C3::find((1, "bob".to_string(), day(1, 5)))
                .on(&db)
                .await
                .unwrap()
                .v,
            "upserted"
        );
        let mut order = Vec::new();
        C3::query()
            .batch_size(2)
            .find_in_batches(async |b| {
                order.extend(b.iter().map(|r| (r.room, r.name.clone(), r.day)));
                Ok(())
            })
            .on(&db)
            .await
            .unwrap();
        let mut sorted = order.clone();
        sorted.sort();
        assert_eq!(order, sorted, "{d}: batches follow the 3-part key");

        // tuple lists over the bind limit (3 binds per tuple).
        let n = limit_of(&db) / 3 + 1;
        db.transaction(async |t| -> Result<()> {
            let mut at = 0usize;
            while at < n {
                let to = (at + 5_000).min(n);
                C3::insert_all((at..to).map(|i| {
                    C3::new()
                        .set(C3::room, i32::try_from(i).unwrap())
                        .set(C3::name, "w")
                        .set(C3::day, day(6, 1))
                        .set(C3::v, "w")
                }))
                .run()
                .on(t)
                .await?;
                at = to;
            }
            Ok(())
        })
        .await
        .unwrap();
        let wanted: Vec<(i32, String, Date)> = (0..n)
            .map(|i| (i32::try_from(i).unwrap(), "w".to_string(), day(6, 1)))
            .collect();
        let found = C3::find_many(wanted.clone()).on(&db).await;
        let counted = C3::query().filter_keys(wanted).count().on(&db).await;
        // D1711: `find_many` chunks the 3-part key list; `filter_keys` stays one statement.
        assert_eq!(found.map(|v| v.len()).unwrap(), n, "{d}");
        assert!(
            matches!(counted, Err(Error::Database(_))),
            "{d}: {counted:?}"
        );
    }
}

#[tokio::test]
async fn s_key_none() {
    for (d, db) in each_db("key_none", comp_ddl).await {
        // read, filter, aggregate and insert work without a key.
        NoKey::insert_all((0..30i64).map(|i| NoKey::new().set(NoKey::grp, i % 3).set(NoKey::n, i)))
            .run()
            .on(&db)
            .await
            .unwrap();
        NoKey::new()
            .set(NoKey::grp, 9)
            .set(NoKey::n, 900)
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(NoKey::query().count().on(&db).await.unwrap(), 31, "{d}");
        assert_eq!(
            NoKey::filter(NoKey::grp.eq(1))
                .count()
                .on(&db)
                .await
                .unwrap(),
            10
        );
        assert_eq!(
            NoKey::query().sum(NoKey::n).on(&db).await.unwrap(),
            Some(435 + 900)
        );
        assert_eq!(
            NoKey::query().maximum(NoKey::n).on(&db).await.unwrap(),
            Some(900)
        );
        // Order is explicit: the default order of a key-less query is none.
        let rows = NoKey::query()
            .order((NoKey::grp.desc(), NoKey::n.asc()))
            .limit(3)
            .all()
            .on(&db)
            .await
            .unwrap();
        let got: Vec<(i64, i64)> = rows.iter().map(|r| (r.grp, r.n)).collect();
        assert_eq!(got, [(9, 900), (2, 2), (2, 5)], "{d}");
        let page = NoKey::query()
            .order(NoKey::n)
            .paginate(2, 10)
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            page.items.iter().map(|r| r.n).collect::<Vec<_>>(),
            (10..20).collect::<Vec<_>>()
        );
        // find_in_batches / find / update by key need a key: they do not compile for NoKey.
        assert_eq!(
            NoKey::filter(NoKey::grp.eq(9))
                .delete_all()
                .on(&db)
                .await
                .unwrap(),
            1
        );

        // A view mapped as a read-only model.
        let sums = NoKeySum::query()
            .order(NoKeySum::grp)
            .all()
            .on(&db)
            .await
            .unwrap();
        let got: Vec<(i64, i64)> = sums.iter().map(|s| (s.grp, s.total)).collect();
        assert_eq!(got, [(0, 135), (1, 145), (2, 155)], "{d}");
        assert_eq!(
            NoKeySum::filter(NoKeySum::total.gt(140))
                .count()
                .on(&db)
                .await
                .unwrap(),
            2
        );
        assert!(
            NoKeySum::new()
                .set(NoKeySum::grp, 1)
                .set(NoKeySum::total, 1)
                .create()
                .on(&db)
                .await
                .is_err(),
            "{d}: a view is read-only"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// rel.fanout
// ---------------------------------------------------------------------------------------------

#[model(table_name = "kh_fpar")]
#[has_many(kids: FKid, foreign_key = fpar_id)]
#[has_one(lead: FKid, foreign_key = fpar_id)]
#[has_many(links: FLink, foreign_key = fpar_id)]
#[has_many(tags: FTag, through = links, source = tag)]
pub struct FPar {
    pub id: Id<FPar>,
    pub name: String,
}

#[model(table_name = "kh_fkid")]
#[belongs_to(par: FPar, foreign_key = fpar_id)]
pub struct FKid {
    pub id: Id<FKid>,
    pub fpar_id: Id<FPar>,
    pub tag: String,
}

#[model(table_name = "kh_ftag")]
pub struct FTag {
    pub id: Id<FTag>,
    pub name: String,
}

#[model(table_name = "kh_flink")]
#[belongs_to(par: FPar, foreign_key = fpar_id)]
#[belongs_to(tag: FTag, foreign_key = ftag_id)]
pub struct FLink {
    pub id: Id<FLink>,
    pub fpar_id: Id<FPar>,
    pub ftag_id: Id<FTag>,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}

fn fan_ddl(sqlite: bool) -> Vec<String> {
    let (i, t) = (ints(sqlite), text(sqlite));
    vec![
        format!("CREATE TABLE kh_fpar (id {}, name {t} NOT NULL)", pk(sqlite)),
        // No foreign key constraint: a child may name a parent that does not exist.
        format!("CREATE TABLE kh_fkid (id {}, fpar_id {i} NOT NULL, tag {t} NOT NULL)", pk(sqlite)),
        format!("CREATE TABLE kh_ftag (id {}, name {t} NOT NULL)", pk(sqlite)),
        format!(
            "CREATE TABLE kh_flink (id {}, fpar_id {i} NOT NULL, ftag_id {i} NOT NULL, deleted_at {})",
            pk(sqlite),
            ts(sqlite)
        ),
    ]
}

#[tokio::test]
async fn s_rel_fanout() {
    for (d, db) in each_db("rel_fanout", fan_ddl).await {
        // A parent with 0, 1 and 10,000 children.
        let p0 = FPar::new()
            .set(FPar::name, "p0")
            .create()
            .on(&db)
            .await
            .unwrap();
        let p1 = FPar::new()
            .set(FPar::name, "p1")
            .create()
            .on(&db)
            .await
            .unwrap();
        let pn = FPar::new()
            .set(FPar::name, "pn")
            .create()
            .on(&db)
            .await
            .unwrap();
        FKid::new()
            .set(FKid::fpar_id, p1.id)
            .set(FKid::tag, "only")
            .create()
            .on(&db)
            .await
            .unwrap();
        db.transaction(async |t| -> Result<()> {
            FKid::insert_all((0..10_000).map(|i| {
                FKid::new()
                    .set(FKid::fpar_id, pn.id)
                    .set(FKid::tag, format!("t{i:05}"))
            }))
            .run()
            .on(t)
            .await?;
            Ok(())
        })
        .await
        .unwrap();
        let seen = sink(&db);
        let pars = FPar::query()
            .order(FPar::id)
            .includes(FPar::kids.order(FKid::id))
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            seen.lock().unwrap().len(),
            2,
            "{d}: one statement per level"
        );
        assert_eq!(
            pars.iter().map(|p| p.kids().len()).collect::<Vec<_>>(),
            [0, 1, 10_000],
            "{d}"
        );
        assert_eq!(pars[2].kids()[9_999].tag, "t09999");
        assert!(pars[2].kids().iter().all(|k| k.fpar_id == pn.id));
        assert_eq!(p0.id, pars[0].id);

        // has_one over two children: the lowest key wins, no error.
        FKid::new()
            .set(FKid::fpar_id, p1.id)
            .set(FKid::tag, "second")
            .create()
            .on(&db)
            .await
            .unwrap();
        let ones = FPar::query()
            .order(FPar::id)
            .includes(FPar::lead)
            .all()
            .on(&db)
            .await
            .unwrap();
        let first = |i: usize| ones[i].lead().map(|k| k.tag.clone());
        assert_eq!(first(0), None, "{d}");
        assert_eq!(
            first(1).as_deref(),
            Some("only"),
            "{d}: which child: the first by key"
        );
        assert!(first(2).is_some());

        // A child whose parent key points at no row: no parent, no error; the others unaffected.
        let orphan = FKid::new()
            .set(FKid::fpar_id, Id::new(9_999))
            .set(FKid::tag, "orphan")
            .create()
            .on(&db)
            .await
            .unwrap();
        let kids = FKid::query()
            .filter(FKid::id.in_list([orphan.id]))
            .includes(FKid::par)
            .all()
            .on(&db)
            .await;
        // A required belongs_to with no parent row is a typed NotFound, not a panic.
        assert!(
            matches!(kids, Err(Error::NotFound { .. })),
            "{d}: {:?}",
            kids.map(|k| k.len())
        );
        let lone = FKid::query()
            .filter(FKid::id.in_list([orphan.id]))
            .sole()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(lone.tag, "orphan", "{d}: the row itself still loads");
        let joined = FKid::query()
            .joins(FKid::par)
            .count()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(joined, 10_002, "{d}: the inner join drops the orphan");

        // Duplicate rows in a link table, one soft-deleted middle row.
        let tags = [
            FTag::new()
                .set(FTag::name, "red")
                .create()
                .on(&db)
                .await
                .unwrap(),
            FTag::new()
                .set(FTag::name, "blue")
                .create()
                .on(&db)
                .await
                .unwrap(),
        ];
        for t in [&tags[0], &tags[0], &tags[1]] {
            FLink::new()
                .set(FLink::fpar_id, p1.id)
                .set(FLink::ftag_id, t.id)
                .create()
                .on(&db)
                .await
                .unwrap();
        }
        let loaded = FPar::filter(FPar::id.eq(p1.id))
            .includes(FPar::tags)
            .sole()
            .on(&db)
            .await
            .unwrap();
        let mut names: Vec<&str> = loaded.tags().iter().map(|t| t.name.as_str()).collect();
        names.sort_unstable();
        eprintln!("{d}: through over a duplicated link row: {names:?}");
        assert_eq!(
            names,
            ["blue", "red", "red"],
            "{d}: a duplicated link row repeats the tag"
        );
        let links = FLink::query().order(FLink::id).all().on(&db).await.unwrap();
        links[2].clone().destroy().on(&db).await.unwrap();
        let loaded = FPar::filter(FPar::id.eq(p1.id))
            .includes(FPar::tags)
            .sole()
            .on(&db)
            .await
            .unwrap();
        let mut names: Vec<&str> = loaded.tags().iter().map(|t| t.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(
            names,
            ["red", "red"],
            "{d}: a soft-deleted middle row drops out of the through"
        );
        let counted = FPar::filter(FPar::id.eq(p1.id))
            .joins(FPar::tags)
            .count()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(counted, 2, "{d}: and out of the join");
    }
}

/// 100,000 parents with one child each, preloaded in one query per level.
#[tokio::test]
async fn s_rel_fanout_100k_parents() {
    for (d, db) in each_db("rel_fan100k", fan_ddl).await {
        db.transaction(async |t| -> Result<()> {
            let mut at = 0usize;
            while at < 100_000 {
                let to = at + 20_000;
                FPar::insert_all((at..to).map(|i| FPar::new().set(FPar::name, format!("p{i}"))))
                    .run()
                    .on(t)
                    .await?;
                at = to;
            }
            let ids = FPar::query().order(FPar::id).ids().on(t).await?;
            for chunk in ids.chunks(20_000) {
                FKid::insert_all(
                    chunk
                        .iter()
                        .map(|id| FKid::new().set(FKid::fpar_id, *id).set(FKid::tag, "c")),
                )
                .run()
                .on(t)
                .await?;
            }
            Ok(())
        })
        .await
        .unwrap();
        let started = std::time::Instant::now();
        let seen = sink(&db);
        let pars = FPar::query()
            .includes(FPar::kids)
            .all()
            .on(&db)
            .await
            .unwrap();
        eprintln!("{d}: 1e5 parents preloaded in {:?}", started.elapsed());
        assert_eq!(pars.len(), 100_000);
        assert!(
            pars.iter()
                .all(|p| p.kids().len() == 1 && p.kids()[0].fpar_id == p.id),
            "{d}"
        );
        let statements = seen.lock().unwrap().len();
        // One read of the parents, then the child key list chunked under the bind limit.
        assert!(
            (2..=12).contains(&statements),
            "{d}: {statements} statements"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// rel.poly_unknown
// ---------------------------------------------------------------------------------------------

#[model(table_name = "kh_pa")]
pub struct PolyA {
    pub id: Id<PolyA>,
    pub name: String,
}

#[model(table_name = "kh_pc")]
pub struct PolyC {
    pub id: Id<PolyC>,
    pub name: String,
}

#[model(table_name = "kh_pb")]
pub struct PolyB {
    #[primary_key]
    pub id: Uuid,
    pub name: String,
}

#[model(table_name = "kh_pnotes")]
pub struct PolyNote {
    pub id: Id<PolyNote>,
    #[polymorphic(PolyA, PolyC, PolyB)]
    pub subject: Option<Subject>,
}

/// The same table through plain columns, to write what the closed enum cannot name.
#[model(table_name = "kh_pnotes")]
pub struct PolyRaw {
    pub id: Id<PolyRaw>,
    pub subject_type: Option<String>,
    pub subject_id: Option<i64>,
}

fn poly_ddl(sqlite: bool) -> Vec<String> {
    let (uuid, t) = if sqlite {
        ("TEXT", "TEXT")
    } else {
        ("uuid", "text")
    };
    vec![
        format!("CREATE TABLE kh_pa (id {}, name {t} NOT NULL)", pk(sqlite)),
        format!("CREATE TABLE kh_pc (id {}, name {t} NOT NULL)", pk(sqlite)),
        format!("CREATE TABLE kh_pb (id {uuid} PRIMARY KEY, name {t} NOT NULL)"),
        format!(
            "CREATE TABLE kh_pnotes (id {}, subject_type {t}, subject_id {})",
            pk(sqlite),
            ints(sqlite)
        ),
    ]
}

#[tokio::test]
async fn s_rel_poly_unknown() {
    for (d, db) in each_db("rel_poly", poly_ddl).await {
        let a = PolyA::new()
            .set(PolyA::name, "alpha")
            .create()
            .on(&db)
            .await
            .unwrap();
        let b = PolyB::new()
            .set(PolyB::id, Uuid::new_v4())
            .set(PolyB::name, "beta")
            .create()
            .on(&db)
            .await
            .unwrap();
        // Every declared target type: two integer keys, then a uuid key.
        let c = PolyC::new()
            .set(PolyC::name, "gamma")
            .create()
            .on(&db)
            .await
            .unwrap();
        PolyNote::new()
            .set(PolyNote::subject, Some(Subject::from(a.id)))
            .create()
            .on(&db)
            .await
            .unwrap();
        PolyNote::new()
            .set(PolyNote::subject, Some(Subject::from(c.id)))
            .create()
            .on(&db)
            .await
            .unwrap();
        // A uuid-keyed target: a morph key is an integer column (a known gap, D184
        // `morph-string-key`), so PostgreSQL refuses the write with a typed error; SQLite's weak
        // typing stores the text. Either way the row is removed before the integer cases.
        let uuid_note = PolyNote::new()
            .set(PolyNote::subject, Some(Subject::from(b.id)))
            .create()
            .on(&db)
            .await;
        eprintln!(
            "{d}: morph to a uuid-keyed target -> {:?}",
            uuid_note.as_ref().map(|n| n.id)
        );
        match (db.dialect(), uuid_note) {
            (Dialect::Postgres, res) => assert!(res.is_err(), "{d}: bigint column holds a uuid?"),
            (_, res) => res.unwrap().destroy().on(&db).await.unwrap(),
        }
        let notes = PolyNote::query()
            .order(PolyNote::id)
            .includes(PolyNote::subject)
            .all()
            .on(&db)
            .await
            .unwrap();
        let shown: Vec<String> = notes.iter().map(|n| format!("{:?}", n.subject())).collect();
        assert!(shown[0].contains("alpha"), "{d}: {shown:?}");
        assert!(shown[1].contains("gamma"), "{d}: {shown:?}");

        // What is stored for each, and the shapes the enum cannot name.
        let raw_rows = PolyRaw::query()
            .order(PolyRaw::id)
            .all()
            .on(&db)
            .await
            .unwrap();
        let ty_a = raw_rows[0].subject_type.clone().unwrap();
        let ty_c = raw_rows[1].subject_type.clone().unwrap();
        assert_ne!(ty_a, ty_c, "{d}");
        assert_eq!(raw_rows[0].subject_id, Some(a.id.into_inner()), "{d}");
        let bad = |ty: Option<&str>, id: Option<i64>| {
            PolyRaw::new()
                .set(PolyRaw::subject_type, ty.map(String::from))
                .set(PolyRaw::subject_id, id)
        };
        let unknown = bad(Some("Bogus"), Some(1)).create().on(&db).await.unwrap();
        let ty_no_id = bad(Some(ty_a.as_str()), None)
            .create()
            .on(&db)
            .await
            .unwrap();
        let id_no_ty = bad(None, Some(1)).create().on(&db).await.unwrap();
        let both_null = bad(None, None).create().on(&db).await.unwrap();
        let missing_target = bad(Some(ty_a.as_str()), Some(424_242))
            .create()
            .on(&db)
            .await
            .unwrap();

        // The rows that carry a valid pair still read.
        let ok = PolyNote::filter(PolyNote::id.in_list([Id::new(raw_rows[0].id.into_inner())]))
            .includes(PolyNote::subject)
            .all()
            .on(&db)
            .await
            .unwrap();
        assert!(format!("{:?}", ok[0].subject()).contains("alpha"));

        // Each odd row on its own: a typed Decode error (plain read and preload alike) for a
        // type outside the enum, a type without a key and a key without a type; NULL / NULL and
        // a pair whose target row is gone read as no subject.
        for (label, row, decodes) in [
            ("unknown", &unknown, true),
            ("type_no_id", &ty_no_id, true),
            ("id_no_type", &id_no_ty, true),
            ("both_null", &both_null, false),
            ("missing_target", &missing_target, false),
        ] {
            let one = || PolyNote::filter(PolyNote::id.in_list([Id::new(row.id.into_inner())]));
            let loaded = one().includes(PolyNote::subject).all().on(&db).await;
            let plain = one().all().on(&db).await;
            if decodes {
                assert!(
                    matches!(loaded, Err(Error::Decode { .. })),
                    "{d} {label}: {loaded:?}"
                );
                assert!(
                    matches!(plain, Err(Error::Decode { .. })),
                    "{d} {label}: {plain:?}"
                );
            } else {
                assert_eq!(loaded.unwrap().len(), 1, "{d} {label}");
                assert_eq!(plain.unwrap().len(), 1, "{d} {label}");
            }
        }
        // A query that reaches the bad rows fails whole (rows decode all or none); one that
        // filters them out is unaffected.
        let all = PolyNote::query()
            .includes(PolyNote::subject)
            .all()
            .on(&db)
            .await;
        assert!(matches!(all, Err(Error::Decode { .. })), "{d}");
        let good = PolyNote::filter(PolyNote::id.in_list([Id::new(1), Id::new(2)]))
            .includes(PolyNote::subject)
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(good.len(), 2, "{d}");
    }
}

// ---------------------------------------------------------------------------------------------
// tree.self_ref_50, tree.eager_depth
// ---------------------------------------------------------------------------------------------

#[model(table_name = "kh_tn")]
#[belongs_to(parent: Tn, foreign_key = parent_id)]
#[has_many(kids: Tn, foreign_key = parent_id)]
#[has_many(alts: Tn, foreign_key = alt_id)]
pub struct Tn {
    pub id: Id<Tn>,
    pub parent_id: Option<Id<Tn>>,
    pub alt_id: Option<Id<Tn>>,
    pub name: String,
}

/// The recursive shape: a node and its parent.
#[model(table_name = "kh_tree_cte")]
pub struct TnCte {
    #[primary_key]
    pub id: Id<Tn>,
    pub parent_id: Option<Id<Tn>>,
}

fn tree_ddl(sqlite: bool) -> Vec<String> {
    let (i, t) = (ints(sqlite), text(sqlite));
    vec![format!(
        "CREATE TABLE kh_tn (id {}, parent_id {i}, alt_id {i}, name {t} NOT NULL)",
        pk(sqlite)
    )]
}

fn names_of(rows: &[Tn]) -> Vec<String> {
    rows.iter().map(|r| r.name.clone()).collect()
}

#[tokio::test]
async fn s_tree_self_ref_50() {
    for (d, db) in each_db("tree50", tree_ddl).await {
        // A chain of depth 50: n0 <- n1 <- ... <- n49, the root has a NULL parent.
        let mut prev: Option<Id<Tn>> = None;
        for i in 0..50 {
            let n = Tn::new()
                .set(Tn::parent_id, prev)
                .set(Tn::name, format!("n{i}"))
                .create()
                .on(&db)
                .await
                .unwrap();
            prev = Some(n.id);
        }
        let root = Tn::filter(Tn::parent_id.is_null())
            .sole()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(root.name, "n0", "{d}");

        // Repeated self-preload, one level at a time, reaches depth 50 in 49 rounds.
        let mut frontier = vec![root.id];
        let mut by_preload = vec![root.name.clone()];
        let mut rounds = 0;
        loop {
            let level = Tn::filter(Tn::id.in_list(frontier.clone()))
                .includes(Tn::kids)
                .all()
                .on(&db)
                .await
                .unwrap();
            let next: Vec<Tn> = level.iter().flat_map(|n| n.kids().to_vec()).collect();
            if next.is_empty() {
                break;
            }
            rounds += 1;
            by_preload.extend(names_of(&next));
            frontier = next.iter().map(|n| n.id).collect();
        }
        assert_eq!((rounds, by_preload.len()), (49, 50), "{d}");

        // The recursive CTE gives the same set, with depths.
        let below = Query::<TnCte>::recursive_cte(
            Tn::filter(Tn::id.eq(root.id)).select((Tn::id, Tn::parent_id)),
            |t| {
                t.join_on::<Tn, _, _>(Tn::parent_id.eq(TnCte::id))
                    .select((Tn::id, Tn::parent_id))
            },
        );
        let mut by_cte: Vec<String> = Tn::query()
            .with_cte(&below)
            .filter(Tn::id.in_query(TnCte::query().select(TnCte::id)))
            .order(Tn::id)
            .select(Tn::name)
            .all()
            .on(&db)
            .await
            .unwrap();
        let mut walked = by_preload.clone();
        by_cte.sort();
        walked.sort();
        assert_eq!(
            by_cte, walked,
            "{d}: recursive CTE and repeated preload agree"
        );

        // A wide level: one node with 10,000 children, one preload, in order.
        let hub = Tn::new()
            .set(Tn::name, "hub")
            .create()
            .on(&db)
            .await
            .unwrap();
        db.transaction(async |t| -> Result<()> {
            Tn::insert_all((0..10_000).map(|i| {
                Tn::new()
                    .set(Tn::parent_id, Some(hub.id))
                    .set(Tn::name, format!("h{i:05}"))
            }))
            .run()
            .on(t)
            .await?;
            Ok(())
        })
        .await
        .unwrap();
        let hub = Tn::find(hub.id).on(&db).await.unwrap();
        let hub = Tn::filter(Tn::id.eq(hub.id))
            .includes(Tn::kids.order(Tn::id))
            .sole()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(hub.kids().len(), 10_000, "{d}");
        assert_eq!(hub.kids()[9_999].name, "h09999");
        assert!(hub.kids().iter().all(|k| k.parent_id == Some(hub.id)));

        // A row that is its own parent and a 2-cycle: the preload is bounded by the declared
        // depth and ends with a typed result; no recursion runs away.
        let selfish = Tn::new()
            .set(Tn::name, "selfish")
            .create()
            .on(&db)
            .await
            .unwrap();
        let sid = selfish.id;
        let selfish = selfish
            .change()
            .set(Tn::parent_id, Some(sid))
            .update()
            .on(&db)
            .await
            .unwrap();
        let two_a = Tn::new()
            .set(Tn::name, "two_a")
            .create()
            .on(&db)
            .await
            .unwrap();
        let two_b = Tn::new()
            .set(Tn::name, "two_b")
            .set(Tn::parent_id, Some(two_a.id))
            .create()
            .on(&db)
            .await
            .unwrap();
        let two_a_id = two_a.id;
        two_a
            .change()
            .set(Tn::parent_id, Some(two_b.id))
            .update()
            .on(&db)
            .await
            .unwrap();
        let s = Tn::filter(Tn::id.eq(selfish.id))
            .includes(Tn::parent.includes(Tn::parent.includes(Tn::parent)))
            .sole()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(s.parent().unwrap().id, selfish.id, "{d}");
        assert_eq!(
            s.parent().unwrap().parent().unwrap().parent().unwrap().id,
            selfish.id
        );
        let c = Tn::filter(Tn::id.eq(two_b.id))
            .includes(Tn::kids.includes(Tn::kids.includes(Tn::kids.includes(Tn::kids))))
            .sole()
            .on(&db)
            .await
            .unwrap();
        // two_b's kids: two_a; two_a's kids: two_b; and so on, four levels deep.
        let deep = &c.kids()[0].kids()[0].kids()[0].kids()[0];
        assert_eq!(deep.name, "two_b", "{d}");
        // A CTE over a cycle: UNION (not UNION ALL) ends the recursion.
        let cyc = Query::<TnCte>::recursive_cte_distinct(
            Tn::filter(Tn::id.eq(two_a_id)).select((Tn::id, Tn::parent_id)),
            |t| {
                t.join_on::<Tn, _, _>(Tn::parent_id.eq(TnCte::id))
                    .select((Tn::id, Tn::parent_id))
            },
        );
        let seen_ids: Vec<Id<Tn>> = Tn::query()
            .with_cte(&cyc)
            .filter(Tn::id.in_query(TnCte::query().select(TnCte::id)))
            .ids()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(seen_ids.len(), 2, "{d}: the cycle visits each node once");
    }
}

#[model(table_name = "kh_un")]
#[has_many(kids: Un, foreign_key = parent)]
pub struct Un {
    #[primary_key]
    pub id: Uuid,
    pub parent: Option<Uuid>,
    pub name: String,
}

#[model(table_name = "kh_sn")]
#[has_many(kids: Sn, foreign_key = parent)]
pub struct Sn {
    #[primary_key]
    pub code: String,
    pub parent: Option<String>,
    pub name: String,
}

fn eager_ddl(sqlite: bool) -> Vec<String> {
    let mut v = tree_ddl(sqlite);
    let (u, t) = (if sqlite { "TEXT" } else { "uuid" }, text(sqlite));
    v.push(format!(
        "CREATE TABLE kh_un (id {u} PRIMARY KEY, parent {u}, name {t} NOT NULL)"
    ));
    v.push(format!(
        "CREATE TABLE kh_sn (code {t} PRIMARY KEY, parent {t}, name {t} NOT NULL)"
    ));
    v
}

#[tokio::test]
async fn s_tree_eager_depth() {
    for (d, db) in each_db("treeeager", eager_ddl).await {
        // A chain of depth 8 under one root; nested preloads of depth 1..=6, written out.
        let mut prev: Option<Id<Tn>> = None;
        let mut head = None;
        for i in 0..8 {
            let n = Tn::new()
                .set(Tn::parent_id, prev)
                .set(Tn::name, format!("c{i}"))
                .create()
                .on(&db)
                .await
                .unwrap();
            head.get_or_insert(n.id);
            prev = Some(n.id);
        }
        let head = head.unwrap();
        let seen = sink(&db);
        macro_rules! at_depth {
            ($n:expr, $w:expr, $($walk:tt)*) => {{
                seen.lock().unwrap().clear();
                let r = Box::pin(Tn::filter(Tn::id.eq(head)).includes($w).sole().on(&db).into_future()).await.unwrap();
                assert_eq!(r$($walk)*.name, format!("c{}", $n), "{d}: depth {}", $n);
                assert_eq!(seen.lock().unwrap().len(), $n + 1, "{d}: depth {}", $n);
            }};
        }
        at_depth!(1, Tn::kids, .kids()[0]);
        at_depth!(2, Tn::kids.includes(Tn::kids), .kids()[0].kids()[0]);
        at_depth!(3, Tn::kids.includes(Tn::kids.includes(Tn::kids)), .kids()[0].kids()[0].kids()[0]);
        at_depth!(4, Tn::kids.includes(Tn::kids.includes(Tn::kids.includes(Tn::kids))), .kids()[0].kids()[0].kids()[0].kids()[0]);
        at_depth!(
            5,
            Tn::kids.includes(Tn::kids.includes(Tn::kids.includes(Tn::kids.includes(Tn::kids)))),
            .kids()[0].kids()[0].kids()[0].kids()[0].kids()[0]
        );
        at_depth!(
            6,
            Tn::kids.includes(Tn::kids.includes(Tn::kids.includes(Tn::kids.includes(Tn::kids.includes(Tn::kids))))),
            .kids()[0].kids()[0].kids()[0].kids()[0].kids()[0].kids()[0]
        );

        // A zero-row level stops the lower statements: a leaf with a 3-deep request is 2 statements
        // (the node itself, then the empty first level), not 4.
        let leaf = Tn::new()
            .set(Tn::name, "leaf")
            .create()
            .on(&db)
            .await
            .unwrap();
        seen.lock().unwrap().clear();
        let l = Tn::filter(Tn::id.eq(leaf.id))
            .includes(Tn::kids.includes(Tn::kids.includes(Tn::kids)))
            .sole()
            .on(&db)
            .await
            .unwrap();
        assert!(l.kids().is_empty(), "{d}");
        assert_eq!(
            seen.lock().unwrap().len(),
            2,
            "{d}: empty level ends the descent"
        );
    }
}

#[tokio::test]
async fn s_tree_eager_siblings() {
    for (d, db) in each_db("treesib", eager_ddl).await {
        let seen = sink(&db);
        // Two sibling relations at three levels: a full tree, 2 kids + 2 alts per node.
        let root = Tn::new().set(Tn::name, "r").create().on(&db).await.unwrap();
        let mut level = vec![root.id];
        for depth in 1..=3 {
            let mut next = Vec::new();
            for p in &level {
                for j in 0..2 {
                    let k = Tn::new()
                        .set(Tn::parent_id, Some(*p))
                        .set(Tn::name, format!("k{depth}.{j}"))
                        .create()
                        .on(&db)
                        .await
                        .unwrap();
                    let a = Tn::new()
                        .set(Tn::alt_id, Some(*p))
                        .set(Tn::name, format!("a{depth}.{j}"))
                        .create()
                        .on(&db)
                        .await
                        .unwrap();
                    next.push(k.id);
                    next.push(a.id);
                }
            }
            level = next;
        }
        seen.lock().unwrap().clear();
        let x_k = || Tn::kids.includes(Tn::kids).includes(Tn::alts);
        let x_a = || Tn::alts.includes(Tn::kids).includes(Tn::alts);
        let y_k = || Tn::kids.includes(x_k()).includes(x_a());
        let y_a = || Tn::alts.includes(x_k()).includes(x_a());
        let t = Tn::filter(Tn::id.eq(root.id))
            .includes(y_k())
            .includes(y_a())
            .sole()
            .on(&db)
            .await
            .unwrap();
        // 14 relation nodes (2 + 4 + 8) share statements per (depth, relation): the same relation
        // reached through different parents is one batched statement per depth, so the count is
        // the root select + 2 relations x 3 depths, not 15.
        assert_eq!(
            seen.lock().unwrap().len(),
            7,
            "{d}: one statement per depth and relation"
        );
        assert_eq!(t.kids().len(), 2, "{d}");
        assert_eq!(t.alts().len(), 2, "{d}");
        let leafish = &t.kids()[0].alts()[1].kids()[0];
        assert!(leafish.name.starts_with("k3."), "{d}: {}", leafish.name);
        // Each child hangs off the parent it names.
        for k in t.kids() {
            assert_eq!(k.parent_id, Some(root.id), "{d}");
            for g in k.kids() {
                assert_eq!(g.parent_id, Some(k.id), "{d}");
            }
            for g in k.alts() {
                assert_eq!(g.alt_id, Some(k.id), "{d}");
            }
        }
    }
}

#[tokio::test]
async fn s_tree_eager_key_types() {
    for (d, db) in each_db("treekeys", eager_ddl).await {
        // The same descent over uuid and string keys attaches children to the right parent.
        let ids: Vec<Uuid> = (0..3).map(|i| uuid7(1_700_000_000_000 + i, i)).collect();
        for (i, id) in ids.iter().enumerate() {
            let parent = if i == 0 { None } else { Some(ids[i - 1]) };
            Un::new()
                .set(Un::id, *id)
                .set(Un::parent, parent)
                .set(Un::name, format!("u{i}"))
                .create()
                .on(&db)
                .await
                .unwrap();
            // A second child of the root, to prove siblings stay apart.
            if i == 0 {
                Un::new()
                    .set(Un::id, Uuid::new_v4())
                    .set(Un::parent, Some(*id))
                    .set(Un::name, "sib")
                    .create()
                    .on(&db)
                    .await
                    .unwrap();
            }
        }
        let u = Un::find(ids[0]).on(&db).await.unwrap();
        let u = Un::filter(Un::id.eq(u.id))
            .includes(Un::kids.includes(Un::kids.includes(Un::kids)))
            .sole()
            .on(&db)
            .await
            .unwrap();
        let mut names: Vec<&str> = u.kids().iter().map(|k| k.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["sib", "u1"], "{d}");
        let u1 = u.kids().iter().find(|k| k.name == "u1").unwrap();
        assert_eq!(u1.kids()[0].name, "u2", "{d}");
        assert!(u1.kids()[0].kids().is_empty(), "{d}");

        for (code, parent) in [
            ("a", None),
            ("b", Some("a")),
            ("c", Some("b")),
            ("b2", Some("a")),
        ] {
            Sn::new()
                .set(Sn::code, code)
                .set(Sn::parent, parent.map(str::to_string))
                .set(Sn::name, format!("s_{code}"))
                .create()
                .on(&db)
                .await
                .unwrap();
        }
        let s = Sn::filter(Sn::code.eq("a"))
            .includes(Sn::kids.includes(Sn::kids))
            .sole()
            .on(&db)
            .await
            .unwrap();
        let mut codes: Vec<&str> = s.kids().iter().map(|k| k.code.as_str()).collect();
        codes.sort_unstable();
        assert_eq!(codes, ["b", "b2"], "{d}");
        let b = s.kids().iter().find(|k| k.code == "b").unwrap();
        assert_eq!(b.kids()[0].code, "c", "{d}");
        let b2 = s.kids().iter().find(|k| k.code == "b2").unwrap();
        assert!(b2.kids().is_empty(), "{d}");
    }
}

// ---------------------------------------------------------------------------------------------
// soft.deleted_mix
// ---------------------------------------------------------------------------------------------

#[model(table_name = "kh_sd_owners")]
#[has_many(kids: SdKid, foreign_key = owner_id)]
pub struct SdOwner {
    pub id: Id<SdOwner>,
    pub name: String,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}

#[model(table_name = "kh_sd_kids")]
#[belongs_to(owner: SdOwner, foreign_key = owner_id)]
pub struct SdKid {
    pub id: Id<SdKid>,
    pub owner_id: Id<SdOwner>,
    pub n: i32,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}

/// A unique `code` enforced by a plain unique index.
#[model(table_name = "kh_sd_full")]
pub struct SdFull {
    pub id: Id<SdFull>,
    pub code: String,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}

/// A unique `code` enforced by an index that only covers live rows.
#[model(table_name = "kh_sd_part")]
pub struct SdPart {
    pub id: Id<SdPart>,
    pub code: String,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}

fn soft_ddl(sqlite: bool) -> Vec<String> {
    let (i, t, z) = (ints(sqlite), text(sqlite), ts(sqlite));
    vec![
        format!(
            "CREATE TABLE kh_sd_owners (id {}, name {t} NOT NULL, deleted_at {z})",
            pk(sqlite)
        ),
        format!(
            "CREATE TABLE kh_sd_kids (id {}, owner_id {i} NOT NULL, n integer NOT NULL, deleted_at {z})",
            pk(sqlite)
        ),
        format!(
            "CREATE TABLE kh_sd_full (id {}, code {t} NOT NULL, deleted_at {z})",
            pk(sqlite)
        ),
        "CREATE UNIQUE INDEX kh_sd_full_code ON kh_sd_full (code)".to_string(),
        format!(
            "CREATE TABLE kh_sd_part (id {}, code {t} NOT NULL, deleted_at {z})",
            pk(sqlite)
        ),
        "CREATE UNIQUE INDEX kh_sd_part_code ON kh_sd_part (code) WHERE deleted_at IS NULL"
            .to_string(),
    ]
}

#[allow(
    clippy::cast_sign_loss,
    reason = "the test values are small and in range"
)]
#[tokio::test]
async fn s_soft_deleted_mix() {
    for (d, db) in each_db("softmix", soft_ddl).await {
        // 20 owners x 50 kids; half the kids (the even n) are soft-deleted.
        let mut owners = Vec::new();
        for i in 0..20 {
            owners.push(
                SdOwner::new()
                    .set(SdOwner::name, format!("o{i}"))
                    .create()
                    .on(&db)
                    .await
                    .unwrap(),
            );
        }
        db.transaction(async |t| -> Result<()> {
            SdKid::insert_all((0..1000).map(|n| {
                SdKid::new()
                    .set(SdKid::owner_id, owners[((n / 2) % 20) as usize].id)
                    .set(SdKid::n, n)
            }))
            .run()
            .on(t)
            .await?;
            Ok(())
        })
        .await
        .unwrap();
        let evens = SdKid::filter(SdKid::n.ge(0)).all().on(&db).await.unwrap();
        assert_eq!(evens.len(), 1000, "{d}");
        for k in evens.into_iter().filter(|k| k.n % 2 == 0) {
            k.destroy().on(&db).await.unwrap();
        }

        // Every read leaves the marked half out; the with_/only_ forms see them.
        assert_eq!(SdKid::query().count().on(&db).await.unwrap(), 500, "{d}");
        assert_eq!(
            SdKid::query().with_deleted().count().on(&db).await.unwrap(),
            1000,
            "{d}"
        );
        assert_eq!(
            SdKid::query().only_deleted().count().on(&db).await.unwrap(),
            500,
            "{d}"
        );
        assert!(
            SdKid::filter(SdKid::n.eq(3))
                .exists()
                .on(&db)
                .await
                .unwrap(),
            "{d}"
        );
        assert!(
            !SdKid::filter(SdKid::n.eq(4))
                .exists()
                .on(&db)
                .await
                .unwrap(),
            "{d}"
        );
        assert!(
            SdKid::filter(SdKid::n.eq(4))
                .with_deleted()
                .exists()
                .on(&db)
                .await
                .unwrap(),
            "{d}"
        );
        assert_eq!(
            SdKid::query().minimum(SdKid::n).on(&db).await.unwrap(),
            Some(1),
            "{d}"
        );
        assert_eq!(
            SdKid::query().maximum(SdKid::n).on(&db).await.unwrap(),
            Some(999),
            "{d}"
        );
        // 1 + 3 + ... + 999 = 500^2.
        assert_eq!(
            SdKid::query().sum(SdKid::n).on(&db).await.unwrap(),
            Some(250_000),
            "{d}"
        );
        let page = SdKid::query().paginate(1, 100).on(&db).await.unwrap();
        assert_eq!(page.total_items, 500, "{d}");
        assert!(page.items.iter().all(|k| k.n % 2 == 1), "{d}");
        assert_eq!(
            SdKid::query()
                .limit(10)
                .offset(495)
                .all()
                .on(&db)
                .await
                .unwrap()
                .len(),
            5,
            "{d}"
        );
        let mut batched = 0;
        SdKid::query()
            .batch_size(128)
            .find_in_batches(async |b| {
                assert!(b.iter().all(|k| k.n % 2 == 1));
                batched += b.len();
                Ok(())
            })
            .on(&db)
            .await
            .unwrap();
        assert_eq!(batched, 500, "{d}");
        assert_eq!(
            SdKid::query().ids().on(&db).await.unwrap().len(),
            500,
            "{d}"
        );

        // A join leaves marked rows out on both sides.
        let joined = SdKid::query()
            .joins(SdKid::owner)
            .count()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(joined, 500, "{d}");

        // A marked parent with live kids: the kids stay readable, a join through the parent
        // and a required preload no longer find it.
        let o0 = owners[0].clone();
        let live_of_o0 = SdKid::filter(SdKid::owner_id.eq(o0.id))
            .count()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(live_of_o0, 25, "{d}");
        o0.destroy().on(&db).await.unwrap();
        assert_eq!(
            SdKid::filter(SdKid::owner_id.eq(owners[0].id))
                .count()
                .on(&db)
                .await
                .unwrap(),
            25,
            "{d}: kids of a marked parent stay live"
        );
        let through = SdKid::query()
            .joins(SdKid::owner)
            .count()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            through, 475,
            "{d}: the join drops kids whose parent is marked"
        );
        let pre = SdKid::filter(SdKid::owner_id.eq(owners[0].id))
            .includes(SdKid::owner)
            .all()
            .on(&db)
            .await;
        assert!(
            matches!(pre, Err(Error::NotFound { .. })),
            "{d}: required parent marked deleted: {pre:?}"
        );
        // The parent with preloaded kids reads only live kids; a marked parent is not found.
        let o1 = SdOwner::filter(SdOwner::id.eq(owners[1].id))
            .includes(SdOwner::kids)
            .sole()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(o1.kids().len(), 25, "{d}: owner 1 keeps its 25 live kids");
        assert!(o1.kids().iter().all(|k| k.n % 2 == 1));
        assert!(SdOwner::find(owners[0].id).on(&db).await.is_err(), "{d}");
        assert_eq!(SdOwner::query().count().on(&db).await.unwrap(), 19, "{d}");
        assert_eq!(
            SdOwner::query()
                .with_deleted()
                .count()
                .on(&db)
                .await
                .unwrap(),
            20,
            "{d}"
        );

        // update_all touches the live rows and leaves the marked ones as they were.
        let touched = SdKid::query()
            .all_rows()
            .change()
            .set(SdKid::n, -1)
            .update_all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(touched, 500, "{d}: update_all counts live rows only");
        assert_eq!(
            SdKid::filter(SdKid::n.eq(-1))
                .with_deleted()
                .count()
                .on(&db)
                .await
                .unwrap(),
            500,
            "{d}"
        );
        assert_eq!(
            SdKid::query()
                .only_deleted()
                .filter(SdKid::n.eq(-1))
                .count()
                .on(&db)
                .await
                .unwrap(),
            0,
            "{d}: marked rows were not updated"
        );

        // delete_all on the soft model marks the live rows and counts only those.
        let marked = SdKid::filter(SdKid::n.eq(-1))
            .delete_all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(marked, 500, "{d}");
        assert_eq!(SdKid::query().count().on(&db).await.unwrap(), 0, "{d}");
        assert_eq!(
            SdKid::query().with_deleted().count().on(&db).await.unwrap(),
            1000,
            "{d}: rows kept"
        );
        assert_eq!(
            SdKid::query().only_deleted().count().on(&db).await.unwrap(),
            1000,
            "{d}"
        );
        // A second delete_all finds nothing live.
        assert_eq!(
            SdKid::query()
                .all_rows()
                .delete_all()
                .on(&db)
                .await
                .unwrap(),
            0,
            "{d}"
        );
    }
}

#[tokio::test]
async fn s_soft_deleted_unique_index() {
    for (d, db) in each_db("softuniq", soft_ddl).await {
        // Full unique index: a marked row still holds its value, so the same code cannot be reused.
        let a = SdFull::new()
            .set(SdFull::code, "a")
            .create()
            .on(&db)
            .await
            .unwrap();
        a.destroy().on(&db).await.unwrap();
        let again = SdFull::new().set(SdFull::code, "a").create().on(&db).await;
        assert!(
            again.as_ref().is_err_and(Error::is_unique_violation),
            "{d}: full index keeps marked rows unique: {again:?}"
        );

        // Partial index (live rows only): the code can be reused, and restoring the old row
        // then collides with the new live one.
        let p = SdPart::new()
            .set(SdPart::code, "a")
            .create()
            .on(&db)
            .await
            .unwrap();
        p.clone().destroy().on(&db).await.unwrap();
        let q = SdPart::new()
            .set(SdPart::code, "a")
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_ne!(p.id, q.id, "{d}");
        let marked = SdPart::query().only_deleted().sole().on(&db).await.unwrap();
        let restored = marked.restore().on(&db).await;
        assert!(
            restored.as_ref().is_err_and(Error::is_unique_violation),
            "{d}: restore into a taken code is a typed unique violation: {restored:?}"
        );
        // The failed restore changed nothing.
        assert_eq!(
            SdPart::query()
                .only_deleted()
                .count()
                .on(&db)
                .await
                .unwrap(),
            1,
            "{d}"
        );
        assert_eq!(SdPart::query().count().on(&db).await.unwrap(), 1, "{d}");
    }
}

// ---------------------------------------------------------------------------------------------
// wide.120cols: id + 119 columns, six types in rotation, odd columns nullable (60 of them)
// ---------------------------------------------------------------------------------------------
#[model(table_name = "kh_wide")]
pub struct Wide {
    pub id: Id<Wide>,
    pub c001: Option<i32>,
    pub c002: String,
    pub c003: Option<bool>,
    pub c004: f64,
    pub c005: Option<String>,
    pub c006: i64,
    pub c007: Option<i32>,
    pub c008: String,
    pub c009: Option<bool>,
    pub c010: f64,
    pub c011: Option<String>,
    pub c012: i64,
    pub c013: Option<i32>,
    pub c014: String,
    pub c015: Option<bool>,
    pub c016: f64,
    pub c017: Option<String>,
    pub c018: i64,
    pub c019: Option<i32>,
    pub c020: String,
    pub c021: Option<bool>,
    pub c022: f64,
    pub c023: Option<String>,
    pub c024: i64,
    pub c025: Option<i32>,
    pub c026: String,
    pub c027: Option<bool>,
    pub c028: f64,
    pub c029: Option<String>,
    pub c030: i64,
    pub c031: Option<i32>,
    pub c032: String,
    pub c033: Option<bool>,
    pub c034: f64,
    pub c035: Option<String>,
    pub c036: i64,
    pub c037: Option<i32>,
    pub c038: String,
    pub c039: Option<bool>,
    pub c040: f64,
    pub c041: Option<String>,
    pub c042: i64,
    pub c043: Option<i32>,
    pub c044: String,
    pub c045: Option<bool>,
    pub c046: f64,
    pub c047: Option<String>,
    pub c048: i64,
    pub c049: Option<i32>,
    pub c050: String,
    pub c051: Option<bool>,
    pub c052: f64,
    pub c053: Option<String>,
    pub c054: i64,
    pub c055: Option<i32>,
    pub c056: String,
    pub c057: Option<bool>,
    pub c058: f64,
    pub c059: Option<String>,
    pub c060: i64,
    pub c061: Option<i32>,
    pub c062: String,
    pub c063: Option<bool>,
    pub c064: f64,
    pub c065: Option<String>,
    pub c066: i64,
    pub c067: Option<i32>,
    pub c068: String,
    pub c069: Option<bool>,
    pub c070: f64,
    pub c071: Option<String>,
    pub c072: i64,
    pub c073: Option<i32>,
    pub c074: String,
    pub c075: Option<bool>,
    pub c076: f64,
    pub c077: Option<String>,
    pub c078: i64,
    pub c079: Option<i32>,
    pub c080: String,
    pub c081: Option<bool>,
    pub c082: f64,
    pub c083: Option<String>,
    pub c084: i64,
    pub c085: Option<i32>,
    pub c086: String,
    pub c087: Option<bool>,
    pub c088: f64,
    pub c089: Option<String>,
    pub c090: i64,
    pub c091: Option<i32>,
    pub c092: String,
    pub c093: Option<bool>,
    pub c094: f64,
    pub c095: Option<String>,
    pub c096: i64,
    pub c097: Option<i32>,
    pub c098: String,
    pub c099: Option<bool>,
    pub c100: f64,
    pub c101: Option<String>,
    pub c102: i64,
    pub c103: Option<i32>,
    pub c104: String,
    pub c105: Option<bool>,
    pub c106: f64,
    pub c107: Option<String>,
    pub c108: i64,
    pub c109: Option<i32>,
    pub c110: String,
    pub c111: Option<bool>,
    pub c112: f64,
    pub c113: Option<String>,
    pub c114: i64,
    pub c115: Option<i32>,
    pub c116: String,
    pub c117: Option<bool>,
    pub c118: f64,
    pub c119: Option<String>,
}

const fn wv_i64(seed: i64, i: i64) -> i64 {
    seed * 1000 + i
}

fn wv_i32(seed: i64, i: i64) -> i32 {
    i32::try_from((seed * 7 + i) % 1_000_000).unwrap()
}

fn wv_str(seed: i64, i: i64) -> String {
    format!("s{seed}-{i}")
}

const fn wv_bool(seed: i64, i: i64) -> bool {
    (seed + i) % 2 == 0
}

fn wv_f64(seed: i64, i: i64) -> f64 {
    f64::from(i32::try_from(seed % 1000).unwrap()) * 0.5 + f64::from(i32::try_from(i).unwrap())
}

fn wv_big(seed: i64, big: &str) -> String {
    format!("{seed}:{big}")
}

/// Whether the nullable columns of row `seed` hold a value (two rows in three do).
const fn wv_some(seed: i64) -> bool {
    seed % 3 != 0
}

#[allow(
    clippy::match_same_arms,
    reason = "the arms stay separate so each case reads on its own"
)]
fn wide_ddl(sqlite: bool) -> Vec<String> {
    let mut cols = vec![format!("id {}", pk(sqlite))];
    let mut push = |n: &str, kind: usize, null: bool| {
        let sql = match (kind, sqlite) {
            (0, true) => "INTEGER",
            (0, false) => "bigint",
            (1, _) => "integer",
            (3, true) => "INTEGER",
            (3, false) => "boolean",
            (4, true) => "REAL",
            (4, false) => "double precision",
            _ => text(sqlite),
        };
        let nn = if null { "" } else { " NOT NULL" };
        cols.push(format!("c{n} {sql}{nn}"));
    };
    for (n, kind, null) in [
        ("001", 1, true),
        ("002", 2, false),
        ("003", 3, true),
        ("004", 4, false),
        ("005", 5, true),
        ("006", 0, false),
        ("007", 1, true),
        ("008", 2, false),
        ("009", 3, true),
        ("010", 4, false),
        ("011", 5, true),
        ("012", 0, false),
        ("013", 1, true),
        ("014", 2, false),
        ("015", 3, true),
        ("016", 4, false),
        ("017", 5, true),
        ("018", 0, false),
        ("019", 1, true),
        ("020", 2, false),
        ("021", 3, true),
        ("022", 4, false),
        ("023", 5, true),
        ("024", 0, false),
        ("025", 1, true),
        ("026", 2, false),
        ("027", 3, true),
        ("028", 4, false),
        ("029", 5, true),
        ("030", 0, false),
        ("031", 1, true),
        ("032", 2, false),
        ("033", 3, true),
        ("034", 4, false),
        ("035", 5, true),
        ("036", 0, false),
        ("037", 1, true),
        ("038", 2, false),
        ("039", 3, true),
        ("040", 4, false),
        ("041", 5, true),
        ("042", 0, false),
        ("043", 1, true),
        ("044", 2, false),
        ("045", 3, true),
        ("046", 4, false),
        ("047", 5, true),
        ("048", 0, false),
        ("049", 1, true),
        ("050", 2, false),
        ("051", 3, true),
        ("052", 4, false),
        ("053", 5, true),
        ("054", 0, false),
        ("055", 1, true),
        ("056", 2, false),
        ("057", 3, true),
        ("058", 4, false),
        ("059", 5, true),
        ("060", 0, false),
        ("061", 1, true),
        ("062", 2, false),
        ("063", 3, true),
        ("064", 4, false),
        ("065", 5, true),
        ("066", 0, false),
        ("067", 1, true),
        ("068", 2, false),
        ("069", 3, true),
        ("070", 4, false),
        ("071", 5, true),
        ("072", 0, false),
        ("073", 1, true),
        ("074", 2, false),
        ("075", 3, true),
        ("076", 4, false),
        ("077", 5, true),
        ("078", 0, false),
        ("079", 1, true),
        ("080", 2, false),
        ("081", 3, true),
        ("082", 4, false),
        ("083", 5, true),
        ("084", 0, false),
        ("085", 1, true),
        ("086", 2, false),
        ("087", 3, true),
        ("088", 4, false),
        ("089", 5, true),
        ("090", 0, false),
        ("091", 1, true),
        ("092", 2, false),
        ("093", 3, true),
        ("094", 4, false),
        ("095", 5, true),
        ("096", 0, false),
        ("097", 1, true),
        ("098", 2, false),
        ("099", 3, true),
        ("100", 4, false),
        ("101", 5, true),
        ("102", 0, false),
        ("103", 1, true),
        ("104", 2, false),
        ("105", 3, true),
        ("106", 4, false),
        ("107", 5, true),
        ("108", 0, false),
        ("109", 1, true),
        ("110", 2, false),
        ("111", 3, true),
        ("112", 4, false),
        ("113", 5, true),
        ("114", 0, false),
        ("115", 1, true),
        ("116", 2, false),
        ("117", 3, true),
        ("118", 4, false),
        ("119", 5, true),
    ] {
        push(n, kind, null);
    }
    vec![format!("CREATE TABLE kh_wide ({})", cols.join(", "))]
}
/// A complete row for `seed`; `big` is the filler of the large text columns.
macro_rules! wide_row {
    ($seed:expr, $big:expr) => {{
        let (seed, big): (i64, &str) = ($seed, $big);
        Wide::new()
            .set(Wide::c001, wv_some(seed).then(|| wv_i32(seed, 1)))
            .set(Wide::c002, wv_str(seed, 2))
            .set(Wide::c003, wv_some(seed).then(|| wv_bool(seed, 3)))
            .set(Wide::c004, wv_f64(seed, 4))
            .set(Wide::c005, wv_some(seed).then(|| wv_big(seed, big)))
            .set(Wide::c006, wv_i64(seed, 6))
            .set(Wide::c007, wv_some(seed).then(|| wv_i32(seed, 7)))
            .set(Wide::c008, wv_str(seed, 8))
            .set(Wide::c009, wv_some(seed).then(|| wv_bool(seed, 9)))
            .set(Wide::c010, wv_f64(seed, 10))
            .set(Wide::c011, wv_some(seed).then(|| wv_big(seed, big)))
            .set(Wide::c012, wv_i64(seed, 12))
            .set(Wide::c013, wv_some(seed).then(|| wv_i32(seed, 13)))
            .set(Wide::c014, wv_str(seed, 14))
            .set(Wide::c015, wv_some(seed).then(|| wv_bool(seed, 15)))
            .set(Wide::c016, wv_f64(seed, 16))
            .set(Wide::c017, wv_some(seed).then(|| wv_big(seed, big)))
            .set(Wide::c018, wv_i64(seed, 18))
            .set(Wide::c019, wv_some(seed).then(|| wv_i32(seed, 19)))
            .set(Wide::c020, wv_str(seed, 20))
            .set(Wide::c021, wv_some(seed).then(|| wv_bool(seed, 21)))
            .set(Wide::c022, wv_f64(seed, 22))
            .set(Wide::c023, wv_some(seed).then(|| wv_big(seed, big)))
            .set(Wide::c024, wv_i64(seed, 24))
            .set(Wide::c025, wv_some(seed).then(|| wv_i32(seed, 25)))
            .set(Wide::c026, wv_str(seed, 26))
            .set(Wide::c027, wv_some(seed).then(|| wv_bool(seed, 27)))
            .set(Wide::c028, wv_f64(seed, 28))
            .set(Wide::c029, wv_some(seed).then(|| wv_big(seed, big)))
            .set(Wide::c030, wv_i64(seed, 30))
            .set(Wide::c031, wv_some(seed).then(|| wv_i32(seed, 31)))
            .set(Wide::c032, wv_str(seed, 32))
            .set(Wide::c033, wv_some(seed).then(|| wv_bool(seed, 33)))
            .set(Wide::c034, wv_f64(seed, 34))
            .set(Wide::c035, wv_some(seed).then(|| wv_big(seed, big)))
            .set(Wide::c036, wv_i64(seed, 36))
            .set(Wide::c037, wv_some(seed).then(|| wv_i32(seed, 37)))
            .set(Wide::c038, wv_str(seed, 38))
            .set(Wide::c039, wv_some(seed).then(|| wv_bool(seed, 39)))
            .set(Wide::c040, wv_f64(seed, 40))
            .set(Wide::c041, wv_some(seed).then(|| wv_big(seed, big)))
            .set(Wide::c042, wv_i64(seed, 42))
            .set(Wide::c043, wv_some(seed).then(|| wv_i32(seed, 43)))
            .set(Wide::c044, wv_str(seed, 44))
            .set(Wide::c045, wv_some(seed).then(|| wv_bool(seed, 45)))
            .set(Wide::c046, wv_f64(seed, 46))
            .set(Wide::c047, wv_some(seed).then(|| wv_big(seed, big)))
            .set(Wide::c048, wv_i64(seed, 48))
            .set(Wide::c049, wv_some(seed).then(|| wv_i32(seed, 49)))
            .set(Wide::c050, wv_str(seed, 50))
            .set(Wide::c051, wv_some(seed).then(|| wv_bool(seed, 51)))
            .set(Wide::c052, wv_f64(seed, 52))
            .set(Wide::c053, wv_some(seed).then(|| wv_big(seed, big)))
            .set(Wide::c054, wv_i64(seed, 54))
            .set(Wide::c055, wv_some(seed).then(|| wv_i32(seed, 55)))
            .set(Wide::c056, wv_str(seed, 56))
            .set(Wide::c057, wv_some(seed).then(|| wv_bool(seed, 57)))
            .set(Wide::c058, wv_f64(seed, 58))
            .set(Wide::c059, wv_some(seed).then(|| wv_big(seed, big)))
            .set(Wide::c060, wv_i64(seed, 60))
            .set(Wide::c061, wv_some(seed).then(|| wv_i32(seed, 61)))
            .set(Wide::c062, wv_str(seed, 62))
            .set(Wide::c063, wv_some(seed).then(|| wv_bool(seed, 63)))
            .set(Wide::c064, wv_f64(seed, 64))
            .set(Wide::c065, wv_some(seed).then(|| wv_big(seed, big)))
            .set(Wide::c066, wv_i64(seed, 66))
            .set(Wide::c067, wv_some(seed).then(|| wv_i32(seed, 67)))
            .set(Wide::c068, wv_str(seed, 68))
            .set(Wide::c069, wv_some(seed).then(|| wv_bool(seed, 69)))
            .set(Wide::c070, wv_f64(seed, 70))
            .set(Wide::c071, wv_some(seed).then(|| wv_big(seed, big)))
            .set(Wide::c072, wv_i64(seed, 72))
            .set(Wide::c073, wv_some(seed).then(|| wv_i32(seed, 73)))
            .set(Wide::c074, wv_str(seed, 74))
            .set(Wide::c075, wv_some(seed).then(|| wv_bool(seed, 75)))
            .set(Wide::c076, wv_f64(seed, 76))
            .set(Wide::c077, wv_some(seed).then(|| wv_big(seed, big)))
            .set(Wide::c078, wv_i64(seed, 78))
            .set(Wide::c079, wv_some(seed).then(|| wv_i32(seed, 79)))
            .set(Wide::c080, wv_str(seed, 80))
            .set(Wide::c081, wv_some(seed).then(|| wv_bool(seed, 81)))
            .set(Wide::c082, wv_f64(seed, 82))
            .set(Wide::c083, wv_some(seed).then(|| wv_big(seed, big)))
            .set(Wide::c084, wv_i64(seed, 84))
            .set(Wide::c085, wv_some(seed).then(|| wv_i32(seed, 85)))
            .set(Wide::c086, wv_str(seed, 86))
            .set(Wide::c087, wv_some(seed).then(|| wv_bool(seed, 87)))
            .set(Wide::c088, wv_f64(seed, 88))
            .set(Wide::c089, wv_some(seed).then(|| wv_big(seed, big)))
            .set(Wide::c090, wv_i64(seed, 90))
            .set(Wide::c091, wv_some(seed).then(|| wv_i32(seed, 91)))
            .set(Wide::c092, wv_str(seed, 92))
            .set(Wide::c093, wv_some(seed).then(|| wv_bool(seed, 93)))
            .set(Wide::c094, wv_f64(seed, 94))
            .set(Wide::c095, wv_some(seed).then(|| wv_big(seed, big)))
            .set(Wide::c096, wv_i64(seed, 96))
            .set(Wide::c097, wv_some(seed).then(|| wv_i32(seed, 97)))
            .set(Wide::c098, wv_str(seed, 98))
            .set(Wide::c099, wv_some(seed).then(|| wv_bool(seed, 99)))
            .set(Wide::c100, wv_f64(seed, 100))
            .set(Wide::c101, wv_some(seed).then(|| wv_big(seed, big)))
            .set(Wide::c102, wv_i64(seed, 102))
            .set(Wide::c103, wv_some(seed).then(|| wv_i32(seed, 103)))
            .set(Wide::c104, wv_str(seed, 104))
            .set(Wide::c105, wv_some(seed).then(|| wv_bool(seed, 105)))
            .set(Wide::c106, wv_f64(seed, 106))
            .set(Wide::c107, wv_some(seed).then(|| wv_big(seed, big)))
            .set(Wide::c108, wv_i64(seed, 108))
            .set(Wide::c109, wv_some(seed).then(|| wv_i32(seed, 109)))
            .set(Wide::c110, wv_str(seed, 110))
            .set(Wide::c111, wv_some(seed).then(|| wv_bool(seed, 111)))
            .set(Wide::c112, wv_f64(seed, 112))
            .set(Wide::c113, wv_some(seed).then(|| wv_big(seed, big)))
            .set(Wide::c114, wv_i64(seed, 114))
            .set(Wide::c115, wv_some(seed).then(|| wv_i32(seed, 115)))
            .set(Wide::c116, wv_str(seed, 116))
            .set(Wide::c117, wv_some(seed).then(|| wv_bool(seed, 117)))
            .set(Wide::c118, wv_f64(seed, 118))
            .set(Wide::c119, wv_some(seed).then(|| wv_big(seed, big)))
    }};
}

/// Every column of `row` is what `wide_row!(seed, big)` wrote.
macro_rules! assert_wide {
    ($row:expr, $seed:expr, $big:expr, $d:expr) => {{
        let (row, seed, big): (&Wide, i64, &str) = ($row, $seed, $big);
        assert_eq!(
            row.c001,
            wv_some(seed).then(|| wv_i32(seed, 1)),
            "{}: c001 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c002, wv_str(seed, 2), "{}: c002 of seed {}", $d, seed);
        assert_eq!(
            row.c003,
            wv_some(seed).then(|| wv_bool(seed, 3)),
            "{}: c003 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c004, wv_f64(seed, 4), "{}: c004 of seed {}", $d, seed);
        assert_eq!(
            row.c005,
            wv_some(seed).then(|| wv_big(seed, big)),
            "{}: c005 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c006, wv_i64(seed, 6), "{}: c006 of seed {}", $d, seed);
        assert_eq!(
            row.c007,
            wv_some(seed).then(|| wv_i32(seed, 7)),
            "{}: c007 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c008, wv_str(seed, 8), "{}: c008 of seed {}", $d, seed);
        assert_eq!(
            row.c009,
            wv_some(seed).then(|| wv_bool(seed, 9)),
            "{}: c009 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c010, wv_f64(seed, 10), "{}: c010 of seed {}", $d, seed);
        assert_eq!(
            row.c011,
            wv_some(seed).then(|| wv_big(seed, big)),
            "{}: c011 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c012, wv_i64(seed, 12), "{}: c012 of seed {}", $d, seed);
        assert_eq!(
            row.c013,
            wv_some(seed).then(|| wv_i32(seed, 13)),
            "{}: c013 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c014, wv_str(seed, 14), "{}: c014 of seed {}", $d, seed);
        assert_eq!(
            row.c015,
            wv_some(seed).then(|| wv_bool(seed, 15)),
            "{}: c015 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c016, wv_f64(seed, 16), "{}: c016 of seed {}", $d, seed);
        assert_eq!(
            row.c017,
            wv_some(seed).then(|| wv_big(seed, big)),
            "{}: c017 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c018, wv_i64(seed, 18), "{}: c018 of seed {}", $d, seed);
        assert_eq!(
            row.c019,
            wv_some(seed).then(|| wv_i32(seed, 19)),
            "{}: c019 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c020, wv_str(seed, 20), "{}: c020 of seed {}", $d, seed);
        assert_eq!(
            row.c021,
            wv_some(seed).then(|| wv_bool(seed, 21)),
            "{}: c021 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c022, wv_f64(seed, 22), "{}: c022 of seed {}", $d, seed);
        assert_eq!(
            row.c023,
            wv_some(seed).then(|| wv_big(seed, big)),
            "{}: c023 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c024, wv_i64(seed, 24), "{}: c024 of seed {}", $d, seed);
        assert_eq!(
            row.c025,
            wv_some(seed).then(|| wv_i32(seed, 25)),
            "{}: c025 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c026, wv_str(seed, 26), "{}: c026 of seed {}", $d, seed);
        assert_eq!(
            row.c027,
            wv_some(seed).then(|| wv_bool(seed, 27)),
            "{}: c027 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c028, wv_f64(seed, 28), "{}: c028 of seed {}", $d, seed);
        assert_eq!(
            row.c029,
            wv_some(seed).then(|| wv_big(seed, big)),
            "{}: c029 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c030, wv_i64(seed, 30), "{}: c030 of seed {}", $d, seed);
        assert_eq!(
            row.c031,
            wv_some(seed).then(|| wv_i32(seed, 31)),
            "{}: c031 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c032, wv_str(seed, 32), "{}: c032 of seed {}", $d, seed);
        assert_eq!(
            row.c033,
            wv_some(seed).then(|| wv_bool(seed, 33)),
            "{}: c033 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c034, wv_f64(seed, 34), "{}: c034 of seed {}", $d, seed);
        assert_eq!(
            row.c035,
            wv_some(seed).then(|| wv_big(seed, big)),
            "{}: c035 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c036, wv_i64(seed, 36), "{}: c036 of seed {}", $d, seed);
        assert_eq!(
            row.c037,
            wv_some(seed).then(|| wv_i32(seed, 37)),
            "{}: c037 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c038, wv_str(seed, 38), "{}: c038 of seed {}", $d, seed);
        assert_eq!(
            row.c039,
            wv_some(seed).then(|| wv_bool(seed, 39)),
            "{}: c039 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c040, wv_f64(seed, 40), "{}: c040 of seed {}", $d, seed);
        assert_eq!(
            row.c041,
            wv_some(seed).then(|| wv_big(seed, big)),
            "{}: c041 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c042, wv_i64(seed, 42), "{}: c042 of seed {}", $d, seed);
        assert_eq!(
            row.c043,
            wv_some(seed).then(|| wv_i32(seed, 43)),
            "{}: c043 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c044, wv_str(seed, 44), "{}: c044 of seed {}", $d, seed);
        assert_eq!(
            row.c045,
            wv_some(seed).then(|| wv_bool(seed, 45)),
            "{}: c045 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c046, wv_f64(seed, 46), "{}: c046 of seed {}", $d, seed);
        assert_eq!(
            row.c047,
            wv_some(seed).then(|| wv_big(seed, big)),
            "{}: c047 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c048, wv_i64(seed, 48), "{}: c048 of seed {}", $d, seed);
        assert_eq!(
            row.c049,
            wv_some(seed).then(|| wv_i32(seed, 49)),
            "{}: c049 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c050, wv_str(seed, 50), "{}: c050 of seed {}", $d, seed);
        assert_eq!(
            row.c051,
            wv_some(seed).then(|| wv_bool(seed, 51)),
            "{}: c051 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c052, wv_f64(seed, 52), "{}: c052 of seed {}", $d, seed);
        assert_eq!(
            row.c053,
            wv_some(seed).then(|| wv_big(seed, big)),
            "{}: c053 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c054, wv_i64(seed, 54), "{}: c054 of seed {}", $d, seed);
        assert_eq!(
            row.c055,
            wv_some(seed).then(|| wv_i32(seed, 55)),
            "{}: c055 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c056, wv_str(seed, 56), "{}: c056 of seed {}", $d, seed);
        assert_eq!(
            row.c057,
            wv_some(seed).then(|| wv_bool(seed, 57)),
            "{}: c057 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c058, wv_f64(seed, 58), "{}: c058 of seed {}", $d, seed);
        assert_eq!(
            row.c059,
            wv_some(seed).then(|| wv_big(seed, big)),
            "{}: c059 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c060, wv_i64(seed, 60), "{}: c060 of seed {}", $d, seed);
        assert_eq!(
            row.c061,
            wv_some(seed).then(|| wv_i32(seed, 61)),
            "{}: c061 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c062, wv_str(seed, 62), "{}: c062 of seed {}", $d, seed);
        assert_eq!(
            row.c063,
            wv_some(seed).then(|| wv_bool(seed, 63)),
            "{}: c063 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c064, wv_f64(seed, 64), "{}: c064 of seed {}", $d, seed);
        assert_eq!(
            row.c065,
            wv_some(seed).then(|| wv_big(seed, big)),
            "{}: c065 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c066, wv_i64(seed, 66), "{}: c066 of seed {}", $d, seed);
        assert_eq!(
            row.c067,
            wv_some(seed).then(|| wv_i32(seed, 67)),
            "{}: c067 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c068, wv_str(seed, 68), "{}: c068 of seed {}", $d, seed);
        assert_eq!(
            row.c069,
            wv_some(seed).then(|| wv_bool(seed, 69)),
            "{}: c069 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c070, wv_f64(seed, 70), "{}: c070 of seed {}", $d, seed);
        assert_eq!(
            row.c071,
            wv_some(seed).then(|| wv_big(seed, big)),
            "{}: c071 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c072, wv_i64(seed, 72), "{}: c072 of seed {}", $d, seed);
        assert_eq!(
            row.c073,
            wv_some(seed).then(|| wv_i32(seed, 73)),
            "{}: c073 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c074, wv_str(seed, 74), "{}: c074 of seed {}", $d, seed);
        assert_eq!(
            row.c075,
            wv_some(seed).then(|| wv_bool(seed, 75)),
            "{}: c075 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c076, wv_f64(seed, 76), "{}: c076 of seed {}", $d, seed);
        assert_eq!(
            row.c077,
            wv_some(seed).then(|| wv_big(seed, big)),
            "{}: c077 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c078, wv_i64(seed, 78), "{}: c078 of seed {}", $d, seed);
        assert_eq!(
            row.c079,
            wv_some(seed).then(|| wv_i32(seed, 79)),
            "{}: c079 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c080, wv_str(seed, 80), "{}: c080 of seed {}", $d, seed);
        assert_eq!(
            row.c081,
            wv_some(seed).then(|| wv_bool(seed, 81)),
            "{}: c081 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c082, wv_f64(seed, 82), "{}: c082 of seed {}", $d, seed);
        assert_eq!(
            row.c083,
            wv_some(seed).then(|| wv_big(seed, big)),
            "{}: c083 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c084, wv_i64(seed, 84), "{}: c084 of seed {}", $d, seed);
        assert_eq!(
            row.c085,
            wv_some(seed).then(|| wv_i32(seed, 85)),
            "{}: c085 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c086, wv_str(seed, 86), "{}: c086 of seed {}", $d, seed);
        assert_eq!(
            row.c087,
            wv_some(seed).then(|| wv_bool(seed, 87)),
            "{}: c087 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c088, wv_f64(seed, 88), "{}: c088 of seed {}", $d, seed);
        assert_eq!(
            row.c089,
            wv_some(seed).then(|| wv_big(seed, big)),
            "{}: c089 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c090, wv_i64(seed, 90), "{}: c090 of seed {}", $d, seed);
        assert_eq!(
            row.c091,
            wv_some(seed).then(|| wv_i32(seed, 91)),
            "{}: c091 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c092, wv_str(seed, 92), "{}: c092 of seed {}", $d, seed);
        assert_eq!(
            row.c093,
            wv_some(seed).then(|| wv_bool(seed, 93)),
            "{}: c093 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c094, wv_f64(seed, 94), "{}: c094 of seed {}", $d, seed);
        assert_eq!(
            row.c095,
            wv_some(seed).then(|| wv_big(seed, big)),
            "{}: c095 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c096, wv_i64(seed, 96), "{}: c096 of seed {}", $d, seed);
        assert_eq!(
            row.c097,
            wv_some(seed).then(|| wv_i32(seed, 97)),
            "{}: c097 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c098, wv_str(seed, 98), "{}: c098 of seed {}", $d, seed);
        assert_eq!(
            row.c099,
            wv_some(seed).then(|| wv_bool(seed, 99)),
            "{}: c099 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c100, wv_f64(seed, 100), "{}: c100 of seed {}", $d, seed);
        assert_eq!(
            row.c101,
            wv_some(seed).then(|| wv_big(seed, big)),
            "{}: c101 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c102, wv_i64(seed, 102), "{}: c102 of seed {}", $d, seed);
        assert_eq!(
            row.c103,
            wv_some(seed).then(|| wv_i32(seed, 103)),
            "{}: c103 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c104, wv_str(seed, 104), "{}: c104 of seed {}", $d, seed);
        assert_eq!(
            row.c105,
            wv_some(seed).then(|| wv_bool(seed, 105)),
            "{}: c105 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c106, wv_f64(seed, 106), "{}: c106 of seed {}", $d, seed);
        assert_eq!(
            row.c107,
            wv_some(seed).then(|| wv_big(seed, big)),
            "{}: c107 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c108, wv_i64(seed, 108), "{}: c108 of seed {}", $d, seed);
        assert_eq!(
            row.c109,
            wv_some(seed).then(|| wv_i32(seed, 109)),
            "{}: c109 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c110, wv_str(seed, 110), "{}: c110 of seed {}", $d, seed);
        assert_eq!(
            row.c111,
            wv_some(seed).then(|| wv_bool(seed, 111)),
            "{}: c111 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c112, wv_f64(seed, 112), "{}: c112 of seed {}", $d, seed);
        assert_eq!(
            row.c113,
            wv_some(seed).then(|| wv_big(seed, big)),
            "{}: c113 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c114, wv_i64(seed, 114), "{}: c114 of seed {}", $d, seed);
        assert_eq!(
            row.c115,
            wv_some(seed).then(|| wv_i32(seed, 115)),
            "{}: c115 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c116, wv_str(seed, 116), "{}: c116 of seed {}", $d, seed);
        assert_eq!(
            row.c117,
            wv_some(seed).then(|| wv_bool(seed, 117)),
            "{}: c117 of seed {}",
            $d,
            seed
        );
        assert_eq!(row.c118, wv_f64(seed, 118), "{}: c118 of seed {}", $d, seed);
        assert_eq!(
            row.c119,
            wv_some(seed).then(|| wv_big(seed, big)),
            "{}: c119 of seed {}",
            $d,
            seed
        );
    }};
}

#[tokio::test]
async fn s_wide_120cols() {
    for (d, db) in each_db("wide", wide_ddl).await {
        let big = "x".repeat(600);
        assert_eq!(Wide::COLUMNS.len(), 120, "{d}: the model has 120 columns");

        // One row: 19 large text columns put it over 8 kB; create returns what was stored.
        let one = wide_row!(1, &big).create().on(&db).await.unwrap();
        assert_wide!(&one, 1, &big, d);
        let loaded = Wide::find(one.id).on(&db).await.unwrap();
        assert_wide!(&loaded, 1, &big, d);
        let bytes: usize = loaded.c005.as_ref().map_or(0, String::len) * 19;
        assert!(bytes > 8 * 1024, "{d}: row is over 8 kB ({bytes})");
        // A row whose nullable columns are all NULL (seed 3) reads back as None everywhere.
        let nulls = wide_row!(3, &big).create().on(&db).await.unwrap();
        assert_wide!(&Wide::find(nulls.id).on(&db).await.unwrap(), 3, &big, d);
        assert!(nulls.c001.is_none() && nulls.c119.is_none(), "{d}");

        // A one-column changeset touches that column only.
        let renamed = loaded
            .change()
            .set(Wide::c002, "changed".to_string())
            .update()
            .on(&db)
            .await
            .unwrap();
        let again = Wide::find(one.id).on(&db).await.unwrap();
        assert_eq!(renamed.c002, "changed", "{d}");
        assert_eq!(again.c002, "changed", "{d}");
        assert_eq!(again.c001, Some(wv_i32(1, 1)), "{d}");
        assert_eq!(again.c119, Some(wv_big(1, &big)), "{d}");
        assert_eq!(again.c118, wv_f64(1, 118) + 0.0, "{d}");

        // 1,000 rows in one insert_many: 119 binds per row, so the statement is chunked.
        let seen = sink(&db);
        let n = db
            .transaction(async |t| -> Result<u64> {
                Wide::insert_all((100..1100).map(|s| wide_row!(s, &big)))
                    .run()
                    .on(t)
                    .await
            })
            .await
            .unwrap();
        assert_eq!(n, 1000, "{d}");
        let per_stmt = limit_of(&db) / 119;
        let expected = 1000usize.div_ceil(per_stmt);
        assert_eq!(
            inserts(&seen),
            expected,
            "{d}: chunked at {per_stmt} rows per INSERT"
        );
        assert_eq!(Wide::query().count().on(&db).await.unwrap(), 1002, "{d}");

        // Spot-check rows from the first and last chunk, and a filter on a late column.
        for seed in [100, 399, 400, 777, 1099] {
            let row = Wide::filter(Wide::c002.eq(wv_str(seed, 2)))
                .sole()
                .on(&db)
                .await
                .unwrap();
            assert_wide!(&row, seed, &big, d);
        }
        assert_eq!(
            Wide::filter(Wide::c117.is_null())
                .count()
                .on(&db)
                .await
                .unwrap(),
            // seeds 100..1100 with seed % 3 == 0, plus the seed-3 row.
            i64::try_from((100..1100).filter(|s| s % 3 == 0).count()).unwrap() + 1,
            "{d}"
        );
        let all = Wide::query().order(Wide::id).all().on(&db).await.unwrap();
        assert_eq!(all.len(), 1002, "{d}");
        assert_wide!(&all[1001], 1099, &big, d);
    }
}

// ---------------------------------------------------------------------------------------------
// schema.drift: the model and the table disagree
// ---------------------------------------------------------------------------------------------

/// The table has a nullable column the model lacks.
#[model(table_name = "kh_dr_extra")]
pub struct DrExtra {
    pub id: Id<DrExtra>,
    pub name: String,
}

/// The table has a NOT NULL column without a default the model lacks.
#[model(table_name = "kh_dr_extra_nn")]
pub struct DrExtraNn {
    pub id: Id<DrExtraNn>,
    pub name: String,
}

/// The model has a column the table lacks.
#[model(table_name = "kh_dr_missing")]
pub struct DrMissing {
    pub id: Id<DrMissing>,
    pub name: String,
    pub gone: String,
}

/// The model without the missing field: the table is fine for it.
#[model(table_name = "kh_dr_missing")]
pub struct DrMissingOk {
    pub id: Id<DrMissingOk>,
    pub name: String,
}

/// The table stores the columns in another physical order.
#[model(table_name = "kh_dr_order")]
pub struct DrOrder {
    pub id: Id<DrOrder>,
    pub a: i32,
    pub b: String,
}

/// `name` is `NOT NULL` in the model and nullable in the table.
#[model(table_name = "kh_dr_null")]
pub struct DrNull {
    pub id: Id<DrNull>,
    pub name: String,
}

/// The same table as the writer that knows `name` is nullable.
#[model(table_name = "kh_dr_null")]
pub struct DrNullWriter {
    pub id: Id<DrNullWriter>,
    pub name: Option<String>,
}

/// An `i64` field over a 32-bit column.
#[model(table_name = "kh_dr_int")]
pub struct DrInt64 {
    pub id: Id<DrInt64>,
    pub n: i64,
}

/// An `i32` field over a 64-bit column.
#[model(table_name = "kh_dr_big")]
pub struct DrInt32 {
    pub id: Id<DrInt32>,
    pub n: i32,
}

#[model(table_name = "kh_dr_big")]
pub struct DrBigWriter {
    pub id: Id<DrBigWriter>,
    pub n: i64,
}

/// A `String` field over `varchar(10)`.
#[model(table_name = "kh_dr_var")]
pub struct DrVar {
    pub id: Id<DrVar>,
    pub s: String,
}

fn drift_ddl(sqlite: bool) -> Vec<String> {
    let t = text(sqlite);
    let plain_pk = pk(sqlite);
    let pk = format!("{plain_pk} NOT NULL");
    let (small, big) = if sqlite {
        ("INTEGER", "INTEGER")
    } else {
        ("integer", "bigint")
    };
    let var = if sqlite { "VARCHAR(10)" } else { "varchar(10)" };
    vec![
        format!("CREATE TABLE kh_dr_extra (id {plain_pk}, name {t} NOT NULL, extra {t})"),
        format!("CREATE TABLE kh_dr_extra_nn (id {pk}, name {t} NOT NULL, extra {t} NOT NULL)"),
        format!("CREATE TABLE kh_dr_missing (id {pk}, name {t} NOT NULL)"),
        format!("CREATE TABLE kh_dr_order (b {t} NOT NULL, id {pk}, a {small} NOT NULL)"),
        format!("CREATE TABLE kh_dr_null (id {pk}, name {t})"),
        format!("CREATE TABLE kh_dr_int (id {pk}, n {small} NOT NULL)"),
        format!("CREATE TABLE kh_dr_big (id {pk}, n {big} NOT NULL)"),
        format!("CREATE TABLE kh_dr_var (id {pk}, s {var} NOT NULL)"),
    ]
}

fn drift_kinds(drifts: &[loco_orm::migrate::Drift]) -> Vec<(String, DriftKind)> {
    drifts
        .iter()
        .map(|x| (x.column.clone().unwrap_or_default(), x.kind))
        .collect()
}

#[tokio::test]
async fn s_schema_drift() {
    for (d, db) in each_db("drift", drift_ddl).await {
        let pg = !d.starts_with("sqlite");

        // Extra nullable column: reads and writes of the model work, check names it as harmless.
        let e = DrExtra::new()
            .set(DrExtra::name, "x")
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(DrExtra::find(e.id).on(&db).await.unwrap().name, "x", "{d}");
        let extra_drift = drift_kinds(&db.check_schema::<DrExtra>().await.unwrap());
        // D1712: a rowid-alias `INTEGER PRIMARY KEY AUTOINCREMENT` is not flagged as nullable.
        let want = vec![("extra".to_string(), DriftKind::ExtraColumn)];
        assert_eq!(extra_drift, want, "{d}");

        // Extra NOT NULL column without a default: reads work, a create is a typed database
        // error (never a silent row), and the check says "inserts will fail".
        let nn = DrExtraNn::new()
            .set(DrExtraNn::name, "x")
            .create()
            .on(&db)
            .await;
        assert!(
            matches!(nn, Err(Error::NotNullViolation(_) | Error::Database(_))),
            "{d}: {nn:?}"
        );
        assert_eq!(DrExtraNn::query().count().on(&db).await.unwrap(), 0, "{d}");
        let nn_drift = db.check_schema::<DrExtraNn>().await.unwrap();
        assert_eq!(
            drift_kinds(&nn_drift),
            [("extra".to_string(), DriftKind::ExtraColumn)],
            "{d}"
        );
        assert!(nn_drift[0].detail.contains("inserts will fail"), "{d}");

        // Missing column: every statement that names it is a typed error, the check says so, and a
        // model without the field still works on the same table.
        let miss = DrMissing::new()
            .set(DrMissing::name, "m")
            .set(DrMissing::gone, "g")
            .create()
            .on(&db)
            .await;
        assert!(miss.is_err(), "{d}: create names the missing column");
        assert!(
            DrMissing::query().all().on(&db).await.is_err(),
            "{d}: select names it too"
        );
        assert_eq!(
            drift_kinds(&db.check_schema::<DrMissing>().await.unwrap()),
            [("gone".to_string(), DriftKind::MissingColumn)],
            "{d}"
        );
        let ok = DrMissingOk::new()
            .set(DrMissingOk::name, "m")
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            DrMissingOk::find(ok.id).on(&db).await.unwrap().name,
            "m",
            "{d}"
        );

        // Physical column order is not the model's order: values land in the right fields.
        let o = DrOrder::new()
            .set(DrOrder::a, 7)
            .set(DrOrder::b, "seven")
            .create()
            .on(&db)
            .await
            .unwrap();
        let o2 = DrOrder::new()
            .set(DrOrder::a, 8)
            .set(DrOrder::b, "eight")
            .create()
            .on(&db)
            .await
            .unwrap();
        let back = DrOrder::find(o.id).on(&db).await.unwrap();
        assert_eq!((back.a, back.b.as_str()), (7, "seven"), "{d}");
        let all = DrOrder::query()
            .order(DrOrder::id)
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(all.len(), 2, "{d}");
        assert_eq!(
            (all[1].id, all[1].a, all[1].b.as_str()),
            (o2.id, 8, "eight"),
            "{d}"
        );
        assert_eq!(
            db.check_schema::<DrOrder>().await.unwrap(),
            [],
            "{d}: order is not drift"
        );

        // NULL in a column the model says is NOT NULL: a typed decode error, never a default value.
        let seeded = DrNullWriter::new()
            .set(DrNullWriter::name, None)
            .create()
            .on(&db)
            .await
            .unwrap();
        let fine = DrNullWriter::new()
            .set(DrNullWriter::name, Some("n".to_string()))
            .create()
            .on(&db)
            .await
            .unwrap();
        let bad = DrNull::find(Id::new(*seeded.id.get())).on(&db).await;
        assert!(
            matches!(bad, Err(Error::Decode { .. })),
            "{d}: NULL into String: {bad:?}"
        );
        assert_eq!(
            DrNull::find(Id::new(*fine.id.get()))
                .on(&db)
                .await
                .unwrap()
                .name,
            "n",
            "{d}"
        );
        let whole = DrNull::query().all().on(&db).await;
        assert!(
            whole.is_err(),
            "{d}: a list that holds the NULL row fails as a whole"
        );
        assert_eq!(
            drift_kinds(&db.check_schema::<DrNull>().await.unwrap()),
            [("name".to_string(), DriftKind::NullabilityMismatch)],
            "{d}"
        );

        // i64 field over a 32-bit column: values that fit round-trip.
        let n = DrInt64::new()
            .set(DrInt64::n, 2_000_000_000)
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            DrInt64::find(n.id).on(&db).await.unwrap().n,
            2_000_000_000,
            "{d}"
        );
        // A value past the column's width is the database's error, not a wrapped value (PG); SQLite
        // has no 32-bit integer and stores it.
        let wide = DrInt64::new()
            .set(DrInt64::n, 5_000_000_000)
            .create()
            .on(&db)
            .await;
        if pg {
            assert!(wide.is_err(), "{d}: int4 overflow is an error: {wide:?}");
        } else {
            assert_eq!(wide.unwrap().n, 5_000_000_000, "{d}");
        }
        // The check does not call a 64-bit field over a 32-bit column drift: values widen safely.
        assert_eq!(db.check_schema::<DrInt64>().await.unwrap(), [], "{d}");

        // i32 field over a 64-bit column: a value past i32 is a typed error on read, not a wrap.
        let small = DrBigWriter::new()
            .set(DrBigWriter::n, 41)
            .create()
            .on(&db)
            .await
            .unwrap();
        let huge = DrBigWriter::new()
            .set(DrBigWriter::n, i64::from(i32::MAX) + 1)
            .create()
            .on(&db)
            .await
            .unwrap();
        let small_read = DrInt32::find(Id::new(*small.id.get())).on(&db).await;
        if pg {
            // PG decodes by wire type: INT8 into i32 is a typed Decode error even for 41.
            assert!(
                matches!(small_read, Err(Error::Decode { .. })),
                "{d}: {small_read:?}"
            );
        } else {
            assert_eq!(small_read.unwrap().n, 41, "{d}");
        }
        let overflow = DrInt32::find(Id::new(*huge.id.get())).on(&db).await;
        assert!(
            overflow.is_err(),
            "{d}: 2^31 into i32 is an error, not a wrap: {overflow:?}"
        );
        assert!(DrInt32::query().all().on(&db).await.is_err(), "{d}");
        let narrow = drift_kinds(&db.check_schema::<DrInt32>().await.unwrap());
        if pg {
            assert_eq!(narrow, [("n".to_string(), DriftKind::TypeMismatch)], "{d}");
        } else {
            assert_eq!(narrow, [], "{d}: SQLite has one integer type");
        }

        // String field over varchar(10): a long value is PG's error (not truncated); SQLite keeps it.
        DrVar::new()
            .set(DrVar::s, "0123456789")
            .create()
            .on(&db)
            .await
            .unwrap();
        let long = DrVar::new()
            .set(DrVar::s, "0123456789A")
            .create()
            .on(&db)
            .await;
        if pg {
            assert!(long.is_err(), "{d}: varchar(10) rejects 11 chars: {long:?}");
            assert_eq!(DrVar::query().count().on(&db).await.unwrap(), 1, "{d}");
        } else {
            assert_eq!(long.unwrap().s, "0123456789A", "{d}");
        }
        assert_eq!(
            db.check_schema::<DrVar>().await.unwrap(),
            [],
            "{d}: varchar vs text is not drift"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// ddl.populated: migrations over a table that already holds 10,000 rows and an inbound FK
// ---------------------------------------------------------------------------------------------

/// The table as the first migration made it.
#[model(table_name = "kh_dp_parents")]
pub struct DpBase {
    pub id: Id<DpBase>,
    pub name: String,
    pub qty: i32,
    pub note: Option<String>,
}

/// The table after the migrations: wider `qty`, a required `note`, a new `score`.
#[model(table_name = "kh_dp_parents")]
pub struct DpFinal {
    pub id: Id<DpFinal>,
    pub name: String,
    pub qty: i64,
    pub note: String,
    pub score: i32,
}

#[model(table_name = "kh_dp_kids")]
pub struct DpKid {
    pub id: Id<DpKid>,
    pub parent_id: Id<DpBase>,
    pub label: String,
}

#[model(table_name = "kh_dp_audit")]
pub struct DpAudit {
    pub id: Id<DpAudit>,
    pub note: String,
}

/// A view over the populated table, mapped read-only.
#[model(table_name = "kh_dp_v", primary_key = none)]
pub struct DpView {
    pub id: i64,
    pub name: String,
}

fn dp_tables(s: &mut Schema) {
    s.create_table("kh_dp_parents", |t| {
        t.id();
        t.string("name");
        t.integer("qty");
        t.text("note").null();
    });
    s.create_table("kh_dp_kids", |t| {
        t.id();
        t.references("parent_id", "kh_dp_parents")
            .foreign_key(true)
            .on_delete(OnDelete::Cascade);
        t.string("label");
    });
    s.create_table("kh_dp_audit", |t| {
        t.id();
        t.string("note");
    });
    s.add_index("kh_dp_parents", "name")
        .where_("qty > 0")
        .name("kh_dp_partial");
    // An expression with a newline inside it.
    s.add_index("kh_dp_parents", Vec::<&str>::new())
        .expression("lower(\n  name)")
        .name("kh_dp_expr");
    s.create_view("kh_dp_v", "SELECT id, name FROM kh_dp_parents");
}

fn dp_trigger_sqlite(s: &mut Schema) {
    s.execute_with_down(
        "CREATE TRIGGER kh_dp_audit_t AFTER INSERT ON kh_dp_parents BEGIN \
         INSERT INTO kh_dp_audit (note) VALUES ('ins:' || NEW.id); END",
        "DROP TRIGGER kh_dp_audit_t",
    );
}

fn dp_trigger_pg(s: &mut Schema) {
    s.execute_with_down(
        "CREATE FUNCTION kh_dp_fn() RETURNS trigger AS $$ BEGIN \
         INSERT INTO kh_dp_audit (note) VALUES ('ins:' || NEW.id); RETURN NEW; END $$ \
         LANGUAGE plpgsql",
        "DROP FUNCTION kh_dp_fn()",
    );
    s.execute_with_down(
        "CREATE TRIGGER kh_dp_audit_t AFTER INSERT ON kh_dp_parents \
         FOR EACH ROW EXECUTE FUNCTION kh_dp_fn()",
        "DROP TRIGGER kh_dp_audit_t ON kh_dp_parents",
    );
}

fn dp_bad_add(s: &mut Schema) {
    s.add_column("kh_dp_parents", "required", |c| {
        c.integer();
    });
}

fn dp_add_score(s: &mut Schema) {
    s.add_column("kh_dp_parents", "score", |c| {
        c.integer().default(5);
    });
}

fn dp_widen_qty(s: &mut Schema) {
    s.change_column("kh_dp_parents", "qty", |c| {
        c.bigint();
    })
    .from(|c| {
        c.integer();
    });
}

fn dp_note_required(s: &mut Schema) {
    s.change_column_null("kh_dp_parents", "note", false)
        .backfill("none".to_string());
}

fn dp_base() -> Migrations {
    Migrations::new().add(1, "tables", F(dp_tables))
}

/// The rebuilds come first and the raw trigger last: the SQLite migrator refuses to rebuild a table
/// that raw `execute()` changed (asserted at the end of the test).
fn dp_full(sqlite: bool) -> Migrations {
    dp_base()
        .add(2, "add_score", F(dp_add_score))
        .add(3, "widen_qty", F(dp_widen_qty))
        .add(4, "note_required", F(dp_note_required))
        .add(
            5,
            "trigger",
            F(if sqlite {
                dp_trigger_sqlite
            } else {
                dp_trigger_pg
            }),
        )
}

fn dp_widen_score(s: &mut Schema) {
    s.change_column("kh_dp_parents", "score", |c| {
        c.bigint().default(5);
    })
    .from(|c| {
        c.integer().default(5);
    });
}

/// The lines of the schema snapshot that describe the populated table's indexes, constraints and
/// views, which a table rebuild must keep.
fn dp_shape(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .filter(|l| l.starts_with("idx|") || l.starts_with("fk|") || l.starts_with("view|"))
        .cloned()
        .collect()
}

#[tokio::test]
async fn s_ddl_populated() {
    for (d, db) in each_db("ddlpop", |_| Vec::new()).await {
        let sqlite = d.starts_with("sqlite");
        Migrator::new(&db, dp_base()).up().await.unwrap();

        // 10,000 typed rows, one inbound FK child each; the trigger writes one audit row per parent.
        db.transaction(async |t| -> Result<()> {
            DpBase::insert_all((0..10_000).map(|i| {
                DpBase::new()
                    .set(DpBase::name, format!("p{i:05}"))
                    .set(DpBase::qty, i % 7)
                    .set(DpBase::note, (i % 2 == 0).then(|| format!("n{i}")))
            }))
            .run()
            .on(t)
            .await?;
            Ok(())
        })
        .await
        .unwrap();
        let pids = DpBase::query()
            .order(DpBase::id)
            .ids()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(pids.len(), 10_000, "{d}");
        db.transaction(async |t| -> Result<()> {
            DpKid::insert_all(pids.iter().map(|p| {
                DpKid::new()
                    .set(DpKid::parent_id, *p)
                    .set(DpKid::label, "kid")
            }))
            .run()
            .on(t)
            .await?;
            Ok(())
        })
        .await
        .unwrap();
        assert_eq!(DpKid::query().count().on(&db).await.unwrap(), 10_000, "{d}");
        assert_eq!(
            DpView::query().count().on(&db).await.unwrap(),
            10_000,
            "{d}: the view reads"
        );
        let before_rows = DpBase::query()
            .order(DpBase::id)
            .all()
            .on(&db)
            .await
            .unwrap();

        // NOT NULL column without a default over 10,000 rows: a typed error, and the failed
        // migration leaves no half-applied column and no recorded version.
        let bad = Migrator::new(&db, dp_base().add(2, "bad_add", F(dp_bad_add)))
            .up()
            .await;
        assert!(
            bad.is_err(),
            "{d}: NOT NULL without default cannot backfill: {bad:?}"
        );
        assert_eq!(
            DpBase::query().count().on(&db).await.unwrap(),
            10_000,
            "{d}"
        );
        assert_eq!(
            db.check_schema::<DpBase>().await.unwrap(),
            [],
            "{d}: nothing half-applied"
        );
        let status = Migrator::new(&db, dp_base()).status().await.unwrap();
        assert_eq!(status.len(), 1, "{d}");

        // The same change with a default backfills every row; the rest of the chain widens a column
        // (a table rebuild on SQLite) and makes a nullable column required with a backfill.
        let full = Migrator::new(&db, dp_full(sqlite));
        let applied = full.up().await.unwrap();
        assert_eq!(applied.len(), 4, "{d}");
        assert_eq!(
            DpFinal::query().count().on(&db).await.unwrap(),
            10_000,
            "{d}"
        );
        assert_eq!(
            DpFinal::filter(DpFinal::score.eq(5))
                .count()
                .on(&db)
                .await
                .unwrap(),
            10_000,
            "{d}: the default backfilled every row"
        );
        assert_eq!(
            DpFinal::filter(DpFinal::note.eq("none"))
                .count()
                .on(&db)
                .await
                .unwrap(),
            5_000,
            "{d}: the NULL notes took the backfill"
        );
        // The inbound FK child rows survived the rebuild (CASCADE did not fire).
        assert_eq!(
            DpKid::query().count().on(&db).await.unwrap(),
            10_000,
            "{d}: kids survived"
        );
        // The rows are what they were, in the wider column.
        let after_rows = DpFinal::query()
            .order(DpFinal::id)
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(after_rows.len(), before_rows.len(), "{d}");
        for (a, b) in after_rows.iter().zip(&before_rows) {
            assert_eq!(
                (a.id.get(), &a.name, a.qty),
                (b.id.get(), &b.name, i64::from(b.qty)),
                "{d}"
            );
            match &b.note {
                Some(n) => assert_eq!(&a.note, n, "{d}"),
                None => assert_eq!(a.note, "none", "{d}"),
            }
        }
        // The trigger, the view and the key survived the rebuild: a new parent is audited, and
        // the cascade still works.
        DpFinal::new()
            .set(DpFinal::name, "late")
            .set(DpFinal::qty, 1)
            .set(DpFinal::note, "x")
            .set(DpFinal::score, 1)
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            DpAudit::query().count().on(&db).await.unwrap(),
            1,
            "{d}: the trigger fires"
        );
        assert_eq!(
            DpView::query().count().on(&db).await.unwrap(),
            10_001,
            "{d}: view survived"
        );
        // A rebuild after the raw trigger: SQLite reflects the table live, rebuilds it and replays its
        // triggers (D1178, D1715);
        // Postgres alters in place. Both apply, and both reverse.
        let widen = Migrator::new(
            &db,
            dp_full(sqlite).add(6, "widen_score", F(dp_widen_score)),
        );
        let r = widen.up().await;
        assert_eq!(r.unwrap().len(), 1, "{d}");
        // Only SQLite rebuilds; on PostgreSQL the column is bigint now and the model's i32 cannot decode it.
        if sqlite {
            // The rebuild replays the raw trigger: a new parent is still audited.
            let audits = DpAudit::query().count().on(&db).await.unwrap();
            DpFinal::new()
                .set(DpFinal::name, "after_widen")
                .set(DpFinal::qty, 1)
                .set(DpFinal::note, "x")
                .set(DpFinal::score, 1)
                .create()
                .on(&db)
                .await
                .unwrap();
            assert_eq!(
                DpAudit::query().count().on(&db).await.unwrap(),
                audits + 1,
                "{d}: the trigger survived the widen"
            );
            DpFinal::filter(DpFinal::name.eq("after_widen"))
                .delete_all()
                .on(&db)
                .await
                .unwrap();
        }
        widen.down(1).await.unwrap();
        assert_eq!(
            DpFinal::query().count().on(&db).await.unwrap(),
            10_001,
            "{d}"
        );
        DpFinal::filter(DpFinal::name.eq("p00000"))
            .delete_all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            DpKid::query().count().on(&db).await.unwrap(),
            9_999,
            "{d}: FK cascade survived"
        );

        // Down to the start: the schema is back to what migration 2 left, and the data is the
        // data (the backfilled notes stay backfilled).
        let shape_up = dp_shape(&snapshot(&db).await);
        let down = full.down(4).await.unwrap();
        assert_eq!(down.len(), 4, "{d}");
        assert_eq!(
            db.check_schema::<DpBase>().await.unwrap(),
            [],
            "{d}: back to the base shape"
        );
        assert_eq!(
            DpBase::query().count().on(&db).await.unwrap(),
            10_000,
            "{d}"
        );
        assert_eq!(DpKid::query().count().on(&db).await.unwrap(), 9_999, "{d}");
        let shape_down = dp_shape(&snapshot(&db).await);
        assert_eq!(
            shape_down.len(),
            shape_up.len(),
            "{d}: indexes, keys and views are the same set after down"
        );
        let partial = snapshot(&db).await;
        assert!(partial.iter().any(|l| l.contains("kh_dp_partial")), "{d}");
        assert!(partial.iter().any(|l| l.contains("kh_dp_expr")), "{d}");
        // Up again: the chain is repeatable over the data it left.
        assert_eq!(full.up().await.unwrap().len(), 4, "{d}");
        assert_eq!(
            DpFinal::query().count().on(&db).await.unwrap(),
            10_000,
            "{d}"
        );
    }
}
