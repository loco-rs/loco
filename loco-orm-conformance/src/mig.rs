//! Migrations-area harness: a scratch database per test.
//!
//! Also cumulative migration steps, and the projections that put loco-orm's
//! recorded operations into the shape Rails' command recorder and migrator record.
//!
//! A migrations test changes the schema, so it cannot share [`Cx`]'s database or
//! roll back inside its transaction (DDL autocommits on SQLite's rebuilds, and
//! the runner commits its own `schema_migrations` rows):
//!
//! - **SQLite**: a scratch *file* (`<tmp>/loco-orm-mig-<pid>.db`), recreated per
//!   test and removed when the test ends. A file, not `sqlite::memory:`, because
//!   the catalog reads in [`crate::catalog`] use their own raw sqlx connection.
//! - **PostgreSQL**: a scratch *schema* `mig_p<pid>` in the `ORM_PG_URL`
//!   database, dropped and recreated per test; both connections pin
//!   `search_path` to it. A schema is far cheaper than a template clone, and
//!   `schema_migrations` lands in it too. Schemas left by dead processes are
//!   dropped on the next run.
//!
//! Tests in one process are serialised by [`Cx`]'s lock, so one scratch name per
//! process is enough.

use std::sync::{Arc, Mutex, PoisonError};

use loco_orm::migrate::{Applied, Change, Direction, Event, Migrations, Migrator, Schema};
use loco_orm::reflect::DbColumn;
use loco_orm::{raw, ConnectOptions, Db};
use serde_json::{json, Value};
use sqlx::{Connection as _, Executor as _};

use crate::catalog::Catalog;
use crate::db::{Cluster, Cx};
use crate::oracle::Dialect;
use crate::ser::Ser;

type Body = Arc<dyn Fn(&mut Schema) + Send + Sync>;

/// One migration whose `change` is a closure: Rails' `Class.new(Migration) { def
/// change … end }`.
#[derive(Clone)]
pub struct Step(Body);

impl Step {
    /// A migration recording what `f` records.
    pub fn new(f: impl Fn(&mut Schema) + Send + Sync + 'static) -> Self {
        Self(Arc::new(f))
    }
}

impl Change for Step {
    fn change(&self, s: &mut Schema) {
        (self.0)(s);
    }
}

/// A migrations test: the oracle (through [`Cx`]), a scratch database, and a raw
/// catalog connection to it.
pub struct Mig {
    db: Db,
    catalog: Catalog,
    steps: Vec<Step>,
    file: Option<std::path::PathBuf>,
    url: String,
    // Dropped last: ends the oracle and hands back the test lock. A second database of the
    // same test (`Mig::secondary`) has none: the first one holds it.
    /// Held so the connection pool outlives the migration run.
    _cx: Option<Cx>,
    dialect: Dialect,
    /// The PostgreSQL server of the scratch schema.
    cluster: Cluster,
}

impl std::fmt::Debug for Mig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Mig")
            .field("steps", &self.steps.len())
            .finish_non_exhaustive()
    }
}

impl Drop for Mig {
    fn drop(&mut self) {
        if let Some(f) = &self.file {
            for suffix in ["", "-wal", "-shm", "-journal"] {
                let _ = std::fs::remove_file(format!("{}{suffix}", f.display()));
            }
        }
    }
}

impl Mig {
    /// Start a migrations test on an empty scratch database.
    ///
    /// # Panics
    /// When the scratch database cannot be set up or the test has no trace.
    pub async fn new() -> Self {
        let cx = Cx::new(&[]).await;
        let dialect = cx.dialect();
        Self::open(Some(cx), dialect, "", Cluster::Main).await
    }

