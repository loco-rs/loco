//! Per-test isolation (PLAN §5.3) and the Rails fixtures.
//!
//! - **SQLite**: every [`Cx`] is a fresh in-memory database with
//!   `oracle/schema/sqlite.sql` and only the fixture sets the test declares.
//! - **PostgreSQL**: once per process a template database is built from
//!   `oracle/schema/postgres.sql` (under an advisory lock, reused while the schema
//!   is unchanged) and cloned into `orm_conf_p<pid>`. Every test then runs in one
//!   transaction that loads its fixtures and is rolled back when dropped.
//!   A test that needs a real commit (`after_commit`, `ALTER TABLE`) uses
//!   [`Cx::isolated`]: its own clone of the template, dropped with the `Cx`.
//!
//! Arel tests get their own small schema (`src/arel_schema.sql`: Arel's
//! `FakeRecord` tables), because Arel's `users` and `products` are not the Rails
//! test schema's.

use std::fmt::Write as _;
use std::path::Path;
use std::sync::{Mutex, OnceLock, PoisonError};

use loco_orm::{
    raw, Clock, ConnectOptions, Db, FixedClock, MessageVerifiers, Timestamp, Transaction,
};
use serde_json::Value;
use sqlx::{Connection as _, Executor as _};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

use crate::oracle::{self, Dialect};

const AREL_SCHEMA: &str = include_str!("arel_schema.sql");

/// One conformance test: its database and its oracle. Create it first thing in the
/// test; the test's name (its manifest id) selects the recorded trace.
pub struct Cx {
    db: Db,
    dialect: Dialect,
    fixtures: Vec<Fixture>,
    id: String,
    /// The throwaway database of an isolated PostgreSQL test.
    private: Option<String>,
    /// The server holding `private` ([`Cluster::Pg18`] for a [`Cx::pg18`] test).
    private_cluster: Cluster,
    /// Rails' second database (`arunit2`, `ARUnit2Model`) of a [`Cx::with_second`] test, and on
    /// PostgreSQL the name of the throwaway database holding it.
    second: Option<Db>,
    second_private: Option<String>,
    /// The clock of a [`Cx::travelling`] test.
    travel: Option<Arc<TravelClock>>,
    /// Dropping this (with the `Cx`) disarms the watchdog thread of [`watchdog`].
    _watchdog: std::sync::mpsc::Sender<()>,
}

impl std::fmt::Debug for Cx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cx")
            .field("id", &self.id)
            .field("dialect", &self.dialect)
            .finish_non_exhaustive()
    }
}

/// A clock `Cx::travel` moves (Rails `travel 2.minutes`): the wall clock plus an offset.
struct TravelClock {
    micros: AtomicI64,
    /// `Some`: the clock stands at this instant until `travel` moves it (Rails `travel_to
    /// Time.now` then `travel`); `None`: it follows the wall clock.
    anchor: Option<Timestamp>,
}

/// What the pool is given as its clock.
struct SharedClock(Arc<TravelClock>);

impl Clock for SharedClock {
    fn now(&self) -> Timestamp {
        self.0.anchor.unwrap_or_else(chrono::Utc::now)
            + chrono::Duration::microseconds(self.0.micros.load(Ordering::SeqCst))
    }
}

/// The `Cx`'s way of choosing a clock: the system's, a fixed instant, or a movable one.
enum ClockChoice {
    System,
    At(Timestamp),
    Travel(Arc<TravelClock>),
    /// The system clock, with `ActiveRecord.default_timezone = :local` in the process zone named here
    /// (Rails `with_env_tz zone { with_timezone_config default: :local { .. } }`).
    LocalZone(&'static str),
}

/// Tests in one process run one at a time: the SQL capture and the oracle state
/// are process-wide.
static SERIAL: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

/// How long the harness waits for the test lock or a database connection before it
/// panics with a message instead of hanging the whole run (D132).
const ACQUIRE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

/// Per-test time limit in seconds (env `ORM_TEST_TIMEOUT_SECS`, default 300, 0 = none).
#[allow(
    clippy::option_if_let_else,
    reason = "the explicit match mirrors the Rails branch being ported"
)]
fn test_timeout() -> Option<std::time::Duration> {
    let secs = match std::env::var("ORM_TEST_TIMEOUT_SECS") {
        Ok(v) => v.trim().parse::<u64>().unwrap_or_else(|_| {
            panic!("oracle: ORM_TEST_TIMEOUT_SECS must be a whole number of seconds, got {v:?}")
        }),
        Err(_) => 300,
    };
    (secs > 0).then(|| std::time::Duration::from_secs(secs))
}

/// libtest has no per-test timeout, so a test that hangs would stall the whole run. A watchdog
/// thread aborts the process, naming the test, if the returned sender is not dropped (the `Cx`
/// dropped) within the limit (D133). It writes straight to stderr: libtest's capture would
/// swallow `eprintln!` from a thread spawned by a test.
fn watchdog(id: &str) -> std::sync::mpsc::Sender<()> {
    use std::io::Write as _;
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    if let Some(limit) = test_timeout() {
        let id = id.to_owned();
        let spawned = std::thread::Builder::new()
            .name("orm-watchdog".into())
            .spawn(move || {
                if rx.recv_timeout(limit) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                    let msg = format!(
                        "\nORM_TEST_TIMEOUT: test `{id}` ran longer than {}s \
                         (ORM_TEST_TIMEOUT_SECS); aborting the process\n",
                        limit.as_secs()
                    );
                    let _ = std::io::stderr().write_all(msg.as_bytes());
                    let _ = std::io::stdout().write_all(msg.as_bytes());
                    std::process::abort();
                }
            });
        assert!(
            spawned.is_ok(),
            "oracle: cannot start the test watchdog thread"
        );
    }
    tx
}

