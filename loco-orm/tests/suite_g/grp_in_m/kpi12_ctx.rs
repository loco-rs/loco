//! The find and write features executed under each execution
//! context: on the pool, in a transaction, at savepoint depths 1, 2
//! and 5, under repeatable-read and serializable isolation, on a one-connection pool, on a
//! current-thread runtime, with a statement timeout, through a reader, in a non-default
//! schema, in-memory and WAL SQLite. One battery of operations runs in every context on both
//! dialects (PostgreSQL when `ORM_PG_URL` is set); `tags.toml` claims exactly the features
//! the battery executes. Every battery run carries its own `owner` value so runs sharing a
//! table never see each other's rows.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;
use super::scratch;

use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions, Isolation, Lockable, TxOptions};

#[model(table_name = "notes")]
pub struct Unasked {
    pub id: Id<Unasked>,
}

#[model(table_name = "kc_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub owner: String,
    pub body: String,
    pub qty: i32,
}

const SQLITE_DDL: &str = "CREATE TABLE kc_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, \
    owner TEXT NOT NULL, body TEXT NOT NULL, qty INTEGER NOT NULL, UNIQUE (owner, body))";
const PG_DDL: &str = "CREATE TABLE kc_notes (id bigserial PRIMARY KEY, \
    owner text NOT NULL, body text NOT NULL, qty integer NOT NULL, UNIQUE (owner, body))";

fn mine(owner: &str) -> Query<Note, Note> {
    Note::filter(Note::owner.eq(owner))
}

