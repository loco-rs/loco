//! The statements of a transaction run on the calling thread or on the connection's worker. Whichever
//! it is, they do and answer the same, and a transaction that SQLite has ended stores nothing.
#![cfg(feature = "sqlite")]

use crate::scratch;
use loco_orm::connection_pool::transactions_on_worker;
use loco_orm::{raw, ConnectOptions, Db, Result, TxOptions};
use std::cell::Cell;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The switch is for the whole process: one test at a time has it.
static SWITCH: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Run `$body` with the statements on the calling thread, then on the worker.
macro_rules! on_both {
    ($worker:ident => $body:block) => {{
        let _switch = SWITCH.lock().await;
        for $worker in [false, true] {
            transactions_on_worker($worker);
            $body
        }
        transactions_on_worker(cfg!(loco_orm_sqlite_worker));
    }};
}

macro_rules! exec {
    ($on:expr, $sql:expr) => {
        raw::execute($sql).run().on($on).await
    };
}

macro_rules! put {
    ($on:expr, $v:expr) => {
        exec!($on, &format!("INSERT INTO t (v) VALUES ('{}')", $v))
    };
}

/// A database file, removed on drop.
struct File(scratch::Scratch);

impl File {
    fn new(name: &str) -> Self {
        let name = format!("loco-orm-tx-{}-{name}.db", std::process::id());
        Self(scratch::path(name))
    }

    fn url(&self) -> String {
        format!("sqlite://{}?mode=rwc", self.0.display())
    }
}

async fn open(url: &str, connections: u32) -> Db {
    let options = ConnectOptions::new(url).max_connections(connections);
    Db::connect_with(options).await.unwrap()
}

async fn table(name: &str, connections: u32) -> (Db, File) {
    let file = File::new(name);
    let db = open(&file.url(), connections).await;
    exec!(
        &db,
        "CREATE TABLE t (id INTEGER PRIMARY KEY, v TEXT UNIQUE)"
    )
    .unwrap();
    (db, file)
}

async fn count(db: &Db) -> u64 {
    exec!(db, "UPDATE t SET id = id").unwrap()
}

const SCHEMA: &[&str] = &[
    "CREATE TABLE p (id INTEGER PRIMARY KEY)",
    "CREATE TABLE t (id INTEGER PRIMARY KEY, u TEXT UNIQUE, n INTEGER NOT NULL DEFAULT 0, \
     c INTEGER CHECK (c < 10), p INTEGER REFERENCES p(id), \
     d INTEGER REFERENCES p(id) DEFERRABLE INITIALLY DEFERRED, b BLOB)",
    "CREATE TABLE s (id INTEGER PRIMARY KEY, n INTEGER) STRICT",
    "CREATE TABLE a (x INTEGER)",
    "CREATE TABLE r (x INTEGER)",
    "CREATE TABLE f (x INTEGER)",
    "CREATE TRIGGER ta BEFORE INSERT ON a BEGIN SELECT RAISE(ABORT, 'no abort'); END",
    "CREATE TRIGGER tr BEFORE INSERT ON r BEGIN SELECT RAISE(ROLLBACK, 'no rollback'); END",
    "CREATE TRIGGER tf AFTER INSERT ON f BEGIN SELECT RAISE(FAIL, 'no fail'); END",
    "INSERT INTO p VALUES (1)",
    "INSERT INTO t (id, u) VALUES (1, 'one')",
];

/// Overwrite pages in the middle of the file.
async fn spoil(db: Db, file: &File) -> Db {
    for i in 0..200 {
        let sql = format!("INSERT INTO t (u, b) VALUES ('c{i}', zeroblob(900))");
        exec!(&db, &sql).unwrap();
    }
    exec!(&db, "PRAGMA wal_checkpoint(TRUNCATE)").unwrap();
    db.close().await;
    let mut bytes = std::fs::read(&*file.0).unwrap();
    bytes[12 * 4096..50 * 4096].fill(0x5a);
    std::fs::write(&*file.0, bytes).unwrap();
    open(&file.url(), 1).await
}

