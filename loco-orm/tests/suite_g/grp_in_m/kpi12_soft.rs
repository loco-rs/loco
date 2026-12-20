//! KPI 12 (D1700): soft delete (`delete`, `restore`, `force_destroy`, `only_deleted`,
//! `with_deleted`) and the write hooks (`before_save_in`, `after_write`, `after_commit`)
//! executed under the contexts of the maturity space on SQLite and PostgreSQL (when
//! `ORM_PG_URL` is set).

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;
use super::scratch;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions, Isolation, TxOptions};

#[model(table_name = "ks_docs", callbacks)]
pub struct Doc {
    pub id: Id<Doc>,
    pub title: String,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Soft delete without callbacks: every write is one statement, so it runs on any executor.
#[model(table_name = "ks_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub title: String,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// `(hook, op, title)` in the order the hooks ran.
static EVENTS: Mutex<Vec<(&'static str, Op, String)>> = Mutex::new(Vec::new());
static SERIAL: AtomicU64 = AtomicU64::new(0);

fn note(hook: &'static str, op: Op, title: &str) {
    EVENTS.lock().unwrap().push((hook, op, title.to_string()));
}

fn events_of(prefix: &str) -> Vec<(&'static str, Op, String)> {
    EVENTS
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, _, t)| t.starts_with(prefix))
        .cloned()
        .collect()
}

impl Callbacks for Doc {
    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait declares this method async"
    )]
    async fn before_save_in<E: loco_orm::Primary>(
        draft: &mut Draft<'_, Self>,
        op: Op,
        _db: &E,
    ) -> Result<()> {
        if let Some(title) = draft.get(Self::title) {
            note("before_write", op, &title);
            if title.ends_with("-halt") {
                return Err(Error::aborted::<Self>(op));
            }
        }
        Ok(())
    }

    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait declares this method async"
    )]
    async fn after_write<E: Executor>(&self, op: Op, _db: &E) -> Result<()> {
        note("after_write", op, &self.title);
        Ok(())
    }

    fn after_commit(&self, op: Op) {
        note("after_commit", op, &self.title);
    }
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE ks_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, \
     deleted_at TEXT, created_at TEXT NOT NULL, updated_at TEXT NOT NULL)",
    "CREATE TABLE ks_docs (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, \
     deleted_at TEXT, created_at TEXT NOT NULL, updated_at TEXT NOT NULL)",
];
const PG_DDL: [&str; 2] = [
    "CREATE TABLE ks_notes (id bigserial PRIMARY KEY, title text NOT NULL, \
     deleted_at timestamptz, created_at timestamptz NOT NULL, updated_at timestamptz NOT NULL)",
    "CREATE TABLE ks_docs (id bigserial PRIMARY KEY, title text NOT NULL, \
     deleted_at timestamptz, created_at timestamptz NOT NULL, updated_at timestamptz NOT NULL)",
];

async fn setup(db: &Db, ddl: &[&str]) {
    for s in ddl {
        raw::execute(s).run().on(db).await.unwrap();
    }
}

/// A title no other battery run (any test, any context) shares.
fn unique(kind: &str) -> String {
    let tag = TAG.with(|t| t.borrow().clone());
    format!("{tag}{}-{kind}", SERIAL.fetch_add(1, Ordering::SeqCst))
}

