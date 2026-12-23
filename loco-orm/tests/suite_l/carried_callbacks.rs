//! `after_commit` and `after_rollback` when the code that opened the transaction goes away: a dropped
//! future (a client that hung up, a timeout, a `select!`), a panic, a guard nobody ended. The transaction
//! ends all the same and its callbacks run. `SQLite`, and Postgres when `ORM_PG_URL` is set.

use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::pin::pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::task::Poll;
use std::time::Duration;

use loco_orm::prelude::*;
use loco_orm::{raw, CallbackPhase, ConnectOptions, Current, Db, Dialect, Error, Op, Transaction};

type Log = Arc<Mutex<Vec<String>>>;

/// What the model's callbacks did, by the row's title: tests run side by side.
static SEEN: LazyLock<Mutex<Vec<String>>> = LazyLock::new(Mutex::default);

fn note(what: String) {
    SEEN.lock().unwrap().push(what);
}

/// The rows whose `before_commit` ran: the next thing sent is the `COMMIT`.
static COMMITTING: LazyLock<Mutex<Vec<String>>> = LazyLock::new(Mutex::default);
/// The rows whose `before_commit` started.
static ENDING: LazyLock<Mutex<Vec<String>>> = LazyLock::new(Mutex::default);

fn ending(title: &str) -> bool {
    ENDING.lock().unwrap().iter().any(|t| t == title)
}

fn committing(title: &str) -> bool {
    COMMITTING.lock().unwrap().iter().any(|t| t == title)
}

/// The model callbacks that ran for `title`.
fn seen(title: &str) -> Vec<String> {
    let tail = format!(" {title}");
    let seen = SEEN.lock().unwrap();
    seen.iter()
        .filter_map(|s| s.strip_suffix(&tail).map(ToOwned::to_owned))
        .collect()
}

#[model(table_name = "carried_notes", callbacks)]
pub struct Note {
    pub id: Id<Note>,
    pub title: String,
}

impl Callbacks for Note {
    fn after_commit(&self, op: Op) {
        note(format!("commit {op:?} {}", self.title));
    }
    fn after_rollback(&self, op: Op) {
        note(format!("rollback {op:?} {}", self.title));
    }
    async fn before_commit_in(&self, _op: Op, _tx: &Transaction<'_>) -> Result<(), Error> {
        ENDING.lock().unwrap().push(self.title.clone());
        // One await point at least before the `COMMIT`.
        tokio::task::yield_now().await;
        COMMITTING.lock().unwrap().push(self.title.clone());
        Ok(())
    }
    async fn after_commit_in(&self, _op: Op, db: &Db) -> Result<(), Error> {
        // Several await points after the `COMMIT`, on a pool whose connection is back.
        tokio::task::yield_now().await;
        let n = Note::count().on(db).await?;
        assert!(n > 0);
        note(format!("commit_in {}", self.title));
        Ok(())
    }
}

/// Its commit and rollback callbacks fail as its title says.
#[model(table_name = "carried_failings", callbacks)]
pub struct Failing {
    pub id: Id<Failing>,
    pub title: String,
}

impl Callbacks for Failing {
    fn callbacks(chain: &mut Chain<Self>) {
        let fail = |row: &Self, _op: Op| {
            assert!(!row.title.contains("panics"), "{}", row.title);
            Err(Error::Configuration(row.title.clone()))
        };
        chain
            .before_commit(|row, _| COMMITTING.lock().unwrap().push(row.title.clone()))
            .try_after_commit(fail)
            .try_after_rollback(fail);
    }
}

/// Only an `after_commit`: a save is one statement that commits on its own.
#[model(table_name = "carried_bares", callbacks)]
pub struct Bare {
    pub id: Id<Bare>,
    pub title: String,
}

impl Callbacks for Bare {
    fn after_commit(&self, op: Op) {
        note(format!("commit {op:?} {}", self.title));
    }
}

/// No callback of its own: the tests set runtime ones.
#[model(table_name = "carried_plains")]
pub struct Plain {
    pub id: Id<Plain>,
    pub title: String,
}

const TABLES: [&str; 4] = [
    "carried_notes",
    "carried_bares",
    "carried_plains",
    "carried_failings",
];