pub(crate) fn test_id() -> String {
    let t = std::thread::current();
    let name = t.name().unwrap_or("");
    let id = name.rsplit("::").next().unwrap_or(name);
    assert!(
        !id.is_empty() && id != "main",
        "oracle: cannot tell the test name from thread {name:?}; run under libtest (`cargo test`)"
    );
    id.to_owned()
}

/// Sets the sequence of every single-column integer primary key of the current schema (whatever
/// the column is called: `id`, `"ID"`) to `MAX(key) + 1` of its table.
const RESET_SEQUENCES: &str = r"DO $$
DECLARE r record;
BEGIN
  FOR r IN
    SELECT c.relname, a.attname FROM pg_class c
    JOIN pg_index i ON i.indrelid = c.oid AND i.indisprimary AND i.indnatts = 1
    JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum = i.indkey[0]
    WHERE c.relkind IN ('r', 'p') AND c.relnamespace = current_schema()::regnamespace
      AND NOT a.attisdropped
      AND a.atttypid IN ('int2'::regtype, 'int4'::regtype, 'int8'::regtype)
  LOOP
    EXECUTE format(
      'SELECT setval(pg_get_serial_sequence(%L, %L), (SELECT COALESCE(MAX(%I), 0) + 1 FROM %I), false)',
      quote_ident(r.relname), r.attname, r.attname, r.relname);
  END LOOP;
END $$";

impl Cx {
    /// An ActiveRecord-area test with the Rails fixture sets it declares
    /// (`fixtures :accounts, :companies` -> `&["accounts", "companies"]`).
    ///
    /// # Panics
    /// When the database cannot be set up or the test has no recorded trace.
    pub async fn new(fixtures: &[&str]) -> Self {
        Self::open_with(fixtures, false, false, false, ClockChoice::System).await
    }

    /// An ActiveRecord-area test run with `default_timezone = :local` in the process zone `zone`
    /// (Rails `with_env_tz` + `with_timezone_config default: :local`); the zone stays set for the
    /// rest of the process, which only a `:local` connection reads.
    ///
    /// # Panics
    /// When the database cannot be set up or the test has no recorded trace.
    pub async fn in_zone(fixtures: &[&str], zone: &'static str) -> Self {
        Self::open_with(fixtures, false, false, false, ClockChoice::LocalZone(zone)).await
    }

    /// An ActiveRecord-area test whose clock [`Cx::travel`] moves (Rails `travel 2.minutes`).
    ///
    /// # Panics
    /// When the database cannot be set up or the test has no recorded trace.
    pub async fn travelling(fixtures: &[&str]) -> Self {
        let clock = Arc::new(TravelClock {
            micros: AtomicI64::new(0),
            anchor: None,
        });
        let mut cx = Self::open_with(
            fixtures,
            false,
            false,
            false,
            ClockChoice::Travel(clock.clone()),
        )
        .await;
        cx.travel = Some(clock);
        cx
    }

    /// Like [`Cx::travelling`], but the clock stands still at the instant the `Cx` opens
    /// until `travel` moves it (Rails `travel_to Time.now` followed by `travel`), so a stamp
    /// can be checked against the clock exactly.
    ///
    /// # Panics
    /// When the database cannot be set up or the test has no recorded trace.
    pub async fn frozen_travelling(fixtures: &[&str]) -> Self {
        let clock = Arc::new(TravelClock {
            micros: AtomicI64::new(0),
            anchor: Some(
                Timestamp::from_timestamp(chrono::Utc::now().timestamp(), 0).unwrap_or_default(),
            ),
        });
        let mut cx = Self::open_with(
            fixtures,
            false,
            false,
            false,
            ClockChoice::Travel(clock.clone()),
        )
        .await;
        cx.travel = Some(clock);
        cx
    }

    /// Rails `travel duration`: every clock reading of this test's pool moves on by `by`.
    ///
    /// # Panics
    /// When the test was not opened with [`Cx::travelling`].
    pub fn travel(&self, by: chrono::Duration) {
        let clock = self
            .travel
            .as_ref()
            .unwrap_or_else(|| panic!("oracle: `travel` needs `Cx::travelling`"));
        clock
            .micros
            .fetch_add(by.num_microseconds().unwrap_or(i64::MAX), Ordering::SeqCst);
    }

    /// An ActiveRecord-area test whose clock stands at `now` (Rails `travel_to`): every
    /// `updated_at` a write stamps is `now`.
    ///
    /// # Panics
    /// When the database cannot be set up or the test has no recorded trace.
    pub async fn at(fixtures: &[&str], now: Timestamp) -> Self {
        Self::open_with(fixtures, false, false, false, ClockChoice::At(now)).await
    }

    /// An Arel-area test: the `FakeRecord` schema, no fixtures.
    ///
    /// # Panics
    /// When the database cannot be set up or the test has no recorded trace.
    pub async fn arel() -> Self {
        Self::open_with(&[], true, false, false, ClockChoice::System).await
    }

    /// An `ActiveModel`-area test. Rails runs them without a database; loco-orm's calls need one in
    /// scope, so this opens the small `FakeRecord` schema and no fixtures.
    ///
    /// # Panics
    /// When the database cannot be set up or the test has no recorded trace.
    pub async fn active_model() -> Self {
        Self::arel().await
    }

    /// An ActiveRecord-area test that commits for real: its own database, so what it
    /// commits (or alters) cannot reach another test. On SQLite every `Cx` already is
    /// a fresh in-memory database. On PostgreSQL it is a throwaway clone of the schema
    /// template, dropped when the `Cx` is, and the fixtures are committed in it, so
    /// [`Cx::db`] sees them and [`Cx::tx`] does not load them a second time.
    ///
    /// # Panics
    /// When the database cannot be set up or the test has no recorded trace.
    pub async fn isolated(fixtures: &[&str]) -> Self {
        let mut cx = Self::open_with(fixtures, false, true, false, ClockChoice::System).await;
        if cx.private.is_some() && !cx.fixtures.is_empty() {
            let tx = cx.tx().await;
            tx.commit()
                .await
                .unwrap_or_else(|e| panic!("oracle: fixtures commit failed: {e}"));
            cx.fixtures.clear();
        }
        cx
    }