thread_local! {
    /// The running test's prefix (each test owns its thread: a current-thread runtime).
    static TAG: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

fn tag_test(tag: &str) -> String {
    TAG.with(|t| *t.borrow_mut() = tag.to_string());
    tag.to_string()
}

fn hooks(title: &str) -> Vec<(&'static str, Op)> {
    events_of(title)
        .into_iter()
        .map(|(h, o, _)| (h, o))
        .collect()
}

/// soft.delete / restore / `force_delete` / `only_deleted` / `with_deleted` on a model without
/// callbacks, on the executor as given.
async fn soft_battery(ex: &impl loco_orm::Primary) -> Result<()> {
    let stem = unique("n");
    let keep = format!("{stem}-keep");
    let gone = format!("{stem}-gone");
    let live = Note::new()
        .set(Note::title, keep.as_str())
        .create()
        .on(ex)
        .await?;
    let doomed = Note::new()
        .set(Note::title, gone.as_str())
        .create()
        .on(ex)
        .await?;
    let mine = |q: Query<Note>| q.filter(Note::title.starts_with(stem.as_str()));

    // soft.delete: the row is marked, not removed, and reads leave it out.
    doomed.clone().destroy().on(ex).await?;
    assert!(matches!(
        Note::find(doomed.id).on(ex).await,
        Err(Error::NotFound { .. })
    ));
    assert_eq!(mine(Note::query()).count().on(ex).await?, 1);
    // soft.with_deleted: marked rows are back.
    assert_eq!(mine(Note::query().with_deleted()).count().on(ex).await?, 2);
    // soft.only_deleted: only the marked ones.
    let marked = mine(Note::query().only_deleted()).all().on(ex).await?;
    assert_eq!(marked.len(), 1);
    assert_eq!(marked[0].id, doomed.id);
    assert!(marked[0].deleted_at.is_some());

    // soft.restore: the marker is cleared, the row is live again.
    let back = marked.into_iter().next().unwrap().restore().on(ex).await?;
    assert_eq!(back.deleted_at, None);
    assert_eq!(Note::find(doomed.id).on(ex).await?.title, gone);
    assert_eq!(mine(Note::query().only_deleted()).count().on(ex).await?, 0);

    // soft.force_delete: a real DELETE of a live row ...
    back.force_destroy().on(ex).await?;
    assert_eq!(mine(Note::query().with_deleted()).count().on(ex).await?, 1);
    // ... and of a row that is already marked.
    live.destroy().on(ex).await?;
    assert_eq!(mine(Note::query().only_deleted()).count().on(ex).await?, 1);
    let marked = mine(Note::query().only_deleted()).sole().on(ex).await?;
    marked.force_destroy().on(ex).await?;
    assert_eq!(mine(Note::query().with_deleted()).count().on(ex).await?, 0);
    Ok(())
}

/// `hook.before_write` / `after_write` (and, with `check_commits` once the outermost
/// transaction ended, `after_commit`) on a soft-delete model with callbacks, which writes only
/// through a transaction.
async fn hook_battery(
    tx: &(impl loco_orm::InTransaction + loco_orm::Primary),
    kind: &str,
) -> Result<()> {
    let keep = unique(&format!("{kind}keep"));
    let gone = unique(&format!("{kind}gone"));
    let live = Doc::new()
        .set(Doc::title, keep.as_str())
        .create()
        .on(tx)
        .await?;
    let doomed = Doc::new()
        .set(Doc::title, gone.as_str())
        .create()
        .on(tx)
        .await?;
    assert_eq!(
        hooks(&keep),
        [("before_write", Op::Create), ("after_write", Op::Create)]
    );

    // On update.
    let renamed = format!("{keep}-renamed");
    let live = live
        .change()
        .set(Doc::title, renamed.as_str())
        .update()
        .on(tx)
        .await?;
    assert_eq!(live.title, renamed);
    assert_eq!(
        hooks(&renamed),
        [("before_write", Op::Update), ("after_write", Op::Update)]
    );

    // before_write may abort: no row, no after_write.
    let halted = unique("halt");
    let err = Doc::new()
        .set(Doc::title, halted.as_str())
        .create()
        .on(tx)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Aborted { .. }), "{err:?}");
    assert_eq!(hooks(&halted), [("before_write", Op::Create)]);
    assert_eq!(
        Doc::query()
            .filter(Doc::title.eq(halted.as_str()))
            .count()
            .on(tx)
            .await?,
        0
    );

    // A soft delete runs after_write(Delete); the row is marked and restore brings it back.
    doomed.clone().destroy().on(tx).await?;
    assert_eq!(
        hooks(&gone),
        [
            ("before_write", Op::Create),
            ("after_write", Op::Create),
            ("after_write", Op::Delete)
        ]
    );
    let marked = Doc::query()
        .only_deleted()
        .filter(Doc::title.eq(gone.as_str()))
        .sole()
        .on(tx)
        .await?;
    assert!(marked.deleted_at.is_some());
    let back = marked.restore().on(tx).await?;
    assert_eq!(back.deleted_at, None);
    back.force_destroy().on(tx).await?;
    assert_eq!(
        Doc::query()
            .with_deleted()
            .filter(Doc::title.eq(gone.as_str()))
            .count()
            .on(tx)
            .await?,
        0
    );
    Ok(())
}

/// Every soft-delete and hook feature once, on one executor over the table's own rows (unique
/// titles, so it runs repeatedly over one table).
async fn battery(ex: &impl loco_orm::Transact) -> Result<()> {
    soft_battery(ex).await?;
    // A write that rolls back never reaches after_commit (checked at the end of the test).
    let rolled = unique("-rb-rolled");
    let attempt: Result<()> = ex
        .transaction(async |t| -> Result<()> {
            hook_battery(t, "rb").await?;
            Doc::new()
                .set(Doc::title, rolled.as_str())
                .create()
                .on(t)
                .await?;
            Err(Error::aborted::<Doc>(Op::Create))
        })
        .await;
    assert!(attempt.is_err());
    assert_eq!(
        Doc::query()
            .filter(Doc::title.eq(rolled.as_str()))
            .count()
            .on(ex)
            .await?,
        0
    );
    // The same battery committed.
    ex.transaction(async |t| -> Result<()> { hook_battery(t, "ok").await })
        .await?;
    Ok(())
}