    /// [`Mig::new`] on the PostgreSQL 18 server (`ORM_PG18_URL`): the scratch schema is made
    /// there, for a row that needs PostgreSQL 18 (`VIRTUAL` generated columns). Its rows start
    /// with `if oracle::pg18_missing() { return; }`.
    ///
    /// # Panics
    /// Off PostgreSQL, when `ORM_PG18_URL` is unset, or when the scratch schema cannot be set up.
    pub async fn pg18() -> Self {
        let cx = Cx::new(&[]).await;
        let dialect = cx.dialect();
        assert!(
            dialect == Dialect::Postgres,
            "mig: `Mig::pg18` is for PostgreSQL rows (dialects = [\"postgres\"])"
        );
        Self::open(Some(cx), dialect, "", Cluster::Pg18).await
    }

    /// A second scratch database of the same test: Rails' `:secondary` connection next to
    /// the primary one this `Mig` is. It shares the primary's oracle and test lock.
    ///
    /// # Panics
    /// When the scratch database cannot be set up.
    pub async fn secondary(&self) -> Self {
        Self::open(None, self.dialect, "_b", self.cluster).await
    }

    async fn open(
        cx: Option<Cx>,
        dialect: Dialect,
        suffix: &'static str,
        cluster: Cluster,
    ) -> Self {
        let (db, catalog, file, url) = match dialect {
            Dialect::Sqlite => {
                let path = std::env::temp_dir()
                    .join(format!("loco-orm-mig-{}{suffix}.db", std::process::id()));
                for suffix in ["", "-wal", "-shm", "-journal"] {
                    let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
                }
                let url = format!("sqlite://{}?mode=rwc", path.display());
                let db = Db::connect_with(ConnectOptions::new(url.clone()).max_connections(1))
                    .await
                    .unwrap_or_else(|e| panic!("mig: cannot open {url}: {e}"));
                let conn = sqlx::SqliteConnection::connect(&url)
                    .await
                    .unwrap_or_else(|e| panic!("mig: catalog connection: {e}"));
                (db, Catalog::Sqlite(conn), Some(path), url)
            }
            Dialect::Postgres => {
                let schema = pg_scratch(cluster, suffix)
                    .await
                    .unwrap_or_else(|e| panic!("mig: scratch schema: {e}"));
                let url = pg_url_with_path(cluster, &schema);
                let db = Db::connect_with(ConnectOptions::new(url.clone()).max_connections(2))
                    .await
                    .unwrap_or_else(|e| panic!("mig: cannot open {schema}: {e}"));
                let conn = sqlx::PgConnection::connect(&url)
                    .await
                    .unwrap_or_else(|e| panic!("mig: catalog connection: {e}"));
                (db, Catalog::Postgres(conn), None, url)
            }
        };
        Self {
            db,
            catalog,
            steps: Vec::new(),
            file,
            url,
            _cx: cx,
            dialect,
            cluster,
        }
    }

    /// The URL of the scratch database, for a task that opens it itself.
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The dialect of this run.
    #[must_use]
    pub const fn dialect(&self) -> Dialect {
        self.dialect
    }

    /// The scratch database.
    #[must_use]
    pub const fn db(&self) -> &Db {
        &self.db
    }

    /// The scratch schema with `public` after it on the `search_path`: for a row that needs a type an
    /// extension installs. An extension is database-wide and lives in one schema, so such a row
    /// creates it in `public` (another test may already have) and reads it through this handle.
    ///
    /// # Panics
    /// Off PostgreSQL, or when the connection cannot be opened.
    pub async fn db_with_public(&self) -> Db {
        assert!(
            self.dialect == Dialect::Postgres,
            "mig: `db_with_public` is for PostgreSQL rows"
        );
        let schema = format!("mig_p{}", std::process::id());
        let url = pg_url_with_path(self.cluster, &format!("{schema}%2Cpublic"));
        Db::connect_with(ConnectOptions::new(url.clone()).max_connections(1))
            .await
            .unwrap_or_else(|e| panic!("mig: cannot open {url}: {e}"))
    }

    /// The raw catalog of the scratch database (harness reads, D66.1).
    pub const fn catalog(&mut self) -> &mut Catalog {
        &mut self.catalog
    }

