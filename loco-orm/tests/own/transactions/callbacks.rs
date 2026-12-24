//! What runs when a transaction or a savepoint ends: the callbacks of rows, the hooks given to a block, late touches.

use loco_orm::exec::{Current, Suits, TxStep};
use loco_orm::prelude::*;
use loco_orm::write::callbacks::Chain;
use loco_orm::{
    after_all_commit, CallbackPhase, ConnectOptions, Db, Dialect, Error, Executor, Isolation, Op,
    Transaction, TxOptions,
};

use super::blocks::{Cart, CartLine};
use super::handles::Entry;
use super::{count, dbs, run, statements, targets, File, Log};

/// A row whose title says which of its callbacks fail.
#[model(table_name = "rows_of", callbacks)]
pub struct Row {
    pub id: Id<Row>,
    pub title: String,
}

fn fails(row: &Row, when: &str) -> Result<()> {
    if row.title.starts_with(when) {
        return Err(Error::Configuration(row.title.clone()));
    }
    Ok(())
}

impl Callbacks for Row {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .try_before_commit(|row, _| fails(row, "before commit"))
            .try_after_commit(|row, _| fails(row, "after commit"))
            .try_after_rollback(|row, _| fails(row, "after rollback"));
    }

    async fn before_commit_in(&self, _op: Op, tx: &Transaction<'_>) -> Result<()> {
        if self.title == "logged" {
            let sql = "INSERT INTO rows_of (title) VALUES ('its log line')";
            raw::execute(sql).run().on(tx).await?;
        }
        fails(self, "in commit")
    }
}

async fn row(
    title: &str,
    on: &(impl loco_orm::Primary + Suits<<Row as loco_orm::Model>::Write>),
) -> Row {
    Row::new()
        .set(Row::title, title)
        .create()
        .on(on)
        .await
        .unwrap()
}

/// The commit and rollback callbacks of the rows of `db`, as they run.
fn ends(db: &Db) -> Log {
    let log = Log::default();
    for (phase, name) in [
        (CallbackPhase::AfterCommit, "commit"),
        (CallbackPhase::AfterRollback, "rollback"),
    ] {
        let to = log.clone();
        db.set_callback::<Row>(phase, name, None, move |row, op| {
            to.push(format!("{name} {op:?} {}", row.title));
        });
    }
    log
}

/// The errors no caller gets.
fn unseen(db: &Db) -> Log {
    let log = Log::default();
    let to = log.clone();
    db.on_callback_error(move |error| to.push(error.to_string()));
    log
}

/// A row written several times in a transaction has one commit callback, at its first place, with what became of it.
#[tokio::test]
async fn a_row_written_twice_has_one_commit_callback() {
    for db in dbs("own_cb_once").await {
        let (old, gone) = (row("old", &db).await, row("gone", &db).await);
        let log = ends(&db);
        db.transaction::<_, _, Error>(async |tx| {
            let made = row("made", tx).await;
            let brief = row("brief", tx).await;
            let old = old
                .change()
                .set(Row::title, "old 2")
                .update()
                .on(tx)
                .await?;
            gone.change()
                .set(Row::title, "gone 2")
                .update()
                .on(tx)
                .await?;
            old.change()
                .set(Row::title, "old 3")
                .update()
                .on(tx)
                .await?;
            made.change()
                .set(Row::title, "made 2")
                .update()
                .on(tx)
                .await?;
            brief.destroy().on(tx).await?;
            gone.destroy().on(tx).await?;
            assert!(log.all().is_empty());
            Ok(())
        })
        .await
        .unwrap();
        let mut said = log.all();
        // The titles are those of the instance kept, the operations and places what matters.
        for line in &mut said {
            *line = line.rsplit_once(' ').map_or(line.clone(), |(l, last)| {
                if last.parse::<i32>().is_ok() {
                    l.to_owned()
                } else {
                    line.clone()
                }
            });
        }
        let want = [
            "commit Create made",
            "commit Delete brief",
            "commit Update old",
            "commit Delete gone",
        ];
        assert_eq!(said, want);
        db.close().await;
    }
}