    /// Like [`Cx::isolated`], but on SQLite the database is a file with two connections, so
    /// two transactions can overlap (opt-in: every other test keeps its one in-memory
    /// connection). On PostgreSQL it is [`Cx::isolated`].
    ///
    /// # Panics
    /// When the database cannot be set up or the test has no recorded trace.
    pub async fn isolated_file(fixtures: &[&str]) -> Self {
        let mut cx = Self::open_with(fixtures, false, true, true, ClockChoice::System).await;
        if cx.private.is_some() && !cx.fixtures.is_empty() {
            let tx = cx.tx().await;
            tx.commit()
                .await
                .unwrap_or_else(|e| panic!("oracle: fixtures commit failed: {e}"));
            cx.fixtures.clear();
        }
        cx
    }

    /// A PostgreSQL test that needs PostgreSQL 18 (`if database_version >= 18_00_00`) or an
    /// extension only that server has (`pg_hint_plan`): [`Cx::isolated`], on the `ORM_PG18_URL`
    /// server. Its rows start with `if oracle::pg18_missing() { return; }`.
    ///
    /// # Panics
    /// Off PostgreSQL, when `ORM_PG18_URL` is unset, or when the database cannot be set up.
    pub async fn pg18(fixtures: &[&str]) -> Self {
        assert!(
            Dialect::current() == Dialect::Postgres,
            "oracle: `Cx::pg18` is for PostgreSQL rows (dialects = [\"postgres\"])"
        );
        let mut cx = Self::open_on(
            Cluster::Pg18,
            fixtures,
            false,
            true,
            false,
            ClockChoice::System,
        )
        .await;
        if !cx.fixtures.is_empty() {
            let tx = cx.tx().await;
            tx.commit()
                .await
                .unwrap_or_else(|e| panic!("oracle: fixtures commit failed: {e}"));
            cx.fixtures.clear();
        }
        cx
    }

    async fn open_with(
        fixtures: &[&str],
        arel: bool,
        isolated: bool,
        file: bool,
        clock: ClockChoice,
    ) -> Self {
        Self::open_on(Cluster::Main, fixtures, arel, isolated, file, clock).await
    }

    async fn open_on(
        cluster: Cluster,
        fixtures: &[&str],
        arel: bool,
        isolated: bool,
        file: bool,
        clock: ClockChoice,
    ) -> Self {
        // The template is built, and what earlier runs left is dropped, by the first test of a process: that can take
        // longer than a test may wait for the lock, so it comes before the lock.
        if Dialect::current() == Dialect::Postgres {
            set_up_pg(cluster).await;
        }
        // The permit is handed back by `Drop for Cx` (a guard field would make every
        // test trip clippy's significant-drop lint).
        tokio::time::timeout(ACQUIRE_TIMEOUT, SERIAL.acquire())
            .await
            .unwrap_or_else(|_| {
                panic!(
                    "oracle: waited {}s for the test lock: an earlier test in this process \
                     never handed it back (see D132)",
                    ACQUIRE_TIMEOUT.as_secs()
                )
            })
            .unwrap_or_else(|_| panic!("oracle: the test lock is closed"))
            .forget();
        // Until `Self` exists, a panic while opening must still hand it back.
        let opening = Release;
        let id = test_id();
        let watchdog = watchdog(&id);
        let dialect = Dialect::current();
        oracle::begin(&id, dialect);
        let fixtures: Vec<Fixture> = fixtures.iter().filter_map(|s| load_fixture(s)).collect();
        let mut private = None;
        let db = match dialect {
            Dialect::Sqlite => sqlite(arel, &fixtures, &clock, file.then_some(id.as_str())).await,
            Dialect::Postgres if isolated => {
                let (db, name) = postgres_private_on(cluster, &id).await;
                private = Some(name);
                db
            }
            Dialect::Postgres => postgres(arel, &clock).await,
        };
        db.on_statement(crate::sql::record);
        // Rails' `ActiveRecord.message_verifiers = MessageVerifiers.new { "secret" }` (signed_id_test,
        // token_for_test); a test of the unconfigured case calls `set_message_verifiers(none())`.
        db.set_message_verifiers(
            MessageVerifiers::new("secret").unwrap_or_else(|e| panic!("oracle: verifiers: {e}")),
        );
        std::mem::forget(opening);
        Self {
            travel: None,
            second: None,
            second_private: None,
            private_cluster: cluster,
            db,
            dialect,
            fixtures,
            id,
            private,
            _watchdog: watchdog,
        }
    }

    /// An ActiveRecord-area test with Rails' second database too (`arunit2`: `ARUnit2Model`, the
    /// databases of `connects_to`): a second in-memory SQLite database with the same schema, or on
    /// PostgreSQL a throwaway clone of the schema template, dropped with the `Cx`. [`Cx::db2`] reads
    /// it; no fixtures are loaded into it.
    ///
    /// # Panics
    /// When a database cannot be set up or the test has no recorded trace.
    pub async fn with_second(fixtures: &[&str]) -> Self {
        let mut cx = Self::open_with(fixtures, false, false, false, ClockChoice::System).await;
        match cx.dialect {
            Dialect::Sqlite => {
                cx.second = Some(sqlite(false, &[], &ClockChoice::System, None).await);
            }
            Dialect::Postgres => {
                let (db, name) = postgres_private(&format!("{}#second", cx.id)).await;
                cx.second = Some(db);
                cx.second_private = Some(name);
            }
        }
        cx
    }