    /// Run `f` as the next migration: Rails' `connection.<op>` outside a migration
    /// class. The runner is given every step so far (versions 1..=n), because the
    /// SQLite rebuild replays the earlier migrations' recorded operations.
    ///
    /// # Errors
    /// What the runner returns.
    pub async fn apply(
        &mut self,
        f: impl Fn(&mut Schema) + Send + Sync + 'static,
    ) -> loco_orm::Result<Vec<Applied>> {
        self.steps.push(Step::new(f));
        let result = Migrator::new(&self.db, self.migrations()).up().await;
        if result.is_err() {
            // A `connection.<op>` that raised changed nothing; the failed step must
            // not run again with the next one (D229).
            self.steps.pop();
        }
        result
    }

    /// [`Mig::apply`], returning how many statements each of the step's operations
    /// sent (`Event::OperationFinished`): Rails' `assert_queries_count` around a
    /// `connection.<op>` call. `schema_migrations` bookkeeping is not counted.
    ///
    /// # Errors
    /// What the runner returns.
    pub async fn apply_counted(
        &mut self,
        f: impl Fn(&mut Schema) + Send + Sync + 'static,
    ) -> loco_orm::Result<Vec<u32>> {
        self.steps.push(Step::new(f));
        let version = i64::try_from(self.steps.len()).unwrap_or(i64::MAX);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        Migrator::new(&self.db, self.migrations())
            .on_event(move |e| {
                if let Event::OperationFinished {
                    version: v,
                    statements,
                    ..
                } = e
                    && *v == version
                {
                    log.lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(*statements);
                }
            })
            .up()
            .await?;
        let counts = std::mem::take(&mut *seen.lock().unwrap_or_else(PoisonError::into_inner));
        Ok(counts)
    }

    /// [`Mig::revert_last`], returning how many statements each of the step's operations
    /// sent: Rails' `assert_queries_count` around `migration.migrate(:down)`.
    ///
    /// # Errors
    /// What the runner returns.
    pub async fn revert_counted(&self) -> loco_orm::Result<Vec<u32>> {
        let version = i64::try_from(self.steps.len()).unwrap_or(i64::MAX);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        Migrator::new(&self.db, self.migrations())
            .on_event(move |e| {
                if let Event::OperationFinished {
                    version: v,
                    statements,
                    ..
                } = e
                    && *v == version
                {
                    log.lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(*statements);
                }
            })
            .down(1)
            .await?;
        let counts = std::mem::take(&mut *seen.lock().unwrap_or_else(PoisonError::into_inner));
        Ok(counts)
    }

    /// Roll back the last applied step.
    ///
    /// # Errors
    /// What the runner returns.
    pub async fn revert_last(&self) -> loco_orm::Result<Vec<Applied>> {
        Migrator::new(&self.db, self.migrations()).down(1).await
    }

    fn migrations(&self) -> Migrations {
        self.steps
            .iter()
            .zip(1_i64..)
            .fold(Migrations::new(), |m, (s, v)| {
                m.add(v, &format!("step_{v}"), s.clone())
            })
    }

    /// Rails' migration helper setup: `create_table :test_models { t.timestamps
    /// null: true }` (an `id` primary key and two nullable timestamps).
    ///
    /// # Panics
    /// When the table cannot be created.
    pub async fn test_models(&mut self) {
        self.apply(|s| {
            s.create_table("test_models", |t| {
                t.id();
                t.timestamp("created_at").null();
                t.timestamp("updated_at").null();
            });
        })
        .await
        .unwrap_or_else(|e| panic!("mig: test_models setup: {e}"));
    }

    /// `connection.execute(sql)` on the scratch database, through loco-orm.
    ///
    /// # Errors
    /// The database error.
    pub async fn execute(&self, sql: &str) -> loco_orm::Result<()> {
        raw::execute(sql).run().on(&self.db).await.map(|_| ())
    }
}