/// `before_commit` sees the row before the `COMMIT`; an error of it takes the transaction back.
#[tokio::test]
async fn a_failing_before_commit_rolls_back() {
    for db in dbs("own_cb_before").await {
        for title in ["before commit", "in commit"] {
            let log = ends(&db);
            let tx = db.begin().await.unwrap();
            row(title, &tx).await;
            let refused = tx.commit().await.unwrap_err();
            assert!(refused.to_string().contains(title), "{refused}");
            assert_eq!(count(&db, "rows_of").await, 0);
            assert_eq!(log.all(), [format!("rollback Create {title}")]);
        }
        db.close().await;
    }
}

/// `before_commit_in` writes in the transaction that is about to commit.
#[tokio::test]
async fn a_before_commit_hook_writes_in_the_transaction() {
    for db in dbs("own_cb_in").await {
        let tx = db.begin().await.unwrap();
        row("logged", &tx).await;
        tx.commit().await.unwrap();
        assert_eq!(count(&db, "rows_of").await, 2);
        db.close().await;
    }
}

/// A commit callback that fails is the error of the commit, which stands; of two, the other goes to the observer.
#[tokio::test]
async fn the_first_failing_callback_is_the_error_of_the_commit() {
    for db in dbs("own_cb_first").await {
        let log = unseen(&db);
        let tx = db.begin().await.unwrap();
        row("after commit", &tx).await;
        let failed = tx.commit().await.unwrap_err();
        assert!(failed.to_string().contains("after commit"), "{failed}");
        assert_eq!(count(&db, "rows_of").await, 1);
        assert!(log.all().is_empty());

        // Each savepoint that rolls back has one: the first is kept for the end.
        let tx = db.begin().await.unwrap();
        for title in ["after rollback 1", "after rollback 2"] {
            let sp = tx.begin_savepoint().await.unwrap();
            row(title, &sp).await;
            sp.rollback().await.unwrap();
        }
        assert_eq!(log.all().len(), 1, "{:?}", log.all());
        assert!(log.all()[0].contains("after rollback 2"));
        let failed = tx.commit().await.unwrap_err();
        assert!(failed.to_string().contains("after rollback 1"), "{failed}");
        db.close().await;
    }
}

/// A block that fails answers with its own error; the error of a rollback callback goes to the observer.
#[tokio::test]
async fn a_failing_rollback_callback_does_not_hide_the_error_of_the_block() {
    for db in dbs("own_cb_hide").await {
        let log = unseen(&db);
        let failed = db
            .transaction::<_, (), Error>(async |tx| {
                row("after rollback", tx).await;
                Err(Error::Configuration("the block".into()))
            })
            .await
            .unwrap_err();
        assert!(failed.to_string().contains("the block"), "{failed}");
        assert_eq!(log.all().len(), 1);
        assert!(log.all()[0].contains("after rollback"));

        // Asked for by the caller, the rollback answers with it, and nobody else hears of it.
        let tx = db.begin().await.unwrap();
        row("after rollback", &tx).await;
        let failed = tx.rollback().await.unwrap_err();
        assert!(failed.to_string().contains("after rollback"), "{failed}");
        assert_eq!(log.all().len(), 1);

        // The rollback itself failed: that is the error.
        db.fail_next_tx(TxStep::Rollback, "no rollback");
        let tx = db.begin().await.unwrap();
        row("after rollback", &tx).await;
        let failed = tx.rollback().await.unwrap_err();
        assert!(failed.to_string().contains("no rollback"), "{failed}");
        assert_eq!(log.all().len(), 2);
        db.close().await;
    }
}