/// Each database, with a pool of one connection: a callback that ran before the connection was back
/// would wait for it for ever.
async fn dbs(name: &str) -> Vec<Db> {
    let one = |url: &str| ConnectOptions::new(url).max_connections(1);
    let mut out = vec![Db::connect_with(one("sqlite::memory:")).await.unwrap()];
    if let Some(db) = crate::common::pg(name).await {
        db.close().await;
        let url = std::env::var(["ORM", "PG", "URL"].join("_")).unwrap();
        let sep = if url.contains('?') { '&' } else { '?' };
        let url = format!("{url}{sep}options=-c%20search_path%3D{name}");
        out.push(Db::connect_with(one(&url)).await.unwrap());
    }
    for db in &out {
        let id = match db.dialect() {
            Dialect::Postgres => "BIGSERIAL PRIMARY KEY",
            _ => "INTEGER PRIMARY KEY",
        };
        for table in TABLES {
            let ddl = format!("CREATE TABLE {table} (id {id}, title TEXT NOT NULL)");
            raw::execute(&ddl).run().on(db).await.unwrap();
        }
    }
    out
}

/// A title of this call's own.
fn title() -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    format!("t{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// How many rows of `table` are called `title`.
async fn stored(db: &Db, table: &str, title: &str) -> i64 {
    let sql = format!("SELECT count(*) FROM {table} WHERE title = '{title}'");
    raw::query::<(i64,)>(&sql).one().on(db).await.unwrap().0
}

/// Poll `fut` until it is done, or is pending when `stop` says so: then drop it. `true` when it finished.
async fn drop_when(fut: impl Future, mut stop: impl FnMut() -> bool) -> bool {
    let mut fut = pin!(fut);
    std::future::poll_fn(move |cx| match fut.as_mut().poll(cx) {
        Poll::Ready(_) => Poll::Ready(true),
        Poll::Pending if stop() => Poll::Ready(false),
        Poll::Pending => Poll::Pending,
    })
    .await
}

/// The errors `db` reported.
fn reported(db: &Db) -> Log {
    let log = Log::default();
    let to = log.clone();
    db.on_callback_error(move |e| to.lock().unwrap().push(e.to_string()));
    log
}

fn push(log: &Log, what: &str) -> impl FnOnce() + Send + 'static {
    let (log, what) = (log.clone(), what.to_owned());
    move || log.lock().unwrap().push(what)
}

#[derive(Clone, Copy, Debug)]
enum Form {
    Free,
    Method,
    Guard,
}

const FORMS: [Form; 3] = [Form::Free, Form::Method, Form::Guard];

/// Save a row in a transaction of `form` and register what it owes.
async fn save(form: Form, db: &Db, title: &str, log: &Log) {
    let owes = |tx: &Transaction<'_>| {
        tx.after_commit(push(log, "after_commit"));
        tx.after_rollback(push(log, "after_rollback"));
    };
    match form {
        Form::Free => {
            let block = loco_orm::transaction::<_, _, Error>(async |current| {
                current.after_commit(push(log, "after_commit"));
                current.after_rollback(push(log, "after_rollback"));
                Note::new().set(Note::title, title).create().await?;
                Ok(())
            });
            db.scope(block).await.unwrap();
        }
        Form::Method => db
            .transaction::<_, _, Error>(async |tx| {
                owes(tx);
                Note::new().set(Note::title, title).create().on(tx).await?;
                Ok(())
            })
            .await
            .unwrap(),
        Form::Guard => {
            let tx = db.begin().await.unwrap();
            owes(&tx);
            let new = Note::new().set(Note::title, title);
            new.create().on(&tx).await.unwrap();
            tx.commit().await.unwrap();
        }
    }
}

const COMMITTED: [&str; 2] = ["commit Create", "commit_in"];

/// The caller goes away with the `COMMIT` sent and its reply not read.
#[tokio::test]
async fn a_caller_dropped_during_commit_loses_no_after_commit() {
    for db in dbs("carried_commit").await {
        for form in FORMS {
            let (title, log) = (title(), Log::default());
            let save = save(form, &db, &title, &log);
            let finished = drop_when(save, || committing(&title)).await;
            assert!(!finished, "{form:?}: the COMMIT was not waited for");
            db.finish_callbacks().await;
            assert_eq!(stored(&db, TABLES[0], &title).await, 1, "{form:?}");
            assert_eq!(*log.lock().unwrap(), ["after_commit"], "{form:?}");
            assert_eq!(seen(&title), COMMITTED, "{form:?}");
        }
        db.close().await;
    }
}