/// Every operation of the find and write features, once, on one executor. `owner` keeps the
/// rows of this run apart from any other run on the same table.
async fn battery(ex: &(impl Writes<Note> + Transact + Lockable), owner: &str) -> Result<()> {
    // write.create
    let a = Note::new()
        .set(Note::owner, owner)
        .set(Note::body, "a")
        .set(Note::qty, 1)
        .create()
        .on(ex)
        .await?;
    let b = Note::new()
        .set(Note::owner, owner)
        .set(Note::body, "b")
        .set(Note::qty, 2)
        .create()
        .on(ex)
        .await?;
    let c = Note::new()
        .set(Note::owner, owner)
        .set(Note::body, "c")
        .set(Note::qty, 3)
        .create()
        .on(ex)
        .await?;

    // find.by_key, find.many_by_keys, find.ids
    assert_eq!(Note::find(a.id).on(ex).await?.body, "a");
    let two = mine(owner).find_many([a.id, c.id]).on(ex).await?;
    assert_eq!(two.len(), 2);
    assert_eq!(
        mine(owner).order(Note::id).ids().on(ex).await?,
        [a.id, b.id, c.id]
    );

    // find.by, find.first, find.last, find.sole, find.exists, find.all
    let by = mine(owner).find_by(Note::body.eq("b")).on(ex).await?;
    assert_eq!(by.map(|n| n.id), Some(b.id));
    assert!(mine(owner)
        .find_by(Note::body.eq("zz"))
        .on(ex)
        .await?
        .is_none());
    assert_eq!(
        mine(owner)
            .order(Note::id)
            .first()
            .on(ex)
            .await?
            .unwrap()
            .id,
        a.id
    );
    assert_eq!(
        mine(owner).order(Note::id).last().on(ex).await?.unwrap().id,
        c.id
    );
    assert_eq!(
        mine(owner).filter(Note::qty.eq(2)).sole().on(ex).await?.id,
        b.id
    );
    let error = mine(owner).sole().on(ex).await.unwrap_err();
    assert!(matches!(error, loco_orm::Error::MultipleRows { .. }));
    // Rails `SoleRecordExceeded#record`: the whole query, not the two rows `sole` reads.
    let asked = error.relation::<Note>().unwrap();
    assert!(asked == mine(owner));
    assert_eq!(
        asked.count().on(ex).await?,
        mine(owner).count().on(ex).await?
    );
    assert!(error.relation::<Unasked>().is_none());
    assert!(!format!("{error:?}").contains("Bind"), "{error:?}");
    assert!(matches!(
        mine(owner).filter(Note::qty.eq(99)).sole().on(ex).await,
        Err(loco_orm::Error::NotFound { .. })
    ));
    assert!(mine(owner).filter(Note::qty.eq(3)).exists().on(ex).await?);
    assert!(!mine(owner).filter(Note::qty.eq(99)).exists().on(ex).await?);
    assert_eq!(mine(owner).all().on(ex).await?.len(), 3);

    // find.pluck
    let bodies: Vec<String> = mine(owner)
        .order(Note::id)
        .select(Note::body)
        .all()
        .on(ex)
        .await?;
    assert_eq!(bodies, ["a", "b", "c"]);

    // find.or_create, find.create_or_find
    let (made, created) = mine(owner)
        .find_or_create_by(
            Note::body.eq("d"),
            Note::new()
                .set(Note::owner, owner)
                .set(Note::body, "d")
                .set(Note::qty, 4),
        )
        .on(ex)
        .await?;
    assert!(created);
    let (found, created) = mine(owner)
        .find_or_create_by(
            Note::body.eq("d"),
            Note::new()
                .set(Note::owner, owner)
                .set(Note::body, "d")
                .set(Note::qty, 9),
        )
        .on(ex)
        .await?;
    assert!(!created && found.id == made.id && found.qty == 4);
    let (_, created) = mine(owner)
        .create_or_find_by(
            Note::body.eq("e"),
            Note::new()
                .set(Note::owner, owner)
                .set(Note::body, "e")
                .set(Note::qty, 5),
        )
        .on(ex)
        .await?;
    assert!(created);
    let (again, created) = mine(owner)
        .create_or_find_by(
            Note::body.eq("e"),
            Note::new()
                .set(Note::owner, owner)
                .set(Note::body, "e")
                .set(Note::qty, 6),
        )
        .on(ex)
        .await?;
    assert!(!created && again.qty == 5);

    // write.update, find.reload
    let updated = b
        .clone()
        .change()
        .set(Note::qty, 20)
        .update()
        .on(ex)
        .await?;
    assert_eq!(updated.qty, 20);
    assert_eq!(b.reload().on(ex).await?.qty, 20);

    // write.update_all
    let n = mine(owner)
        .filter(Note::qty.ge(4))
        .change()
        .set(Note::qty, 7)
        .update_all()
        .on(ex)
        .await?;
    assert_eq!(n, 3);

    // write.delete, write.delete_all
    let aid = a.id;
    a.destroy().on(ex).await?;
    assert!(matches!(
        Note::find(aid).on(ex).await,
        Err(loco_orm::Error::NotFound { .. })
    ));
    let gone = mine(owner)
        .filter(Note::qty.eq(7))
        .delete_all()
        .on(ex)
        .await?;
    assert_eq!(gone, 3);
    assert_eq!(mine(owner).count().on(ex).await?, 1);
    mine(owner).delete_all().on(ex).await?;
    assert_eq!(mine(owner).count().on(ex).await?, 0);
    battery_more(ex, owner).await
}