    /// [`Cx::with_second`] over a primary database of its own, so rows the test commits or loads cannot meet those of
    /// tests running beside it (on SQLite both databases are private already).
    ///
    /// # Panics
    /// When a database cannot be set up or the test has no recorded trace.
    pub async fn isolated_with_second(fixtures: &[&str]) -> Self {
        let mut cx = Self::open_with(fixtures, false, true, false, ClockChoice::System).await;
        match cx.dialect {
            Dialect::Sqlite => {
                cx.second = Some(sqlite(false, &[], &ClockChoice::System, None).await);
            }
            Dialect::Postgres => {
                let (db, name) = postgres_private(&format!("{}#second", cx.id)).await;
                cx.second = Some(db);
                cx.second_private = Some(name);
            }
        }
        cx
    }

    /// Rails' second pool on the same database (`Tag2`, `Dog` of `transaction_isolation_test.rb`:
    /// classes with a connection of their own): a pool with its own identity on this test's
    /// PostgreSQL database, so a block open on [`Cx::db`] never joins its statements. A handle made
    /// with `Db::with_default_isolation` is a view of the same pool, not this.
    ///
    /// # Panics
    /// Off PostgreSQL, or when the pool cannot connect.
    pub async fn second_pool(&self) -> Db {
        assert!(
            self.dialect == Dialect::Postgres,
            "oracle: `Cx::second_pool` is for PostgreSQL rows"
        );
        let name = self.private.clone().unwrap_or_else(pg_database_name);
        let options =
            ConnectOptions::new(pg_url_on(self.private_cluster, &name, "")).max_connections(2);
        Db::connect_with(with_clock(options, &ClockChoice::System))
            .await
            .unwrap_or_else(|e| panic!("oracle: cannot open a second pool on {name}: {e}"))
    }

    /// Another pool on this test's database, with `configure` applied to its options (an option a pool
    /// takes only when it connects, such as `async_destroyer`). Its statements are captured too.
    ///
    /// # Panics
    /// When the test was not opened with [`Cx::isolated_file`], or when the pool cannot connect.
    pub async fn pool_with(
        &self,
        configure: impl FnOnce(ConnectOptions) -> ConnectOptions + Send,
    ) -> Db {
        let url = match self.dialect {
            Dialect::Sqlite => {
                let path = sqlite_file(&self.id);
                assert!(
                    path.exists(),
                    "oracle: `Cx::pool_with` needs `Cx::isolated_file`"
                );
                format!("sqlite://{}?mode=rw", path.display())
            }
            Dialect::Postgres => {
                let name = self
                    .private
                    .as_ref()
                    .unwrap_or_else(|| panic!("oracle: `Cx::pool_with` needs `Cx::isolated_file`"));
                pg_url_on(self.private_cluster, name, "")
            }
        };
        let options = configure(ConnectOptions::new(url).max_connections(2));
        let db = Db::connect_with(with_clock(options, &ClockChoice::System))
            .await
            .unwrap_or_else(|e| panic!("oracle: cannot open another pool: {e}"));
        db.on_statement(crate::sql::record);
        db
    }

    /// Another pool on this test's database with `default_timezone = :local` in the process zone `zone`
    /// (see [`Cx::in_zone`]); the test's own pool stays at `:utc`.
    ///
    /// # Panics
    /// As [`Cx::pool_with`].
    pub async fn local_pool(&self, zone: &'static str) -> Db {
        self.pool_with(|options| with_clock(options, &ClockChoice::LocalZone(zone)))
            .await
    }

    /// The second database of a [`Cx::with_second`] test.
    ///
    /// # Panics
    /// When the test was not opened with [`Cx::with_second`].
    #[must_use]
    pub fn db2(&self) -> &Db {
        self.second
            .as_ref()
            .unwrap_or_else(|| panic!("oracle: `db2` needs `Cx::with_second`"))
    }

    /// The test's manifest id.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The dialect of this run.
    #[must_use]
    pub const fn dialect(&self) -> Dialect {
        self.dialect
    }

    /// The database. Outside a transaction on Postgres no fixtures are visible: use
    /// [`Cx::tx`] unless the Rails test itself runs outside one.
    #[must_use]
    pub const fn db(&self) -> &Db {
        &self.db
    }

    /// A transaction holding the declared fixtures, rolled back when dropped —
    /// Rails' transactional tests. On SQLite the single in-memory connection is
    /// held by the transaction while it lives.
    ///
    /// # Panics
    /// When the transaction cannot start or the fixtures cannot be loaded.
    pub async fn tx(&self) -> Transaction<'_> {
        let tx = tokio::time::timeout(ACQUIRE_TIMEOUT, self.db.begin())
            .await
            .unwrap_or_else(|_| {
                panic!(
                    "oracle: no connection for BEGIN after {}s (test {}): is another \
                     transaction of this test still open?",
                    ACQUIRE_TIMEOUT.as_secs(),
                    self.id
                )
            })
            .unwrap_or_else(|e| panic!("oracle: BEGIN failed: {e}"));
        if self.dialect == Dialect::Postgres {
            if !self.fixtures.is_empty() {
                run(&tx, "SET LOCAL session_replication_role = replica").await;
                for f in &self.fixtures {
                    for t in &f.tables {
                        if let Some(sql) = insert_sql(t, Dialect::Postgres) {
                            run(&tx, &sql).await;
                        }
                    }
                }
                run(&tx, "SET LOCAL session_replication_role = origin").await;
            }
            // Sequences are not rolled back with the transaction. Rewind every
            // integer-id sequence, as the Rails recorder does before each test
            // (`oracle/lib/ar_recorder.rb`, D139), so the id of a created row does not
            // depend on which tests ran before in this database.
            run(&tx, RESET_SEQUENCES).await;
        }
        // Rails' fixture transaction is not joinable: a user transaction inside it is the
        // outermost one for `touch_later` (D219).
        tx.__fixture();
        tx
    }
}