/// A refused commit runs the rollback callbacks. PostgreSQL: when the connection is lost on the way, nobody knows
/// whether it committed, and neither kind runs.
#[tokio::test]
async fn a_failed_commit_runs_rollback_callbacks_only_when_it_is_known_to_have_failed() {
    for (options, postgres) in targets("own_cb_lost").await.into_iter().zip([false, true]) {
        let db = Db::connect_with(options.max_connections(if postgres { 2 } else { 1 }));
        let db = db.await.unwrap();
        let id = if postgres { "BIGSERIAL" } else { "INTEGER" };
        run(
            &db,
            &format!("CREATE TABLE rows_of (id {id} PRIMARY KEY, title TEXT)"),
        )
        .await;
        let log = ends(&db);
        db.fail_next_tx(TxStep::Commit, "no commit");
        let tx = db.begin().await.unwrap();
        row("refused", &tx).await;
        assert!(tx.commit().await.is_err());
        assert_eq!(log.all(), ["rollback Create refused"]);
        if postgres {
            let tx = db.begin().await.unwrap();
            row("lost", &tx).await;
            let pid = raw::query::<(i32,)>("SELECT pg_backend_pid()").one();
            let pid = pid.on(&tx).await.unwrap().0;
            raw::query::<(bool,)>("SELECT pg_terminate_backend($1, 5000)")
                .bind(pid)
                .one()
                .on(&db)
                .await
                .unwrap();
            let lost = tx.commit().await.unwrap_err();
            assert!(lost.outcome_unknown(), "{lost:?}");
            assert_eq!(log.all().len(), 1, "{:?}", log.all());
        }
        db.close().await;
    }
}

/// Under a transaction that cannot be joined, a savepoint is what the application sees as its transaction: its rows'
/// commit callbacks run as it ends.
#[tokio::test]
async fn a_savepoint_of_a_transaction_nobody_joins_runs_its_callbacks() {
    for db in dbs("own_cb_apart").await {
        let log = ends(&db);
        for (joinable, ran) in [(false, 1), (true, 0)] {
            let from = log.all().len();
            let options = TxOptions::new().joinable(joinable);
            let tx = db.begin_with(options).await.unwrap();
            let outer = tx.begin_savepoint().await.unwrap();
            let inner = outer.begin_savepoint().await.unwrap();
            row("inner", &inner).await;
            inner.commit().await.unwrap();
            assert_eq!(log.all().len(), from);
            outer.commit().await.unwrap();
            assert_eq!(log.all().len(), from + ran, "joinable {joinable}");
            tx.commit().await.unwrap();
            assert_eq!(log.all().len(), from + 1);
        }
        db.close().await;
    }
}

/// `after_commit` given to a savepoint waits for the transaction around it, and is dropped with a rollback.
#[tokio::test]
async fn a_hook_of_a_savepoint_waits_for_the_transaction() {
    for db in dbs("own_cb_hooks").await {
        let log = Log::default();
        let say = |what: &'static str| {
            let log = log.clone();
            move || log.push(what)
        };
        let tx = db.begin().await.unwrap();
        let sp = tx.begin_savepoint().await.unwrap();
        sp.after_commit(say("savepoint"));
        sp.__tx_ref().unwrap().after_commit(say("by reference"));
        tx.__tx_ref().unwrap().after_commit(say("transaction"));
        after_all_commit(&[&tx, &sp], say("both"));
        after_all_commit(&[], say("none open"));
        assert_eq!(log.all(), ["none open"]);
        sp.commit().await.unwrap();
        assert_eq!(log.all().len(), 1);
        tx.commit().await.unwrap();
        let mut said = log.all().split_off(1);
        said.sort();
        assert_eq!(said, ["both", "by reference", "savepoint", "transaction"]);

        let from = log.all().len();
        let tx = db.begin().await.unwrap();
        let sp = tx.begin_savepoint().await.unwrap();
        sp.after_commit(say("undone"));
        sp.after_rollback(say("rolled back"));
        after_all_commit(&[&tx, &sp], say("both"));
        sp.rollback().await.unwrap();
        tx.commit().await.unwrap();
        assert_eq!(log.all().split_off(from), ["rolled back"]);
        db.close().await;
    }
}

