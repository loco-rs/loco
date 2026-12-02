//! Proof PE (PLAN §3): one executor path. A function generic over the executor runs
//! unchanged on the pool, a dedicated connection, a transaction and a savepoint, and
//! every future involved is `Send`.
//!
//! Primary design for the transaction block is the async-closure form
//! (`db.transaction(async |tx| ..)`); it is exercised here, and its `Send`-ness is
//! pinned by `tests/ui/ok_transaction_closure_send.rs`. The boxed fallback of PLAN §2
//! (`Db::transaction_boxed`) is asserted `Send` here, so the proof holds either way.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use std::future::Future;

use loco_orm::prelude::*;
use loco_orm::raw;

#[model]
pub struct Entry {
    pub id: Id<Entry>,
    pub label: String,
    #[column(default)]
    pub hits: i32,
}

const fn assert_send<F: Future + Send>(future: F) -> F {
    future
}

/// The one path: a create, an update with an expression, a read and a count. It
/// asks only for "an executor that may write".
async fn record<E: Primary>(label: &str, db: &E) -> Result<Entry> {
    let entry = Entry::new().label(label).create(db).await?;
    let entry = entry.change().hits(Entry::hits + 1).update(db).await?;
    let again = Entry::find(entry.id, db).await?;
    assert_eq!(again, entry);
    assert_eq!(Entry::filter(Entry::label.eq(label)).count(db).await?, 1);
    Ok(entry)
}

/// A read-only path asks for less: any executor, the replica included.
async fn labels<E: Executor>(db: &E) -> Result<Vec<String>> {
    Entry::query()
        .order_by(Entry::id)
        .select(Entry::label)
        .all(db)
        .await
}

async fn setup() -> Result<Db> {
    let db = Db::connect("sqlite::memory:").await?;
    // TODO(spec §10): replace with a migration once the schema builder exists.
    raw::execute(
        "CREATE TABLE entries (id INTEGER PRIMARY KEY AUTOINCREMENT, \
         label TEXT NOT NULL, hits INTEGER NOT NULL DEFAULT 0)",
        &db,
    )
    .await?;
    Ok(db)
}

#[tokio::test]
async fn one_path_over_every_executor() -> Result<()> {
    let db = setup().await?;

    // Pool.
    let entry = assert_send(record("pool", &db)).await?;
    assert_eq!(entry.hits, 1);

    // Dedicated connection.
    {
        let connection = db.acquire().await?;
        assert_send(record("connection", &connection)).await?;
    }

    // Transaction and savepoint guards.
    {
        let tx = assert_send(db.begin()).await?;
        assert_send(record("transaction", &tx)).await?;
        {
            let savepoint = assert_send(tx.begin_savepoint()).await?;
            assert_send(record("savepoint", &savepoint)).await?;
            let nested = savepoint.begin_savepoint().await?;
            assert_send(record("nested", &nested)).await?;
            assert_send(nested.rollback()).await?;
            assert_send(savepoint.commit()).await?;
        }
        assert_send(labels(&tx)).await?;
        assert_send(tx.commit()).await?;
    }

    assert_eq!(
        labels(&db).await?,
        ["pool", "connection", "transaction", "savepoint"]
    );
    assert_eq!(
        assert_send(labels(&db.replica())).await?,
        labels(&db).await?
    );
    Ok(())
}

#[tokio::test]
async fn transaction_blocks_commit_and_roll_back() -> Result<()> {
    let db = setup().await?;

    // Ok commits.
    let kept = db
        .transaction(async |tx| {
            let entry = record("kept", tx).await?;
            Ok::<Entry, Error>(entry)
        })
        .await?;
    assert_eq!(kept.label, "kept");

    // Err rolls back and comes out unchanged.
    let outcome: Result<()> = db
        .transaction(async |tx| {
            record("lost", tx).await?;
            Err(Error::Configuration("deliberate failure".to_string()))
        })
        .await;
    assert!(matches!(outcome, Err(Error::Configuration(ref m)) if m == "deliberate failure"));

    // A failed savepoint undoes only its own work.
    db.transaction(async |tx| {
        record("outer", tx).await?;
        let inner: Result<()> = tx
            .savepoint(async |sp| {
                record("inner", sp).await?;
                Err(Error::Configuration("inner failure".to_string()))
            })
            .await;
        assert!(inner.is_err());
        tx.savepoint(async |sp| {
            record("second", sp).await?;
            Ok::<(), Error>(())
        })
        .await?;
        Ok::<(), Error>(())
    })
    .await?;

    assert_eq!(labels(&db).await?, ["kept", "outer", "second"]);
    Ok(())
}

#[tokio::test]
async fn dropping_a_guard_rolls_back() -> Result<()> {
    let db = setup().await?;
    {
        let tx = db.begin().await?;
        record("dropped", &tx).await?;
    }
    assert!(labels(&db).await?.is_empty());

    {
        let tx = db.begin().await?;
        record("kept", &tx).await?;
        {
            let savepoint = tx.begin_savepoint().await?;
            record("dropped savepoint", &savepoint).await?;
        }
        record("after", &tx).await?;
        tx.commit().await?;
    }
    assert_eq!(labels(&db).await?, ["kept", "after"]);
    Ok(())
}

#[tokio::test]
async fn boxed_transaction_block_is_send() -> Result<()> {
    let db = setup().await?;

    let entry = assert_send(db.transaction_boxed(|tx| {
        Box::pin(async move {
            let entry = record("boxed", tx).await?;
            Ok::<Entry, Error>(entry)
        })
    }))
    .await?;
    assert_eq!(entry.label, "boxed");

    let outcome: Result<()> = assert_send(db.transaction_boxed(|tx| {
        Box::pin(async move {
            record("boxed and lost", tx).await?;
            Err(Error::Configuration("deliberate failure".to_string()))
        })
    }))
    .await;
    assert!(outcome.is_err());
    assert_eq!(labels(&db).await?, ["boxed"]);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_path_runs_on_a_spawned_task() -> Result<()> {
    let db = setup().await?;

    // `tokio::spawn` needs a `Send + 'static` future: the pool handle is cloned in.
    let task = tokio::spawn({
        let db = db.clone();
        async move {
            record("spawned", &db).await?;
            let tx = db.begin().await?;
            record("spawned in a transaction", &tx).await?;
            let savepoint = tx.begin_savepoint().await?;
            record("spawned in a savepoint", &savepoint).await?;
            savepoint.commit().await?;
            tx.commit().await?;
            labels(&db).await
        }
    });
    let seen = match task.await {
        Ok(result) => result?,
        Err(join) => panic!("task failed: {join}"),
    };
    assert_eq!(
        seen,
        [
            "spawned",
            "spawned in a transaction",
            "spawned in a savepoint"
        ]
    );
    Ok(())
}
