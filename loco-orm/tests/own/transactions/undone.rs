//! What a `Saved` answers once its write was rolled back, and what else waits for a rollback or a level.
use loco_orm::prelude::*;
use loco_orm::{
    after_all_commit, default_transaction_isolation_level, raw, with_transaction_isolation_level,
    Dialect, Error, Isolation, Saved, TxOptions,
};

use super::{count, dbs, run, Log};

#[model(table_name = "rows_of")]
pub struct Line {
    pub id: Id<Line>,
    pub title: Option<String>,
}

#[model(table_name = "keyless_of", primary_key = none)]
pub struct Keyless {
    pub thing_id: Option<i32>,
}

/// `new_record?`, `persisted?`, `destroyed?`.
fn state(saved: &Saved<Line>) -> [bool; 3] {
    [saved.new_record(), saved.persisted(), saved.destroyed()]
}

const NEW: [bool; 3] = [true, false, false];
const STORED: [bool; 3] = [false, true, false];
const GONE: [bool; 3] = [false, false, true];

/// Whichever block around the write is rolled back, and however it ends, the record is new again.
#[tokio::test]
async fn a_create_is_undone_by_every_block_around_it() {
    for db in dbs("own_un_blocks").await {
        // A commit keeps it, on the pool, in a transaction and in a savepoint.
        let alone = Line::new().create_saved().on(&db).await.unwrap();
        assert_eq!(state(&alone), STORED);
        assert_eq!(alone.current_key(), Some(alone.id));

        // The savepoint alone.
        let tx = db.begin().await.unwrap();
        let outside = Line::new().create_saved().on(&tx).await.unwrap();
        let sp = tx.begin_savepoint().await.unwrap();
        let inside = Line::new().create_saved().on(&sp).await.unwrap();
        assert_eq!(state(&inside), STORED);
        sp.rollback().await.unwrap();
        assert_eq!((state(&outside), state(&inside)), (STORED, NEW));
        assert_eq!(inside.current_key(), None);
        tx.commit().await.unwrap();
        assert_eq!((state(&outside), state(&inside)), (STORED, NEW));

        // A savepoint that was released goes with the one around it, and with the transaction.
        let tx = db.begin().await.unwrap();
        let outer = tx.begin_savepoint().await.unwrap();
        let inner = outer.begin_savepoint().await.unwrap();
        let first = Line::new().create_saved().on(&inner).await.unwrap();
        inner.commit().await.unwrap();
        outer.rollback().await.unwrap();
        assert_eq!(state(&first), NEW);
        let released = tx.begin_savepoint().await.unwrap();
        let second = Line::new().create_saved().on(&released).await.unwrap();
        released.commit().await.unwrap();
        assert_eq!(state(&second), STORED);
        // A transaction that is dropped rolls back.
        drop(tx);
        assert_eq!(state(&second), NEW);
        assert_eq!(count(&db, "rows_of").await, 2);
        db.close().await;
    }
}

/// Two writes of one record: the last one that stands answers.
#[tokio::test]
async fn of_two_writes_the_one_that_stands_answers() {
    for db in dbs("own_un_two").await {
        let made = Line::new().create_saved().on(&db).await.unwrap();
        assert!(made.previously_new_record());
        let id = made.id;

        // An update that moved the key.
        let tx = db.begin().await.unwrap();
        let change = made.dup().into_record().change().rekey(Id::new(42));
        let moved = change.update_saved().on(&tx).await.unwrap();
        assert_eq!(moved.current_key(), Some(Id::new(42)));
        assert!(!moved.previously_new_record());
        let both = made.dup().and_then(moved.dup());
        assert!(!both.previously_new_record());
        tx.rollback().await.unwrap();
        assert_eq!((state(&moved), moved.current_key()), (STORED, Some(id)));
        assert_eq!((state(&both), both.current_key()), (STORED, Some(id)));
        assert!(both.previously_new_record());

        // A destroy, undone and kept.
        let tx = db.begin().await.unwrap();
        let record = made.dup().into_record();
        let destroyed = record.destroy_saved().on(&tx).await.unwrap();
        let both = made.dup().and_then(destroyed);
        assert_eq!(state(&both), GONE);
        tx.rollback().await.unwrap();
        assert_eq!(state(&both), STORED);
        let record = made.dup().into_record();
        let destroyed = record.destroy_saved().on(&db).await.unwrap();
        assert_eq!(state(&made.and_then(destroyed)), GONE);
        assert_eq!(count(&db, "rows_of").await, 0);

        // Created and destroyed in one transaction: a new record again.
        let tx = db.begin().await.unwrap();
        let made = Line::new().create_saved().on(&tx).await.unwrap();
        let destroyed = made.dup().into_record().destroy_saved().on(&tx);
        let both = made.and_then(destroyed.await.unwrap());
        assert_eq!(state(&both), GONE);
        tx.rollback().await.unwrap();
        assert_eq!((state(&both), both.current_key()), (NEW, None));
        db.close().await;
    }
}