/// A savepoint rolled back takes back its own writes, not those before it, and the transaction goes on.
#[tokio::test]
async fn a_savepoint_takes_back_its_own_writes() {
    for db in dbs("own_cb_back").await {
        let tx = db.begin().await.unwrap();
        row("before", &tx).await;
        let sp = tx.savepoint("mine").await.unwrap();
        row("inside", &sp).await;
        sp.rollback().await.unwrap();
        row("after", &tx).await;
        tx.commit().await.unwrap();
        let titles = raw::query::<(String,)>("SELECT title FROM rows_of ORDER BY id");
        let titles = titles.all().on(&db).await.unwrap();
        assert_eq!(titles, [("before".to_owned(),), ("after".to_owned(),)]);
        db.close().await;
    }
}

/// A savepoint says what it is: joinable or not, its isolation, an id of its own.
#[tokio::test]
async fn a_savepoint_says_what_it_is() {
    for db in dbs("own_cb_what").await {
        let level = (db.dialect() == Dialect::Postgres).then_some(Isolation::RepeatableRead);
        let options = level.map_or_else(TxOptions::new, |l| TxOptions::new().isolation(l));
        let tx = db.begin_with(options).await.unwrap();
        assert_eq!(tx.isolation(), level);
        assert!(tx.uuid_if_computed().is_none());
        let id = tx.uuid().to_owned();
        assert_eq!(tx.uuid_if_computed(), Some(id.as_str()));
        assert_eq!(tx.transaction_uuid(), Some(id.clone()));
        let sp = tx.begin_savepoint().await.unwrap();
        assert_eq!(sp.isolation(), level);
        let own = sp.transaction_uuid().unwrap();
        assert_eq!(own.len(), 36);
        assert_ne!(own, id);
        assert_eq!(sp.transaction_uuid(), Some(own));
        assert!(sp.is_joinable());
        sp.transaction_with::<_, _, Error>(TxOptions::new().joinable(false), async |inner| {
            assert!(!inner.is_joinable());
            Ok(())
        })
        .await
        .unwrap();
        sp.commit().await.unwrap();
        tx.commit().await.unwrap();
        db.close().await;
    }
}

/// Rails: `cannot set transaction isolation in a nested transaction`; the other options belong to the outermost block too.
#[tokio::test]
async fn a_nested_block_takes_no_options_of_the_session() {
    for db in dbs("own_cb_nested").await {
        let strict = || TxOptions::new().isolation(Isolation::Serializable);
        let timeout = || TxOptions::new().lock_timeout(std::time::Duration::from_secs(1));
        let tx = db.begin().await.unwrap();
        let nested = async |options| {
            tx.transaction_with::<_, _, Error>(options, async |_| Ok(()))
                .await
        };
        let refused = nested(strict()).await.unwrap_err();
        assert!(
            matches!(refused, Error::TransactionIsolation(_)),
            "{refused}"
        );
        let refused = nested(timeout()).await.unwrap_err();
        assert!(matches!(refused, Error::Configuration(_)), "{refused}");
        nested(TxOptions::new()).await.unwrap();
        let sp = tx.begin_savepoint().await.unwrap();
        let refused = sp
            .transaction_with::<_, _, Error>(strict(), async |_| Ok(()))
            .await;
        assert!(matches!(refused, Err(Error::TransactionIsolation(_))));
        drop(sp);
        tx.rollback().await.unwrap();
        if db.dialect() == Dialect::Sqlite {
            db.close().await;
            continue;
        }
        // The level the transaction has is no change of it.
        let tx = db.begin_with(strict()).await.unwrap();
        tx.transaction_with::<_, _, Error>(strict(), async |_| Ok(()))
            .await
            .unwrap();
        tx.rollback().await.unwrap();
        db.close().await;
    }
}