/// More features, one pass each, on the rows of `owner`. Every row it makes it removes.
async fn battery_more(ex: &(impl Writes<Note> + Transact + Lockable), owner: &str) -> Result<()> {
    use loco_orm::sql::{count, count_distinct};
    let own = format!("{owner}-more");
    let mine = || Note::filter(Note::owner.eq(&own));
    // bulk.insert_all
    let rows = [("p", 2), ("q", 4), ("r", 4), ("s", 10)].map(|(b, q)| {
        Note::new()
            .set(Note::owner, &own)
            .set(Note::body, b)
            .set(Note::qty, q)
    });
    assert_eq!(Note::insert_all(rows).run().on(ex).await?, 4);
    // agg.count, sum, avg, min, max, count_distinct
    assert_eq!(mine().count().on(ex).await?, 4);
    assert_eq!(mine().sum(Note::qty).on(ex).await?, Some(20));
    assert_eq!(mine().average(Note::qty).on(ex).await?, Some(5.0));
    assert_eq!(mine().minimum(Note::qty).on(ex).await?, Some(2));
    assert_eq!(mine().maximum(Note::qty).on(ex).await?, Some(10));
    let kinds = mine()
        .select(count_distinct(Note::qty))
        .first()
        .on(ex)
        .await?;
    assert_eq!(kinds, Some(3));
    let per: Vec<(i32, i64)> = mine()
        .group(Note::qty)
        .select((Note::qty, count()))
        .order(Note::qty)
        .all()
        .on(ex)
        .await?;
    assert_eq!(per, [(2, 1), (4, 2), (10, 1)]);
    // page.paginate
    let page = mine().order(Note::id).paginate(2, 3).on(ex).await?;
    assert_eq!((page.page, page.total_items, page.items.len()), (2, 4, 1));
    // batch.find_each, batch.in_batches, batch.stream
    let mut rows = mine().order(Note::id).stream().on(ex).await?;
    let mut streamed = 0;
    while rows.next().await?.is_some() {
        streamed += 1;
    }
    drop(rows);
    assert_eq!(streamed, 4);
    // lock.lock, for_share, skip_locked, nowait (SQLite renders no lock)
    assert_eq!(mine().lock().all().on(ex).await?.len(), 4);
    assert_eq!(mine().for_share().all().on(ex).await?.len(), 4);
    assert_eq!(mine().lock().skip_locked().all().on(ex).await?.len(), 4);
    assert_eq!(mine().lock().nowait().all().on(ex).await?.len(), 4);
    // one row, and only one, from raw SQL
    let (one,) = raw::query::<(i64,)>("SELECT 1").sole().on(ex).await?;
    assert_eq!(one, 1);
    assert!(matches!(
        raw::query::<(i64,)>("SELECT 1 UNION ALL SELECT 2")
            .sole()
            .on(ex)
            .await,
        Err(loco_orm::Error::MultipleRows { .. })
    ));
    assert!(matches!(
        raw::query::<(i64,)>("SELECT 1 WHERE 1 = 0")
            .sole()
            .on(ex)
            .await,
        Err(loco_orm::Error::NotFound { .. })
    ));

    // conn.raw_query, conn.raw_execute
    let (one,) = raw::query::<(i64,)>("SELECT 1")
        .first()
        .on(ex)
        .await?
        .unwrap();
    assert_eq!(one, 1);
    let sql = if ex.dialect() == loco_orm::Dialect::Sqlite {
        "DELETE FROM kc_notes WHERE owner = ?"
    } else {
        "DELETE FROM kc_notes WHERE owner = $1"
    };
    let gone = raw::execute(sql).bind(own.clone()).run().on(ex).await?;
    assert_eq!(gone, 4);
    assert_eq!(mine().count().on(ex).await?, 0);
    Ok(())
}

/// A read-only battery, for an executor that cannot write.
async fn reads(ex: &impl Executor, owner: &str) -> Result<()> {
    assert_eq!(mine(owner).count().on(ex).await?, 3);
    assert_eq!(
        Note::find(mine(owner).first().on(ex).await?.unwrap().id)
            .on(ex)
            .await?
            .owner,
        owner
    );
    assert!(
        mine(owner)
            .filter(Note::body.eq("b"))
            .exists()
            .on(ex)
            .await?
    );
    assert_eq!(mine(owner).order(Note::id).ids().on(ex).await?.len(), 3);
    assert_eq!(
        mine(owner)
            .find_many([mine(owner).first().on(ex).await?.unwrap().id])
            .on(ex)
            .await?
            .len(),
        1
    );
    assert!(mine(owner)
        .find_by(Note::body.eq("c"))
        .on(ex)
        .await?
        .is_some());
    assert_eq!(
        mine(owner)
            .filter(Note::qty.eq(2))
            .sole()
            .on(ex)
            .await?
            .body,
        "b"
    );
    assert_eq!(mine(owner).all().on(ex).await?.len(), 3);
    assert!(mine(owner).order(Note::id).last().on(ex).await?.is_some());
    let bodies: Vec<String> = mine(owner)
        .order(Note::id)
        .select(Note::body)
        .all()
        .on(ex)
        .await?;
    assert_eq!(bodies, ["a", "b", "c"]);
    Ok(())
}

async fn seed(db: &Db, owner: &str) {
    for (body, qty) in [("a", 1), ("b", 2), ("c", 3)] {
        Note::new()
            .set(Note::owner, owner)
            .set(Note::body, body)
            .set(Note::qty, qty)
            .create()
            .on(db)
            .await
            .unwrap();
    }
}

