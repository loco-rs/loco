//! A hooked create or update whose hooks need no transaction runs without `BEGIN`/`COMMIT`.
//!
//! The skip holds only when the model keeps every transaction-needing `Callbacks` method at its
//! default (`before_save_in`, `after_write`, `after_write_in`, `before_commit_in`,
//! `after_commit_in`), its chain holds `before_*` entries alone, and nothing else on the write
//! needs one: no db-touching validation, counter cache, touch, runtime callback, outer
//! transaction or pinned connection. Dependents and an optimistic lock add no statement to a
//! create or update. Every case below checks the
//! `BEGIN` count, the stored rows and the callback order. SQLite always runs; PostgreSQL runs
//! after it, in the same test, when `ORM_PG_URL` is set: the "defaults seen" record is
//! process-wide, so only the first backend starts from a model that has never saved.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::scratch;
use std::cell::{Cell, RefCell};
use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{CallbackPhase, Dialect};

thread_local! {
    static RAN: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    static FAIL: Cell<bool> = const { Cell::new(false) };
}

fn ran(what: &'static str) {
    RAN.with(|r| r.borrow_mut().push(what));
}

fn take() -> Vec<&'static str> {
    RAN.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

fn fail() -> bool {
    FAIL.with(Cell::get)
}

fn set_fail(on: bool) {
    FAIL.with(|f| f.set(on));
}

fn boom() -> Error {
    Error::Configuration("p9 boom".into())
}

/// Only sync `before_*` hooks: the case that skips.
#[model(table_name = "p9_bare", callbacks)]
pub struct P9Bare {
    pub id: Id<P9Bare>,
    pub title: String,
    #[column(default)]
    pub votes: i32,
}

impl Callbacks for P9Bare {
    fn before_create(new: &mut Draft<'_, Self>) -> Result<()> {
        ran("before_create");
        if let Some(title) = new.get(Self::title) {
            new.set(Self::title, title.to_uppercase());
        }
        Ok(())
    }
    fn before_update(_changes: &mut Draft<'_, Self>) -> Result<()> {
        ran("before_update");
        Ok(())
    }
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_save(|_| {
            ran("before_save");
            Ok(())
        });
    }
}

/// An `after_save` chain entry keeps the transaction.
#[model(table_name = "p9_after_save", callbacks)]
pub struct P9AfterSave {
    pub id: Id<P9AfterSave>,
    pub title: String,
}

impl Callbacks for P9AfterSave {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_save(|_| {
            ran("after_save");
            Ok(())
        });
    }
}

/// An `after_commit` chain entry keeps the transaction.
#[model(table_name = "p9_after_commit", callbacks)]
pub struct P9AfterCommit {
    pub id: Id<P9AfterCommit>,
    pub title: String,
}

impl Callbacks for P9AfterCommit {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_commit(|_, _| ran("after_commit"));
    }
}

#[model(table_name = "p9_ov_bwi", callbacks)]
pub struct P9OvBwi {
    pub id: Id<P9OvBwi>,
    pub title: String,
}

impl Callbacks for P9OvBwi {
    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait declares this method async"
    )]
    async fn before_save_in<E: loco_orm::Primary>(
        _draft: &mut Draft<'_, Self>,
        _op: Op,
        _db: &E,
    ) -> Result<()> {
        ran("before_save_in");
        Ok(())
    }
}

/// `after_write` that fails on demand: the failure rolls the save back.
#[model(table_name = "p9_ov_aw", callbacks)]
pub struct P9OvAw {
    pub id: Id<P9OvAw>,
    pub title: String,
}

impl Callbacks for P9OvAw {
    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait declares this method async"
    )]
    async fn after_write<E: Executor>(&self, _op: Op, _db: &E) -> Result<()> {
        ran("after_write");
        if fail() {
            return Err(boom());
        }
        Ok(())
    }
}

#[model(table_name = "p9_ov_awi", callbacks)]
pub struct P9OvAwi {
    pub id: Id<P9OvAwi>,
    pub title: String,
}

impl Callbacks for P9OvAwi {
    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait declares this method async"
    )]
    async fn after_write_in<E: loco_orm::Primary + loco_orm::Lockable>(
        &self,
        _op: Op,
        _db: &E,
    ) -> Result<()> {
        ran("after_write_in");
        Ok(())
    }
}

#[model(table_name = "p9_ov_bci", callbacks)]
pub struct P9OvBci {
    pub id: Id<P9OvBci>,
    pub title: String,
}