/// `migrator.current_version`: the highest applied version, 0 when none.
///
/// # Errors
/// What `Migrator::current_version` returns.
pub async fn current_version(m: &Migrator<'_>) -> loco_orm::Result<i64> {
    Ok(m.current_version().await?.unwrap_or(0))
}

/// `error.message` of a schema call Rails' test makes on the connection, empty when nothing was
/// raised. The port runs the call in a migration, whose name loco-orm's message starts with.
pub fn call_message<T>(result: &loco_orm::Result<T>) -> String {
    let message = result
        .as_ref()
        .err()
        .map(ToString::to_string)
        .unwrap_or_default();
    message
        .strip_prefix("configuration: migration ")
        .and_then(|rest| rest.split_once(": "))
        .map_or_else(|| message.clone(), |(_, text)| text.to_owned())
}

/// The migrator's `calls` log of Rails' `sensors`: `[[:up, 1], …]` per migration
/// run, from what the runner reports it applied.
#[must_use]
pub fn calls(applied: &[Applied]) -> Value {
    Value::Array(
        applied
            .iter()
            .map(|a| {
                let dir = match a.direction {
                    Direction::Up => "up",
                    Direction::Down => "down",
                };
                json!([Sym::new(dir).ser(), a.version])
            })
            .collect(),
    )
}

/// `Migrations::check_reversible` for one migration recording `f`: Rails'
/// `recorder.revert { … }` / `recorder.inverse_of`, which raises
/// `IrreversibleMigration` while recording.
///
/// # Errors
/// `Error::Irreversible` for the first operation without an inverse.
pub fn check_reversible(f: impl Fn(&mut Schema) + Send + Sync + 'static) -> loco_orm::Result<()> {
    Migrations::new()
        .add(1, "recorded", Step::new(f))
        .check_reversible()
}

/// What `f` records when reverted, one description per operation.
#[must_use]
pub fn reverted(f: impl FnOnce(&mut Schema)) -> Vec<String> {
    let mut s = Schema::new();
    s.revert(f);
    s.operations()
}

/// A Ruby symbol (`{"__sym": …}` in the trace).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sym(String);

impl Sym {
    /// The symbol `:name`.
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self(name.to_owned())
    }
}

impl Ser for Sym {
    fn ser(&self) -> Value {
        json!({ "__sym": self.0 })
    }
}

/// A recorded operation as Rails' recorder lists it: `[:verb, [args…], block]`.
///
/// loco-orm describes an operation as `"verb table"` or `"verb table.column"`; the
/// target's parts become the symbol arguments. loco-orm records no block, so the
/// block slot is `nil`.
#[must_use]
pub fn command(description: &str) -> Value {
    let (verb, target) = description.split_once(' ').unwrap_or((description, ""));
    let args: Vec<Value> = target
        .split('.')
        .filter(|p| !p.is_empty())
        .map(|p| Sym::new(p).ser())
        .collect();
    json!([Sym::new(verb).ser(), args, Value::Null])
}

/// Rails' `Minitest::Mock` for `change_table` (D66 addendum).
///
/// Each `expect :verb, nil, [:table, :name…]` is the operation loco-orm records for it, and
/// `verify` is true when the recorded list is exactly the expected one.
#[derive(Debug, Default)]
pub struct Mock {
    expected: Vec<String>,
}

impl Mock {
    /// No expectations yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// `expect :add_column, nil, [:table, :name, :type]` and the like: loco-orm's
    /// description of that call (`add_column table.name`). Rails' `remove_columns`
    /// is loco-orm's `remove_column`; an index is named by its index name.
    pub fn expect(&mut self, verb: &str, table: &str, name: &str) -> &mut Self {
        let verb = match verb {
            "remove_columns" => "remove_column",
            v => v,
        };
        self.expected.push(format!("{verb} {table}.{name}"));
        self
    }