/// What each step of a transaction answers: an insert, `sql`, a savepoint with another insert, one more
/// insert and the commit; and which rows are there afterwards.
async fn answers(name: &str, before: &[&str], sql: &str, worker: bool) -> Vec<String> {
    let file = File::new(&format!("{name}-{worker}"));
    let mut db = open(&file.url(), 1).await;
    for sql in SCHEMA {
        exec!(&db, sql).unwrap();
    }
    if name.starts_with("corrupt") {
        db = spoil(db, &file).await;
    }
    for sql in before {
        exec!(&db, sql).unwrap();
    }
    let mut out = Vec::new();
    let tx = match db.begin().await {
        Ok(tx) => tx,
        Err(error) => return vec![format!("begin {:?}", error.to_string())],
    };
    let first = exec!(&tx, "INSERT INTO t (id, u) VALUES (50, 'first')");
    out.push(format!("first {first:?}"));
    out.push(format!("hit {:?}", exec!(&tx, sql)));
    match tx.savepoint("one").await {
        Ok(inner) => {
            let nested = exec!(&inner, "INSERT INTO t (id, u) VALUES (52, 'nested')");
            out.push(format!("nested {nested:?}"));
            out.push(format!("back {:?}", inner.rollback_to().await));
            out.push(format!("release {:?}", inner.release().await));
        }
        Err(error) => out.push(format!("savepoint {error:?}")),
    }
    let next = exec!(&tx, "INSERT INTO t (id, u) VALUES (51, 'next')");
    out.push(format!("next {next:?}"));
    out.push(format!("commit {:?}", tx.commit().await));
    for id in 50..53 {
        let left = exec!(&db, &format!("UPDATE t SET n = 1 WHERE id = {id}"));
        out.push(format!("left {id} {left:?}"));
    }
    // The pool is another one each time.
    for line in &mut out {
        while let Some(from) = line.find("connection_pool: Some(") {
            let to = from + line[from..].find(')').unwrap();
            line.replace_range(from..=to, "");
        }
    }
    out
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_failure_is_the_same_on_both_threads() {
    let rows = (0..900).map(|i| format!("('b{i}')")).collect::<Vec<_>>();
    let many = format!("INSERT INTO t (u) VALUES {}", rows.join(","));
    let small: &[&str] = &["PRAGMA max_page_count = 30"];
    let cases: &[(&str, &[&str], &str)] = &[
        ("fine", &[], "INSERT INTO t (u) VALUES ('ok')"),
        ("unique", &[], "INSERT INTO t (u) VALUES ('one')"),
        ("pk", &[], "INSERT INTO t (id, u) VALUES (1, 'z')"),
        ("not_null", &[], "INSERT INTO t (n) VALUES (NULL)"),
        ("check", &[], "INSERT INTO t (c) VALUES (11)"),
        ("fk", &[], "INSERT INTO t (p) VALUES (77)"),
        (
            "fk_delete",
            &["INSERT INTO t (id, p) VALUES (5, 1)"],
            "DELETE FROM p WHERE id = 1",
        ),
        ("deferred_fk", &[], "INSERT INTO t (d) VALUES (77)"),
        ("strict", &[], "INSERT INTO s (n) VALUES ('word')"),
        ("mismatch", &[], "INSERT INTO t (id) VALUES ('word')"),
        ("raise_abort", &[], "INSERT INTO a VALUES (1)"),
        ("raise_rollback", &[], "INSERT INTO r VALUES (1)"),
        ("raise_fail", &[], "INSERT INTO f VALUES (1)"),
        (
            "or_rollback",
            &[],
            "INSERT OR ROLLBACK INTO t (u) VALUES ('one')",
        ),
        (
            "or_fail",
            &[],
            "INSERT OR FAIL INTO t (u) VALUES ('q'), ('one')",
        ),
        (
            "or_ignore",
            &[],
            "INSERT OR IGNORE INTO t (u) VALUES ('one')",
        ),
        (
            "or_replace",
            &[],
            "INSERT OR REPLACE INTO t (u) VALUES ('one')",
        ),
        (
            "upsert",
            &[],
            "INSERT INTO t (id, u) VALUES (1, 'n') ON CONFLICT (id) DO UPDATE SET u = 'm'",
        ),
        ("syntax", &[], "INSERT INTTO t"),
        ("no_table", &[], "INSERT INTO nope VALUES (1)"),
        ("no_column", &[], "UPDATE t SET nope = 1 WHERE id = 1"),
        ("full", small, "INSERT INTO t (b) VALUES (zeroblob(900000))"),
        (
            "too_big",
            &[],
            "INSERT INTO t (b) VALUES (zeroblob(2000000000))",
        ),
        ("many", &[], &many),
        (
            "overflow",
            &[],
            "UPDATE t SET n = abs(-9223372036854775808) WHERE id = 1",
        ),
        ("corrupt", &[], "UPDATE t SET n = n + 1 WHERE id = 150"),
        (
            "corrupt_insert",
            &[],
            "INSERT INTO t (u, b) VALUES ('c1000', zeroblob(900))",
        ),
        ("rollback_text", &[], "ROLLBACK"),
        ("commit_text", &[], "COMMIT"),
        (
            "query_only",
            &["PRAGMA query_only = 1"],
            "INSERT INTO t (u) VALUES ('ok')",
        ),
        ("read", &[], "SELECT count(*) FROM t"),
    ];
    let mut told = Vec::new();
    on_both!(worker => {
        let mut all = Vec::new();
        for (name, before, sql) in cases {
            all.push((*name, answers(name, before, sql, worker).await));
        }
        told.push(all);
    });
    for ((name, direct), (_, worker)) in told[0].iter().zip(&told[1]) {
        assert_eq!(direct, worker, "{name}");
    }
    for name in ["raise_rollback", "or_rollback", "full", "rollback_text"] {
        let (_, said) = told[0].iter().find(|(n, _)| *n == name).unwrap();
        let end = said.iter().find(|line| line.starts_with("commit")).unwrap();
        assert!(end.contains("Err"), "{name}: {said:?}");
        for id in 50..53 {
            assert!(
                said.contains(&format!("left {id} Ok(0)")),
                "{name}: {said:?}"
            );
        }
    }
    let (_, said) = told[0].iter().find(|(n, _)| *n == "deferred_fk").unwrap();
    assert!(said
        .iter()
        .any(|line| line.starts_with("commit Err(ForeignKeyViolation")));
}

/// A text of several statements can end the transaction after its first word. What comes next is refused, or the
/// rollback would leave it stored.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nothing_is_written_after_a_text_that_ended_the_transaction() {
    on_both!(worker => {
        for end in ["COMMIT", "ROLLBACK"] {
            let (db, _file) = table(&format!("ended-{end}-{worker}"), 1).await;
            put!(&db, "a").unwrap();
            let tx = db.begin().await.unwrap();
            put!(&tx, "b").unwrap();
            exec!(&tx, &format!("INSERT INTO t (v) VALUES ('c'); {end}")).unwrap();
            let after = put!(&tx, "d");
            assert!(after.is_err(), "{end} {worker}: {after:?}");
            drop(tx.rollback().await);
            let kept = if end == "COMMIT" { 3 } else { 1 };
            assert_eq!(count(&db).await, kept, "{end} {worker}");
            assert_eq!(exec!(&db, "UPDATE t SET id = id WHERE v = 'd'").unwrap(), 0);
        }
    });
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_transaction_dropped_anywhere_leaves_nothing() {
    on_both!(worker => {
        let (db, _file) = table(&format!("drop-{worker}"), 2).await;
        for k in 0..60 {
            let mut work = Box::pin(async {
                let tx = db.begin().await?;
                for i in 0..4 {
                    put!(&tx, format!("{k}-{i}"))?;
                    tokio::task::yield_now().await;
                }
                if k % 2 == 0 {
                    return tx.rollback().await;
                }
                std::future::pending::<Result<()>>().await
            });
            for _ in 0..k {
                if std::future::poll_fn(|cx| std::task::Poll::Ready(work.as_mut().poll(cx))).await.is_ready() {
                    break;
                }
                tokio::task::yield_now().await;
            }
            drop(work);
            assert_eq!(count(&db).await, 0, "after {k} polls");
        }
        let tx = db.begin().await.unwrap();
        put!(&tx, "kept").unwrap();
        tx.commit().await.unwrap();
        assert_eq!(count(&db).await, 1);
    });
}

/// The caller of a long write gives up. SQLite may then have rolled back: what follows is part of the
/// transaction or refused, never stored alone.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nothing_is_stored_alone_after_a_statement_was_given_up() {
    on_both!(worker => {
        let (db, file) = table(&format!("given-up-{worker}"), 1).await;
        exec!(&db, "INSERT INTO t (v) WITH RECURSIVE k(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM k \
                    WHERE i < 50000) SELECT 'title ' || i FROM k").unwrap();
        for wait in [0, 1, 5, 20] {
            // A connection leaves the transactions after a long one to the worker.
            let db = open(&file.url(), 1).await;
            let tx = db.begin().await.unwrap();
            put!(&tx, "before").unwrap();
            let long = raw::execute("UPDATE t SET v = v || 'x'").run().on(&tx);
            let _ = tokio::time::timeout(Duration::from_millis(wait), long).await;
            let after = put!(&tx, "after");
            let end = tx.commit().await;
            let left = exec!(&db, "DELETE FROM t WHERE v LIKE 'before%' OR v = 'after'").unwrap();
            let stored = if end.is_ok() { 1 + u64::from(after.is_ok()) } else { 0 };
            assert_eq!(left, stored, "{wait} ms: {after:?} {end:?}");
        }
    });
}