impl Callbacks for P9OvBci {
    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait declares this method async"
    )]
    async fn before_commit_in(&self, _op: Op, _tx: &loco_orm::Transaction<'_>) -> Result<()> {
        ran("before_commit_in");
        Ok(())
    }
}

#[model(table_name = "p9_ov_aci", callbacks)]
pub struct P9OvAci {
    pub id: Id<P9OvAci>,
    pub title: String,
}

impl Callbacks for P9OvAci {
    fn before_create(_new: &mut Draft<'_, Self>) -> Result<()> {
        if fail() {
            return Err(boom());
        }
        Ok(())
    }
    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait declares this method async"
    )]
    async fn after_commit_in(&self, _op: Op, _db: &Db) -> Result<()> {
        ran("after_commit_in");
        Ok(())
    }
}

/// `before_destroy_in` is no part of a create or update: the save still skips.
#[model(table_name = "p9_ov_bdi", callbacks)]
pub struct P9OvBdi {
    pub id: Id<P9OvBdi>,
    pub title: String,
}

impl Callbacks for P9OvBdi {
    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait declares this method async"
    )]
    async fn before_destroy_in<E: loco_orm::Primary>(&self, _db: &E) -> Result<()> {
        ran("before_destroy_in");
        Ok(())
    }
}

/// A first save that stops in `before_create` decides nothing.
#[model(table_name = "p9_early", callbacks)]
pub struct P9Early {
    pub id: Id<P9Early>,
    pub title: String,
}

impl Callbacks for P9Early {
    fn before_create(_new: &mut Draft<'_, Self>) -> Result<()> {
        ran("before_create");
        if fail() {
            return Err(boom());
        }
        Ok(())
    }
}

#[model(table_name = "p9_box")]
#[has_many(counted: P9Counted)]
pub struct P9Box {
    pub id: Id<P9Box>,
    #[column(default)]
    pub counted_count: i32,
}

#[model(table_name = "p9_counted", callbacks)]
#[belongs_to(p9_box: P9Box, counter_cache = counted_count)]
pub struct P9Counted {
    pub id: Id<P9Counted>,
    pub p9_box_id: Id<P9Box>,
    pub title: String,
}

impl Callbacks for P9Counted {}

#[model(table_name = "p9_shelf")]
pub struct P9Shelf {
    pub id: Id<P9Shelf>,
    pub updated_at: Timestamp,
}

#[model(table_name = "p9_touched", callbacks)]
#[belongs_to(p9_shelf: P9Shelf, touch)]
pub struct P9Touched {
    pub id: Id<P9Touched>,
    pub p9_shelf_id: Id<P9Shelf>,
    pub title: String,
}

impl Callbacks for P9Touched {}

#[model(table_name = "p9_locked", callbacks)]
pub struct P9Locked {
    pub id: Id<P9Locked>,
    pub title: String,
    #[lock_version]
    pub lock_version: i32,
}

impl Callbacks for P9Locked {}

#[model(table_name = "p9_unique", callbacks)]
pub struct P9Unique {
    pub id: Id<P9Unique>,
    #[validate(uniqueness)]
    pub title: String,
}

impl Callbacks for P9Unique {}

#[model(table_name = "p9_parent", callbacks)]
#[has_many(p9_kids: P9Kid, dependent = delete)]
pub struct P9Parent {
    pub id: Id<P9Parent>,
    pub title: String,
}

impl Callbacks for P9Parent {}

#[model(table_name = "p9_kid")]
#[belongs_to(p9_parent: P9Parent)]
pub struct P9Kid {
    pub id: Id<P9Kid>,
    pub p9_parent_id: Id<P9Parent>,
}

/// A runtime `set_callback` keeps the transaction.
#[model(table_name = "p9_dyn", callbacks)]
pub struct P9Dyn {
    pub id: Id<P9Dyn>,
    pub title: String,
}

impl Callbacks for P9Dyn {}

const TITLED: [&str; 11] = [
    "p9_after_save",
    "p9_after_commit",
    "p9_ov_bwi",
    "p9_ov_aw",
    "p9_ov_awi",
    "p9_ov_bci",
    "p9_ov_aci",
    "p9_ov_bdi",
    "p9_early",
    "p9_parent",
    "p9_dyn",
];