    /// `@connection.verify`.
    #[must_use]
    pub fn verify(&self, recorded: &[String]) -> bool {
        recorded == self.expected.as_slice()
    }
}

/// What `change_table(table, f)` records.
#[must_use]
pub fn change_table(
    table: &str,
    f: impl FnOnce(&mut loco_orm::migrate::TableBuilder),
) -> Vec<String> {
    let mut s = Schema::new();
    s.change_table(table, f);
    s.operations()
}

// ---- PostgreSQL scratch schema ------------------------------------------------------

fn pg_admin_url(cluster: Cluster) -> String {
    cluster.url()
}

fn pg_url_with_path(cluster: Cluster, schema: &str) -> String {
    let url = pg_admin_url(cluster);
    let sep = if url.contains('?') { '&' } else { '?' };
    format!("{url}{sep}options=-c%20search_path%3D{schema}")
}

async fn pg_scratch(cluster: Cluster, suffix: &str) -> Result<String, sqlx::Error> {
    let name = format!("mig_p{}{suffix}", std::process::id());
    let mut admin = sqlx::PgConnection::connect(&pg_admin_url(cluster)).await?;
    let schemas: Vec<(String,)> =
        sqlx::query_as("SELECT nspname::text FROM pg_namespace WHERE nspname LIKE 'mig\\_p%'")
            .fetch_all(&mut admin)
            .await?;
    for (s,) in schemas {
        let stale = s.strip_prefix("mig_p").is_some_and(|pid| {
            pid.trim_end_matches("_b")
                .parse::<u32>()
                .is_ok_and(|p| !std::path::Path::new(&format!("/proc/{p}")).exists())
        });
        if stale || s == name {
            admin
                .execute(sqlx::AssertSqlSafe(format!(
                    "DROP SCHEMA IF EXISTS \"{s}\" CASCADE"
                )))
                .await?;
        }
    }
    admin
        .execute(sqlx::AssertSqlSafe(format!("CREATE SCHEMA \"{name}\"")))
        .await?;
    admin.close().await?;
    Ok(name)
}

/// What an `assert_nothing_raised { .. }` block records, given that the effect the Rails
/// test relies on holds in the scratch database (D229): the block's own return value
/// when it does, a marker no recording equals when it does not. Rails' return value is
/// the adapter's (`nil`, a `PG::Result`, a list of table names), so a port reads the
/// effect from the database and states the value Rails returns for it.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[must_use]
pub fn returned(effect_held: bool, value: Value) -> Value {
    if effect_held {
        value
    } else {
        json!({ "__effect_missing": true })
    }
}

/// What SQLite's `alter_table` returns for an `ALTER` it did by rebuilding `table`: the
/// copy's name, `a<table>`. PostgreSQL's value is a `PG::Result` or `nil`.
#[must_use]
pub fn altered(dialect: Dialect, table: &str) -> Value {
    match dialect {
        Dialect::Sqlite => json!([format!("a{table}")]),
        Dialect::Postgres => Value::Null,
    }
}

/// What an `assert_nothing_raised { add_index(..) }` returns on SQLite: `[]`. (PostgreSQL's
/// is a `PG::Result`, which the trace marks opaque.)
#[must_use]
pub const fn created(dialect: Dialect) -> Value {
    match dialect {
        Dialect::Sqlite => json!([]),
        Dialect::Postgres => Value::Null,
    }
}

