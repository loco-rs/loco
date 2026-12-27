//! `transactions_test.rb` rows about the `COMMIT` statement (D3621): a block left early still
//! commits; a `COMMIT` that fails rolls the transaction back.
use loco_orm::exec::TxStep;
use loco_orm::{ConnectOptions, Db};
use loco_orm_conformance::fixtures::topics;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::oracle::{check_held, check_passes, Dialect};
use loco_orm_conformance::prelude::*;
use std::future::Future as _;

const FIXTURES: &[&str] = &["topics"];

/// Every statement the pool sends from now on, transaction control included.
fn record_statements(db: &Db) -> std::sync::Arc<std::sync::Mutex<Vec<String>>> {
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = std::sync::Arc::clone(&seen);
    db.on_statement(move |event| {
        sink.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(event.sql().trim().to_uppercase());
    });
    seen
}

fn count(seen: &std::sync::Mutex<Vec<String>>, word: &str) -> usize {
    seen.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .filter(|s| s.starts_with(word))
        .count()
}

async fn approve(db: &impl Primary, id: i64, value: bool) -> Result<()> {
    Topic::find(Id::new(id))
        .on(db)
        .await?
        .change()
        .set(Topic::approved, value)
        .update()
        .on(db)
        .await?;
    Ok(())
}

/// `transaction_with_shallow_return`: the inner block's work is written, then the outer block is left early
/// (`return`): the outer transaction still commits.
async fn transaction_with_shallow_return(db: &Db) -> Result<()> {
    db.transaction::<_, _, Error>(async |tx| {
        tx.transaction::<_, _, Error>(async |sp| {
            approve(sp, topics::FIRST, true).await?;
            approve(sp, topics::SECOND, false).await?;
            Ok(())
        })
        .await?;
        Ok(())
    })
    .await
}

#[tokio::test]
async fn transactions__test_successful_with_return_outside_inner_transaction() {
    // The `COMMIT` is the real one: the fixtures are committed, not held in a test transaction.
    let cx = Cx::isolated(FIXTURES).await;
    // The second topic starts approved, so the unapproving is a real change.
    approve(cx.db(), topics::SECOND, true).await.unwrap();
    let seen = record_statements(cx.db());
    transaction_with_shallow_return(cx.db()).await.unwrap();
    check_passes("L471", count(&seen, "COMMIT") >= 1);
    let first = Topic::find(Id::new(topics::FIRST))
        .on(cx.db())
        .await
        .unwrap();
    let second = Topic::find(Id::new(topics::SECOND))
        .on(cx.db())
        .await
        .unwrap();
    check_held("L473", &["assert_predicate"], first.approved == Some(true));
    check_held("L474", &["refute_predicate"], second.approved != Some(true));
}

/// `Topic.transaction { materialize_transactions }` with `commit_db_transaction` stubbed to raise: the
/// `BEGIN` goes out once, the failing `COMMIT` raises, and the transaction is rolled back once. The
/// statements are those of a `COMMIT` that fails for real (a deferred foreign key, which only the
/// `COMMIT` reports); the message is the one of a `COMMIT` armed to fail.
#[tokio::test]
async fn transactions__test_rollback_when_commit_raises() {
    let cx = Cx::isolated(FIXTURES).await;
    for sql in [
        "DROP TABLE IF EXISTS xq_cr_children",
        "DROP TABLE IF EXISTS xq_cr_parents",
        "CREATE TABLE xq_cr_parents (id INTEGER PRIMARY KEY)",
        "CREATE TABLE xq_cr_children (id INTEGER PRIMARY KEY, parent_id INTEGER NOT NULL \
         REFERENCES xq_cr_parents(id) DEFERRABLE INITIALLY DEFERRED)",
    ] {
        loco_orm::raw::execute(sql).run().on(cx.db()).await.unwrap();
    }
    let seen = record_statements(cx.db());
    let outcome = cx
        .db()
        .transaction::<_, _, Error>(async |tx| {
            loco_orm::raw::execute("INSERT INTO xq_cr_children (id, parent_id) VALUES (1, 99)")
                .run()
                .on(tx)
                .await?;
            Ok(())
        })
        .await;
    let (begun, rolled_back) = (count(&seen, "BEGIN"), count(&seen, "ROLLBACK"));
    for sql in ["DROP TABLE xq_cr_children", "DROP TABLE xq_cr_parents"] {
        loco_orm::raw::execute(sql).run().on(cx.db()).await.unwrap();
    }
    cx.db().fail_next_tx(TxStep::Commit, "OH NOES");
    let armed = cx
        .db()
        .transaction::<_, _, Error>(async |tx| tx.materialize().await)
        .await;
    check_held(
        "L1044",
        &["assert_raises"],
        outcome.is_err() && armed.is_err(),
    );
    check("L1049", &message(&armed));
    check("L1041", &begun);
    check("L1043", &rolled_back);
}