async fn schema(db: &Db) -> Result<()> {
    let (pk, fk, ts) = match db.dialect() {
        Dialect::Sqlite => ("INTEGER PRIMARY KEY AUTOINCREMENT", "INTEGER", "TEXT"),
        _ => ("bigserial PRIMARY KEY", "bigint", "timestamptz"),
    };
    let mut ddl = Vec::new();
    for table in [
        "p9_kid",
        "p9_counted",
        "p9_touched",
        "p9_box",
        "p9_shelf",
        "p9_bare",
        "p9_locked",
        "p9_unique",
    ]
    .into_iter()
    .chain(TITLED)
    {
        ddl.push(format!("DROP TABLE IF EXISTS {table}"));
    }
    for table in TITLED {
        ddl.push(format!(
            "CREATE TABLE {table} (id {pk}, title TEXT NOT NULL)"
        ));
    }
    ddl.extend([
        format!("CREATE TABLE p9_bare (id {pk}, title TEXT NOT NULL, votes INTEGER NOT NULL DEFAULT 0)"),
        format!("CREATE TABLE p9_box (id {pk}, counted_count INTEGER NOT NULL DEFAULT 0)"),
        format!("CREATE TABLE p9_counted (id {pk}, p9_box_id {fk} NOT NULL, title TEXT NOT NULL)"),
        format!("CREATE TABLE p9_shelf (id {pk}, updated_at {ts} NOT NULL)"),
        format!("CREATE TABLE p9_touched (id {pk}, p9_shelf_id {fk} NOT NULL, title TEXT NOT NULL)"),
        format!("CREATE TABLE p9_locked (id {pk}, title TEXT NOT NULL, lock_version INTEGER NOT NULL DEFAULT 0)"),
        format!("CREATE TABLE p9_unique (id {pk}, title TEXT NOT NULL)"),
        format!("CREATE TABLE p9_kid (id {pk}, p9_parent_id {fk} NOT NULL)"),
    ]);
    for statement in &ddl {
        raw::execute(statement).run().on(db).await?;
    }
    Ok(())
}

/// The statements the pool runs, from the moment this is called.
struct Seen(Arc<Mutex<Vec<String>>>);

impl Seen {
    fn on(db: &Db) -> Self {
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = seen.clone();
        db.on_statement(move |event| sink.lock().unwrap().push(event.sql().trim().to_owned()));
        Self(seen)
    }

    /// The statements since the last call.
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }

    /// How many transactions began since the last call.
    fn begins(&self) -> usize {
        self.take()
            .iter()
            .filter(|s| s.starts_with("BEGIN"))
            .count()
    }
}

/// Saves `M` three times with one create shape: every save keeps its transaction.
macro_rules! keeps {
    ($db:expr, $seen:expr, $model:ident) => {{
        for n in 0..3 {
            $model::new()
                .set($model::title, format!("t{n}"))
                .create()
                .on($db)
                .await?;
            assert_eq!(
                $seen.begins(),
                1,
                "{} create {n} kept BEGIN",
                stringify!($model)
            );
        }
        let row = $model::query().first().on($db).await?.unwrap();
        row.change()
            .set($model::title, "changed")
            .update()
            .on($db)
            .await?;
        assert_eq!(
            $seen.begins(),
            1,
            "{} update kept BEGIN",
            stringify!($model)
        );
        assert_eq!($model::query().count().on($db).await?, 3);
    }};
}

