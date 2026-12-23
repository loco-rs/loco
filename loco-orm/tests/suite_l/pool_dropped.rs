//! A caller that goes away in the middle of a statement (a visitor who closes the page): the
//! statement is stopped on the server, and nobody else gets its connection before that.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::time::{Duration, Instant};

use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

/// Longer than any test may take: a statement nobody stops is still there at the end.
const LONG: u32 = 60;

struct Setup {
    db: Db,
    /// Watches the server from outside the pool under test.
    admin: Db,
    /// Written into every statement of the test, to find them on the server.
    mark: &'static str,
}

async fn setup(mark: &'static str, max: u32) -> Option<Setup> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("pool_dropped: ORM_PG_URL is not set; skipped");
        return None;
    };
    let db = Db::connect_with(
        ConnectOptions::new(&url)
            .max_connections(max)
            .copy_threshold(Some(1000))
            .acquire_timeout(Duration::from_secs(5)),
    )
    .await
    .unwrap();
    let admin = Db::connect(&url).await.unwrap();
    Some(Setup { db, admin, mark })
}

impl Setup {
    fn sleep(&self) -> String {
        format!("SELECT pg_sleep({LONG}) /* {} */", self.mark)
    }

    /// Statements of this test the server is working on.
    async fn running(&self) -> i64 {
        let (n,): (i64,) = raw::query(&format!(
            "SELECT count(*) FROM pg_stat_activity WHERE state = 'active' \
             AND pid <> pg_backend_pid() AND query LIKE '%/* {} */%'",
            self.mark
        ))
        .one()
        .on(&self.admin)
        .await
        .unwrap();
        n
    }