/// `hook.after_commit`, once the outermost transaction (if any) has ended: a committed
/// transaction runs it once per row, for the row's last state (a created-then-renamed row
/// reports `Create` with the new title, a created-then-deleted one `Delete`); a rolled-back
/// one never does.
fn check_commits(tag: &str) {
    check_commits_of(tag, None);
}

/// `check_commits`, with the number of batteries that ran to the end named by the caller. A test
/// that cancels batteries mid-run cannot count them from `after_write`: a cancelled body reaches
/// its writes (how far depends on how often the database answers before a poll) and rolls back.
fn check_commits_of(tag: &str, completed: Option<usize>) {
    let seen = events_of(tag);
    let commits: Vec<(Op, String)> = seen
        .iter()
        .filter(|(h, _, _)| *h == "after_commit")
        .map(|(_, o, t)| (*o, t.clone()))
        .collect();
    assert!(
        commits.iter().all(|(_, t)| !t.contains("-rb")),
        "rolled back, yet committed: {commits:?}"
    );
    let renamed = commits
        .iter()
        .filter(|(o, t)| *o == Op::Create && t.ends_with("-okkeep-renamed"))
        .count();
    let deleted = commits
        .iter()
        .filter(|(o, t)| *o == Op::Delete && t.ends_with("-okgone"))
        .count();
    let batteries = seen
        .iter()
        .filter(|(h, o, t)| *h == "after_write" && *o == Op::Create && t.ends_with("-okkeep"))
        .count();
    let batteries = completed.unwrap_or(batteries);
    assert!(batteries > 0);
    assert_eq!(renamed, batteries, "{commits:?}");
    assert_eq!(deleted, batteries, "{commits:?}");
    assert_eq!(commits.len(), 2 * batteries, "{commits:?}");
}

async fn each_db(
    name: &str,
    opts: impl Fn(ConnectOptions) -> ConnectOptions,
) -> scratch::Held<Vec<(&'static str, Db)>> {
    let mut out = Vec::new();
    let dir = scratch::path(format!("kpi12s_{name}_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&dir);
    let url = format!("sqlite://{}?mode=rwc", dir.display());
    if name != "stmt" && name != "tz" {
        let db = Db::connect_with(opts(ConnectOptions::new(&url)))
            .await
            .unwrap();
        setup(&db, &SQLITE_DDL).await;
        out.push(("sqlite", db));
    }
    if let Ok(pg_url) = crate::common::pg_server_url() {
        let admin = Db::connect(&pg_url).await.unwrap();
        let schema = format!("ks_{name}");
        for sql in [
            format!("DROP SCHEMA IF EXISTS {schema} CASCADE"),
            format!("CREATE SCHEMA {schema}"),
        ] {
            raw::execute(&sql).run().on(&admin).await.unwrap();
        }
        let o = opts(
            ConnectOptions::new(&pg_url)
                .session_variable("search_path", loco_orm::SessionValue::Text(schema)),
        );
        let db = Db::connect_with(o).await.unwrap();
        setup(&db, &PG_DDL).await;
        out.push(("postgres", db));
    }
    scratch::Held::new(out, [dir])
}

macro_rules! nest {
    ($ex:expr;) => { battery($ex).await };
    ($ex:expr; $x:ident $($rest:ident)*) => {
        $ex.transaction(async |$x| -> Result<()> { nest!($x; $($rest)*) }).await
    };
}

#[tokio::test]
async fn s_pool() {
    let tag = tag_test("kspool_");
    for (_, db) in each_db("pool", |o| o).await {
        battery(&db).await.unwrap();
    }
    check_commits(&tag);
}
#[tokio::test]
async fn s_tx() {
    let tag = tag_test("kstx_");
    for (_, db) in each_db("tx", |o| o).await {
        nest!(&db; t).unwrap();
    }
    check_commits(&tag);
}
#[tokio::test]
async fn s_savepoint_d1() {
    let tag = tag_test("kssp1_");
    for (_, db) in each_db("sp1", |o| o).await {
        nest!(&db; t s1).unwrap();
    }
    check_commits(&tag);
}
#[tokio::test]
async fn s_pool_size_1() {
    let tag = tag_test("ksp1_");
    for (_, db) in each_db("p1", |o| o.max_connections(1)).await {
        battery(&db).await.unwrap();
        nest!(&db; t s1).unwrap();
    }
    check_commits(&tag);
}
#[tokio::test]
async fn s_pg_schema() {
    let Some(db) = common::pg("ks_schema").await else {
        return;
    };
    setup(&db, &PG_DDL).await;
    battery(&db).await.unwrap();
}

// ---- the remaining contexts of the maturity space (D2026)

#[tokio::test]
async fn s_savepoint_d2() {
    let tag = tag_test("kssp2_");
    for (_, db) in each_db("sp2", |o| o).await {
        nest!(&db; t s1 s2).unwrap();
    }
    check_commits(&tag);
}

#[tokio::test]
async fn s_savepoint_d5() {
    let tag = tag_test("kssp5_");
    for (_, db) in each_db("sp5", |o| o).await {
        nest!(&db; t s1 s2 s3 s4 s5).unwrap();
    }
    check_commits(&tag);
}

#[tokio::test(flavor = "current_thread")]
async fn s_rt_current_thread() {
    let tag = tag_test("ksrt_");
    for (_, db) in each_db("rtc", |o| o).await {
        battery(&db).await.unwrap();
        nest!(&db; t s1).unwrap();
    }
    check_commits(&tag);
}

async fn at_isolation(tag: &str, name: &str, level: Isolation) {
    if crate::common::pg_server_url().is_err() {
        return;
    }
    let tag = tag_test(tag);
    for (d, db) in each_db(name, |o| o).await {
        if d != "postgres" {
            continue;
        }
        db.transaction_with(
            TxOptions::new().isolation(level),
            async |tx| -> Result<()> { battery(tx).await },
        )
        .await
        .unwrap();
    }
    check_commits(&tag);
}

#[tokio::test]
async fn s_tx_repeatable_read() {
    at_isolation("ksrr_", "rr", Isolation::RepeatableRead).await;
}

#[tokio::test]
async fn s_tx_serializable() {
    at_isolation("ksser_", "ser", Isolation::Serializable).await;
}

#[tokio::test]
async fn s_stmt_timeout() {
    if crate::common::pg_server_url().is_err() {
        return;
    }
    let tag = tag_test("kssto_");
    let opts = |o: ConnectOptions| o.statement_timeout(Some(std::time::Duration::from_secs(20)));
    for (d, db) in each_db("stmt", opts).await {
        if d != "postgres" {
            continue;
        }
        battery(&db).await.unwrap();
        nest!(&db; t s1).unwrap();
    }
    check_commits(&tag);
}

#[tokio::test]
async fn s_sqlite_wal() {
    let tag = tag_test("kswal_");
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
        battery(&db).await.unwrap();
        nest!(&db; t s1).unwrap();
    }
    check_commits(&tag);
}

#[tokio::test]
async fn s_sqlite_memory() {
    let tag = tag_test("ksmem_");
    let db = Db::connect("sqlite::memory:").await.unwrap();
    setup(&db, &SQLITE_DDL).await;
    battery(&db).await.unwrap();
    nest!(&db; t s1).unwrap();
    check_commits(&tag);
}

#[tokio::test]
async fn s_tz_non_utc() {
    if crate::common::pg_server_url().is_err() {
        return;
    }
    let tag = tag_test("kstz_");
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
        battery(&db).await.unwrap();
        nest!(&db; t s1).unwrap();
    }
    check_commits(&tag);
}