impl Drop for Cx {
    fn drop(&mut self) {
        // `oracle::end` panics when a test made no oracle call (and `drop_private` may
        // too); the permit must go back on that path as well, or every later test in
        // the process waits for it forever (D132). Locals drop during unwinding.
        let _release = Release;
        if self.dialect == Dialect::Sqlite {
            // The file database of an `isolated_file` test (`sqlite`): nothing else removes it.
            let path = std::env::temp_dir().join(format!(
                "loco-orm-cx-{}-{}.db",
                std::process::id(),
                self.id
            ));
            for suffix in ["", "-wal", "-shm", "-journal"] {
                let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
            }
        }
        if let Some(name) = self.private.take() {
            drop_private_on(self.private_cluster, &name);
        }
        if let Some(name) = self.second_private.take() {
            drop_private(&name);
        }
        oracle::end();
    }
}

/// Hands the test permit back on drop.
struct Release;

impl Drop for Release {
    fn drop(&mut self) {
        SERIAL.add_permits(1);
    }
}

async fn run<E: loco_orm::Primary>(db: &E, sql: &str) {
    raw::execute(sql)
        .run()
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("oracle: setup statement failed: {e}\n{}", truncate(sql)));
}

fn truncate(s: &str) -> &str {
    s.get(..s.char_indices().nth(400).map_or(s.len(), |(i, _)| i))
        .unwrap_or(s)
}

fn statements(script: &str) -> impl Iterator<Item = &str> {
    script
        .split(";\n")
        .map(|s| {
            s.lines()
                .filter(|l| !l.trim_start().starts_with("--"))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .filter(|s| !s.trim().is_empty())
        .map(|s| &*Box::leak(s.into_boxed_str()))
        .collect::<Vec<_>>()
        .into_iter()
}

// ---- SQLite -----------------------------------------------------------------------

fn with_clock(options: ConnectOptions, clock: &ClockChoice) -> ConnectOptions {
    // The Rails test suite runs with ActiveRecord's own default (false): commit callbacks run in
    // reverse. A Loco pool defaults to the new-app value (true), so the suite says it (D2108).
    let options = options.run_after_transaction_callbacks_in_order_defined(false);
    match clock {
        ClockChoice::System => options,
        ClockChoice::At(at) => options.clock(FixedClock(*at)),
        ClockChoice::Travel(shared) => options.clock(SharedClock(shared.clone())),
        ClockChoice::LocalZone(zone) => {
            // SAFETY: tests of one process hold `SERIAL`, so nothing reads the environment while it changes.
            unsafe { std::env::set_var("TZ", zone) };
            options.default_timezone(loco_orm::DefaultTimezone::Local)
        }
    }
}

/// The database file of the [`Cx::isolated_file`] test `id`.
fn sqlite_file(id: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("loco-orm-cx-{}-{id}.db", std::process::id()))
}

#[allow(
    clippy::option_if_let_else,
    reason = "the explicit match mirrors the Rails branch being ported"
)]
async fn sqlite(arel: bool, fixtures: &[Fixture], clock: &ClockChoice, file: Option<&str>) -> Db {
    // `file`: a database file with two connections (Rails' own SQLite run of a test that
    // overlaps two transactions); the default is one in-memory connection.
    let options = match file {
        None => ConnectOptions::new("sqlite::memory:"),
        Some(id) => {
            let path = sqlite_file(id);
            for suffix in ["", "-wal", "-shm", "-journal"] {
                let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
            }
            ConnectOptions::new(format!("sqlite://{}?mode=rwc", path.display())).max_connections(2)
        }
    };
    let db = Db::connect_with(with_clock(options, clock))
        .await
        .unwrap_or_else(|e| panic!("oracle: cannot open SQLite: {e}"));
    let schema: &str = if arel { AREL_SCHEMA } else { sqlite_schema() };
    for s in sqlite_statements(schema) {
        run(&db, s).await;
    }
    if !fixtures.is_empty() {
        run(&db, "PRAGMA foreign_keys = OFF").await;
        for f in fixtures {
            for t in &f.tables {
                if let Some(sql) = insert_sql(t, Dialect::Sqlite) {
                    run(&db, &sql).await;
                }
            }
        }
        run(&db, "PRAGMA foreign_keys = ON").await;
    }
    if std::env::var("ORM_REVERSE_UNORDERED_SELECTS").is_ok_and(|v| v == "1") {
        run(&db, "PRAGMA reverse_unordered_selects = ON").await;
    }
    db
}

fn sqlite_schema() -> &'static str {
    static S: OnceLock<String> = OnceLock::new();
    S.get_or_init(|| read(&oracle::root().join("oracle/schema/sqlite.sql")))
}

fn sqlite_statements(script: &'static str) -> &'static [&'static str] {
    static CACHE: Mutex<Vec<(usize, &'static [&'static str])>> = Mutex::new(Vec::new());
    let key = script.as_ptr() as usize;
    let mut c = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, v)) = c.iter().find(|(k, _)| *k == key) {
        return v;
    }
    let v: &'static [&'static str] =
        Box::leak(statements(script).collect::<Vec<_>>().into_boxed_slice());
    c.push((key, v));
    v
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p)
        .unwrap_or_else(|e| panic!("oracle: cannot read {}: {e}", p.display()))
}

// ---- PostgreSQL -------------------------------------------------------------------