/// The names a savepoint may have.
#[tokio::test]
async fn a_savepoint_name_is_a_plain_identifier() {
    let long: &'static str = "a".repeat(63).leak();
    let longer: &'static str = "a".repeat(64).leak();
    for db in dbs("own_cb_names").await {
        let tx = db.begin().await.unwrap();
        for name in ["_mine", "one_2", long] {
            let sp = tx.savepoint(name).await.unwrap();
            assert_eq!(sp.savepoint_name(), name);
            sp.commit().await.unwrap();
        }
        for name in ["", "1st", "a b", "a;b", "é", "loco_sp_1", longer] {
            let refused = tx.savepoint(name).await.map(|_| ()).unwrap_err();
            assert!(
                matches!(refused, Error::Configuration(_)),
                "{name}: {refused}"
            );
        }
        tx.rollback().await.unwrap();
        db.close().await;
    }
}

/// A `Current` kept past its transaction keeps it from ending: that is an error, and nothing is committed.
#[tokio::test]
async fn a_transaction_does_not_end_while_its_current_is_kept() {
    for db in dbs("own_cb_kept").await {
        let tx = db.begin().await.unwrap();
        row("kept", &tx).await;
        let kept = tx.scope(async { Current::get().unwrap() }).await;
        let refused = tx.commit().await.unwrap_err();
        assert!(refused.to_string().contains("outlived"), "{refused}");
        drop(kept);
        assert_eq!(count(&db, "rows_of").await, 0);
        db.close().await;
    }
}

/// PostgreSQL: a deadlock or a serialization failure in the raw connection's hands leaves the transaction invalidated.
/// SQLite has no such errors to tell of.
#[tokio::test]
async fn a_serialization_failure_invalidates_the_transaction() {
    for db in dbs("own_cb_invalid").await {
        let postgres = db.dialect() == Dialect::Postgres;
        for (error, invalid) in [
            (None, false),
            (Some(Error::RolledBack), false),
            (Some(Error::Deadlock), postgres),
            (Some(Error::SerializationFailure), postgres),
        ] {
            let tx = db.begin().await.unwrap();
            let failed = error.is_some();
            let out = tx
                .with_raw_connection(async || error.map_or(Ok(7), Err))
                .await;
            assert_eq!(out.is_err(), failed);
            assert_eq!(tx.is_invalidated(), invalid, "{out:?}");
            tx.rollback().await.unwrap();
        }
        db.close().await;
    }
}

/// Saving a comment saves a row in the comment's transaction.
#[model(table_name = "own_comments", callbacks)]
pub struct Comment {
    pub id: Id<Comment>,
    pub text: String,
}

impl Callbacks for Comment {
    async fn after_write_in<E: loco_orm::Primary + loco_orm::exec::Lockable>(
        &self,
        _op: Op,
        db: &E,
    ) -> Result<()> {
        let notice = Entry::new().set(Entry::title, "notice").create();
        match notice.on(db).await {
            // Nothing was saved, and the comment is none the worse for it.
            Ok(_) | Err(Error::Suppressed { .. }) => Ok(()),
            Err(error) => Err(error),
        }
    }
}

/// Rails `Notification.suppress { comment.save }`: what the hooks of the comment save is suppressed, the comment is not.
#[tokio::test]
async fn rows_saved_by_a_hook_can_be_suppressed() {
    for db in dbs("own_cb_suppress").await {
        let id = match db.dialect() {
            Dialect::Postgres => "BIGSERIAL PRIMARY KEY",
            _ => "INTEGER PRIMARY KEY",
        };
        run(
            &db,
            &format!("CREATE TABLE own_comments (id {id}, text TEXT)"),
        )
        .await;
        let comment = || Comment::new().set(Comment::text, "hello").create();
        comment().on(&db.suppress::<Entry>()).await.unwrap();
        assert_eq!(count(&db, "own_comments").await, 1);
        assert_eq!(count(&db, "rows_of").await, 0);
        comment().on(&db).await.unwrap();
        assert_eq!(count(&db, "own_comments").await, 2);
        assert_eq!(count(&db, "rows_of").await, 1);
        db.close().await;
    }
}