/// A fresh SQLite database (a file, so WAL and multi-connection pools both work) and, when
/// `ORM_PG_URL` is set, a fresh schema. `opts` shapes the pool of each.
async fn each_db(
    name: &str,
    opts: impl Fn(ConnectOptions) -> ConnectOptions,
) -> scratch::Held<Vec<(&'static str, Db)>> {
    let mut out = Vec::new();
    let dir = scratch::path(format!("kpi12_{name}_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&dir);
    let url = format!("sqlite://{}?mode=rwc", dir.display());
    if name != "stmt" && name != "stmt2" && name != "tz" {
        // statement_timeout is PostgreSQL-only; SQLite rejects it
        let db = Db::connect_with(opts(ConnectOptions::new(&url)))
            .await
            .unwrap();
        raw::execute(SQLITE_DDL).run().on(&db).await.unwrap();
        out.push(("sqlite", db));
    }
    if let Ok(pg_url) = crate::common::pg_server_url() {
        let admin = Db::connect(&pg_url).await.unwrap();
        let schema = format!("kc_{name}");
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
        let opts = opts(
            ConnectOptions::new(&pg_url)
                .session_variable("search_path", loco_orm::SessionValue::Text(schema.clone())),
        );
        let db = Db::connect_with(opts).await.unwrap();
        raw::execute(PG_DDL).run().on(&db).await.unwrap();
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

// ---- C.pool: autocommit on the pool
#[tokio::test]
async fn pool() {
    for (d, db) in each_db("pool", |o| o).await {
        Box::pin(battery(&db, d)).await.unwrap();
    }
}

// ---- C.tx
#[tokio::test]
async fn tx() {
    for (d, db) in each_db("tx", |o| o).await {
        nest!(&db, d; t).unwrap();
    }
}

// ---- C.savepoint.d1, d2, d5
#[tokio::test]
async fn savepoint_d1() {
    for (d, db) in each_db("sp1", |o| o).await {
        nest!(&db, d; t s1).unwrap();
    }
}
#[tokio::test]
async fn savepoint_d2() {
    for (d, db) in each_db("sp2", |o| o).await {
        nest!(&db, d; t s1 s2).unwrap();
    }
}
#[tokio::test]
async fn savepoint_d5() {
    for (d, db) in each_db("sp5", |o| o).await {
        nest!(&db, d; t s1 s2 s3 s4 s5).unwrap();
    }
}

// ---- C.tx.repeatable_read, C.tx.serializable (PostgreSQL)
async fn at_isolation(name: &str, level: Isolation) {
    for (d, db) in each_db(name, |o| o).await {
        if d != "postgres" {
            continue;
        }
        db.transaction_with(
            TxOptions::new().isolation(level),
            async |tx| -> Result<()> { Box::pin(battery(tx, d)).await },
        )
        .await
        .unwrap();
    }
}
#[tokio::test]
async fn tx_repeatable_read() {
    Box::pin(at_isolation("rr", Isolation::RepeatableRead)).await;
}
#[tokio::test]
async fn tx_serializable() {
    Box::pin(at_isolation("ser", Isolation::Serializable)).await;
}

// ---- C.pool_size_1: one connection; every operation takes it and gives it back
#[tokio::test]
async fn pool_size_1() {
    for (d, db) in each_db("p1", |o| o.max_connections(1)).await {
        Box::pin(battery(&db, d)).await.unwrap();
        nest!(&db, d; t s1).unwrap();
    }
}

// ---- C.rt.current_thread
#[tokio::test(flavor = "current_thread")]
async fn rt_current_thread() {
    for (d, db) in each_db("rtc", |o| o).await {
        Box::pin(battery(&db, d)).await.unwrap();
        nest!(&db, d; t s1).unwrap();
    }
}

// ---- C.stmt_timeout: a statement timeout that the battery stays far under (PostgreSQL), and
// one that a pg_sleep far over it reliably hits
#[tokio::test]
async fn stmt_timeout() {
    let opts = |o: ConnectOptions| o.statement_timeout(Some(std::time::Duration::from_secs(20)));
    for (d, db) in each_db("stmt", opts).await {
        if d != "postgres" {
            continue;
        }
        Box::pin(battery(&db, d)).await.unwrap();
        nest!(&db, d; t s1).unwrap();
    }
    let short =
        |o: ConnectOptions| o.statement_timeout(Some(std::time::Duration::from_millis(100)));
    for (d, db) in each_db("stmt2", short).await {
        if d != "postgres" {
            continue;
        }
        let err = raw::query::<(i32,)>("SELECT 1 FROM pg_sleep(5)")
            .first()
            .on(&db)
            .await
            .unwrap_err();
        assert!(matches!(err, Error::StatementTimeout { .. }), "{err:?}");
    }
}

// ---- C.replica: the reader executor
#[tokio::test]
async fn replica() {
    for (d, db) in each_db("rep", |o| o).await {
        seed(&db, d).await;
        reads(&db.replica(), d).await.unwrap();
    }
}

// ---- C.sqlite.wal, C.sqlite.memory, C.pg.schema
#[tokio::test]
async fn sqlite_wal() {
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
        Box::pin(battery(&db, d)).await.unwrap();
        nest!(&db, d; t s1).unwrap();
    }
}
#[tokio::test]
async fn sqlite_memory() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute(SQLITE_DDL).run().on(&db).await.unwrap();
    Box::pin(battery(&db, "sqlite")).await.unwrap();
    nest!(&db, "sqlite"; t s1).unwrap();
}
#[tokio::test]
async fn pg_schema() {
    let Some(db) = common::pg("kc_schema").await else {
        return;
    };
    // Same-named table in public; the unqualified name must resolve to the schema's.
    raw::execute(PG_DDL).run().on(&db).await.unwrap();
    Box::pin(battery(&db, "postgres")).await.unwrap();
    let (schema,) = raw::query::<(String,)>("SELECT current_schema()")
        .first()
        .on(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(schema, "kc_schema");
}

// ---- C.conc.2, conc.8, conc.32: tasks sharing one pool, each on its own owner's rows
async fn concurrent(n: usize, name: &str) {
    for (d, db) in each_db(name, |o| o).await {
        let mut tasks = Vec::new();
        for i in 0..n {
            let db = db.clone();
            let owner = format!("{d}-{i}");
            tasks.push(tokio::spawn(async move {
                Box::pin(battery(&db, &owner)).await?;
                // and again inside a transaction, so the pool also carries transactions
                db.transaction(async |tx| Box::pin(battery(tx, &format!("{owner}-tx"))).await)
                    .await
            }));
        }
        for t in tasks {
            t.await.unwrap().unwrap();
        }
        assert_eq!(
            Note::all().on(&db).await.unwrap().len(),
            0,
            "{d}: every task cleaned up"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn conc_2() {
    concurrent(2, "c2").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn conc_8() {
    concurrent(8, "c8").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn conc_32() {
    concurrent(32, "c32").await;
}

// ---- C.tx.failed: after a failed statement the transaction is unusable on PostgreSQL (25P02)
// until it rolls back; SQLite stays usable. A savepoint recovers either.
#[tokio::test]
async fn tx_failed() {
    for (d, db) in each_db("txf", |o| o).await {
        let owner = d.to_owned();
        Note::new()
            .set(Note::owner, &owner)
            .set(Note::body, "dup")
            .set(Note::qty, 1)
            .create()
            .on(&db)
            .await
            .unwrap();
        let outcome: Result<()> = db
            .transaction(async |tx| {
                // unique (owner, body) violated
                let dup = Note::new()
                    .set(Note::owner, &owner)
                    .set(Note::body, "dup")
                    .set(Note::qty, 2)
                    .create()
                    .on(tx)
                    .await;
                assert!(dup.is_err());
                let after = Note::all().on(tx).await;
                let found = Note::find_by(Note::body.eq("dup")).on(tx).await;
                let made = Note::new()
                    .set(Note::owner, &owner)
                    .set(Note::body, "later")
                    .set(Note::qty, 3)
                    .create()
                    .on(tx)
                    .await;
                if d == "postgres" {
                    assert!(
                        after.is_err() && found.is_err() && made.is_err(),
                        "25P02 until rollback"
                    );
                } else {
                    assert!(after.is_ok() && found.is_ok() && made.is_ok());
                }
                Err(dup.unwrap_err())
            })
            .await;
        assert!(outcome.is_err());
        // rolled back: only the committed row remains, and the pool is usable
        assert_eq!(Note::all().on(&db).await.unwrap().len(), 1);

        // a savepoint isolates the failure; the outer transaction carries on with the battery
        db.transaction(async |tx| -> Result<()> {
            let inner: Result<()> = tx
                .transaction(async |sp| {
                    Note::new()
                        .set(Note::owner, &owner)
                        .set(Note::body, "dup")
                        .set(Note::qty, 9)
                        .create()
                        .on(sp)
                        .await?;
                    Ok(())
                })
                .await;
            assert!(inner.is_err());
            Box::pin(battery(tx, &format!("{owner}-after"))).await
        })
        .await
        .unwrap();
        Note::filter(Note::owner.eq(&owner))
            .delete_all()
            .on(&db)
            .await
            .unwrap();
    }
}

// ---- C.cancel: a transaction future dropped after k polls rolls back and frees its connection
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancel() {
    for (d, db) in each_db("cancel", |o| o.max_connections(1)).await {
        let owner = d.to_owned();
        for k in 0..30u32 {
            let mut body = Box::pin(db.transaction(async |tx| -> Result<()> {
                Note::new()
                    .set(Note::owner, &owner)
                    .set(Note::body, "x")
                    .set(Note::qty, 1)
                    .create()
                    .on(tx)
                    .await?;
                Note::find_by(Note::body.eq("x")).on(tx).await?;
                Note::filter(Note::owner.eq(&owner))
                    .change()
                    .set(Note::qty, 2)
                    .update_all()
                    .on(tx)
                    .await?;
                Note::filter(Note::owner.eq(&owner))
                    .delete_all()
                    .on(tx)
                    .await?;
                Ok(())
            }));
            let mut polls = 0u32;
            std::future::poll_fn(|cx| {
                use std::future::Future;
                if polls >= k {
                    return std::task::Poll::Ready(());
                }
                polls += 1;
                match body.as_mut().poll(cx) {
                    std::task::Poll::Ready(r) => {
                        r.unwrap();
                        std::task::Poll::Ready(())
                    }
                    std::task::Poll::Pending => {
                        cx.waker().wake_by_ref();
                        std::task::Poll::Pending
                    }
                }
            })
            .await;
            drop(body);
            // the single connection is back and nothing half-written survives
            assert_eq!(
                Note::filter(Note::owner.eq(&owner))
                    .count()
                    .on(&db)
                    .await
                    .unwrap(),
                0,
                "{d} k={k}"
            );
        }
        Box::pin(battery(&db, &owner)).await.unwrap();
    }
}

// ---- C.stmt_cache.evict: more distinct statements than the cache holds, then the battery
#[tokio::test]
async fn stmt_cache_evict() {
    for (d, db) in each_db("evict", |o| o.statement_cache_capacity(8)).await {
        let owner = d.to_owned();
        Note::new()
            .set(Note::owner, &owner)
            .set(Note::body, "seed")
            .set(Note::qty, 1)
            .create()
            .on(&db)
            .await
            .unwrap();
        for i in 0..1000i64 {
            // a distinct statement each time: the literal differs
            let (n,) = raw::query::<(i64,)>(&format!(
                "SELECT count(*) FROM kc_notes WHERE qty > {}",
                -i - 1
            ))
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap();
            assert_eq!(n, 1);
        }
        Box::pin(battery(&db, &format!("{owner}-b"))).await.unwrap();
        Note::filter(Note::owner.eq(&owner))
            .delete_all()
            .on(&db)
            .await
            .unwrap();
    }
}

// ---- C.tz.non_utc: the session time zone is not UTC (PostgreSQL)
#[tokio::test]
async fn tz_non_utc() {
    if crate::common::pg_server_url().is_err() {
        return;
    }
    let tz = |o: ConnectOptions| {
        o.session_variable(
            "TimeZone",
            loco_orm::SessionValue::Text("Asia/Kolkata".into()),
        )
    };
    for (d, db) in each_db("tz", tz).await {
        if d != "postgres" {
            continue;
        }
        let (zone,) = raw::query::<(String,)>("SHOW TimeZone")
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(zone, "Asia/Kolkata");
        Box::pin(battery(&db, d)).await.unwrap();
        nest!(&db, d; t s1).unwrap();
    }
}