#[tokio::test]
async fn s_stmt_cache_evict() {
    let tag = tag_test("ksev_");
    for (_, db) in each_db("evict", |o| o.statement_cache_capacity(8)).await {
        for i in 0..200i64 {
            let (n,) = raw::query::<(i64,)>(&format!("SELECT {i}"))
                .first()
                .on(&db)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(n, i);
        }
        battery(&db).await.unwrap();
    }
    check_commits(&tag);
}

// ---- D2027: after a failed statement (isolated by a savepoint), and a cancelled transaction

#[tokio::test]
async fn s_tx_failed() {
    let tag = tag_test("kstf_");
    for (_, db) in each_db("txf", |o| o).await {
        db.transaction(async |tx| -> Result<()> {
            let inner: Result<()> = tx
                .transaction(async |sp| {
                    raw::execute("SELECT * FROM ks_no_such_table")
                        .run()
                        .on(sp)
                        .await?;
                    Ok(())
                })
                .await;
            assert!(inner.is_err());
            battery(tx).await
        })
        .await
        .unwrap();
    }
    check_commits(&tag);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s_cancel() {
    let tag = tag_test("kscn_");
    let mut completed = 0;
    for (_, db) in each_db("cancel", |o| o.max_connections(1)).await {
        for k in 0..20u32 {
            let mut body = Box::pin(db.transaction(async |tx| -> Result<()> {
                battery(tx).await?;
                raw::execute("SELECT * FROM ks_no_such_table")
                    .run()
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
                    std::task::Poll::Ready(_) => std::task::Poll::Ready(()),
                    std::task::Poll::Pending => {
                        cx.waker().wake_by_ref();
                        std::task::Poll::Pending
                    }
                }
            })
            .await;
            drop(body);
        }
        battery(&db).await.unwrap();
        completed += 1;
    }
    check_commits_of(&tag, Some(completed));
}