async fn run(db: &Db, fresh: bool) -> Result<()> {
    schema(db).await?;
    let seen = Seen::on(db);
    take();
    set_fail(false);

    // The skip case. The first save probes the defaults (a transaction); once each
    // transaction-needing default has been seen to run, the next saves go straight through.
    let first = P9Bare::new()
        .set(P9Bare::title, "one")
        .create()
        .on(db)
        .await?;
    assert_eq!(seen.begins(), usize::from(fresh), "the probing create");
    assert_eq!(take(), ["before_create", "before_save"]);
    let second = P9Bare::new()
        .set(P9Bare::title, "two")
        .create()
        .on(db)
        .await?;
    let statements = seen.take();
    assert!(
        statements
            .iter()
            .all(|s| !s.starts_with("BEGIN") && !s.starts_with("COMMIT")),
        "a bare create: {statements:?}"
    );
    assert_eq!(statements.len(), 1, "one INSERT: {statements:?}");
    assert_eq!(take(), ["before_create", "before_save"]);
    assert_eq!((second.title.as_str(), second.votes), ("TWO", 0));
    let first = first.change().set(P9Bare::votes, 5).update().on(db).await?;
    assert_eq!(seen.begins(), 0, "a bare update");
    assert_eq!(take(), ["before_update", "before_save"]);
    let stored = P9Bare::query().order(P9Bare::id.asc()).all().on(db).await?;
    assert_eq!(
        stored
            .iter()
            .map(|r| (r.title.as_str(), r.votes))
            .collect::<Vec<_>>(),
        [("ONE", 5), ("TWO", 0)]
    );
    assert_eq!(first.votes, 5);

    // Inside an outer transaction the save runs on it: one BEGIN, the outer one.
    db.transaction(async |tx| {
        P9Bare::new()
            .set(P9Bare::title, "three")
            .create()
            .on(tx)
            .await?;
        P9Bare::new()
            .set(P9Bare::title, "four")
            .create()
            .on(tx)
            .await?;
        Ok(())
    })
    .await?;
    assert_eq!(seen.begins(), 1, "the outer transaction only");
    assert_eq!(P9Bare::query().count().on(db).await?, 4);
    take();

    // A rolled-back outer transaction takes the bare save with it.
    let undone: Result<()> = db
        .transaction(async |tx| {
            P9Bare::new()
                .set(P9Bare::title, "five")
                .create()
                .on(tx)
                .await?;
            Err(boom())
        })
        .await;
    assert!(undone.is_err());
    assert_eq!(P9Bare::query().count().on(db).await?, 4);
    seen.take();
    take();

    // A `before_*` that stops the save: no row, no transaction to undo.
    set_fail(true);
    assert!(P9Early::new()
        .set(P9Early::title, "x")
        .create()
        .on(db)
        .await
        .is_err());
    assert_eq!(take(), ["before_create"]);
    set_fail(false);
    assert_eq!(P9Early::query().count().on(db).await?, 0);
    seen.take();
    // A first save that stopped early decided nothing: the next one still probes.
    P9Early::new()
        .set(P9Early::title, "y")
        .create()
        .on(db)
        .await?;
    assert_eq!(
        seen.begins(),
        usize::from(fresh),
        "the probe after an early stop"
    );
    P9Early::new()
        .set(P9Early::title, "z")
        .create()
        .on(db)
        .await?;
    assert_eq!(seen.begins(), 0, "decided after a full save");
    take();

    // Each transaction-needing override keeps the transaction on every save.
    keeps!(db, seen, P9OvBwi);
    keeps!(db, seen, P9OvAw);
    keeps!(db, seen, P9OvAwi);
    keeps!(db, seen, P9OvBci);
    keeps!(db, seen, P9OvAci);
    take();

    // An `after_write` that fails rolls its save back.
    set_fail(true);
    let failed = P9OvAw::new()
        .set(P9OvAw::title, "rolled back")
        .create()
        .on(db)
        .await
        .unwrap_err();
    set_fail(false);
    assert!(matches!(failed, Error::Configuration(_)), "{failed:?}");
    assert_eq!(seen.begins(), 1);
    assert_eq!(
        P9OvAw::query()
            .filter(P9OvAw::title.eq("rolled back"))
            .count()
            .on(db)
            .await?,
        0
    );
    assert_eq!(take(), ["after_write"]);

    // A first save that stops early on a model that overrides `after_commit_in` decides
    // nothing either, and the next saves keep their transaction.
    set_fail(true);
    assert!(P9OvAci::new()
        .set(P9OvAci::title, "early")
        .create()
        .on(db)
        .await
        .is_err());
    set_fail(false);
    seen.take();
    for _ in 0..2 {
        P9OvAci::new()
            .set(P9OvAci::title, "later")
            .create()
            .on(db)
            .await?;
        assert_eq!(seen.begins(), 1);
    }
    take();

    // `before_destroy_in` does not touch a create or update.
    P9OvBdi::new()
        .set(P9OvBdi::title, "a")
        .create()
        .on(db)
        .await?;
    seen.take();
    P9OvBdi::new()
        .set(P9OvBdi::title, "b")
        .create()
        .on(db)
        .await?;
    assert_eq!(seen.begins(), 0, "before_destroy_in is no write hook");

    // The write-side disqualifiers.
    keeps!(db, seen, P9AfterSave);
    keeps!(db, seen, P9AfterCommit);
    db.set_callback::<P9Dyn>(CallbackPhase::AfterCommit, "p9", None, |_, _| {});
    keeps!(db, seen, P9Dyn);
    db.reset_callbacks();
    take();

    let counted_in = P9Box::new().create().on(db).await?;
    seen.take();
    for n in 0..3 {
        P9Counted::new()
            .set(P9Counted::p9_box_id, counted_in.id)
            .set(P9Counted::title, format!("c{n}"))
            .create()
            .on(db)
            .await?;
        assert_eq!(seen.begins(), 1, "counter cache");
    }
    assert_eq!(P9Box::find(counted_in.id).on(db).await?.counted_count, 3);

    let shelf = P9Shelf::new().create().on(db).await?;
    seen.take();
    for n in 0..3 {
        P9Touched::new()
            .set(P9Touched::p9_shelf_id, shelf.id)
            .set(P9Touched::title, format!("t{n}"))
            .create()
            .on(db)
            .await?;
        assert_eq!(seen.begins(), 1, "touch");
    }

    // Dependents are the destroy's, and a lock version is part of the statement.
    for n in 0..3 {
        let probing = usize::from(fresh && n == 0);
        P9Parent::new()
            .set(P9Parent::title, format!("p{n}"))
            .create()
            .on(db)
            .await?;
        assert_eq!(seen.begins(), probing, "dependents create {n}");
        P9Locked::new()
            .set(P9Locked::title, format!("l{n}"))
            .create()
            .on(db)
            .await?;
        assert_eq!(seen.begins(), probing, "lock_version create {n}");
    }
    let parent = P9Parent::query().first().on(db).await?.unwrap();
    parent
        .change()
        .set(P9Parent::title, "changed")
        .update()
        .on(db)
        .await?;
    assert_eq!(seen.begins(), 0, "dependents update");
    let locked = P9Locked::query().first().on(db).await?.unwrap();
    let stale = locked.clone();
    let locked = locked
        .change()
        .set(P9Locked::title, "again")
        .update()
        .on(db)
        .await?;
    assert_eq!(seen.begins(), 0, "lock_version update");
    assert_eq!(locked.lock_version, 1);
    let refused = stale.change().set(P9Locked::title, "stale").update();
    assert!(refused.on(db).await.is_err());
    assert_eq!(P9Locked::find(locked.id).on(db).await?.title, "again");

    for n in 0..3 {
        P9Unique::new()
            .set(P9Unique::title, format!("u{n}"))
            .create()
            .on(db)
            .await?;
        assert_eq!(seen.begins(), 1, "a db-touching validation");
    }
    assert!(P9Unique::new()
        .set(P9Unique::title, "u0")
        .create()
        .on(db)
        .await
        .is_err());
    assert_eq!(P9Unique::query().count().on(db).await?, 3);
    seen.take();

    // A runtime callback set after the model was decided turns the skip off.
    P9Bare::new()
        .set(P9Bare::title, "six")
        .create()
        .on(db)
        .await?;
    assert_eq!(seen.begins(), 0);
    db.set_callback::<P9Bare>(CallbackPhase::AfterCommit, "p9", None, |_, _| {
        ran("dynamic after_commit");
    });
    take();
    P9Bare::new()
        .set(P9Bare::title, "seven")
        .create()
        .on(db)
        .await?;
    assert_eq!(seen.begins(), 1, "a runtime callback");
    assert_eq!(
        take(),
        ["before_create", "before_save", "dynamic after_commit"]
    );
    db.reset_callbacks();
    P9Bare::new()
        .set(P9Bare::title, "eight")
        .create()
        .on(db)
        .await?;
    assert_eq!(seen.begins(), 0);
    take();
    Ok(())
}