/// The same where the write that was given up ends the transaction at its last row: what follows
/// waits for that before it asks whether the transaction is still open.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nothing_is_stored_alone_after_a_given_up_statement_rolled_back() {
    on_both!(worker => {
        let (db, file) = table(&format!("given-up-rollback-{worker}"), 1).await;
        put!(&db, "taken").unwrap();
        let mut refused = 0;
        for wait in [0, 1, 5, 20] {
            let db = open(&file.url(), 1).await;
            let tx = db.begin().await.unwrap();
            put!(&tx, "before").unwrap();
            let long = raw::execute(
                "INSERT OR ROLLBACK INTO t (v) WITH RECURSIVE k(i) AS (SELECT 1 UNION ALL SELECT i + 1 \
                 FROM k WHERE i < 100000) SELECT 'title ' || i FROM k UNION ALL SELECT 'taken'",
            )
            .run()
            .on(&tx);
            let _ = tokio::time::timeout(Duration::from_millis(wait), long).await;
            let after = put!(&tx, "after");
            let end = tx.commit().await;
            let left = exec!(&db, "DELETE FROM t WHERE v <> 'taken'").unwrap();
            let stored = if end.is_ok() { 1 + u64::from(after.is_ok()) } else { 0 };
            assert_eq!(left, stored, "{wait} ms: {after:?} {end:?}");
            refused += u8::from(end.is_err());
        }
        assert!(refused > 0, "no statement ended its transaction");
    });
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn savepoints_and_callbacks() {
    on_both!(worker => {
        let (db, file) = table(&format!("save-{worker}"), 1).await;
        let ran = Arc::new(AtomicU32::new(0));
        let note = || {
            let ran = Arc::clone(&ran);
            move || { ran.fetch_add(1, Ordering::SeqCst); }
        };
        let tx = db.begin().await.unwrap();
        tx.after_commit(note());
        put!(&tx, "a").unwrap();
        {
            let inner = tx.begin_savepoint().await.unwrap();
            put!(&inner, "b").unwrap();
        }
        put!(&tx, "b").unwrap();
        let inner = tx.savepoint("one").await.unwrap();
        put!(&inner, "c").unwrap();
        assert!(put!(&inner, "a").is_err());
        inner.rollback_to().await.unwrap();
        put!(&inner, "c").unwrap();
        inner.release().await.unwrap();
        tx.commit().await.unwrap();
        assert_eq!((count(&db).await, ran.load(Ordering::SeqCst)), (3, 1));

        // SQLite has ended the transaction: the commit fails and calls nothing back.
        let db = open(&file.url(), 1).await;
        let tx = db.begin().await.unwrap();
        tx.after_commit(note());
        put!(&tx, "d").unwrap();
        exec!(&tx, "INSERT OR ROLLBACK INTO t (v) VALUES ('a')").unwrap_err();
        tx.commit().await.unwrap_err();
        assert_eq!((count(&db).await, ran.load(Ordering::SeqCst)), (3, 1));

        // The same with a rollback, which has what it asks for.
        let db = open(&file.url(), 1).await;
        let tx = db.begin().await.unwrap();
        exec!(&tx, "INSERT OR ROLLBACK INTO t (v) VALUES ('a')").unwrap_err();
        tx.rollback().await.unwrap();

        let db = open(&file.url(), 1).await;
        let gone = tokio::spawn({
            let (task, called) = (db.clone(), note());
            async move {
                let tx = task.begin().await.unwrap();
                tx.after_commit(called);
                put!(&tx, "d").unwrap();
                let none: Option<u8> = std::hint::black_box(None);
                none.expect("a panic between two statements");
                tx.commit().await.unwrap();
            }
        });
        assert!(gone.await.unwrap_err().is_panic());
        assert_eq!((count(&db).await, ran.load(Ordering::SeqCst)), (3, 1));
    });
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn read_only() {
    let mut told = Vec::new();
    on_both!(worker => {
        let (db, file) = table(&format!("read-{worker}"), 1).await;
        put!(&db, "a").unwrap();
        let mut said = Vec::new();
        let reads = open(&file.url().replace("rwc", "ro"), 1).await;
        match reads.begin().await {
            Ok(tx) => {
                said.push(format!("{:?}", put!(&tx, "b").is_err()));
                said.push(format!("{:?}", tx.commit().await));
            }
            Err(error) => said.push(format!("{:?}", std::mem::discriminant(&error))),
        }
        match db.begin_with(TxOptions::new().read_only()).await {
            Ok(tx) => {
                said.push(format!("{:?}", put!(&tx, "c").is_err()));
                said.push(format!("{:?}", tx.rollback().await));
            }
            Err(error) => said.push(format!("{:?}", std::mem::discriminant(&error))),
        }
        assert_eq!(count(&db).await, 1);
        told.push(said);
    });
    assert_eq!(told[0], told[1]);
}

/// The longest time the only thread of the runtime was not given back while `work` ran.
async fn longest_hold(work: impl Future<Output = ()>) -> Duration {
    let most = Cell::new(Duration::ZERO);
    let ticks = async {
        loop {
            let since = Instant::now();
            tokio::task::yield_now().await;
            most.set(most.get().max(since.elapsed()));
        }
    };
    tokio::select! { () = ticks => {}, () = work => {} }
    most.get()
}

#[tokio::test]
async fn a_lock_is_not_waited_for_on_the_calling_thread() {
    on_both!(worker => {
        // At the `BEGIN`.
        let (db, file) = table(&format!("busy-{worker}"), 4).await;
        let other = open(&file.url(), 1).await;
        let hold = other.begin().await.unwrap();
        put!(&hold, "held").unwrap();
        let held = longest_hold(async {
            let work = async {
                let tx = db.begin().await.unwrap();
                put!(&tx, "waited").unwrap();
                tx.commit().await.unwrap();
            };
            let free = async {
                tokio::time::sleep(Duration::from_millis(400)).await;
                hold.commit().await.unwrap();
            };
            tokio::join!(work, free);
        }).await;
        assert!(held < Duration::from_millis(200), "{held:?}");
        assert_eq!(count(&db).await, 2);
    });
}

/// Without a WAL a `COMMIT` waits for readers. It stays open meanwhile and can be repeated.
#[tokio::test]
async fn a_commit_that_meets_a_reader() {
    on_both!(worker => {
                let file = File::new(&format!("busy-commit-{worker}"));
                let options = |wait: &str| ConnectOptions::new(file.url())
                    .max_connections(1)
                    .pragma("journal_mode", "memory")
                    .pragma("synchronous", "off")
                    .pragma("busy_timeout", wait);
                let db = Db::connect_with(options("3000")).await.unwrap();
                exec!(&db, "CREATE TABLE t (id INTEGER PRIMARY KEY, v TEXT UNIQUE)").unwrap();
                let other = Db::connect_with(options("0")).await.unwrap();
                for db in [&db, &other] {
                    // Its reads stay on its only connection from here on.
                    exec!(db, "CREATE TEMP TABLE own (id INTEGER)").unwrap();
                }

                exec!(&other, "BEGIN").unwrap();
        raw::select_all("SELECT * FROM t").run().on(&other).await.unwrap();
                let since = Instant::now();
    let held = longest_hold(async {
                    let work = async {
                        let tx = db.begin().await.unwrap();
                        put!(&tx, "waited").unwrap();
                        tx.commit().await.unwrap();
                    };
                    let free = async {
                        tokio::time::sleep(Duration::from_millis(400)).await;
                        exec!(&other, "ROLLBACK").unwrap();
                    };
                    tokio::join!(work, free);
                }).await;
                assert!(held < Duration::from_millis(200), "{held:?}");
    assert!(since.elapsed() > Duration::from_millis(300), "it waited");

                // One that is not free in time: the commit fails, and nothing is stored later.
                exec!(&db, "BEGIN").unwrap();
        raw::select_all("SELECT * FROM t").run().on(&db).await.unwrap();
                let ran = Arc::new(AtomicU32::new(0));
                let tx = other.begin().await.unwrap();
                let called = Arc::clone(&ran);
                tx.after_commit(move || { called.fetch_add(1, Ordering::SeqCst); });
                put!(&tx, "late").unwrap();
                let error = tx.commit().await.unwrap_err();
                assert!(format!("{error:?}").contains("DatabaseLocked"), "{error:?}");
                exec!(&db, "ROLLBACK").unwrap();
                assert_eq!((count(&db).await, ran.load(Ordering::SeqCst)), (1, 0));
            });
}

/// Statements that work for long go to the worker, whatever they do to the transaction.
#[tokio::test]
async fn a_long_statement_does_not_hold_the_calling_thread() {
    on_both!(worker => {
        let (db, file) = table(&format!("long-{worker}"), 1).await;
        exec!(&db, "INSERT INTO t (v) WITH RECURSIVE k(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM k \
                    WHERE i < 200000) SELECT 'title ' || i FROM k").unwrap();
        for sql in [
            "SELECT count(*) FROM t WHERE v LIKE '%q%'",
            "SELECT v FROM t ORDER BY substr(v, 9), id LIMIT 3",
            "SELECT count(*) FROM t",
            "UPDATE t SET v = v || 'x'",
            "DELETE FROM t WHERE v LIKE '%7x'",
            "INSERT INTO t (v) SELECT v || 'y' FROM t",
            "DELETE FROM t",
        ] {
            // A connection leaves the transactions after a long one to the worker.
            let db = open(&file.url(), 1).await;
            let held = longest_hold(async {
                let tx = db.begin().await.unwrap();
                put!(&tx, "mine").unwrap();
                raw::select_all(sql).run().on(&tx).await.unwrap();
                put!(&tx, "mine too").unwrap();
                tx.rollback().await.unwrap();
            }).await;
            assert!(held < Duration::from_millis(60), "{held:?} {sql}");
        }
        assert_eq!(count(&db).await, 200_000);
    });
}

/// Many tasks, each moving between threads while its transaction is open.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn transactions_that_move_between_threads() {
    const TASKS: u64 = 64;
    const EACH: u64 = 50;
    on_both!(worker => {
        let (db, _file) = table(&format!("move-{worker}"), 8).await;
        exec!(&db, "CREATE TABLE sums (id INTEGER PRIMARY KEY, n INTEGER)").unwrap();
        exec!(&db, "INSERT INTO sums VALUES (1, 0), (2, 0)").unwrap();
        let tasks = (0..TASKS).map(|task| {
            let db = db.clone();
            tokio::spawn(async move {
                for i in 0..EACH {
                    let tx = db.begin().await.unwrap();
                    put!(&tx, format!("{task}-{i}")).unwrap();
                    tokio::task::yield_now().await;
                    if i % 7 == 0 {
                        // It walks the table: for the worker.
                        exec!(&tx, "UPDATE sums SET n = n + 1").unwrap();
                    } else {
                        for id in 1..3 {
                            let sql = format!("UPDATE sums SET n = n + 1 WHERE id = {id}");
                            assert_eq!(exec!(&tx, &sql).unwrap(), 1);
                            tokio::task::yield_now().await;
                        }
                    }
                    let inner = tx.begin_savepoint().await.unwrap();
                    put!(&inner, format!("{task}-{i}-inner")).unwrap();
                    tokio::task::yield_now().await;
                    inner.rollback().await.unwrap();
                    match i % 5 {
                        0 => tx.rollback().await.unwrap(),
                        1 => drop(tx),
                        _ => tx.commit().await.unwrap(),
                    }
                }
            })
        });
        for task in tasks.collect::<Vec<_>>() {
            task.await.unwrap();
        }
        let stored = TASKS * EACH / 5 * 3;
        assert_eq!(count(&db).await, stored);
        let sums = format!("UPDATE sums SET n = n WHERE n = {stored}");
        assert_eq!(exec!(&db, &sums).unwrap(), 2);
    });
}