/// Dropped at every point where it waits, counted from the start, from the end of the block and from
/// the `COMMIT` (how often a statement waits differs from run to run): the row is there and `after_commit` ran, or it is not and
/// `after_rollback` ran for what was registered. Never both, never neither.
#[tokio::test]
async fn the_callbacks_match_the_outcome_at_every_await_point() {
    for db in dbs("carried_points").await {
        for form in FORMS {
            let (mut committed, mut undone) = (0, 0);
            let from: [fn(&str) -> bool; 3] = [|_| true, ending, committing];
            for (from, k) in from
                .into_iter()
                .flat_map(|from| (0..20).map(move |k| (from, k)))
            {
                let (title, log) = (title(), Log::default());
                let mut left = k;
                let finished = drop_when(save(form, &db, &title, &log), || {
                    left -= i32::from(from(&title));
                    left < 0
                })
                .await;
                db.finish_callbacks().await;
                let rows = stored(&db, TABLES[0], &title).await;
                let (log, model) = (log.lock().unwrap().clone(), seen(&title));
                assert!(
                    finished || k < 19,
                    "{form:?} waits more often than this looks"
                );
                if rows == 1 {
                    assert_eq!(log, ["after_commit"], "{form:?} point {k}");
                    assert_eq!(model, COMMITTED, "{form:?} point {k}");
                    committed += usize::from(!finished);
                } else {
                    // Nothing registered yet when it was dropped in the `BEGIN`.
                    assert!(log.is_empty() || log == ["after_rollback"], "{log:?}");
                    let saved = model.is_empty() || model == ["rollback Create"];
                    assert!(saved, "{form:?} point {k}: {model:?}");
                    undone += log.len();
                }
            }
            assert!(committed > 0, "{form:?}: no drop after COMMIT");
            assert!(undone > 0, "{form:?}: no drop before COMMIT");
        }
        db.close().await;
    }
}

/// `create`, `update` and `destroy` on the pool, dropped at every await point.
#[tokio::test]
async fn a_save_on_the_pool_is_carried_through() {
    for db in dbs("carried_saves").await {
        let log = Log::default();
        let to = log.clone();
        db.set_callback::<Plain>(CallbackPhase::AfterCommit, "log", None, move |p, op| {
            to.lock()
                .unwrap()
                .push(format!("commit {op:?} {}", p.title));
        });
        // The first save of `Bare` finds out which callbacks it has.
        Bare::new()
            .set(Bare::title, "first")
            .create()
            .on(&db)
            .await
            .unwrap();
        // The transaction of a save with callbacks, dropped with its `COMMIT` sent.
        let caught = title();
        let new = Note::new().set(Note::title, caught.as_str());
        let finished = drop_when(new.create().on(&db).into_future(), || committing(&caught)).await;
        assert!(!finished, "the COMMIT was not waited for");
        db.finish_callbacks().await;
        assert_eq!(stored(&db, TABLES[0], &caught).await, 1);
        assert_eq!(seen(&caught), COMMITTED);
        macro_rules! check {
            ($model:ident, $table:expr, $calls:expr) => {
                for step in ["Create", "Update", "Delete"] {
                    for k in 0.. {
                        assert!(k < 100, "{step} never finished");
                        let (title, was) = (title(), title());
                        let row = if step == "Create" {
                            None
                        } else {
                            let new = $model::new().set($model::title, was.as_str());
                            Some(new.create().on(&db).await.unwrap())
                        };
                        let mut left = k;
                        let write = async {
                            match (step, &row) {
                                ("Update", Some(row)) => {
                                    let to = row.change().set($model::title, title.as_str());
                                    to.update().on(&db).await.unwrap();
                                }
                                ("Delete", Some(row)) => {
                                    row.clone().destroy().on(&db).await.unwrap()
                                }
                                _ => {
                                    let new = $model::new().set($model::title, title.as_str());
                                    new.create().on(&db).await.unwrap();
                                }
                            }
                        };
                        let finished = drop_when(write, || {
                            left -= 1;
                            left < 0
                        })
                        .await;
                        db.finish_callbacks().await;
                        let name = if step == "Delete" { &was } else { &title };
                        let there = stored(&db, $table, name).await == 1;
                        let done = there != (step == "Delete");
                        let calls: fn(&Log, &str) -> Vec<String> = $calls;
                        let ran = calls(&log, name)
                            .iter()
                            .filter(|c| **c == format!("commit {step}"))
                            .count();
                        assert_eq!(ran, usize::from(done), "{step} point {k}");
                        if finished {
                            break;
                        }
                    }
                }
            };
        }
        check!(Note, TABLES[0], |_, title| seen(title));
        check!(Bare, TABLES[1], |_, title| seen(title));
        check!(Plain, TABLES[2], |log, title| {
            let tail = format!(" {title}");
            let log = log.lock().unwrap();
            log.iter()
                .filter_map(|s| s.strip_suffix(&tail).map(ToOwned::to_owned))
                .collect()
        });
        db.close().await;
    }
}