/// The PostgreSQL server a database lives on: the suite's own (`ORM_PG_URL`), or the
/// PostgreSQL 18 server of the rows that need a feature older servers lack (`ORM_PG18_URL`:
/// `VIRTUAL` generated columns, the `pg_hint_plan` extension). Only [`Cx::pg18`] and
/// `Mig::pg18` use the second one; every other test stays on `ORM_PG_URL`.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cluster {
    /// `ORM_PG_URL`.
    Main,
    /// `ORM_PG18_URL`.
    Pg18,
}

impl Cluster {
    /// The variable naming the server.
    #[must_use]
    pub const fn var(self) -> &'static str {
        match self {
            Self::Main => "ORM_PG_URL",
            Self::Pg18 => "ORM_PG18_URL",
        }
    }

    /// The server's URL.
    ///
    /// # Panics
    /// When its variable is unset.
    #[must_use]
    pub fn url(self) -> String {
        let var = self.var();
        std::env::var(var)
            .ok()
            .filter(|u| !u.is_empty())
            .unwrap_or_else(|| panic!("oracle: ORM_DIALECT=postgres needs {var}"))
    }
}

fn pg_base(cluster: Cluster) -> (String, String) {
    let url = cluster.url();
    let (head, query) = url
        .split_once('?')
        .map_or((url.as_str(), ""), |(h, q)| (h, q));
    let base = head.rsplit_once('/').map_or(head, |(b, _)| b).to_owned();
    (base, query.to_owned())
}

fn pg_url(db: &str, extra: &str) -> String {
    pg_url_on(Cluster::Main, db, extra)
}

fn pg_url_on(cluster: Cluster, db: &str, extra: &str) -> String {
    let (base, query) = pg_base(cluster);
    let q: Vec<&str> = [query.as_str(), extra]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
    if q.is_empty() {
        format!("{base}/{db}")
    } else {
        format!("{base}/{db}?{}", q.join("&"))
    }
}

fn fnv(parts: &[&str]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for p in parts {
        for b in p.bytes().chain(std::iter::once(0)) {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

/// The name of the PostgreSQL database this process's tests connect to (`config['arunit']['database']`).
///
/// # Panics
/// Before any PostgreSQL test has opened its database.
#[must_use]
pub fn pg_database_name() -> String {
    PG_DB
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .unwrap_or_else(|| panic!("oracle: no PostgreSQL database opened yet"))
}

/// The per-process clone, built on first use.
static PG_DB: Mutex<Option<String>> = Mutex::new(None);

/// Build the template on `cluster` (and, on the main server, the per-process clone), once per process. The other
/// tests wait here for the one that does.
async fn set_up_pg(cluster: Cluster) {
    static BUILDING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let built = || {
        let slot = template_slot(cluster).lock();
        slot.unwrap_or_else(PoisonError::into_inner).is_some()
    };
    if built() {
        return;
    }
    let turn = BUILDING.lock().await;
    if !built() {
        let (template, clone) = build_pg(cluster)
            .await
            .unwrap_or_else(|e| panic!("oracle: PostgreSQL setup failed: {e}"));
        if cluster == Cluster::Main {
            *PG_DB.lock().unwrap_or_else(PoisonError::into_inner) = Some(clone);
        }
        let slot = template_slot(cluster).lock();
        *slot.unwrap_or_else(PoisonError::into_inner) = Some(template);
    }
    drop(turn);
}

async fn postgres(arel: bool, clock: &ClockChoice) -> Db {
    set_up_pg(Cluster::Main).await;
    let name = pg_database_name();
    let extra = if arel {
        "options=-c%20search_path%3Darel"
    } else {
        ""
    };
    let options = ConnectOptions::new(pg_url(&name, extra)).max_connections(2);
    Db::connect_with(with_clock(options, clock))
        .await
        .unwrap_or_else(|e| panic!("oracle: cannot connect to {name}: {e}"))
}

/// The schema template of this process, once `build_pg` has made sure it exists.
static PG_TEMPLATE: Mutex<Option<String>> = Mutex::new(None);
/// The schema template on the `ORM_PG18_URL` server, once built.
static PG18_TEMPLATE: Mutex<Option<String>> = Mutex::new(None);

const fn template_slot(cluster: Cluster) -> &'static Mutex<Option<String>> {
    match cluster {
        Cluster::Main => &PG_TEMPLATE,
        Cluster::Pg18 => &PG18_TEMPLATE,
    }
}

/// A database of its own, cloned from the template (see [`Cx::isolated`]).
async fn postgres_private(id: &str) -> (Db, String) {
    postgres_private_on(Cluster::Main, id).await
}

async fn postgres_private_on(cluster: Cluster, id: &str) -> (Db, String) {
    set_up_pg(cluster).await;
    let tpl = template_slot(cluster)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .unwrap_or_else(|| panic!("oracle: the schema template is not built"));
    let name = format!(
        "orm_conf_p{}_i{:08x}",
        std::process::id(),
        fnv(&[id]) & 0xffff_ffff
    );
    // The `postgres` maintenance database: advisory locks are per database, and every test binary runs on its own
    // isolated database (pg_isolate.sh), so the lock is only shared when every builder takes it in the same one.
    let admin_url = pg_url_on(cluster, "postgres", "");
    let made = async {
        let mut admin = sqlx::PgConnection::connect(&admin_url).await?;
        admin
            .execute(sqlx::AssertSqlSafe(format!(
                "DROP DATABASE IF EXISTS {} WITH (FORCE)",
                quote_ident(&name)
            )))
            .await?;
        // A template cannot be cloned while another session is connected to it.
        admin.execute("SELECT pg_advisory_lock(7310071)").await?;
        let cloned = admin
            .execute(sqlx::AssertSqlSafe(format!(
                "CREATE DATABASE {} TEMPLATE {}",
                quote_ident(&name),
                quote_ident(&tpl)
            )))
            .await;
        admin.execute("SELECT pg_advisory_unlock(7310071)").await?;
        admin.close().await?;
        cloned.map(|_| ())
    }
    .await;
    made.unwrap_or_else(|e| panic!("oracle: cannot clone the template for {id}: {e}"));
    let db = Db::connect_with(
        ConnectOptions::new(pg_url_on(cluster, &name, ""))
            .max_connections(2)
            .run_after_transaction_callbacks_in_order_defined(false),
    )
    .await
    .unwrap_or_else(|e| panic!("oracle: cannot connect to {name}: {e}"));
    (db, name)
}

/// Drop a throwaway database from a thread of its own: `Drop` cannot await.
fn drop_private(name: &str) {
    drop_private_on(Cluster::Main, name);
}

fn drop_private_on(cluster: Cluster, name: &str) {
    let name = name.to_owned();
    let url = std::env::var(cluster.var()).unwrap_or_default();
    let _ = std::thread::spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return;
        };
        rt.block_on(async {
            if let Ok(mut admin) = sqlx::PgConnection::connect(&url).await {
                let _ = admin
                    .execute(sqlx::AssertSqlSafe(format!(
                        "DROP DATABASE IF EXISTS {} WITH (FORCE)",
                        quote_ident(&name)
                    )))
                    .await;
                let _ = admin.close().await;
            }
        });
    })
    .join();
}