/// The disk refuses to take a `COMMIT`: SQLite rolls back, the caller hears why, and nothing is stored by
/// a second try. In a process of its own, whose files may not grow past a size.
#[cfg(target_os = "linux")] // needs `ulimit -f`
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_commit_the_disk_refuses() {
    const CHILD: &str = "LOCO_ORM_TEST_SMALL_FILES";
    if std::env::var_os(CHILD).is_none() {
        let name = "sqlite_transactions::a_commit_the_disk_refuses";
        let out = std::process::Command::new("bash")
            .args([
                "-c",
                "trap '' XFSZ; ulimit -f 256; exec \"$0\" --exact \"$1\" --nocapture",
            ])
            .arg(std::env::current_exe().unwrap())
            .arg(name)
            .env(CHILD, "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success() && said.contains("1 passed"),
            "{said}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        return;
    }
    let mut told = Vec::new();
    on_both!(worker => {
        let (db, _file) = table(&format!("disk-{worker}"), 1).await;
        exec!(&db, "CREATE TABLE b (id INTEGER PRIMARY KEY, b BLOB)").unwrap();
        let ran = Arc::new(AtomicU32::new(0));
        let mut said = Vec::new();
        for _ in 0..12 {
            let tx = db.begin().await.unwrap();
            let called = Arc::clone(&ran);
            tx.after_commit(move || { called.fetch_add(1, Ordering::SeqCst); });
            exec!(&tx, "INSERT INTO b (b) VALUES (zeroblob(30000))").unwrap();
            said.push(tx.commit().await.map_err(|error| error.to_string()));
        }
        let stored = u32::try_from(said.iter().filter(|end| end.is_ok()).count()).unwrap();
        assert!(stored > 0 && stored < 12, "{said:?}");
        assert_eq!(ran.load(Ordering::SeqCst), stored);
        let rows = raw::select_all("SELECT id FROM b").run().on(&db).await.unwrap();
        assert_eq!(rows.len(), stored as usize);
        told.push(said);
    });
    assert_eq!(told[0], told[1]);
}