/// A write waiting for a connection when its caller goes away is not sent.
#[tokio::test]
async fn a_save_that_has_no_connection_yet_is_not_sent() {
    for db in dbs("carried_waiting").await {
        Bare::new()
            .set(Bare::title, "first")
            .create()
            .on(&db)
            .await
            .unwrap();
        let held = db.acquire().await.unwrap();
        let title = title();
        let finished = drop_when(
            Bare::new()
                .set(Bare::title, title.as_str())
                .create()
                .on(&db)
                .into_future(),
            || true,
        )
        .await;
        assert!(!finished);
        drop(held);
        db.finish_callbacks().await;
        assert_eq!(stored(&db, TABLES[1], &title).await, 0);
        assert!(seen(&title).is_empty());
        db.close().await;
    }
}

/// A panic, a timeout, a dropped guard: the transaction is undone and `after_rollback` runs, the
/// model's before the block's as they were registered, on a connection that is back in the pool.
#[tokio::test]
async fn after_rollback_runs_however_the_block_ends() {
    for db in dbs("carried_undone").await {
        for how in ["error", "panic", "timeout", "guard", "savepoint panic"] {
            let (title, log) = (title(), Log::default());
            let body = async |tx: &Transaction<'_>| -> Result<(), Error> {
                tx.after_commit(push(&log, "after_commit"));
                let new = Note::new().set(Note::title, title.as_str());
                new.create().on(tx).await?;
                tx.after_rollback(push(&log, "outer"));
                match how {
                    "error" => return Err(Error::RolledBack),
                    "panic" => panic!("the block panics"),
                    "timeout" => std::future::pending().await,
                    "savepoint panic" => {
                        tx.transaction::<_, (), Error>(async |sp| {
                            sp.after_rollback(push(&log, "inner"));
                            panic!("the inner block panics")
                        })
                        .await?;
                    }
                    _ => {}
                }
                Ok(())
            };
            if how == "guard" {
                let tx = db.begin().await.unwrap();
                body(&tx).await.unwrap();
                drop(tx);
            } else {
                let block = AssertUnwindSafe(db.transaction(body));
                let block = futures::FutureExt::catch_unwind(block);
                let done = tokio::time::timeout(Duration::from_millis(200), block).await;
                assert!(!matches!(done, Ok(Ok(Ok(())))), "{how}");
            }
            db.finish_callbacks().await;
            assert_eq!(stored(&db, TABLES[0], &title).await, 0, "{how}");
            assert_eq!(seen(&title), ["rollback Create"], "{how}");
            let expected: &[&str] = if how == "savepoint panic" {
                &["inner", "outer"]
            } else {
                &["outer"]
            };
            assert_eq!(*log.lock().unwrap(), expected, "{how}");
        }
        db.close().await;
    }
}

/// A nested block's `after_rollback` runs when the savepoint rolls back, not at the end of the
/// outermost transaction (Rails `SavepointTransaction#rollback`, then `rollback_records`).
#[tokio::test]
async fn a_nested_after_rollback_runs_with_its_savepoint() {
    for db in dbs("carried_nested").await {
        let log = Log::default();
        db.transaction::<_, _, Error>(async |tx| {
            let inner = tx
                .transaction::<_, (), Error>(async |sp| {
                    sp.after_rollback(push(&log, "inner"));
                    Err(Error::RolledBack)
                })
                .await;
            assert!(inner.is_err());
            push(&log, "still open")();
            tx.after_commit(push(&log, "committed"));
            Ok(())
        })
        .await
        .unwrap();
        assert_eq!(*log.lock().unwrap(), ["inner", "still open", "committed"]);
        db.close().await;
    }
}