/// The names of the template and of the per-process clone.
async fn build_pg(cluster: Cluster) -> Result<(String, String), sqlx::Error> {
    let schema = read(&oracle::root().join("oracle/schema/postgres.sql"));
    let tpl = format!(
        "orm_conf_tpl_{:012x}",
        fnv(&[&schema, AREL_SCHEMA, "v1"]) & 0xffff_ffff_ffff
    );
    let clone = format!("orm_conf_p{}", std::process::id());
    // The `postgres` maintenance database: advisory locks are per database, and every test binary runs on its own
    // isolated database (pg_isolate.sh), so the lock is only shared when every builder takes it in the same one.
    let admin_url = pg_url_on(cluster, "postgres", "");
    let mut admin = sqlx::PgConnection::connect(&admin_url).await?;
    admin.execute("SELECT pg_advisory_lock(7310071)").await?;
    let result = async {
        let dbs: Vec<(String,)> = sqlx::query_as(
            "SELECT datname::text FROM pg_database WHERE datname LIKE 'orm\\_conf\\_%'",
        )
        .fetch_all(&mut admin)
        .await?;
        let dbs: Vec<String> = dbs.into_iter().map(|(d,)| d).collect();
        for d in &dbs {
            let stale = d.strip_prefix("orm_conf_p").is_some_and(|pid| {
                pid.split('_')
                    .next()
                    .unwrap_or(pid)
                    .parse::<u32>()
                    .is_ok_and(|p| !Path::new(&format!("/proc/{p}")).exists())
            }) || (d.starts_with("orm_conf_tpl_") && *d != tpl)
                || d.ends_with("_building")
                || *d == clone;
            if stale {
                admin
                    .execute(sqlx::AssertSqlSafe(format!(
                        "DROP DATABASE IF EXISTS {} WITH (FORCE)",
                        quote_ident(d)
                    )))
                    .await?;
            }
        }
        if !dbs.contains(&tpl) {
            let building = format!("{tpl}_building");
            admin
                .execute(sqlx::AssertSqlSafe(format!(
                    "CREATE DATABASE {}",
                    quote_ident(&building)
                )))
                .await?;
            let mut c = sqlx::PgConnection::connect(&pg_url_on(cluster, &building, "")).await?;
            sqlx::raw_sql(sqlx::AssertSqlSafe(schema))
                .execute(&mut c)
                .await?;
            let arel = format!("CREATE SCHEMA arel; SET search_path = arel; {AREL_SCHEMA}");
            sqlx::raw_sql(sqlx::AssertSqlSafe(arel))
                .execute(&mut c)
                .await?;
            c.close().await?;
            admin
                .execute(sqlx::AssertSqlSafe(format!(
                    "ALTER DATABASE {} RENAME TO {}",
                    quote_ident(&building),
                    quote_ident(&tpl)
                )))
                .await?;
        }
        // The PostgreSQL 18 server only serves `Cx::pg18`, whose tests each clone the template.
        if cluster == Cluster::Main {
            admin
                .execute(sqlx::AssertSqlSafe(format!(
                    "CREATE DATABASE {} TEMPLATE {}",
                    quote_ident(&clone),
                    quote_ident(&tpl)
                )))
                .await?;
        }
        Ok::<_, sqlx::Error>(())
    }
    .await;
    admin.execute("SELECT pg_advisory_unlock(7310071)").await?;
    admin.close().await?;
    result.map(|()| (tpl, clone))
}

// ---- fixtures ----------------------------------------------------------------------

/// One recorded fixture set (`oracle/fixtures/<set>.json`).
#[derive(Clone, Debug)]
pub struct Fixture {
    /// The set name as Rails declares it (`"admin/accounts"`).
    pub set: String,
    /// The tables it fills.
    pub tables: Vec<FixtureTable>,
}

/// The rows of one table in a fixture set.
#[derive(Clone, Debug)]
pub struct FixtureTable {
    table: String,
    columns: Vec<(String, String)>,
    rows: Vec<serde_json::Map<String, Value>>,
}