/// A pinned connection (transactional tests) keeps the transaction: on PostgreSQL a failed
/// statement must not abort the pin's own transaction.
async fn pinned(db: &Db) -> Result<()> {
    // Decided first, unpinned.
    P9Bare::new()
        .set(P9Bare::title, "p0")
        .create()
        .on(db)
        .await?;
    P9Bare::new()
        .set(P9Bare::title, "p1")
        .create()
        .on(db)
        .await?;
    let pool = db.connection_pool();
    pool.pin_connection(false).await?;
    let seen = Seen::on(db);
    P9Bare::new()
        .set(P9Bare::title, "p2")
        .create()
        .on(db)
        .await?;
    let statements = seen.take();
    assert!(
        statements
            .iter()
            .any(|s| s.starts_with("SAVEPOINT") || s.starts_with("BEGIN")),
        "a pinned save keeps its transaction: {statements:?}"
    );
    assert!(pool.unpin_connection().await?);
    take();
    Ok(())
}

#[tokio::test]
async fn bare_write_without_transaction() -> Result<()> {
    let path = scratch::path(format!("bare_write_{}.db", std::process::id()));
    let url = format!("sqlite://{}?mode=rwc", path.to_path_buf().display());
    let db = Db::connect(&url).await?;
    run(&db, true).await?;
    pinned(&db).await?;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("bare_write: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(&db, false).await?;
    pinned(&db).await
}