/// Nobody gets the error or the panic of a callback whose caller is gone: the observer does.
#[tokio::test]
async fn an_error_nobody_gets_is_reported() {
    for db in dbs("carried_errors").await {
        let errors = reported(&db);
        let take = || std::mem::take(&mut *errors.lock().unwrap());
        for what in ["fails", "panics"] {
            let row = || {
                let title = format!("{} {what}", title());
                let new = Failing::new().set(Failing::title, title.as_str());
                (title, new)
            };
            let one = |title: &str| {
                let got = take();
                assert!(got.len() == 1 && got[0].contains(title), "{title}: {got:?}");
            };
            // Undone by a drop.
            let (title, new) = row();
            let tx = db.begin().await.unwrap();
            new.create().on(&tx).await.unwrap();
            drop(tx);
            db.finish_callbacks().await;
            one(&title);
            // Committed, the caller gone.
            let (title, new) = row();
            let save = async {
                let tx = db.begin().await.unwrap();
                // Its `after_commit_in` waits, so the caller is still there to be dropped before
                // the next row's callback fails, however fast the `COMMIT` is.
                let first = Note::new().set(Note::title, "first");
                first.create().on(&tx).await.unwrap();
                new.create().on(&tx).await.unwrap();
                tx.commit().await.unwrap();
            };
            assert!(!drop_when(save, || committing(&title)).await);
            db.finish_callbacks().await;
            one(&title);
            assert_eq!(stored(&db, TABLES[3], &title).await, 1);
        }
        // Undone by the block's error, which is the one returned.
        let title = format!("{} fails", title());
        let failed = db
            .transaction::<_, (), Error>(async |tx| {
                let new = Failing::new().set(Failing::title, title.as_str());
                new.create().on(tx).await?;
                Err(Error::Configuration("the block's".into()))
            })
            .await;
        assert!(failed.unwrap_err().to_string().contains("the block's"));
        let got = take();
        assert!(got.len() == 1 && got[0].contains(&title), "{got:?}");
        db.close().await;
    }
}

/// The callbacks of a dropped caller see the pool it ran on, its zone and its locale, never the
/// transaction that is over. `close` waits for them.
#[tokio::test]
async fn a_carried_callback_keeps_its_context() {
    for db in dbs("carried_context").await {
        for commits in [true, false] {
            let title = title();
            let got = Arc::new(Mutex::new(None));
            let to = got.clone();
            let ask = move || {
                let current = Current::get().unwrap();
                *to.lock().unwrap() = Some((
                    !current.__in_block(),
                    loco_orm::zone::current().name(),
                    loco_orm::locale::scoped_locale(),
                ));
            };
            let zone = loco_orm::zone::TimeZone::named("Paris").unwrap();
            let block = loco_orm::transaction::<_, _, Error>(async |current| {
                let new = Note::new().set(Note::title, title.as_str());
                new.create().await?;
                if commits {
                    current.after_commit(ask);
                } else {
                    current.after_rollback(ask);
                    std::future::pending::<()>().await;
                }
                Ok(())
            });
            let block = loco_orm::zone::with_zone(zone, db.scope(block));
            let block = loco_orm::locale::with_locale("fr", block);
            if commits {
                assert!(!drop_when(block, || committing(&title)).await);
            } else {
                let _ = tokio::time::timeout(Duration::from_millis(100), block).await;
            }
            db.finish_callbacks().await;
            let got = got.lock().unwrap().take();
            let expected = (true, "Paris".to_owned(), Some("fr".to_owned()));
            assert_eq!(got, Some(expected), "commits: {commits}");
        }
        // `close` waits: the callback has run when it returns.
        let log = Log::default();
        let tx = db.begin().await.unwrap();
        tx.after_rollback(push(&log, "before close"));
        drop(tx);
        db.close().await;
        assert_eq!(*log.lock().unwrap(), ["before close"]);
    }
}