/// A column read back from the database, spelled as the recorded `SQLite3::Column` or `PostgreSQL::Column`
/// (`__column` with the parts its `==` compares).
#[must_use]
pub fn rails_column(dialect: Dialect, c: &DbColumn) -> Value {
    let virtual_ = c.generated.is_some();
    let mut parts = json!({
        "name": c.name,
        "sql_type": c.rails_sql_type(),
        "type": c.rails_type(),
        "null": c.null,
        "default": c.default_text(),
        "comment": c.comment,
        "collation": c.collation,
        "limit": c.limit,
        "precision": c.precision,
        "scale": c.scale,
        "virtual": virtual_,
    });
    let class = match dialect {
        Dialect::Sqlite => {
            let expression = c.generated.as_deref().filter(|e| !e.is_empty());
            parts["default_function"] = json!(expression.or_else(|| c.default_function()));
            // `extract_value_from_default`: a bare TRUE or FALSE is a boolean, not text.
            match c.default_sql.as_deref() {
                Some(d) if d.eq_ignore_ascii_case("true") => parts["default"] = json!(true),
                Some(d) if d.eq_ignore_ascii_case("false") => parts["default"] = json!(false),
                _ => {}
            }
            parts["auto_increment"] = if c.auto_increment {
                json!(true)
            } else {
                Value::Null
            };
            parts["rowid"] = json!(c.identity);
            parts["generated_type"] = json!(c.generated.as_ref().map(|_| {
                if c.generated_virtual {
                    "virtual"
                } else {
                    "stored"
                }
            }));
            "ActiveRecord::ConnectionAdapters::SQLite3::Column"
        }
        Dialect::Postgres => {
            parts["default_function"] =
                json!(c.generated.as_deref().or_else(|| c.default_function()));
            parts["serial"] = if c.serial { json!(true) } else { Value::Null };
            parts["identity"] = if c.identity { json!(true) } else { Value::Null };
            "ActiveRecord::ConnectionAdapters::PostgreSQL::Column"
        }
    };
    json!({ "__column": class, "parts": parts })
}

/// Rails' `test/migrations` fixture tree (`MIGRATIONS_ROOT`), copied into the crate.
#[must_use]
pub fn migrations_root() -> std::path::PathBuf {
    crate::oracle::root().join("fixtures/migrations")
}

/// A scratch copy of some of Rails' migration fixture directories, deleted on drop: the
/// copy tests write into their destination, so each test gets its own tree.
pub struct FixtureTree {
    root: std::path::PathBuf,
}

impl FixtureTree {
    /// Copy the fixture directories `names` (`"valid"`, `"to_copy"`, ...) into a new directory.
    #[must_use]
    #[allow(
        clippy::missing_panics_doc,
        reason = "test-port helper that panics on a failed setup step by design; ports document the Rails row, not a # Panics contract"
    )]
    pub fn new(names: &[&str]) -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "loco-orm-migrations-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).unwrap_or_else(|e| panic!("scratch dir: {e}"));
        for name in names {
            copy_tree(&migrations_root().join(name), &root.join(name));
        }
        Self { root }
    }

    /// The scratch directory that holds the copied fixture folders.
    #[must_use]
    pub fn root(&self) -> &std::path::Path {
        &self.root
    }

    /// `<scratch>/<name>`.
    #[must_use]
    pub fn path(&self, name: &str) -> std::path::PathBuf {
        self.root.join(name)
    }
}

impl Drop for FixtureTree {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).unwrap_or_default();
    }
}

fn copy_tree(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap_or_else(|e| panic!("mkdir {}: {e}", to.display()));
    for entry in std::fs::read_dir(from).unwrap_or_else(|e| panic!("read {}: {e}", from.display()))
    {
        let path = entry.unwrap_or_else(|e| panic!("entry: {e}")).path();
        let target = to.join(path.file_name().unwrap_or_default());
        if path.is_dir() {
            copy_tree(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap_or_else(|e| panic!("copy: {e}"));
        }
    }
}

/// `Model.type_for_attribute(name).binary?`: whether the model declares the attribute as bytes.
///
/// # Panics
/// When the model has no such column.
#[must_use]
pub fn is_binary<M: loco_orm::Model>(name: &str) -> bool {
    let column = M::COLUMNS.iter().find(|c| c.name == name);
    let column = column.unwrap_or_else(|| panic!("no column {name}"));
    column.logical == loco_orm::types::LogicalType::Bytes
}