// ---- a failing BEGIN / COMMIT / ROLLBACK (Rails stubs the connection's `*_db_transaction`) ----

/// Whether the pool slot is still one of the pool's connections (Rails `connection_pool.connections.include?`).
fn in_pool(db: &Db, slot: u64) -> bool {
    db.connection_pool()
        .connections()
        .iter()
        .any(|c| c.id == slot)
}

/// The one connection of a pool, watched from outside (Rails `connection.active?` on the object the test
/// holds; the pool gives no hold on a slot it dropped).
enum Watched {
    /// The write lock its open transaction has on the file: a connection that is closed has none.
    Sqlite(WriteLock),
    /// Its backends, looked for on the server.
    Postgres { server: Db, backends: Vec<i32> },
}

impl Watched {
    /// Before the transaction, with the pool's connection open.
    async fn new(cx: &Cx) -> Self {
        fifth_title(cx.db()).await;
        match cx.dialect() {
            Dialect::Sqlite => Self::Sqlite(WriteLock::on(cx.db()).await),
            Dialect::Postgres => {
                let server = cx.second_pool().await;
                let backends = backends(&server).await;
                if backends.is_empty() {
                    panic!("no connection to watch");
                }
                Self::Postgres { server, backends }
            }
        }
    }

    /// `connection.active?`, asked for up to two seconds until the answer is no.
    async fn active(&self) -> bool {
        for _ in 0..200 {
            let closed = match self {
                Self::Sqlite(lock) => {
                    let closed = lock.take().await;
                    if closed {
                        lock.give_back().await;
                    }
                    closed
                }
                Self::Postgres {
                    server,
                    backends: watched,
                } => {
                    let now = backends(server).await;
                    !watched.iter().any(|pid| now.contains(pid))
                }
            };
            if closed {
                return false;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        true
    }
}

/// The server processes of the other connections to the database.
async fn backends(server: &Db) -> Vec<i32> {
    let sql = "SELECT pid FROM pg_stat_activity WHERE datname = current_database() \
               AND backend_type = 'client backend' AND pid <> pg_backend_pid()";
    let rows = raw::query::<(i32,)>(sql).all().on(server).await.unwrap();
    rows.into_iter().map(|(pid,)| pid).collect()
}

/// `topic.update(title: ..)` inside a transaction that is then rolled back (`raise ActiveRecord::Rollback`).
async fn update_then_roll_back(db: &Db, title: &str) -> Result<()> {
    db.transaction::<_, _, Error>(async |tx| {
        approve_title(tx, title).await?;
        tx.set_rollback_only();
        Ok(())
    })
    .await
}

async fn approve_title(db: &impl Primary, title: &str) -> Result<()> {
    Topic::find(Id::new(topics::FIFTH))
        .on(db)
        .await?
        .change()
        .set(Topic::title, Some(title.to_owned()))
        .update()
        .on(db)
        .await?;
    Ok(())
}

/// The message of the failure the fault raised.
fn message<T>(outcome: &Result<T>) -> Option<String> {
    match outcome {
        Err(Error::Configuration(m)) => Some(m.clone()),
        _ => None,
    }
}

async fn fifth_title(db: &Db) -> Option<String> {
    Topic::find(Id::new(topics::FIFTH))
        .on(db)
        .await
        .unwrap()
        .title
}

#[tokio::test]
async fn transactions__test_rollback_dirty_changes_even_with_raise_during_rollback_removes_from_pool(
) {
    let cx = Cx::isolated_file(FIXTURES).await;
    let connection = Watched::new(&cx).await;
    cx.db().fail_next_tx(TxStep::Rollback, "rollback failed");
    let _ = update_then_roll_back(cx.db(), "Rails is broken").await;
    let slot = cx.db().tx_fault_fired(TxStep::Rollback).await;
    check_held("L245", &["refute"], !connection.active().await);
    check_held("L246", &["refute"], !in_pool(cx.db(), slot));
}

#[tokio::test]
async fn transactions__test_rollback_dirty_changes_even_with_raise_during_rollback_doesnt_commit_transaction(
) {
    let cx = Cx::isolated_file(FIXTURES).await;
    cx.db().fail_next_tx(TxStep::Rollback, "rollback failed");
    let _ = update_then_roll_back(cx.db(), "Rails is broken").await;
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            Topic::find(Id::new(topics::FIFTH))
                .on(tx)
                .await?
                .change()
                .set(Topic::content, Some("Ruby on Rails - modified".to_owned()))
                .update()
                .on(tx)
                .await?;
            Ok(())
        })
        .await
        .unwrap();
    check("L268", &fifth_title(cx.db()).await);
}