/// Late touches of one row and of several: one `UPDATE` for each row, whatever asked for them.
#[tokio::test]
async fn each_parent_is_touched_once() {
    for db in dbs("own_cb_touch").await {
        super::blocks::carts(&db).await;
        let one = Cart::new().create().on(&db).await.unwrap();
        let two = Cart::new().create().on(&db).await.unwrap();
        let sent = statements(&db);
        db.transaction::<_, _, Error>(async |tx| {
            for cart in [&one, &two, &one, &two] {
                CartLine::new()
                    .set(CartLine::cart_id, cart.id)
                    .create()
                    .on(tx)
                    .await?;
            }
            Ok(())
        })
        .await
        .unwrap();
        assert_eq!(sent.count("UPDATE"), 2, "{:?}", sent.all());
        db.close().await;
    }
}

/// A block inside the transaction of a test sends its late touches as it ends, and drops them when it is undone.
#[tokio::test]
async fn late_touches_go_out_with_the_block_of_a_test() {
    for db in dbs("own_cb_late").await {
        super::blocks::carts(&db).await;
        let old = Timestamp::from_timestamp(1, 0).unwrap();
        let cart = async || {
            Cart::new()
                .set(Cart::updated_at, old)
                .create()
                .on(&db)
                .await
                .unwrap()
        };
        let (kept, undone) = (cart().await, cart().await);
        let sent = statements(&db);
        let tx = db.begin().await.unwrap();
        tx.__fixture();
        let add = async |cart: &Cart, sp: &loco_orm::Savepoint<'_>| {
            CartLine::new()
                .set(CartLine::cart_id, cart.id)
                .create()
                .on(sp)
                .await
                .unwrap();
        };
        let sp = tx.begin_savepoint().await.unwrap();
        add(&undone, &sp).await;
        sp.rollback().await.unwrap();
        let sp = tx.begin_savepoint().await.unwrap();
        add(&kept, &sp).await;
        assert_eq!(sent.count("UPDATE"), 0);
        sp.commit().await.unwrap();
        assert_eq!(sent.count("UPDATE"), 1, "{:?}", sent.all());
        assert!(kept.reload().on(&tx).await.unwrap().updated_at > old);
        assert_eq!(undone.reload().on(&tx).await.unwrap().updated_at, old);
        tx.rollback().await.unwrap();

        // In a real transaction an undone block's touches are dropped, the others wait for the commit.
        let from = sent.count("UPDATE");
        let tx = db.begin().await.unwrap();
        let sp = tx.begin_savepoint().await.unwrap();
        add(&kept, &sp).await;
        sp.commit().await.unwrap();
        let sp = tx.begin_savepoint().await.unwrap();
        add(&undone, &sp).await;
        sp.rollback().await.unwrap();
        assert_eq!(sent.count("UPDATE"), from);
        tx.commit().await.unwrap();
        assert_eq!(sent.count("UPDATE"), from + 1);
        assert_eq!(undone.reload().on(&db).await.unwrap().updated_at, old);
        db.close().await;
    }
}

/// SQLite with a shared cache: `read_uncommitted` is put back when the transaction rolls back too.
#[tokio::test]
async fn read_uncommitted_ends_with_a_rolled_back_transaction() {
    let file = File::new("uncommitted");
    let options = ConnectOptions::new(file.url())
        .shared_cache(true)
        .max_connections(1);
    let db = Db::connect_with(options).await.unwrap();
    let pragma = async |on: &Db| {
        raw::query::<(i64,)>("PRAGMA read_uncommitted")
            .one()
            .on(on)
            .await
            .unwrap()
            .0
    };
    assert_eq!(pragma(&db).await, 0);
    let options = TxOptions::new().isolation(Isolation::ReadUncommitted);
    let tx = db.begin_with(options).await.unwrap();
    let inside = raw::query::<(i64,)>("PRAGMA read_uncommitted").one();
    assert_eq!(inside.on(&tx).await.unwrap().0, 1);
    tx.rollback().await.unwrap();
    assert_eq!(pragma(&db).await, 0);
    db.close().await;
}