    async fn until_running(&self, n: i64) {
        let started = Instant::now();
        while self.running().await != n {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "{} statements run, not {n}",
                self.running().await
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    /// The pool answers, with the right answer, well before the abandoned statement would end.
    async fn serves(&self) {
        let started = Instant::now();
        let (n,): (i32,) = raw::query("SELECT 41 + 1")
            .one()
            .on(&self.db)
            .await
            .unwrap();
        assert_eq!(n, 42);
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "{:?}",
            started.elapsed()
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_dropped_query_is_stopped_and_the_next_caller_does_not_wait_for_it() {
    let Some(t) = setup("dropped_query", 1).await else {
        return;
    };
    for write in [false, true] {
        let (db, sql) = (t.db.clone(), t.sleep());
        let leaver = tokio::spawn(async move {
            if write {
                raw::execute(&sql).run().on(&db).await.map(|_| ())
            } else {
                raw::query::<(Option<String>,)>(&sql)
                    .all()
                    .on(&db)
                    .await
                    .map(|_| ())
            }
        });
        t.until_running(1).await;
        leaver.abort();
        assert!(leaver.await.unwrap_err().is_cancelled());
        t.serves().await;
        t.until_running(0).await;
        assert_eq!(t.db.pool_status().size, 1);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_held_connection_stops_its_dropped_statement_before_the_next_one() {
    let Some(t) = setup("dropped_held", 1).await else {
        return;
    };
    let conn = t.db.acquire().await.unwrap();
    let sql = t.sleep();
    let query = raw::query::<(Option<String>,)>(&sql);
    tokio::select! {
        _ = query.all().on(&conn) => panic!("the statement ended"),
        () = t.until_running(1) => {}
    }
    let started = Instant::now();
    let (n,): (i32,) = raw::query("SELECT 7").one().on(&conn).await.unwrap();
    assert_eq!(n, 7);
    assert!(started.elapsed() < Duration::from_secs(3));
    drop(conn);
    t.serves().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_transaction_dropped_in_a_statement_rolls_back_and_frees_its_locks() {
    let Some(t) = setup("dropped_tx", 1).await else {
        return;
    };
    for sql in [
        "DROP TABLE IF EXISTS pd_rows",
        "CREATE TABLE pd_rows (id bigint PRIMARY KEY, n bigint NOT NULL)",
        "INSERT INTO pd_rows VALUES (1, 0)",
    ] {
        raw::execute(sql).run().on(&t.db).await.unwrap();
    }
    for savepoint in [false, true] {
        let (db, sql) = (t.db.clone(), t.sleep());
        let leaver = tokio::spawn(async move {
            db.transaction::<_, _, Error>(async |tx| {
                raw::execute("UPDATE pd_rows SET n = n + 1 WHERE id = 1")
                    .run()
                    .on(tx)
                    .await?;
                if savepoint {
                    tx.transaction::<_, _, Error>(async |inner| {
                        raw::execute(&sql).run().on(inner).await.map(|_| ())
                    })
                    .await
                } else {
                    raw::execute(&sql).run().on(tx).await.map(|_| ())
                }
            })
            .await
        });
        t.until_running(1).await;
        leaver.abort();
        assert!(leaver.await.unwrap_err().is_cancelled());
        // The row lock went with the transaction, and so did its write.
        raw::execute("SET lock_timeout = '3s'")
            .run()
            .on(&t.admin)
            .await
            .unwrap();
        let (n,): (i64,) = raw::query("SELECT n FROM pd_rows WHERE id = 1 FOR UPDATE")
            .one()
            .on(&t.db)
            .await
            .unwrap();
        assert_eq!(n, 0);
        t.serves().await;
        t.until_running(0).await;
    }
    raw::execute("DROP TABLE pd_rows")
        .run()
        .on(&t.db)
        .await
        .unwrap();
}

#[model(table_name = "pd_numbers")]
pub struct PdNumber {
    pub id: Id<PdNumber>,
    pub n: i32,
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stream_dropped_half_way_is_stopped() {
    let Some(t) = setup("dropped_stream", 1).await else {
        return;
    };
    // A view that gives rows without end, a few at a time.
    raw::execute("DROP VIEW IF EXISTS pd_numbers")
        .run()
        .on(&t.db)
        .await
        .unwrap();
    raw::execute(
        "CREATE VIEW pd_numbers AS SELECT generate_series(1, 2000000000)::bigint AS id, 1 AS n",
    )
    .run()
    .on(&t.db)
    .await
    .unwrap();
    let mut rows = PdNumber::filter(PdNumber::n.eq(1))
        .stream()
        .on(&t.db)
        .await
        .unwrap();
    for _ in 0..3 {
        rows.next().await.unwrap().unwrap();
    }
    drop(rows);
    t.serves().await;
    raw::execute("DROP VIEW pd_numbers")
        .run()
        .on(&t.db)
        .await
        .unwrap();
}

#[model(table_name = "pd_copies")]
pub struct PdCopy {
    pub id: Id<PdCopy>,
    pub name: String,
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_dropped_bulk_insert_stores_nothing_and_leaves_the_pool_usable() {
    let Some(t) = setup("dropped_copy", 1).await else {
        return;
    };
    // Every row takes a millisecond, so the copy is still at work when its caller goes away.
    for sql in [
        "DROP TABLE IF EXISTS pd_copies",
        "CREATE TABLE pd_copies (id bigserial PRIMARY KEY, name text NOT NULL \
         CHECK (pg_sleep(0.001) IS NOT NULL))",
    ] {
        raw::execute(sql).run().on(&t.db).await.unwrap();
    }
    let rows = (0..60_000).map(|i| PdCopy::new().set(PdCopy::name, format!("row {i}")));
    let copied = tokio::time::timeout(
        Duration::from_millis(500),
        PdCopy::insert_all(rows).run().on(&t.db),
    )
    .await;
    assert!(copied.is_err(), "the copy ended: {copied:?}");
    t.serves().await;
    let (n,): (i64,) = raw::query("SELECT count(*) FROM pd_copies")
        .one()
        .on(&t.db)
        .await
        .unwrap();
    assert_eq!(n, 0);
    raw::execute("DROP TABLE pd_copies")
        .run()
        .on(&t.db)
        .await
        .unwrap();
}

/// Many visitors leaving at once: the pool keeps its limit while it clears up, and has all its
/// room back afterwards.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn many_dropped_queries_neither_shrink_nor_overgrow_the_pool() {
    let Some(t) = setup("dropped_many", 4).await else {
        return;
    };
    for _ in 0..5 {
        let leavers: Vec<_> = (0..4)
            .map(|_| {
                let (db, sql) = (t.db.clone(), t.sleep());
                tokio::spawn(async move { raw::execute(&sql).run().on(&db).await })
            })
            .collect();
        t.until_running(4).await;
        for l in &leavers {
            l.abort();
        }
        // Every place is used again at once, with never more than four on the server.
        let next: Vec<_> = (0..4)
            .map(|_| {
                let db = t.db.clone();
                tokio::spawn(async move {
                    let conn = db.acquire().await.unwrap();
                    raw::execute("SELECT 1").run().on(&conn).await.unwrap();
                    tokio::time::sleep(Duration::from_millis(50)).await;
                })
            })
            .collect();
        assert!(t.db.pool_status().size <= 4);
        for n in next {
            tokio::time::timeout(Duration::from_secs(4), n)
                .await
                .unwrap()
                .unwrap();
        }
        assert!(t.db.pool_status().size <= 4);
        t.until_running(0).await;
    }
}