#[tokio::test]
async fn transactions__test_connection_removed_from_pool_when_commit_raises_and_rollback_raises() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let connection = Watched::new(&cx).await;
    cx.db().fail_next_tx(TxStep::Commit, "commit failed");
    cx.db().fail_next_tx(TxStep::Rollback, "rollback failed");
    let outcome = cx
        .db()
        .transaction::<_, _, Error>(async |tx| approve_title(tx, "Updated title").await)
        .await;
    let slot = cx.db().tx_fault_fired(TxStep::Rollback).await;
    check_held("L279", &["assert_raises"], outcome.is_err());
    check("L288", &message(&outcome));
    check_held("L289", &["refute"], !connection.active().await);
    check_held("L290", &["refute"], !in_pool(cx.db(), slot));
    check("L291", &fifth_title(cx.db()).await);
}

#[tokio::test]
async fn transactions__test_connection_removed_from_pool_when_begin_raises_after_successfully_beginning_a_transaction(
) {
    let cx = Cx::isolated_file(FIXTURES).await;
    let connection = Watched::new(&cx).await;
    // `connection.disable_lazy_transactions!`: the BEGIN goes out before the first write.
    let _ = cx.db().raw_connection();
    cx.db().fail_next_tx(TxStep::Begin, "begin failed");
    let outcome = cx.db().transaction::<_, _, Error>(async |_| Ok(())).await;
    let slot = cx.db().tx_fault_fired(TxStep::Begin).await;
    check_held("L302", &["assert_raises"], outcome.is_err());
    check("L307", &message(&outcome));
    check_held("L308", &["refute"], !connection.active().await);
    check_held("L309", &["refute"], !in_pool(cx.db(), slot));
    cx.db().enable_lazy_transactions();
}

/// SQLite's write lock on the file of a test, taken and given back at will.
struct WriteLock {
    connection: loco_orm::exec::Connection,
    own: String,
}

impl WriteLock {
    /// loco-orm lets the writers of one file go one after the other. This connection is out of that turn: its own
    /// file is another one, and the test's is attached.
    async fn on(db: &Db) -> Self {
        let sql = "SELECT file FROM pragma_database_list WHERE name = 'main'";
        let (file,) = raw::query::<(String,)>(sql).one().on(db).await.unwrap();
        let own = format!("{file}-lock");
        let options = ConnectOptions::new(format!("sqlite://{own}?mode=rwc")).max_connections(1);
        let connection = Db::connect_with(options)
            .await
            .unwrap()
            .acquire()
            .await
            .unwrap();
        for sql in [
            "PRAGMA busy_timeout = 0".to_owned(),
            format!("ATTACH '{file}' AS file"),
        ] {
            raw::execute(&sql).run().on(&connection).await.unwrap();
        }
        Self { connection, own }
    }

    /// Whether nobody else had it.
    async fn take(&self) -> bool {
        let taken = raw::execute("BEGIN IMMEDIATE")
            .run()
            .on(&self.connection)
            .await;
        match taken {
            Ok(_) => true,
            Err(Error::StatementTimeout { .. }) => false,
            Err(other) => panic!("{other:?}"),
        }
    }

    async fn give_back(&self) {
        raw::execute("ROLLBACK")
            .run()
            .on(&self.connection)
            .await
            .unwrap();
    }
}