#[tokio::test]
async fn a_row_without_a_key_goes_with_the_transaction() {
    for db in dbs("own_un_keyless").await {
        run(&db, "CREATE TABLE keyless_of (thing_id INTEGER)").await;
        let tx = db.begin().await.unwrap();
        Keyless::new().create().on(&tx).await.unwrap();
        tx.rollback().await.unwrap();
        assert_eq!(count(&db, "keyless_of").await, 0);
        db.close().await;
    }
}

const LEVEL: &str = "SELECT current_setting('transaction_isolation')";

/// Every pool, transactions and single writes; a level of the options wins; the default is gone afterwards.
#[tokio::test]
async fn a_level_for_every_pool_lasts_as_long_as_its_block() {
    for db in dbs("own_un_level").await {
        let scoped = with_transaction_isolation_level(Isolation::RepeatableRead, async {
            assert_eq!(db.default_isolation(), Some(Isolation::RepeatableRead));
            let tx = db.begin().await?;
            let read = raw::query::<(String,)>(LEVEL).one().on(&tx).await?.0;
            tx.rollback().await?;
            let options = TxOptions::new().isolation(Isolation::Serializable);
            let tx = db.begin_with(options).await?;
            let own = raw::query::<(String,)>(LEVEL).one().on(&tx).await?.0;
            tx.rollback().await?;
            let sql =
                "INSERT INTO rows_of (title) VALUES (current_setting('transaction_isolation'))";
            raw::execute(sql).run().on(&db).await?;
            Ok::<_, Error>([read, own])
        })
        .await;
        assert_eq!(default_transaction_isolation_level(), None);
        assert_eq!(db.default_isolation(), None);
        if db.dialect() == Dialect::Sqlite {
            assert!(matches!(scoped, Err(Error::TransactionIsolation(_))));
        } else {
            assert_eq!(scoped.unwrap(), ["repeatable read", "serializable"]);
            let sql = "SELECT title FROM rows_of";
            let written = raw::query::<(String,)>(sql).one().on(&db).await.unwrap();
            assert_eq!(written.0, "repeatable read");

            // A transaction that was open before keeps its level: no write, no block under another one.
            let tx = db.begin().await.unwrap();
            let refused = with_transaction_isolation_level(Isolation::Serializable, async {
                let write = Line::new().create().on(&tx).await.map(drop);
                let block = tx.transaction(async |_| Ok::<_, Error>(())).await;
                [write, block]
            })
            .await;
            for refused in refused {
                assert!(matches!(refused, Err(Error::TransactionIsolation(_))));
            }
            Line::new().create().on(&tx).await.unwrap();
            tx.rollback().await.unwrap();
        }
        db.close().await;
    }
}

/// PostgreSQL has ended an invalidated transaction: nothing waits for its commit.
#[tokio::test]
async fn an_invalidated_transaction_is_not_waited_for() {
    for db in dbs("own_un_invalid").await {
        let log = Log::default();
        let tx = db.begin().await.unwrap();
        let failed = tx.with_raw_connection(|| async { Err::<(), _>(Error::SerializationFailure) });
        failed.await.unwrap_err();
        let kept = log.clone();
        after_all_commit(&[&tx], move || kept.push("ran"));
        let now = db.dialect() == Dialect::Postgres;
        assert_eq!(!log.all().is_empty(), now);
        drop(tx);
        assert_eq!(!log.all().is_empty(), now);
        db.close().await;
    }
}