fn load_fixture(set: &str) -> Option<Fixture> {
    static CACHE: Mutex<Vec<Fixture>> = Mutex::new(Vec::new());
    let cached = CACHE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|f| f.set == set)
        .cloned();
    if cached.is_some() {
        return cached;
    }
    let path = oracle::root().join(format!("oracle/fixtures/{}.json", set.replace('/', "__")));
    if !path.exists() {
        // Rails could not load some sets either (`_index.json` records why); a test
        // declaring one gets the rest.
        let index: Value =
            serde_json::from_str(&read(&oracle::root().join("oracle/fixtures/_index.json")))
                .unwrap_or(Value::Null);
        assert!(
            index[set]["error"].is_string(),
            "oracle: no recorded fixture set `{set}` ({})",
            path.display()
        );
        return None;
    }
    let v: Value = serde_json::from_str(&read(&path))
        .unwrap_or_else(|e| panic!("oracle: bad fixture file {}: {e}", path.display()));
    let tables = v["tables"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| {
            let columns: Vec<(String, String)> = t["columns"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|c| {
                    (
                        c["name"].as_str().unwrap_or("").to_owned(),
                        c["sql_type"].as_str().unwrap_or("").to_ascii_lowercase(),
                    )
                })
                .collect();
            FixtureTable {
                table: table_name(&t["table"]),
                columns,
                rows: t["rows"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|r| r.as_object().cloned())
                    .collect(),
            }
        })
        .collect();
    let f = Fixture {
        set: set.to_owned(),
        tables,
    };
    CACHE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(f.clone());
    Some(f)
}

/// A recorded table name: a string, or `{"__sym": "name"}` where Rails held a Symbol (join-table
/// sets such as `developers_projects`, whose fixture has no model class).
fn table_name(v: &Value) -> String {
    v.as_str()
        .or_else(|| v["__sym"].as_str())
        .unwrap_or("")
        .to_owned()
}

fn quote_ident(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

fn quote_str(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// `"2003-07-16T14:28:11.223300Z"` -> `"2003-07-16 14:28:11.223300"`.
fn iso_to_sql(s: &str) -> String {
    s.trim_end_matches('Z').replacen('T', " ", 1)
}

fn literal(v: &Value, sql_type: &str, dialect: Dialect) -> String {
    use base64::Engine as _;
    match v {
        Value::Null => "NULL".into(),
        Value::Bool(b) => match (dialect, b) {
            (Dialect::Sqlite, true) => "1".into(),
            (Dialect::Sqlite, false) => "0".into(),
            (Dialect::Postgres, true) => "TRUE".into(),
            (Dialect::Postgres, false) => "FALSE".into(),
        },
        Value::Number(n) if dialect == Dialect::Postgres && sql_type.starts_with("bool") => {
            if n.as_f64().is_some_and(|x| x != 0.0) {
                "TRUE".into()
            } else {
                "FALSE".into()
            }
        }
        Value::Number(n) => n.to_string(),
        Value::String(s) => {
            if sql_type.starts_with("datetime") || sql_type.starts_with("timestamp") {
                quote_str(&iso_to_sql(s))
            } else if sql_type.starts_with("time") {
                // Rails records a time column as a Time on 2000-01-01.
                let t = iso_to_sql(s);
                quote_str(t.split_once(' ').map_or(&*t, |(_, time)| time))
            } else {
                quote_str(s)
            }
        }
        Value::Object(o) if o.contains_key("__binary") => {
            let b64 = o["__binary"].as_str().unwrap_or("");
            match dialect {
                Dialect::Sqlite => {
                    let bytes = base64::engine::general_purpose::STANDARD
                        .decode(b64)
                        .unwrap_or_default();
                    let mut hex = String::with_capacity(bytes.len() * 2);
                    for b in bytes {
                        let _ = write!(hex, "{b:02x}");
                    }
                    format!("X'{hex}'")
                }
                Dialect::Postgres => format!("decode({}, 'base64')", quote_str(b64)),
            }
        }
        other => quote_str(&other.to_string()),
    }
}

fn insert_sql(t: &FixtureTable, dialect: Dialect) -> Option<String> {
    if t.rows.is_empty() {
        return None;
    }
    let cols: Vec<&(String, String)> = t
        .columns
        .iter()
        .filter(|(n, _)| t.rows.iter().any(|r| r.contains_key(n)))
        .collect();
    let mut sql = format!(
        "INSERT INTO {} ({}) VALUES ",
        quote_ident(&t.table),
        cols.iter()
            .map(|(n, _)| quote_ident(n))
            .collect::<Vec<_>>()
            .join(", ")
    );
    for (i, r) in t.rows.iter().enumerate() {
        if i > 0 {
            sql.push_str(", ");
        }
        let vals: Vec<String> = cols
            .iter()
            .map(|(n, ty)| literal(r.get(n).unwrap_or(&Value::Null), ty, dialect))
            .collect();
        let _ = write!(sql, "({})", vals.join(", "));
    }
    Some(sql)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A join-table set records its table as `{"__sym": ..}` (no model class names it).
    #[test]
    fn join_table_fixture_has_its_table_name() {
        let f = load_fixture("developers_projects").expect("recorded set");
        let t = &f.tables[0];
        assert_eq!(t.table, "developers_projects");
        assert_eq!(t.rows.len(), 4);
        // The first row of the recorded set, whatever order the dump wrote it in.
        let first = &t.rows[0];
        let field = |name: &str| match &first[name] {
            Value::String(s) => format!("'{s}'"),
            Value::Null => "NULL".to_string(),
            other => other.to_string(),
        };
        let want = format!(
            r#"INSERT INTO "developers_projects" ("developer_id", "project_id", "joined_on", "access_level") VALUES ({}, {}, {}, {})"#,
            field("developer_id"),
            field("project_id"),
            field("joined_on"),
            field("access_level")
        );
        for d in [Dialect::Sqlite, Dialect::Postgres] {
            let sql = insert_sql(t, d).expect("rows to insert");
            assert!(sql.starts_with(&want), "{sql}");
        }
        // The other label-less, Symbol-named set.
        let c = load_fixture("collections").expect("recorded set");
        assert_eq!(c.tables[0].table, "collections");
    }
}