impl Drop for WriteLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.own);
    }
}

/// Another pool on the test's PostgreSQL database, through a relay on this thread: no answer arrives while the
/// thread is polling something else.
async fn relayed(cx: &Cx) -> Db {
    let sql = "SELECT current_database()::text";
    let (name,) = raw::query::<(String,)>(sql)
        .one()
        .on(cx.db())
        .await
        .unwrap();
    let url = std::env::var("ORM_PG_URL").expect("ORM_PG_URL");
    let (user, rest) = url.split_once('@').expect("a user in ORM_PG_URL");
    let host = rest.split('/').next().unwrap_or(rest);
    let server = if host.contains(':') {
        host.to_owned()
    } else {
        format!("{host}:5432")
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut client, _)) = listener.accept().await {
            let mut server = tokio::net::TcpStream::connect(&server).await.unwrap();
            tokio::spawn(async move {
                let _ = tokio::io::copy_bidirectional(&mut client, &mut server).await;
            });
        }
    });
    let url = format!("{user}@127.0.0.1:{port}/{name}?sslmode=disable");
    Db::connect_with(ConnectOptions::new(url).max_connections(2))
        .await
        .unwrap()
}

/// Whether a transaction is open in the database, waited for up to a fifth of a second.
async fn transaction_opens(cx: &Cx, lock: Option<&WriteLock>) -> bool {
    for _ in 0..40 {
        if let Some(lock) = lock {
            if !lock.take().await {
                return true;
            }
            lock.give_back().await;
        } else {
            let sql = "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() \
                       AND state = 'idle in transaction'";
            let (open,) = raw::query::<(i64,)>(sql).one().on(cx.db()).await.unwrap();
            if open > 0 {
                return true;
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    false
}

/// The thread that is in `BEGIN` is killed: here the task's future is dropped when the database has begun the
/// transaction and the task has not heard.
#[tokio::test]
async fn transactions__test_connection_removed_from_pool_when_thread_killed_in_begin_after_successfully_beginning_a_transaction(
) {
    let cx = Cx::isolated_file(FIXTURES).await;
    // The `BEGIN` is not answered while the block is polled: on SQLite somebody else has the write lock then, on
    // PostgreSQL the answer has to pass a task of this thread.
    let (db, lock) = match Dialect::current() {
        Dialect::Sqlite => (cx.db().clone(), Some(WriteLock::on(cx.db()).await)),
        Dialect::Postgres => (relayed(&cx).await, None),
    };
    // The connection is open before the transaction, so the first thing the block waits for is its `BEGIN`.
    fifth_title(&db).await;
    let connection = match cx.dialect() {
        Dialect::Sqlite => Watched::new(&cx).await,
        Dialect::Postgres => {
            let sql = "SELECT pg_backend_pid()";
            let (pid,) = raw::query::<(i32,)>(sql).one().on(&db).await.unwrap();
            Watched::Postgres {
                server: cx.db().clone(),
                backends: vec![pid],
            }
        }
    };
    // `connection.disable_lazy_transactions!`
    let _ = db.raw_connection();
    let began = std::cell::Cell::new(false);
    let mut block = Box::pin(db.transaction::<_, (), Error>(async |_| {
        began.set(true);
        std::future::pending().await
    }));
    // Until the database has begun the transaction and the block, not polled again, does not know.
    loop {
        if let Some(lock) = &lock
            && !lock.take().await
        {
            panic!("the file is locked before the `BEGIN`");
        }
        let polled =
            std::future::poll_fn(|context| std::task::Poll::Ready(block.as_mut().poll(context)))
                .await;
        if polled.is_ready() || began.get() {
            panic!("the `BEGIN` was answered");
        }
        if let Some(lock) = &lock {
            lock.give_back().await;
        }
        if transaction_opens(&cx, lock.as_ref()).await {
            break;
        }
    }
    let connections = db.connection_pool().connections();
    let slot = connections.iter().find(|c| c.in_use).unwrap().id;
    drop(block);
    for _ in 0..200 {
        if !in_pool(&db, slot) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    check_held("L331", &["refute"], !connection.active().await);
    check_held("L332", &["refute"], !in_pool(&db, slot));
    db.enable_lazy_transactions();
}
