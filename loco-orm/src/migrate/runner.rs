//! The runner: `schema_migrations`, the lock, one transaction per
//! migration, the dirty state for non-transactional ones.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use loco_orm_macros::boxed;

use super::catalog::{parsed, Catalog};
use super::data::{DataStep, Work};
use super::live::Dependents;
use super::probe::Probe;
use super::schema::Op;
use super::{plan_entry, Change, Direction, Entry, Migrations, Past, Planned, Schema};
use crate::ast::ddl::{DdlOp, IndexDef};
use crate::ast::Statement;
use crate::driver::Row;
use crate::error::{Dialect, Error, Result, Violation};
use crate::exec::{Connection, Db, Erased, Executor};
use crate::render::ddl::quote;
use crate::render::quote::text;
use crate::types::{Bind, NaiveDateTime, Timestamp};

mod conditional;
mod import;
mod stopped;
pub use import::{ImportedMigration, MigrationImport};
pub use stopped::StoppedMigration;

/// Rails' `Migrator::MIGRATOR_SALT`.
const MIGRATOR_SALT: i64 = 2_053_462_845;

/// Rails' `generate_migrator_advisory_lock_id`: `Zlib.crc32(current_database) * MIGRATOR_SALT`, a
/// positive number below 2^63 (the same id for every Rails release, so two migrators exclude each other).
#[must_use]
pub fn advisory_lock_id(database: &str) -> i64 {
    let mut crc = 0xFFFF_FFFF_u32;
    for byte in database.bytes() {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    i64::from(!crc) * MIGRATOR_SALT
}
const POLL: Duration = Duration::from_millis(100);

/// What `repair` records for a dirty migration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// The migration's work is done: keep the row, clear `dirty`.
    Applied,
    /// The migration's work is undone: delete the row.
    Reverted,
}

/// A migration's state in `status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MigrationState {
    /// Not yet run (`down` in `db:migrate:status`).
    Pending,
    /// Run and recorded in `schema_migrations` (`up` in `db:migrate:status`).
    Applied,
    /// A non-transactional migration stopped half way.
    Dirty,
    /// Recorded in the database, absent from the code.
    Missing,
}

/// One line of `status`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    /// The migration's version number.
    pub version: i64,
    /// The migration's name (`create_posts`); printed humanized.
    pub name: String,
    /// Whether it has run.
    pub state: MigrationState,
    /// When it was recorded as run; `None` for a migration that has not run.
    pub applied_at: Option<Timestamp>,
    /// Set when it ran under another name, as when two branches pick the same version.
    pub reused: Option<ReusedVersion>,
}

impl MigrationState {
    /// The word `db:migrate:status` prints: `up`, `down` or `dirty` (a migration recorded
    /// but absent from the code is `up`).
    const fn word(self) -> &'static str {
        match self {
            Self::Applied | Self::Missing => "up",
            Self::Pending => "down",
            Self::Dirty => "dirty",
        }
    }
}

impl Status {
    /// The table [`Migrator::status_table`] prints, of what [`Migrator::status`] has read.
    #[must_use]
    pub fn table(all: &[Self]) -> String {
        let mut out = String::from(" Status   Migration ID    Migration Name\n");
        out.push_str(&"-".repeat(50));
        out.push('\n');
        for s in all {
            let _ = writeln!(out, "{s}");
        }
        out
    }
}

/// One `db:migrate:status` line, as Rails prints it: the state centred in 8, the version
/// padded to 14, the humanized name (` up     20240101  Create posts`).
impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = if self.state == MigrationState::Missing {
            "********** NO FILE **********".to_owned()
        } else {
            humanize(&self.name)
        };
        write!(
            f,
            "{}  {:<14}  {name}",
            center(self.state.word(), 8),
            format!("{:03}", self.version)
        )
    }
}

fn center(text: &str, width: usize) -> String {
    let total = width.saturating_sub(text.chars().count());
    let left = total / 2;
    format!("{}{text}{}", " ".repeat(left), " ".repeat(total - left))
}

fn humanize(name: &str) -> String {
    let spaced = name.replace('_', " ");
    let mut chars = spaced.chars();
    chars
        .next()
        .map(|f| f.to_uppercase().collect::<String>() + chars.as_str())
        .unwrap_or_default()
}

/// One migration that ran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Applied {
    /// The migration's version number.
    pub version: i64,
    /// The migration's name (`create_posts`).
    pub name: String,
    /// Whether it was applied (`up`) or reverted (`down`).
    pub direction: Direction,
    /// How long the migration took (Rails' `migrated (0.0012s)` banner).
    pub elapsed: Duration,
}

/// `== 20240101 CreatePosts: migrating ===========`, as Rails prints it.
fn banner(version: i64, name: &str, verb: &str, elapsed: Option<Duration>) -> String {
    let camel: String = name
        .split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default()
        })
        .collect();
    let mut text = format!("== {version} {camel}: {verb}");
    if let Some(e) = elapsed {
        let _ = write!(text, " ({:.1}s)", e.as_secs_f64());
    }
    text.push(' ');
    while text.chars().count() < 79 {
        text.push('=');
    }
    text
}

/// Progress reported to `on_event` listeners.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Event {
    /// A migration is about to run (Rails' `== 20240101 CreatePosts: migrating` banner).
    MigrationStarted {
        /// The migration's version number.
        version: i64,
        /// The migration's name (`create_posts`).
        name: String,
        /// Whether it is being applied or reverted.
        direction: Direction,
    },
    /// A migration ran (Rails' `migrated` / `reverted` banner).
    MigrationFinished(Applied),
    /// A migration failed. The run ends there, with the error the migration ended with.
    MigrationFailed {
        /// The migration's version number.
        version: i64,
        /// The migration's name (`create_posts`).
        name: String,
        /// Whether it was being applied or reverted.
        direction: Direction,
        /// What the operations that ran before the error did is still in the database, and the
        /// migration is recorded as stopped half way ([`Migrator::stopped`]). `false` when all
        /// of it was undone.
        stopped: bool,
    },
    /// One operation of a migration is about to run (Rails' `-- create_table(:posts)` line).
    OperationStarted {
        /// The migration's version number.
        version: i64,
        /// The operation's position in the migration, from 0.
        index: u32,
        /// The operation's verb and target (`create_table posts`).
        description: String,
    },
    /// One operation ran: `statements` is how many SQL statements it sent (Rails'
    /// `assert_queries_count` around a schema call), `elapsed` how long they took
    /// (Rails' `-> 0.0012s` line). Bookkeeping of `schema_migrations` is not counted.
    OperationFinished {
        /// The migration's version number.
        version: i64,
        /// The operation's position in the migration, from 0.
        index: u32,
        /// How many SQL statements it sent.
        statements: u32,
        /// How long its statements took.
        elapsed: Duration,
    },
    /// The migration wrote a message (`say`, `say_with_time`).
    Message {
        /// The migration's version number.
        version: i64,
        /// The line as Rails writes it: `-- message`, or `   -> message` for a subitem.
        line: String,
    },
    /// `schema_migrations` records a migration the code does not have: the database is
    /// ahead of the code. Sent once per such migration before the pending ones run.
    MigrationUnknown {
        /// The migration's version number.
        version: i64,
        /// The migration's name, as recorded; empty when none was.
        name: String,
    },
    /// A migration that is rolled back leaves an object in place. It was to be made with
    /// `if_not_exists`, or removed with `if_exists`, and nothing says whether the migration did
    /// that or found it done: the schema was loaded, or the migration ran before this was
    /// recorded.
    ObjectLeft {
        /// The migration's version number.
        version: i64,
        /// The migration's name.
        name: String,
        /// What was left as it is (`column notes.body`), or what the migration asked of the
        /// database with `column_exists` and the like, when no answer was recorded.
        object: String,
        /// The warning that says so, in a line.
        line: String,
    },
}

/// What [`Migrator::prepare`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Prepared {
    /// Nothing had run on the database before: it was empty and has just been set up.
    pub first: bool,
    /// The schema was loaded; the migrations it holds were recorded without running.
    pub loaded: bool,
    /// The migrations that ran.
    pub applied: Vec<Applied>,
}

type Listener = Arc<dyn Fn(&Event) + Send + Sync>;

/// Applies `Migrations` to one `Db`.
#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
pub struct Migrator<'a> {
    db: &'a Db,
    migrations: Migrations,
    lock_timeout: Duration,
    listeners: Vec<Listener>,
    /// Rails' `Migration.verbose`: write the progress lines to `messages`.
    verbose: bool,
    messages: Arc<std::sync::Mutex<Vec<String>>>,
    /// Rails' `ActiveRecord.timestamped_migrations` and `validate_migration_timestamps`:
    /// a version must be a `YYYYMMDDHHMMSS` below tomorrow's when both are on.
    timestamped: bool,
    validate_timestamps: bool,
    /// The environment this run writes to the internal metadata; none, none written.
    environment: Option<String>,
    /// Stored environments that a run of another one leaves as they are, and whether such a run
    /// may still run migrations.
    kept: (Vec<String>, bool),
    metadata: super::InternalMetadata,
    /// The ledger table (`schema_migrations`), with the table-name affixes around it.
    ledger: String,
    /// The two names came with the `Db`, affixes included.
    ledger_given: bool,
    metadata_given: bool,
    /// With [`for_one_command`](Self::for_one_command), whether `seaql_migrations` was looked for
    /// and is not there.
    no_old_ledger: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// It loads a schema dump: nothing is known of how the migrations it names ran.
    loads: bool,
}

impl std::fmt::Debug for Migrator<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Migrator")
            .field("migrations", &self.migrations)
            .field("lock_timeout", &self.lock_timeout)
            .finish_non_exhaustive()
    }
}

/// A schema dump's `schema` function run as the body of one migration, with the statements
/// that record the versions it holds: both are committed together.
struct SchemaBody {
    schema: fn(&mut Schema),
    record: Vec<String>,
}

impl Change for SchemaBody {
    fn up(&self, s: &mut Schema) {
        (self.schema)(s);
        for sql in &self.record {
            s.execute(sql);
        }
    }
}

/// What became of an attempt to run a migration.
enum Ran {
    Done,
    /// Another run made it first.
    Already,
    /// Another run changed the database since the migration was planned.
    Moved,
}

/// A migration as it will run.
struct Plan {
    /// The operations up to the first conditional one after the start, with their statements.
    planned: Vec<Planned>,
    /// The operations after them: each part is planned when the one before it has run.
    later: Vec<Vec<Op>>,
    /// What the migrations and the database say once `planned` has run.
    catalog: Catalog,
    /// Going down, the catalog before the migration.
    before: Option<Catalog>,
    transactional: bool,
    /// The ledger keeps what its conditional operations did, and what its body was told.
    kept: bool,
    /// What the body asked of the database and was told.
    answers: Vec<(String, bool)>,
    /// Going down, what the body asks and nothing recorded answers.
    unknown: Vec<String>,
    /// SQLite, which has no lock for a whole run: what was recorded when this was planned.
    seen: Option<BTreeMap<i64, Recorded>>,
    /// Foreign keys are off meanwhile, and checked at the end.
    fk_off: bool,
    /// PostgreSQL's search path before it, when it may change it: the next migration must not inherit that.
    path: Option<String>,
}

/// One row of `schema_migrations`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Recorded {
    name: String,
    applied_at: Option<Timestamp>,
    dirty: bool,
    completed_operations: u32,
    /// What its conditional operations did ([`conditional::COLUMN`]).
    conditional: Option<String>,
}

/// What `rows` say of the migrations that ran.
fn past(rows: &BTreeMap<i64, Recorded>) -> Past {
    let mut applied: Vec<_> = rows.iter().collect();
    applied.sort_by_key(|(version, row)| (row.applied_at, **version));
    Past {
        applied: Some(applied.into_iter().map(|(version, _)| *version).collect()),
        records: rows
            .iter()
            .filter_map(|(version, row)| Some((*version, row.conditional.clone()?)))
            .collect(),
    }
}

/// What a run of one migration has done so far.
#[derive(Default)]
struct Progress {
    /// Its operations.
    done: u32,
    /// The open `say_with_time` blocks.
    clocks: Vec<Instant>,
    /// What its conditional operations did.
    outcomes: Vec<(String, bool)>,
    /// A SQLite table was rebuilt.
    rebuilt: bool,
}

/// The dedicated connection a run holds, with the lock.
struct Session {
    conn: Connection,
    dialect: Dialect,
    /// SQLite: the `busy_timeout` to restore.
    busy_timeout: Option<i64>,
    /// PostgreSQL: the `statement_timeout` to restore.
    statement_timeout: Option<String>,
    /// The ledger table, with the table-name affixes.
    table: String,
    /// Set once the lock is released; a session dropped before that was cancelled mid-run.
    released: bool,
    /// PostgreSQL: the advisory lock the session holds ([`advisory_lock_id`]).
    lock_id: i64,
    /// What stops a statement left running by a dropped run.
    cancel: Option<i64>,
    /// The migrator's.
    no_old_ledger: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// Set while one transaction holds the whole run ([`Session::in_one_transaction`]).
    whole: AtomicBool,
    /// Set once the ledger is seen to have [`conditional::COLUMN`].
    outcomes: std::sync::OnceLock<()>,
}

impl Drop for Session {
    /// A runner future dropped between two statements leaves its connection inside the
    /// migration's transaction, holding the advisory lock (PostgreSQL) or the write lock
    /// (SQLite), and the statement it was running still runs. Stop that statement and retire
    /// the connection so the pool closes it instead of reusing it: the lock ends with it.
    fn drop(&mut self) {
        if !self.released {
            self.conn.cancel_now(self.cancel);
        }
    }
}

fn stmt(sql: impl Into<String>, binds: Vec<Bind>) -> Statement {
    Statement::new(crate::ast::SqlText::from(sql.into()), binds)
}

pub(super) const fn placeholder(dialect: Dialect, n: usize) -> &'static str {
    match (dialect, n) {
        (Dialect::Postgres, 1) => "$1",
        (Dialect::Postgres, 2) => "$2",
        (Dialect::Postgres, 3) => "$3",
        (Dialect::Postgres, _) => "$4",
        _ => "?",
    }
}

fn millis(d: Duration) -> i64 {
    i64::try_from(d.as_millis()).unwrap_or(i64::MAX)
}

/// An object an extension created, or one PostgreSQL made for another (the functions of a range
/// type): it goes with that and cannot be dropped alone. A partitioned table has such a row for
/// each column of its key (`objsubid`), which says nothing of the table.
macro_rules! not_of_extension {
    ($catalog:literal, $oid:literal) => {
        concat!(
            " AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.classid = '",
            $catalog,
            "'::regclass AND d.objid = ",
            $oid,
            " AND d.objsubid = 0 AND d.deptype IN ('e', 'i'))"
        )
    };
}

/// The relations of one `relkind` in the current schema, quoted.
macro_rules! pg_relations {
    ($kinds:literal) => {
        concat!(
            "SELECT quote_ident(c.relname) FROM pg_class c \
             WHERE c.relnamespace = current_schema()::regnamespace AND c.relkind IN (",
            $kinds,
            ")",
            not_of_extension!("pg_class", "c.oid")
        )
    };
}

/// The types of one kind in the current schema, quoted.
macro_rules! pg_types {
    ($condition:literal) => {
        concat!(
            "SELECT quote_ident(t.typname) FROM pg_type t \
             WHERE t.typnamespace = current_schema()::regnamespace AND ",
            $condition,
            not_of_extension!("pg_type", "t.oid")
        )
    };
}

/// `drop_everything` on PostgreSQL: all a migration can create in the current schema, as the
/// kind to drop and a query for the quoted names. What an extension owns stays, and so does a
/// function of another role, which only its owner can drop.
const POSTGRES_DROPS: &[(&str, &str)] = &[
    ("VIEW", pg_relations!("'v'")),
    ("MATERIALIZED VIEW", pg_relations!("'m'")),
    ("TABLE", pg_relations!("'r', 'p'")),
    ("FOREIGN TABLE", pg_relations!("'f'")),
    (
        "ROUTINE",
        concat!(
            "SELECT p.oid::regprocedure::text FROM pg_proc p \
             WHERE p.pronamespace = current_schema()::regnamespace \
             AND pg_has_role(p.proowner, 'USAGE')",
            not_of_extension!("pg_proc", "p.oid")
        ),
    ),
    ("SEQUENCE", pg_relations!("'S'")),
    ("DOMAIN", pg_types!("t.typtype = 'd'")),
    (
        "TYPE",
        pg_types!(
            "(t.typtype IN ('e', 'r') OR (t.typtype = 'c' AND EXISTS \
             (SELECT 1 FROM pg_class c WHERE c.oid = t.typrelid AND c.relkind = 'c')))"
        ),
    ),
    (
        "COLLATION",
        concat!(
            "SELECT quote_ident(o.collname) FROM pg_collation o \
             WHERE o.collnamespace = current_schema()::regnamespace",
            not_of_extension!("pg_collation", "o.oid")
        ),
    ),
];

/// `drop_everything` on SQLite: the views and tables, leaving SQLite's own. A trigger goes with
/// its table, and a shadow table with its virtual table.
const SQLITE_DROPS: &[(&str, &str)] = &[
    (
        "VIEW",
        "SELECT '\"' || replace(name, '\"', '\"\"') || '\"' FROM sqlite_master WHERE type = 'view'",
    ),
    (
        "TABLE",
        "SELECT '\"' || replace(name, '\"', '\"\"') || '\"' FROM sqlite_master \
         WHERE type = 'table' AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' AND name NOT IN \
         (SELECT name FROM pragma_table_list WHERE schema = 'main' AND type = 'shadow')",
    ),
];

/// The tables and views a migration would find, in every schema it can name without a prefix.
const POSTGRES_TABLES: &str = concat!(
    "SELECT c.relname::text FROM pg_class c \
     WHERE c.relnamespace IN (SELECT n::regnamespace FROM unnest(current_schemas(false)) n) \
     AND c.relkind IN ('r', 'p', 'v', 'm', 'f')",
    not_of_extension!("pg_class", "c.oid"),
    " ORDER BY 1"
);
const SQLITE_TABLES: &str = "SELECT name FROM sqlite_master \
     WHERE type IN ('table', 'view') AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' AND name NOT IN \
     (SELECT name FROM pragma_table_list WHERE schema = 'main' AND type = 'shadow') ORDER BY name";

/// The ledger table's `CREATE TABLE IF NOT EXISTS`.
fn ledger_ddl(ledger: &str, dialect: Dialect) -> String {
    let (applied_type, dirty_default) = match dialect {
        Dialect::Postgres => ("timestamp(6)", "false"),
        Dialect::Sqlite => ("timestamp", "0"),
    };
    format!(
        "CREATE TABLE IF NOT EXISTS {} (\
         version bigint NOT NULL PRIMARY KEY, \
         name varchar(255) NOT NULL, \
         applied_at {applied_type} NOT NULL, \
         dirty boolean NOT NULL DEFAULT {dirty_default}, \
         completed_operations integer NOT NULL DEFAULT 0, \
         {} text)",
        quote(ledger),
        conditional::COLUMN
    )
}

/// The versions a schema function names ([`Schema::versions`]); `None` when it names none.
fn schema_versions(schema: fn(&mut Schema)) -> Option<Vec<i64>> {
    let mut recording = Schema::default();
    schema(&mut recording);
    recording.versions
}

/// What is said of an [`Event::ObjectLeft`].
fn left_line(version: i64, name: &str, object: &str) -> String {
    format!(
        "warning: migration {version} {name}: {object} was left as it is. Nothing is recorded of \
         whether the migration changed it, so undoing that could lose data. Change it by hand if \
         the migration did."
    )
}

/// What is said of a question of the body (`column_exists`) that the ledger has no answer for.
fn unknown_line(version: i64, name: &str, question: &str) -> String {
    format!(
        "warning: migration {version} {name}: nothing is recorded of what it found when it ran \
         ({question}), so rolling back went by what the database has now. Look at what it left, \
         and change it by hand if the migration made it."
    )
}

/// Whether the statement itself does nothing when there is nothing to do.
fn guarded(sql: &str) -> bool {
    sql.contains(" IF NOT EXISTS") || sql.contains(" IF EXISTS ")
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

impl Session {
    async fn execute(&self, sql: impl Into<String>) -> Result<u64> {
        self.conn.__execute(stmt(sql, Vec::new())).await
    }

    async fn execute_with(&self, sql: impl Into<String>, binds: Vec<Bind>) -> Result<u64> {
        self.conn.__execute(stmt(sql, binds)).await
    }

    async fn fetch(&self, sql: impl Into<String>, binds: Vec<Bind>) -> Result<Vec<Row>> {
        self.conn.__fetch(stmt(sql, binds)).await
    }

    const fn ph(&self, n: usize) -> &'static str {
        placeholder(self.dialect, n)
    }

    /// A boolean literal: `true`/`false` on PostgreSQL, `1`/`0` on SQLite.
    const fn bool_sql(&self, b: bool) -> &'static str {
        match (self.dialect, b) {
            (Dialect::Postgres, true) => "true",
            (Dialect::Postgres, _) => "false",
            (_, true) => "1",
            _ => "0",
        }
    }

    async fn rows(&self) -> Result<BTreeMap<i64, Recorded>> {
        let table = quote(&self.table);
        let conditional = if self.keeps_outcomes().await? {
            conditional::COLUMN
        } else {
            "NULL"
        };
        let rows = self
            .fetch(
                format!(
                    "SELECT version, name, applied_at, dirty, completed_operations, {conditional} \
                     FROM {table} ORDER BY version"
                ),
                Vec::new(),
            )
            .await;
        let rows = match rows {
            Ok(rows) => rows,
            Err(error) => return Err(self.foreign_ledger().await.unwrap_or(error)),
        };
        let mut out = BTreeMap::new();
        for row in rows {
            let Some(version) = row.get_i64(0)? else {
                continue;
            };
            out.insert(
                version,
                Recorded {
                    name: row.get_string(1)?.unwrap_or_default(),
                    applied_at: row
                        .get_naive_datetime(2)?
                        .map(|t: NaiveDateTime| t.and_utc()),
                    dirty: row.get_bool(3)?.unwrap_or(false),
                    completed_operations: row
                        .get_i64(4)?
                        .and_then(|n| u32::try_from(n).ok())
                        .unwrap_or(0),
                    conditional: row.get_string(5)?,
                },
            );
        }
        Ok(out)
    }

    /// The columns of the ledger; none when there is no such table.
    async fn ledger_columns(&self) -> Result<Vec<String>> {
        let sql = match self.dialect {
            Dialect::Postgres => format!(
                "SELECT attname::text FROM pg_attribute WHERE attrelid = to_regclass({}) \
                 AND attnum > 0 AND NOT attisdropped ORDER BY attnum",
                text(&quote(&self.table))
            ),
            Dialect::Sqlite => format!(
                "SELECT name FROM pragma_table_info({}) ORDER BY cid",
                text(&self.table)
            ),
        };
        let mut columns = Vec::new();
        for row in self.fetch(sql, Vec::new()).await? {
            columns.extend(row.get_string(0)?);
        }
        Ok(columns)
    }

    /// The error that names the columns of the ledger, when they are not those of a ledger.
    async fn foreign_ledger(&self) -> Option<Error> {
        let columns = self.ledger_columns().await.ok()?;
        let whole = [
            "version",
            "name",
            "applied_at",
            "dirty",
            "completed_operations",
        ]
        .iter()
        .all(|c| columns.iter().any(|have| have == c));
        (!whole && !columns.is_empty()).then(|| super::ledger::foreign(&self.table, &columns))
    }

    /// Whether another run has recorded something since `seen` was read. On PostgreSQL there is no other run.
    async fn moved(&self, seen: Option<&BTreeMap<i64, Recorded>>) -> Result<bool> {
        match seen {
            Some(seen) => Ok(self.rows().await? != *seen),
            None => Ok(false),
        }
    }

    async fn search_path(&self) -> Result<Option<String>> {
        let sql = "SELECT current_setting('search_path')";
        let rows = self.fetch(sql, Vec::new()).await?;
        rows.first().map_or(Ok(None), |row| row.get_string(0))
    }

    async fn recorded(&self, version: i64) -> Result<bool> {
        let table = quote(&self.table);
        let rows = self
            .fetch(
                format!("SELECT version FROM {table} WHERE version = {}", self.ph(1)),
                vec![Bind::I64(version)],
            )
            .await?;
        Ok(!rows.is_empty())
    }

    async fn insert_row(&self, entry: &Entry, now: NaiveDateTime, dirty: bool) -> Result<()> {
        let table = quote(&self.table);
        let dirty_sql = self.bool_sql(dirty);
        self.execute_with(
            format!(
                "INSERT INTO {table} (version, name, applied_at, dirty, completed_operations) \
                 VALUES ({}, {}, {}, {dirty_sql}, 0)",
                self.ph(1),
                self.ph(2),
                self.ph(3)
            ),
            vec![
                Bind::I64(entry.version),
                Bind::Text(entry.name.clone()),
                Bind::NaiveDateTime(now),
            ],
        )
        .await?;
        Ok(())
    }

    /// Record what the conditional operations of `version` did, or are about to do.
    async fn set_outcomes(&self, version: i64, outcomes: &[(String, bool)]) -> Result<()> {
        self.execute_with(
            format!(
                "UPDATE {} SET {} = {} WHERE version = {}",
                quote(&self.table),
                conditional::COLUMN,
                self.ph(1),
                self.ph(2)
            ),
            vec![
                Bind::Text(super::catalog::lines(outcomes)),
                Bind::I64(version),
            ],
        )
        .await?;
        Ok(())
    }

    async fn delete_row(&self, version: i64) -> Result<()> {
        let table = quote(&self.table);
        self.execute_with(
            format!("DELETE FROM {table} WHERE version = {}", self.ph(1)),
            vec![Bind::I64(version)],
        )
        .await?;
        Ok(())
    }

    async fn set_name(&self, version: i64, name: &str) -> Result<()> {
        self.execute_with(
            format!(
                "UPDATE {} SET name = {} WHERE version = {}",
                quote(&self.table),
                self.ph(1),
                self.ph(2)
            ),
            vec![Bind::Text(name.to_owned()), Bind::I64(version)],
        )
        .await?;
        Ok(())
    }

    async fn set_progress(&self, version: i64, done: u32, dirty: bool) -> Result<()> {
        let table = quote(&self.table);
        let dirty_sql = self.bool_sql(dirty);
        self.execute_with(
            format!(
                "UPDATE {table} SET completed_operations = {}, dirty = {dirty_sql} \
                 WHERE version = {}",
                self.ph(1),
                self.ph(2)
            ),
            vec![Bind::I64(i64::from(done)), Bind::I64(version)],
        )
        .await?;
        Ok(())
    }

    async fn begin(&self) -> Result<()> {
        if self.whole.load(Ordering::Relaxed) {
            return Ok(());
        }
        let sql = match self.dialect {
            Dialect::Sqlite => "BEGIN IMMEDIATE",
            _ => "BEGIN",
        };
        match self.execute(sql).await {
            // SQLite BUSY is a `StatementTimeout`, as in Rails.
            Err(Error::LockTimeout | Error::StatementTimeout { .. }) => Err(Error::MigrationLocked),
            other => other.map(|_| ()),
        }
    }

    async fn commit(&self) -> Result<()> {
        if self.whole.load(Ordering::Relaxed) {
            return Ok(());
        }
        self.execute("COMMIT").await.map(|_| ())
    }

    async fn rollback(&self) {
        if self.whole.load(Ordering::Relaxed) {
            return;
        }
        // The error that caused the rollback is the one reported.
        let _ = self.execute("ROLLBACK").await;
    }

    /// Run `f` in one transaction: what it begins, commits and rolls back is part of it.
    async fn in_one_transaction<T>(&self, f: impl AsyncFnOnce() -> Result<T>) -> Result<T> {
        self.begin().await?;
        self.whole.store(true, Ordering::Relaxed);
        let result = f().await;
        self.whole.store(false, Ordering::Relaxed);
        if result.is_ok() {
            self.commit().await?;
        } else {
            self.rollback().await;
        }
        result
    }

    /// SQLite rebuilds run with foreign keys off; violations are checked before
    /// COMMIT.
    async fn foreign_key_check(&self) -> Result<()> {
        let rows = self.fetch("PRAGMA foreign_key_check", Vec::new()).await?;
        match rows.first() {
            None => Ok(()),
            Some(row) => {
                let table = row.get_string(0)?;
                let parent = row.get_string(2)?.unwrap_or_default();
                Err(Error::ForeignKeyViolation(Box::new(Violation {
                    message: format!(
                        "rows of `{}` reference missing rows of `{parent}` after a table rebuild",
                        table.as_deref().unwrap_or("?")
                    ),
                    table,
                    ..Violation::default()
                })))
            }
        }
    }

    async fn foreign_keys(&self, on: bool) -> Result<()> {
        self.execute(format!(
            "PRAGMA foreign_keys = {}",
            if on { "ON" } else { "OFF" }
        ))
        .await
        .map(|_| ())
    }

    /// Foreign keys off before a table is dropped, or an error: SQLite ignores the pragma in a
    /// transaction, and `DROP TABLE` would then delete the rows that reference the table.
    async fn foreign_keys_off(&self) -> Result<()> {
        self.foreign_keys(false).await?;
        let rows = self.fetch("PRAGMA foreign_keys", Vec::new()).await?;
        let on = match rows.first() {
            Some(row) => row.get_i64(0)?.unwrap_or(0) != 0,
            None => false,
        };
        if on {
            return Err(Error::Configuration(
                "SQLite has to rebuild a table for this migration and could not turn foreign \
                 keys off: the connection is inside a transaction"
                    .to_owned(),
            ));
        }
        Ok(())
    }

    async fn release(self) {
        // Releasing is best effort: the lock and the pragma end with the connection.
        let _ = self.release_checked().await;
    }

    /// Release the lock, and say so when the database did not have it (Rails'
    /// `ConcurrentMigrationError`, `RELEASE_LOCK_FAILED_MESSAGE`).
    async fn release_checked(mut self) -> Result<()> {
        let mut outcome = Ok(());
        match self.dialect {
            Dialect::Postgres => {
                if let Some(limit) = &self.statement_timeout {
                    let _ = self
                        .execute(format!("SET statement_timeout = {}", text(limit)))
                        .await;
                }
                if self.lock_id != 0 {
                    let unlocked = self.unlock().await;
                    if !unlocked.unwrap_or(true) {
                        outcome = Err(Error::ConcurrentMigration);
                    }
                }
            }
            _ => {
                if let Some(ms) = self.busy_timeout {
                    let _ = self.execute(format!("PRAGMA busy_timeout = {ms}")).await;
                }
            }
        }
        self.released = true;
        outcome
    }

    /// `pg_advisory_unlock` of the session's lock: `false` when it did not hold it.
    async fn unlock(&self) -> Result<bool> {
        let rows = self
            .fetch(
                format!("SELECT pg_advisory_unlock({})", self.lock_id),
                Vec::new(),
            )
            .await?;
        match rows.first() {
            Some(row) => Ok(row.get_bool(0)?.unwrap_or(false)),
            None => Ok(false),
        }
    }
}

/// The advisory lock a migration run holds, as [`Migrator::with_advisory_lock`] hands it out.
pub struct AdvisoryLock(Session);

impl AdvisoryLock {
    /// The lock's id ([`advisory_lock_id`]).
    #[must_use]
    pub const fn id(&self) -> i64 {
        self.0.lock_id
    }

    /// Rails `release_advisory_lock(id)` on the migrator's connection: `false` when the lock was not held.
    #[boxed]
    pub async fn release(&self) -> Result<bool> {
        self.0.unlock().await
    }
}

/// Whether `applied` starts with the first of `entries`: no other process ran it.
fn begins(entries: &[&Entry], applied: &[Applied]) -> bool {
    entries
        .first()
        .is_none_or(|first| applied.first().is_some_and(|a| a.version == first.version))
}

fn dirty_error(rows: &BTreeMap<i64, Recorded>) -> Result<()> {
    match rows.iter().find(|(_, r)| r.dirty) {
        Some((version, r)) => Err(Error::MigrationDirty {
            version: *version,
            completed_operations: r.completed_operations,
        }),
        None => Ok(()),
    }
}

/// `text` as one SQL comment: a line break in a name would end it.
fn comment(text: &str) -> String {
    format!("-- {}", text.replace(['\n', '\r'], " "))
}

/// An applied version that the code gives to a migration of another name
/// ([`Status::reused`]). `up`, `down` and `check_pending` refuse it; `repair` settles it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ReusedVersion {
    /// The version both have.
    pub version: i64,
    /// The name of the migration that ran.
    pub applied: String,
    /// The name of the one in the code, which did not.
    pub name: String,
}

impl std::fmt::Display for ReusedVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            version,
            applied,
            name,
        } = self;
        write!(
            f,
            "migration {version} was applied as `{applied}`, and the code has `{name}` under that \
             version, which has not run. Give `{name}` a version of its own; or, when it is the \
             same migration under a new name, record that with `cargo loco db migrations repair \
             --applied` (`Migrator::repair` with `Mark::Applied`)"
        )
    }
}

/// Whether `row`, applied as `entry`, has the name of another migration. A row without a name
/// (loaded from a schema, copied from another tool) says nothing, and `CreatePosts` is
/// `create_posts`.
fn reused_by(entry: &Entry, row: &Recorded) -> Option<ReusedVersion> {
    let plain = |name: &str| {
        name.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    let other =
        entry.version != 0 && !row.name.is_empty() && plain(&row.name) != plain(&entry.name);
    other.then(|| ReusedVersion {
        version: entry.version,
        applied: row.name.clone(),
        name: entry.name.clone(),
    })
}

/// Refuse the first [`ReusedVersion`] that `concerns` accepts.
fn reused_error(
    rows: &BTreeMap<i64, Recorded>,
    entries: &[&Entry],
    concerns: impl Fn(i64) -> bool,
) -> Result<()> {
    let found = entries
        .iter()
        .filter(|e| concerns(e.version))
        .find_map(|e| reused_by(e, rows.get(&e.version)?));
    match found {
        Some(found) => Err(Error::Configuration(found.to_string())),
        None => Ok(()),
    }
}

impl<'a> Migrator<'a> {
    /// A runner for `migrations` on `db`, with the tables `ConnectOptions::ledger_table` and
    /// `ConnectOptions::internal_metadata` name.
    #[must_use]
    pub fn new(db: &'a Db, migrations: Migrations) -> Self {
        let own = db.own_tables();
        Self {
            db,
            migrations,
            lock_timeout: Duration::from_secs(60),
            listeners: Vec::new(),
            verbose: false,
            messages: Arc::new(std::sync::Mutex::new(Vec::new())),
            timestamped: true,
            validate_timestamps: true,
            environment: own.environment().cloned(),
            kept: (Vec::new(), true),
            metadata: db.internal_metadata(),
            ledger: db.ledger_table_name().to_owned(),
            ledger_given: own.configured_ledger().is_some(),
            metadata_given: own.configured_metadata().is_some(),
            no_old_ledger: None,
            loads: false,
        }
    }

    /// For a migrator that lives as long as one command: once it has seen that Loco 1.x never
    /// migrated the database (there is no `seaql_migrations`), it does not look again.
    #[must_use]
    pub fn for_one_command(mut self) -> Self {
        self.no_old_ledger = Some(Arc::default());
        self
    }

    /// Rails' `ActiveRecord.timestamped_migrations = false`: versions are plain numbers, so
    /// none is checked as a timestamp.
    #[must_use]
    pub const fn timestamped_migrations(mut self, on: bool) -> Self {
        self.timestamped = on;
        self
    }

    /// Rails' `ActiveRecord.validate_migration_timestamps = false`: a version at or past
    /// tomorrow's `YYYYMMDDHHMMSS` is accepted.
    #[must_use]
    pub const fn validate_migration_timestamps(mut self, on: bool) -> Self {
        self.validate_timestamps = on;
        self
    }

    /// The migrations in version order, each checked as a timestamp when the runner
    /// validates them: `Error::InvalidMigrationTimestamp` for a version at or past
    /// tomorrow's `YYYYMMDDHHMMSS` (Rails `valid_migration_timestamp?`).
    fn entries(&self) -> Result<Vec<&Entry>> {
        let entries = self.migrations.sorted()?;
        if self.timestamped && self.validate_timestamps {
            let limit: i64 = (self.db.now() + chrono::Duration::days(1))
                .format("%Y%m%d%H%M%S")
                .to_string()
                .parse()
                .unwrap_or(i64::MAX);
            if let Some(entry) = entries.iter().find(|e| e.version >= limit) {
                return Err(Error::InvalidMigrationTimestamp {
                    version: entry.version,
                    name: entry.name.clone(),
                    limit,
                });
            }
        }
        Ok(entries)
    }

    /// Another ledger table than `schema_migrations` (Rails `schema_migrations_table_name`).
    #[must_use]
    pub fn ledger_table(mut self, name: &str) -> Self {
        name.clone_into(&mut self.ledger);
        self.ledger_given = false;
        self
    }

    /// Put `names`' prefix and suffix around the ledger table, the internal metadata table
    /// and every table the migrations name (Rails `table_name_prefix` / `table_name_suffix`). A name
    /// from the `ConnectOptions` has them already and stays.
    #[must_use]
    pub fn table_names(mut self, names: &super::TableNames) -> Self {
        if !self.ledger_given {
            self.ledger = names.table(&self.ledger);
        }
        if !self.metadata_given {
            self.metadata = self.metadata.named_with_names(names);
        }
        self.migrations = self.migrations.table_names(names);
        self
    }

    /// The ledger table's name: `schema_migrations` unless changed, with any affixes.
    #[must_use]
    pub fn ledger_table_name(&self) -> &str {
        &self.ledger
    }

    /// The environment this database is for (Rails `env_name`), when it is not the one
    /// `ConnectOptions::environment` gave: each run stores it in
    /// `ar_internal_metadata` (key `environment`) before any migration runs, so it is there
    /// even when a migration fails. Without it nothing is stored.
    #[must_use]
    pub fn environment(mut self, name: &str) -> Self {
        self.environment = Some(name.to_owned());
        self
    }

    /// A database stored as one of `names` stays so when this run is of another environment. With
    /// `run` off, such a run ends with an error before its first migration.
    #[doc(hidden)]
    #[must_use]
    pub fn __keep_environments(mut self, names: &[&str], run: bool) -> Self {
        self.kept = (names.iter().map(|name| (*name).to_owned()).collect(), run);
        self
    }

    /// Where the metadata lives, or that it is not kept (Rails `use_metadata_table: false`).
    #[must_use]
    pub fn internal_metadata(mut self, metadata: super::InternalMetadata) -> Self {
        self.metadata = metadata;
        self.metadata_given = false;
        self
    }

    /// Write Rails' progress lines (`== 1 Name: migrating ====`, `== 1 Name: migrated
    /// (0.0s) ====`) to [`messages`](Self::messages) while migrations run. Off by default.
    #[must_use]
    pub const fn verbose(mut self, verbose: bool) -> Self {
        self.verbose = verbose;
        self
    }

    /// The progress lines written so far, oldest first; they stay until
    /// [`take_messages`](Self::take_messages).
    #[must_use]
    pub fn messages(&self) -> Vec<String> {
        self.messages
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// The progress lines written so far, which are then forgotten (Rails resets
    /// `Migration.message_count`).
    pub fn take_messages(&self) -> Vec<String> {
        std::mem::take(
            &mut *self
                .messages
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }

    /// How long to wait for another runner; then `Error::MigrationLocked`.
    #[must_use]
    pub const fn lock_timeout(mut self, d: Duration) -> Self {
        self.lock_timeout = d;
        self
    }

    /// Call `f` for each `Event`.
    #[must_use]
    pub fn on_event<F>(mut self, f: F) -> Self
    where
        F: Fn(&Event) + Send + Sync + 'static,
    {
        self.listeners.push(Arc::new(f));
        self
    }

    fn emit(&self, event: &Event) {
        if self.verbose {
            let mut log = self
                .messages
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            match event {
                Event::MigrationStarted {
                    version,
                    name,
                    direction,
                } => log.push(banner(
                    *version,
                    name,
                    match direction {
                        Direction::Up => "migrating",
                        Direction::Down => "reverting",
                    },
                    None,
                )),
                Event::MigrationFinished(applied) => {
                    log.push(banner(
                        applied.version,
                        &applied.name,
                        match applied.direction {
                            Direction::Up => "migrated",
                            Direction::Down => "reverted",
                        },
                        Some(applied.elapsed),
                    ));
                    // The blank line Rails writes after each migration.
                    log.push(String::new());
                }
                Event::Message { line, .. } | Event::ObjectLeft { line, .. } => {
                    log.push(line.clone());
                }
                _ => {}
            }
        }
        for listener in &self.listeners {
            listener(event);
        }
    }

    /// The session every run works in: locked, on a database `SeaORM`'s records were carried over
    /// from, with the ledger table in place.
    async fn open(&self) -> Result<Session> {
        let session = self.connect().await?;
        match self.ensure_ledger(&session).await {
            Ok(()) => Ok(session),
            Err(e) => {
                session.release().await;
                Err(e)
            }
        }
    }

    /// Create the ledger table unless it is there: PostgreSQL refuses `CREATE TABLE IF NOT
    /// EXISTS` to a role that may not create tables, whether or not there is one to create.
    async fn ensure_ledger(&self, session: &Session) -> Result<()> {
        let ensured = async {
            session.refuse_unimported(&self.metadata).await?;
            if !session.has_ledger().await? {
                session
                    .execute(ledger_ddl(&self.ledger, session.dialect))
                    .await?;
            }
            Ok(())
        }
        .await;
        ensured.map_err(|e| match e {
            Error::LockTimeout | Error::StatementTimeout { .. } => Error::MigrationLocked,
            e => e,
        })
    }

    /// A connection of its own that holds the lock; nothing in the database has changed.
    async fn connect(&self) -> Result<Session> {
        let mut session = self.reader().await?;
        match session.dialect {
            Dialect::Postgres => {
                self.lift_statement_timeout(&mut session).await?;
                if self.db.advisory_locks_enabled() {
                    self.take_advisory_lock(&mut session).await?;
                }
            }
            Dialect::Sqlite => self.set_busy_timeout(&mut session).await?,
        }
        Ok(session)
    }

    /// A connection of its own, without the lock.
    async fn reader(&self) -> Result<Session> {
        self.db.own_tables().record(&self.ledger, &self.metadata);
        let conn = self.db.acquire().await?;
        let dialect = conn.dialect();
        let cancel = conn.cancel_key().await;
        Ok(Session {
            conn,
            dialect,
            busy_timeout: None,
            statement_timeout: None,
            table: self.ledger.clone(),
            released: false,
            lock_id: 0,
            cancel,
            no_old_ledger: self.no_old_ledger.clone(),
            whole: AtomicBool::new(false),
            outcomes: std::sync::OnceLock::new(),
        })
    }

    /// `connect` on PostgreSQL: the limit the app puts on a query is not one for a migration,
    /// which can copy a table or build an index.
    async fn lift_statement_timeout(&self, session: &mut Session) -> Result<()> {
        let rows = session
            .fetch("SELECT current_setting('statement_timeout')", Vec::new())
            .await?;
        let limit = match rows.first() {
            Some(row) => row.get_string(0)?.filter(|limit| limit != "0"),
            None => None,
        };
        if limit.is_some() {
            session.execute("SET statement_timeout = 0").await?;
            session.statement_timeout = limit;
        }
        Ok(())
    }

    /// `open` on PostgreSQL: wait for the database's advisory lock, up to the lock timeout.
    async fn take_advisory_lock(&self, session: &mut Session) -> Result<()> {
        let rows = session
            .fetch("SELECT current_database()::text", Vec::new())
            .await?;
        let database = match rows.first() {
            Some(row) => row.get_string(0)?.unwrap_or_default(),
            None => String::new(),
        };
        session.lock_id = advisory_lock_id(&database);
        let started = Instant::now();
        loop {
            let rows = session
                .fetch(
                    format!("SELECT pg_try_advisory_lock({})", session.lock_id),
                    Vec::new(),
                )
                .await?;
            let locked = match rows.first() {
                Some(row) => row.get_bool(0)?.unwrap_or(false),
                None => false,
            };
            if locked {
                break;
            }
            if started.elapsed() >= self.lock_timeout {
                return Err(Error::MigrationLocked);
            }
            tokio::time::sleep(POLL.min(self.lock_timeout)).await;
        }
        Ok(())
    }

    /// `open` without advisory locks: note the busy timeout and set the lock timeout in its place.
    async fn set_busy_timeout(&self, session: &mut Session) -> Result<()> {
        let rows = session.fetch("PRAGMA busy_timeout", Vec::new()).await?;
        session.busy_timeout = match rows.first() {
            Some(row) => row.get_i64(0)?,
            None => None,
        };
        session
            .execute(format!(
                "PRAGMA busy_timeout = {}",
                millis(self.lock_timeout)
            ))
            .await?;
        Ok(())
    }

    /// Run `f` with a session, releasing the lock afterwards.
    async fn with_session<T, F>(&self, f: F) -> Result<T>
    where
        F: AsyncFnOnce(&Session) -> Result<T>,
    {
        Self::finish(self.open().await?, f).await
    }

    /// [`with_session`](Self::with_session) without the ledger table or the check for `SeaORM`'s
    /// records.
    async fn with_unchecked_session<T, F>(&self, f: F) -> Result<T>
    where
        F: AsyncFnOnce(&Session) -> Result<T>,
    {
        Self::finish(self.connect().await?, f).await
    }

    /// Run `f` with what the ledger records, without the lock: it waits for no other run,
    /// creates nothing, and works for a role that may only read.
    async fn with_rows<T>(
        &self,
        f: impl FnOnce(&BTreeMap<i64, Recorded>) -> Result<T>,
    ) -> Result<T> {
        Self::finish(self.reader().await?, async |s| {
            s.refuse_unimported(&self.metadata).await?;
            f(&s.rows_if_any().await?)
        })
        .await
    }

    async fn finish<T, F>(session: Session, f: F) -> Result<T>
    where
        F: AsyncFnOnce(&Session) -> Result<T>,
    {
        let result = f(&session).await;
        let released = session.release_checked().await;
        let value = result?;
        released.map(|()| value)
    }

    /// Rails `with_advisory_lock { .. }`: run `f` holding the migrator's lock (PostgreSQL), and
    /// fail with `Error::ConcurrentMigration` when the lock is not there to release afterwards.
    pub async fn with_advisory_lock<T>(
        &self,
        f: impl AsyncFnOnce(&AdvisoryLock) -> Result<T>,
    ) -> Result<T> {
        let lock = AdvisoryLock(self.open().await?);
        let result = f(&lock).await;
        let released = lock.0.release_checked().await;
        let value = result?;
        released.map(|()| value)
    }

    /// Rails `generate_migrator_advisory_lock_id`: the id of the lock this run takes.
    ///
    /// # Errors
    /// `Error::Unsupported` where there are no advisory locks (SQLite), or the database's.
    #[boxed]
    pub async fn advisory_lock_id(&self) -> Result<i64> {
        self.with_advisory_lock(async |lock| {
            if lock.0.dialect == Dialect::Postgres {
                Ok(lock.id())
            } else {
                Err(Error::Unsupported {
                    feature: "advisory locks",
                    dialect: lock.0.dialect,
                })
            }
        })
        .await
    }

    /// Apply every pending migration, in version order.
    #[boxed]
    pub async fn up(&self) -> Result<Vec<Applied>> {
        self.with_session(async |s| self.up_in(s, i64::MAX, None).await)
            .await
    }

    /// Apply every pending migration with a version ≤ `version`. `version` must be
    /// `0` or a migration in the code, else `Error::UnknownMigrationVersion` (Rails
    /// `db:migrate VERSION=x`).
    #[boxed]
    pub async fn up_to(&self, version: i64) -> Result<Vec<Applied>> {
        self.target(version)?;
        self.with_session(async |s| self.up_in(s, version, None).await)
            .await
    }

    /// Rails `migrator.forward(steps)` (`db:forward STEP=n`): apply the pending migrations up to
    /// the one `steps` places after the latest applied, or all of them when there are fewer. With
    /// none applied these are the first `steps` (Rails applies one more there).
    ///
    /// # Errors
    /// `Error::UnknownMigrationVersion` when the latest applied migration is not in the code.
    #[boxed]
    pub async fn forward(&self, steps: u32) -> Result<Vec<Applied>> {
        let entries = self.entries()?;
        self.with_session(async |s| {
            let done = match s.rows().await?.last_key_value() {
                None => 0,
                Some((&version, _)) => {
                    1 + entries
                        .iter()
                        .position(|e| e.version == version)
                        .ok_or(Error::UnknownMigrationVersion { version })?
                }
            };
            let Some(last) = done.saturating_add(steps as usize).checked_sub(1) else {
                return Ok(Vec::new());
            };
            let target = entries.get(last).map_or(i64::MAX, |e| e.version);
            self.up_in(s, target, None).await
        })
        .await
    }

    /// Apply the pending migrations `keep(version, name)` accepts, in version order, and
    /// no others (Rails `migrator.up(&filter)`).
    pub async fn up_matching(&self, keep: impl Fn(i64, &str) -> bool) -> Result<Vec<Applied>> {
        let versions = self.matching(keep)?;
        self.with_session(async |s| self.up_in(s, i64::MAX, Some(&versions)).await)
            .await
    }

    /// Revert the applied migrations `keep(version, name)` accepts, newest first, and no
    /// others (Rails `migrator.down(&filter)`).
    pub async fn down_matching(&self, keep: impl Fn(i64, &str) -> bool) -> Result<Vec<Applied>> {
        let versions = self.matching(keep)?;
        self.with_session(async |s| self.down_in(s, None, i64::MIN, Some(&versions)).await)
            .await
    }

    /// The versions of the migrations `keep` accepts.
    fn matching(&self, keep: impl Fn(i64, &str) -> bool) -> Result<Vec<i64>> {
        Ok(self
            .entries()?
            .iter()
            .filter(|e| keep(e.version, &e.name))
            .map(|e| e.version)
            .collect())
    }

    /// Revert the last `steps` applied migrations.
    #[boxed]
    pub async fn down(&self, steps: u32) -> Result<Vec<Applied>> {
        self.with_session(async |s| self.down_in(s, Some(steps as usize), i64::MIN, None).await)
            .await
    }

    /// Revert every applied migration with a version > `version`; `down_to(0)`
    /// reverts them all. `version` must be `0` or a migration in the code, else
    /// `Error::UnknownMigrationVersion`.
    #[boxed]
    pub async fn down_to(&self, version: i64) -> Result<Vec<Applied>> {
        self.target(version)?;
        self.with_session(async |s| self.down_in(s, None, version, None).await)
            .await
    }

    /// Run one migration in one direction, whatever else is pending (Rails
    /// `db:migrate:up VERSION=x` / `db:migrate:down VERSION=x`). `None` when it is
    /// already in that state. A version that is not in the code, `0` included, is
    /// `Error::UnknownMigrationVersion`.
    #[boxed]
    pub async fn run(&self, version: i64, direction: Direction) -> Result<Option<Applied>> {
        let entries = self.entries()?;
        let Some(entry) = entries.iter().find(|e| e.version == version) else {
            return Err(Error::UnknownMigrationVersion { version });
        };
        self.with_session(async |s| {
            let rows = s.rows().await?;
            dirty_error(&rows)?;
            reused_error(&rows, &entries, |v| v == version)?;
            if rows.contains_key(&version) == (direction == Direction::Up) {
                return Ok(None);
            }
            self.run_entry(s, entry, direction).await
        })
        .await
    }

    /// `Error::PendingMigrations` when a migration in the code is not applied (Rails
    /// `ActiveRecord::Migration.check_pending!`); a dirty row is
    /// `Error::MigrationDirty`. Call it at boot to refuse to serve on an old schema. It reads
    /// only, and does not wait for another process that is migrating.
    #[boxed]
    pub async fn check_pending(&self) -> Result<()> {
        Self::pending_error(self.pending().await?)
    }

    /// [`check_pending`](Self::check_pending) for an app with several databases (Rails
    /// `ActiveRecord::Migration.check_all_pending!`): one `Error::PendingMigrations` with the
    /// versions pending in each, in the order given.
    ///
    /// # Errors
    /// As `check_pending`.
    #[boxed]
    pub async fn check_all_pending(migrators: &[Migrator<'_>]) -> Result<()> {
        let mut pending = Vec::new();
        for migrator in migrators {
            pending.extend(migrator.pending().await?);
        }
        Self::pending_error(pending)
    }

    /// The migrations in the code that are not applied: version and name.
    async fn pending(&self) -> Result<Vec<(i64, String)>> {
        let entries = self.entries()?;
        self.with_rows(|rows| {
            dirty_error(rows)?;
            reused_error(rows, &entries, |_| true)?;
            Ok(entries
                .iter()
                .filter(|e| !rows.contains_key(&e.version))
                .map(|e| (e.version, e.name.clone()))
                .collect())
        })
        .await
    }

    fn pending_error(pending: Vec<(i64, String)>) -> Result<()> {
        if pending.is_empty() {
            Ok(())
        } else {
            let (versions, names) = pending.into_iter().unzip();
            Err(Error::PendingMigrations { versions, names })
        }
    }

    /// Rails `invalid_target?`: a target is `0` or a version in the code.
    fn target(&self, version: i64) -> Result<()> {
        if version == 0 || self.migrations.contains(version) {
            Ok(())
        } else {
            Err(Error::UnknownMigrationVersion { version })
        }
    }

    /// Revert the last `steps` migrations, then apply them again.
    #[boxed]
    pub async fn redo(&self, steps: u32) -> Result<Vec<Applied>> {
        self.with_session(async |s| {
            let mut out = self
                .down_in(s, Some(steps as usize), i64::MIN, None)
                .await?;
            let versions: Vec<i64> = out.iter().map(|a| a.version).collect();
            out.extend(self.up_in(s, i64::MAX, Some(&versions)).await?);
            Ok(out)
        })
        .await
    }

    /// Drop everything migrations can create in the database (PostgreSQL: in the current
    /// schema, except what an extension owns, and the schemas that `create_schema` of an applied
    /// migration made, with all they hold), then apply every migration. What was made without a
    /// migration goes too, also in another schema when it uses something dropped: it is for a
    /// database whose contents you can lose. A schema made with `execute` stays, and the
    /// migration that makes it must allow for one that is there.
    #[boxed]
    pub async fn reset(&self) -> Result<Vec<Applied>> {
        self.with_session(async |s| {
            let schemas = self.created_schemas(s).await?;
            self.drop_everything(s, schemas).await?;
            self.up_in(s, i64::MAX, None).await
        })
        .await
    }

    /// Rails `db:schema:load`: drop everything in the database and build it again from
    /// `schema` (the `pub fn schema` a schema dump writes). The migrations the dump names
    /// ([`Schema::versions`]) are recorded as applied; one that is newer than the dump stays
    /// pending. A schema that names none records every migration. The schema runs as one
    /// migration under the latest version it records (version `0` when there are none); the
    /// result is that one run. On PostgreSQL a schema that fails leaves the database as it was,
    /// unless it builds an index `CONCURRENTLY`.
    #[boxed]
    pub async fn load_schema(&self, schema: fn(&mut Schema)) -> Result<Vec<Applied>> {
        let versions = schema_versions(schema);
        let loader = self.loader(schema, versions)?;
        self.with_session(async |s| {
            let mut whole = s.dialect == Dialect::Postgres;
            if whole {
                for entry in loader.entries()? {
                    whole &= entry.transactional(&entry.record(Direction::Up)?, s.dialect);
                }
            }
            let load = async || {
                self.drop_everything(s, Vec::new()).await?;
                loader.up_in(s, i64::MAX, None).await
            };
            if !whole {
                return load().await;
            }
            let loaded = s.in_one_transaction(load).await;
            self.db.clear_schema_cache();
            loaded
        })
        .await
    }

    /// Rails `db:prepare`, once the database exists: bring it up to date, whatever state it is
    /// in, and drop nothing. On an empty database the `schema` given is loaded and the
    /// migrations it does not hold run; without one, all of them run. On a database where
    /// migrations are recorded, the pending ones run.
    ///
    /// # Errors
    ///
    /// [`Error::UnrecordedDatabase`] when the database has tables but the ledger is
    /// missing or empty: nothing tells what ran on it. `own_tables` are tables that do not
    /// count (a queue that keeps its table in the same database). Nothing is changed then,
    /// nor when `schema` does not say which migrations it holds ([`Schema::versions`]).
    #[boxed]
    pub async fn prepare(
        &self,
        schema: Option<fn(&mut Schema)>,
        own_tables: &[&str],
    ) -> Result<Prepared> {
        let loader = match schema {
            None => None,
            Some(schema) => {
                let versions = schema_versions(schema);
                let named = versions.is_some();
                Some((self.loader(schema, versions)?, named))
            }
        };
        let entries = self.entries()?;
        // The ledger is created after the refusals, which change nothing.
        self.with_unchecked_session(async |s| {
            s.refuse_unimported(&self.metadata).await?;
            let (first, tables) = self.found(s, own_tables).await?;
            let mut from_schema = false;
            if first {
                if !tables.is_empty() {
                    return Err(Error::UnrecordedDatabase {
                        ledger: self.ledger.clone(),
                        tables,
                    });
                }
                if let Some((loader, named)) = &loader {
                    if !named {
                        return Err(Error::Configuration(
                            "the schema does not say which migrations it holds, so the ones to \
                             run after it are unknown. Nothing was changed. Dump the schema \
                             again: the dump names them in `s.versions(..)`"
                                .to_owned(),
                        ));
                    }
                    self.ensure_ledger(s).await?;
                    from_schema = !loader.up_in(s, i64::MAX, None).await?.is_empty();
                }
            }
            self.ensure_ledger(s).await?;
            let applied = self.up_in(s, i64::MAX, None).await?;
            Ok(Prepared {
                // On SQLite another process can have set the database up since `rows` was read.
                first: first && (from_schema || begins(&entries, &applied)),
                loaded: from_schema,
                applied,
            })
        })
        .await
    }

    /// Whether no migration is recorded, and the tables there are then. SQLite has no lock for a
    /// whole run, so both are read in one transaction: another process can be setting the
    /// database up.
    async fn found(&self, s: &Session, own: &[&str]) -> Result<(bool, Vec<String>)> {
        let sqlite = s.dialect == Dialect::Sqlite;
        if sqlite {
            s.execute("BEGIN").await?;
        }
        let read = async {
            if s.rows_if_any().await?.is_empty() {
                Ok((true, self.user_tables(s, own).await?))
            } else {
                Ok((false, Vec::new()))
            }
        }
        .await;
        if sqlite {
            s.rollback().await;
        }
        read
    }

    /// The migrator that builds the database from `schema` and records `versions`, or every
    /// migration when the schema names none.
    fn loader(&self, schema: fn(&mut Schema), versions: Option<Vec<i64>>) -> Result<Self> {
        let entries = self.entries()?;
        let name = |version: i64| {
            entries
                .iter()
                .find(|e| e.version == version)
                .map(|e| e.name.clone())
                .unwrap_or_default()
        };
        let mut versions = versions.unwrap_or_else(|| entries.iter().map(|e| e.version).collect());
        versions.sort_unstable();
        versions.dedup();
        let (version, latest) = versions
            .pop()
            .map_or_else(|| (0, "schema".to_owned()), |v| (v, name(v)));
        let now = self
            .db
            .now()
            .naive_utc()
            .format("%Y-%m-%d %H:%M:%S%.6f")
            .to_string();
        let record = versions
            .iter()
            .map(|v| {
                format!(
                    "INSERT INTO {} (version, name, applied_at) VALUES ({v}, {}, {})",
                    quote(&self.ledger),
                    text(&name(*v)),
                    text(&now)
                )
            })
            .collect();
        Ok(Migrator {
            db: self.db,
            migrations: Migrations::new().table_names(&self.migrations.names).add(
                version,
                &latest,
                SchemaBody { schema, record },
            ),
            lock_timeout: self.lock_timeout,
            listeners: Vec::new(),
            verbose: self.verbose,
            messages: Arc::clone(&self.messages),
            timestamped: false,
            validate_timestamps: false,
            environment: self.environment.clone(),
            kept: self.kept.clone(),
            metadata: self.metadata.clone(),
            ledger: self.ledger.clone(),
            ledger_given: self.ledger_given,
            metadata_given: self.metadata_given,
            no_old_ledger: self.no_old_ledger.clone(),
            loads: true,
        })
    }

    /// The tables and views in the database that are neither the migrator's nor in `own`.
    async fn user_tables(&self, s: &Session, own: &[&str]) -> Result<Vec<String>> {
        let sql = match s.dialect {
            Dialect::Postgres => POSTGRES_TABLES,
            Dialect::Sqlite => SQLITE_TABLES,
        };
        let keeps = self.db.own_tables().names();
        let mut tables = Vec::new();
        for row in s.fetch(sql, Vec::new()).await? {
            let Some(name) = row.get_string(0)? else {
                continue;
            };
            if !keeps.contains(&name) && !own.contains(&name.as_str()) {
                tables.push(name);
            }
        }
        Ok(tables)
    }

    /// Report the recorded migrations the code does not have ([`Event::MigrationUnknown`]).
    /// Version `0` is a schema loaded with no migrations.
    fn report_unknown(&self, rows: &BTreeMap<i64, Recorded>) {
        for (version, row) in rows {
            if *version != 0 && !self.migrations.contains(*version) {
                self.emit(&Event::MigrationUnknown {
                    version: *version,
                    name: row.name.clone(),
                });
            }
        }
    }

    /// The table `db:migrate:status` prints: a header, a rule, and one line per
    /// migration (`Status`'s `Display`).
    #[boxed]
    pub async fn status_table(&self) -> Result<String> {
        Ok(Status::table(&self.status().await?))
    }

    /// Every migration in the code or the database, in version order.
    #[boxed]
    pub async fn status(&self) -> Result<Vec<Status>> {
        let entries = self.entries()?;
        self.with_rows(|rows| {
            let mut out: Vec<Status> = entries
                .iter()
                .map(|e| match rows.get(&e.version) {
                    Some(r) => Status {
                        version: e.version,
                        name: e.name.clone(),
                        state: if r.dirty {
                            MigrationState::Dirty
                        } else {
                            MigrationState::Applied
                        },
                        applied_at: r.applied_at,
                        reused: reused_by(e, r),
                    },
                    None => Status {
                        version: e.version,
                        name: e.name.clone(),
                        state: MigrationState::Pending,
                        applied_at: None,
                        reused: None,
                    },
                })
                .collect();
            for (version, r) in rows {
                if !entries.iter().any(|e| e.version == *version) {
                    out.push(Status {
                        version: *version,
                        name: r.name.clone(),
                        state: if r.dirty {
                            MigrationState::Dirty
                        } else {
                            MigrationState::Missing
                        },
                        applied_at: r.applied_at,
                        reused: None,
                    });
                }
            }
            out.sort_by_key(|s| s.version);
            Ok(out)
        })
        .await
    }

    /// The highest version recorded as applied in `schema_migrations` (Rails
    /// `current_version`), whether or not it is still in the code; `None` when nothing
    /// is applied. A dirty row is not applied and does not count.
    #[boxed]
    pub async fn current_version(&self) -> Result<Option<i64>> {
        self.with_rows(|rows| {
            Ok(rows
                .iter()
                .rev()
                .find(|(_, r)| !r.dirty)
                .map(|(version, _)| *version))
        })
        .await
    }

    /// Clear a dirty row after fixing the database by hand: `Mark::Applied` keeps the
    /// migration as applied, `Mark::Reverted` forgets it. `Mark::Applied` also records the name the
    /// migration has in the code, for one that was renamed.
    #[boxed]
    pub async fn repair(&self, version: i64, mark: Mark) -> Result<()> {
        let entries = self.entries()?;
        self.with_session(async |s| {
            let rows = s.rows().await?;
            let Some(row) = rows.get(&version) else {
                return Err(Error::Configuration(format!(
                    "migration {version} is not recorded in {}",
                    self.ledger
                )));
            };
            match mark {
                Mark::Applied => {
                    if let Some(entry) = entries.iter().find(|e| e.version == version) {
                        s.set_name(version, &entry.name).await?;
                    }
                    s.set_progress(version, row.completed_operations, false)
                        .await
                }
                Mark::Reverted => s.delete_row(version).await,
            }
        })
        .await
    }

    /// The SQL every migration would run, without a database: `Up` applies all of
    /// them in order, `Down` reverts all of them in reverse order. Each migration
    /// starts with a `-- <version> <name>` line.
    pub fn plan(&self, direction: Direction, dialect: Dialect) -> Result<Vec<String>> {
        let mut entries = self.entries()?;
        if direction == Direction::Down {
            entries.reverse();
        }
        let recorded = (entries.iter())
            .map(|entry| entry.ops(direction, Some(dialect)))
            .collect::<Result<Vec<_>>>()?;
        let past = Past::default();
        let all = || self.migrations.catalog_before(i64::MAX, dialect, &past);
        let mut catalog = Catalog::default();
        if direction == Direction::Down {
            if dialect == Dialect::Sqlite {
                catalog = all()?;
            } else if recorded
                .iter()
                .flatten()
                .flat_map(|op| &op.steps)
                .any(super::catalog::undoes)
                && let Ok(all) = all()
            {
                catalog.outcomes_of(all);
            }
        }
        catalog.offline();
        let mut out = Vec::new();
        for (entry, ops) in entries.into_iter().zip(recorded) {
            let mut header = comment(&format!("{} {}", entry.version, entry.name));
            if !entry.transactional(&ops, dialect) {
                header.push_str(" (outside a transaction)");
            }
            out.push(header);
            let before = if direction == Direction::Down {
                self.migrations
                    .catalog_before(entry.version, dialect, &past)
                    .ok()
            } else {
                None
            };
            for planned in plan_entry(
                entry,
                &ops,
                &mut catalog,
                before.as_ref(),
                dialect,
                self.db.foreign_keys_enabled(),
            )? {
                let total = planned.statements.len();
                let steps = |at: usize, last: bool| {
                    planned
                        .data
                        .iter()
                        .filter(move |(i, _)| if last { *i >= at } else { *i == at })
                        .map(|(_, step)| match &step.work {
                            Work::Run(_) => comment(&format!("run {}", step.label)),
                            _ => comment(&format!("say {}", step.label)),
                        })
                        .collect::<Vec<_>>()
                };
                for (at, sql) in planned.statements.iter().enumerate() {
                    out.extend(steps(at, false));
                    for (_, object) in planned.unsure.iter().filter(|(i, _)| *i == at) {
                        if direction == Direction::Down {
                            out.push(comment(&format!("{object}: only if this migration did it")));
                        } else if !guarded(sql) {
                            out.push(comment(&format!(
                                "{object}: only if there is something to do"
                            )));
                        }
                    }
                    out.push(sql.clone());
                }
                out.extend(steps(total, true));
            }
        }
        Ok(out)
    }

    /// Store the environment before anything runs (it stays when a migration fails). The error is
    /// for a migration that would run in a database it may not change.
    async fn record_environment(&self, s: &Session) -> Result<Option<Error>> {
        let Some(environment) = &self.environment else {
            return Ok(None);
        };
        let (kept, run) = &self.kept;
        let stored = self
            .metadata
            .record_environment(&s.conn, environment, kept)
            .await?;
        Ok(stored.filter(|_| !run).map(|stored| {
            Error::Configuration(format!(
                "the database is marked `{stored}` in `{}`, and this is the `{environment}` \
                 environment: no migration was run",
                self.metadata.name()
            ))
        }))
    }

    async fn up_in(&self, s: &Session, target: i64, only: Option<&[i64]>) -> Result<Vec<Applied>> {
        let mut refused = self.record_environment(s).await?;
        let entries = self.entries()?;
        let rows = s.rows().await?;
        if only.is_none() {
            self.report_unknown(&rows);
        }
        dirty_error(&rows)?;
        reused_error(&rows, &entries, |v| {
            v <= target && only.is_none_or(|o| o.contains(&v))
        })?;
        let mut out = Vec::new();
        for entry in entries {
            if entry.version > target
                || rows.contains_key(&entry.version)
                || only.is_some_and(|v| !v.contains(&entry.version))
            {
                continue;
            }
            if let Some(refused) = refused.take() {
                return Err(refused);
            }
            if let Some(applied) = self.run_entry(s, entry, Direction::Up).await? {
                out.push(applied);
            }
        }
        Ok(out)
    }

    async fn down_in(
        &self,
        s: &Session,
        steps: Option<usize>,
        target: i64,
        only: Option<&[i64]>,
    ) -> Result<Vec<Applied>> {
        let mut refused = self.record_environment(s).await?;
        let entries = self.entries()?;
        let rows = s.rows().await?;
        dirty_error(&rows)?;
        let mut versions: Vec<i64> = rows
            .keys()
            .copied()
            .filter(|v| *v > target && only.is_none_or(|o| o.contains(v)))
            .collect();
        versions.reverse();
        if let Some(steps) = steps {
            versions.truncate(steps);
        }
        reused_error(&rows, &entries, |v| versions.contains(&v))?;
        let mut out = Vec::new();
        for version in versions {
            let Some(entry) = entries.iter().find(|e| e.version == version) else {
                return Err(Error::Configuration(format!(
                    "migration {version} is applied but not in the code; it cannot be reverted"
                )));
            };
            if let Some(refused) = refused.take() {
                return Err(refused);
            }
            if let Some(applied) = self.run_entry(s, entry, Direction::Down).await? {
                out.push(applied);
            }
        }
        Ok(out)
    }

    /// Rails' `ArgumentError` for a `VIRTUAL` generated column before PostgreSQL 18
    /// (`postgresql/schema_definitions.rb`): raised before any statement is sent.
    async fn refuse_virtual_columns(s: &Session, ops: &[super::schema::Op]) -> Result<()> {
        fn collect<'a>(step: &'a DdlOp, out: &mut Vec<&'a str>) {
            match step {
                DdlOp::AddColumn { column, .. } if column.generated_virtual => {
                    out.push(&column.name);
                }
                DdlOp::CreateTable { def, .. } => out.extend(
                    def.columns
                        .iter()
                        .filter(|c| c.generated.is_some() && c.generated_virtual)
                        .map(|c| c.name.as_str()),
                ),
                DdlOp::Bulk { ops, .. } => ops.iter().for_each(|op| collect(op, out)),
                _ => {}
            }
        }
        let mut virtual_columns = Vec::new();
        for step in ops.iter().flat_map(|op| op.steps.iter()) {
            collect(step, &mut virtual_columns);
        }
        let Some(name) = virtual_columns.first() else {
            return Ok(());
        };
        let rows = s.fetch("SHOW server_version_num", Vec::new()).await?;
        let version = rows
            .first()
            .and_then(|r| r.get_string(0).ok().flatten())
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(i64::MAX);
        if version < 180_000 {
            return Err(Error::Configuration(format!(
                "PostgreSQL versions before 18 do not support VIRTUAL (not persisted) generated columns.\nSpecify 'stored: true' option for '{name}'\n"
            )));
        }
        Ok(())
    }

    /// Run one migration, reporting it when it fails. `None` when another runner got there first.
    async fn run_entry(
        &self,
        s: &Session,
        entry: &Entry,
        direction: Direction,
    ) -> Result<Option<Applied>> {
        let stopped = AtomicBool::new(false);
        let result = self.attempt_entry(s, entry, direction, &stopped).await;
        if result
            .as_ref()
            .is_err_and(|e| !matches!(e, Error::MigrationLocked))
        {
            self.emit(&Event::MigrationFailed {
                version: entry.version,
                name: entry.name.clone(),
                direction,
                stopped: stopped.into_inner(),
            });
        }
        result
    }

    /// The operations of `entry`, with what the migrations and the database say of the tables
    /// they are about.
    async fn recorded_ops(
        &self,
        s: &Session,
        entry: &Entry,
        direction: Direction,
        rows: &BTreeMap<i64, Recorded>,
    ) -> Result<(Vec<Op>, Probe, Catalog, Option<Catalog>)> {
        let dialect = s.dialect;
        let past = past(rows);
        // Irreversible, Unsupported and bad definitions fail here, before any statement.
        let (ops, probe) = entry
            .live_ops(&s.conn, direction, dialect, past.record(entry.version))
            .await?;
        if dialect == Dialect::Postgres {
            Self::refuse_virtual_columns(s, &ops).await?;
        }
        let mut catalog = self
            .migrations
            .catalog_for(entry, direction, &ops, dialect, &past)?;
        if dialect == Dialect::Sqlite {
            catalog.read_dependents_live();
        }
        // Going up there is none; going down, `None` when it cannot be built.
        let before = (direction == Direction::Down)
            .then(|| {
                self.migrations
                    .catalog_before(entry.version, dialect, &past)
                    .ok()
            })
            .flatten();
        Ok((ops, probe, catalog, before))
    }

    /// Plan `ops`, which run next, for the database as it is.
    async fn plan_part(
        &self,
        s: &Session,
        entry: &Entry,
        ops: &[Op],
        catalog: &mut Catalog,
        before: Option<&Catalog>,
    ) -> Result<Vec<Planned>> {
        self.ask(s, ops, catalog).await?;
        Self::adopt_unknown_tables(s, ops, catalog).await?;
        self.plan_ops(s, entry, ops, catalog, before)
    }

    fn plan_ops(
        &self,
        s: &Session,
        entry: &Entry,
        ops: &[Op],
        catalog: &mut Catalog,
        before: Option<&Catalog>,
    ) -> Result<Vec<Planned>> {
        plan_entry(
            entry,
            ops,
            catalog,
            before,
            s.dialect,
            self.db.foreign_keys_enabled(),
        )
    }

    /// `entry` with its statements, for the database as it is.
    async fn planned(
        &self,
        s: &Session,
        entry: &Entry,
        direction: Direction,
        seen: Option<BTreeMap<i64, Recorded>>,
    ) -> Result<Plan> {
        let rows = match &seen {
            Some(rows) => Cow::Borrowed(rows),
            None => Cow::Owned(s.rows().await?),
        };
        let (ops, probe, mut catalog, before) =
            self.recorded_ops(s, entry, direction, &rows).await?;
        let answers = if direction == Direction::Up {
            probe.answers()
        } else {
            Vec::new()
        };
        let parts = conditional::parts(&ops, s.dialect);
        let mut rebuilds = parts.len() > 1
            && self
                .plan_ahead(s, entry, &ops, &parts, catalog.clone(), before.as_ref())
                .await?;
        let first = &ops[parts[0].clone()];
        let planned = self
            .plan_part(s, entry, first, &mut catalog, before.as_ref())
            .await?;
        rebuilds |= planned.iter().any(|p| !p.rebuilds.is_empty());
        let sets_path = s.dialect == Dialect::Postgres
            && ops
                .iter()
                .flat_map(|op| &op.steps)
                .any(|step| matches!(step, DdlOp::Execute(sql) if sql.contains("search_path")));
        Ok(Plan {
            planned,
            later: parts[1..]
                .iter()
                .map(|at| ops[at.clone()].to_vec())
                .collect(),
            catalog,
            before,
            transactional: entry.transactional(&ops, s.dialect),
            kept: direction == Direction::Up
                && !self.loads
                && (!answers.is_empty()
                    || ops
                        .iter()
                        .any(|op| super::catalog::asked(op).next().is_some())),
            answers,
            unknown: probe.unknown(),
            fk_off: seen.is_some() && rebuilds,
            path: if sets_path {
                s.search_path().await?
            } else {
                None
            },
            seen,
        })
    }

    /// Plan a migration of several parts once before anything runs, so that what is wrong with a
    /// later one is said first, as far as it can be known. `true` when SQLite may rebuild a table.
    async fn plan_ahead(
        &self,
        s: &Session,
        entry: &Entry,
        ops: &[Op],
        parts: &[std::ops::Range<usize>],
        mut catalog: Catalog,
        before: Option<&Catalog>,
    ) -> Result<bool> {
        self.ask(s, &ops[parts[0].clone()], &mut catalog).await?;
        Self::adopt_unknown_tables(s, ops, &mut catalog).await?;
        let mut rebuilds = ops[parts[1].start..]
            .iter()
            .flat_map(|op| &op.steps)
            .any(super::catalog::may_rebuild);
        for (at, part) in parts.iter().enumerate() {
            match self.plan_ops(s, entry, &ops[part.clone()], &mut catalog, before) {
                Ok(planned) => rebuilds |= planned.iter().any(|p| !p.rebuilds.is_empty()),
                // The table is read when its turn comes.
                Err(error) if at > 0 && super::catalog::is_unread(&error) => break,
                Err(error) => return Err(error),
            }
        }
        Ok(rebuilds)
    }

    /// The operations of a migration that stopped half way, to describe them: by what it
    /// recorded, and without asking the database, which has some of them.
    async fn planned_again(
        &self,
        s: &Session,
        entry: &Entry,
        direction: Direction,
        rows: &BTreeMap<i64, Recorded>,
    ) -> Result<Vec<Planned>> {
        let (ops, _, mut catalog, before) = self.recorded_ops(s, entry, direction, rows).await?;
        if direction == Direction::Up {
            let row = rows.get(&entry.version);
            catalog.read_record(row.and_then(|row| row.conditional.as_deref()));
        }
        let planned = async {
            Self::adopt_unknown_tables(s, &ops, &mut catalog).await?;
            self.plan_ops(s, entry, &ops, &mut catalog, before.as_ref())
        };
        Ok(planned.await.unwrap_or_else(|_| {
            ops.iter()
                .map(|op| Planned {
                    description: op.description(),
                    ..Planned::default()
                })
                .collect()
        }))
    }

    /// [`run_entry`](Self::run_entry); `stopped` is set while the migration is recorded as
    /// stopped half way.
    async fn attempt_entry(
        &self,
        s: &Session,
        entry: &Entry,
        direction: Direction,
        stopped: &AtomicBool,
    ) -> Result<Option<Applied>> {
        let started = loop {
            let seen = if s.dialect == Dialect::Sqlite {
                let rows = self.settled(s).await?;
                if rows.contains_key(&entry.version) == (direction == Direction::Up) {
                    return Ok(None);
                }
                Some(rows)
            } else {
                None
            };
            let mut plan = match self.planned(s, entry, direction, seen.clone()).await {
                Ok(plan) => plan,
                Err(error) => {
                    if s.moved(seen.as_ref()).await? {
                        continue;
                    }
                    return Err(error);
                }
            };
            if plan.kept
                && let Some(error) = s.keep_outcomes().await?
            {
                plan.kept = false;
                self.emit(&Event::Message {
                    version: entry.version,
                    line: format!(
                        "warning: `{}` cannot keep what the conditional operations did, and \
                         rolling back will leave in place what it cannot decide: {error}",
                        self.ledger
                    ),
                });
            }
            let fk_off = plan.fk_off;
            let started = Instant::now();
            if fk_off {
                s.foreign_keys_off().await?;
            }
            let path = plan.path.take();
            let ran = if plan.transactional {
                self.run_transactional(s, entry, direction, &mut plan).await
            } else {
                self.run_dirty(s, entry, direction, &mut plan, stopped)
                    .await
            };
            if fk_off {
                Self::restore_foreign_keys(s, ran.is_ok()).await?;
            }
            if let Some(path) = path {
                let sql = "SELECT set_config('search_path', $1, false)";
                let back = s.fetch(sql, vec![Bind::Text(path)]).await;
                // After a failure, its own error is the one to report.
                if ran.is_ok() {
                    back?;
                }
            }
            // Rails clears the schema cache after a migration: what an index check read is stale.
            self.db.clear_schema_cache();
            match ran? {
                Ran::Done => break started,
                Ran::Already => return Ok(None),
                Ran::Moved => {}
            }
        };
        let applied = Applied {
            version: entry.version,
            name: entry.name.clone(),
            direction,
            elapsed: started.elapsed(),
        };
        self.emit(&Event::MigrationFinished(applied.clone()));
        Ok(Some(applied))
    }

    /// What is recorded, once no migration is half way: this run found none when it began, so another process is in
    /// one now. One that stays so for the lock timeout has stopped.
    async fn settled(&self, s: &Session) -> Result<BTreeMap<i64, Recorded>> {
        let started = Instant::now();
        loop {
            let rows = s.rows().await?;
            let half_way = dirty_error(&rows);
            if half_way.is_ok() || started.elapsed() >= self.lock_timeout {
                return half_way.map(|()| rows);
            }
            tokio::time::sleep(POLL.min(self.lock_timeout)).await;
        }
    }

    fn emit_started(&self, entry: &Entry, direction: Direction) {
        self.emit(&Event::MigrationStarted {
            version: entry.version,
            name: entry.name.clone(),
            direction,
        });
    }

    /// A table no migration created (or `execute()` changed) that SQLite has to rebuild, or
    /// that an index, key or constraint is removed from, is read from the database. So is what the
    /// database has on a table SQLite rebuilds and the migrations do not name.
    async fn adopt_unknown_tables(
        s: &Session,
        ops: &[super::schema::Op],
        catalog: &mut super::catalog::Catalog,
    ) -> Result<()> {
        let steps = ops.iter().flat_map(|op| op.steps.iter());
        for (table, rebuilt) in catalog.unknown_tables(steps, s.dialect) {
            if let Some(live) =
                super::live::read(Erased::new(&s.conn), &table, rebuilt, &[]).await?
            {
                catalog.adopt(live);
            }
        }
        if s.dialect == Dialect::Sqlite {
            let steps = ops.iter().flat_map(|op| op.steps.iter());
            for table in catalog.known_rebuilds(steps) {
                let known = catalog.index_names(&table);
                let read = |known| super::live::read(Erased::new(&s.conn), &table, true, known);
                let Some(live) = read(&known).await? else {
                    continue;
                };
                if !catalog.differs(&live) {
                    catalog.supplement(live)?;
                } else if let Some(live) = read(&[]).await? {
                    // The table the database has is the one to keep.
                    catalog.adopt(live);
                }
            }
        }
        Ok(())
    }

    /// Turn SQLite's foreign keys back on after a rebuild; its failure counts only when the
    /// migration itself succeeded.
    async fn restore_foreign_keys(s: &Session, ran_ok: bool) -> Result<()> {
        let restored = s.foreign_keys(true).await;
        if ran_ok {
            restored?;
        }
        Ok(())
    }

    /// SQLite reads a quoted name that is no column as a text, and indexes that text: a unique
    /// index then lets one row in. Rails allows a plain word, and reads anything else, such as
    /// `email COLLATE NOCASE`, as an expression; here `.expression(..)` says so.
    async fn refuse_expressions_as_columns(s: &Session, index: &IndexDef) -> Result<()> {
        let plain = |name: &str| name.chars().all(|c| c.is_alphanumeric() || c == '_');
        if index.expression.is_some() || index.columns.iter().all(|name| plain(name)) {
            return Ok(());
        }
        let held = super::reflect::SchemaReader::internal(Erased::new(&s.conn))
            .columns(&index.table)
            .await?;
        let unknown = index
            .columns
            .iter()
            .find(|name| !plain(name) && !held.iter().any(|c| c.name.eq_ignore_ascii_case(name)));
        match unknown {
            // A table that is not there is the database's error to give.
            Some(name) if !held.is_empty() => Err(Error::Configuration(format!(
                "index `{}`: table `{}` has no column `{name}`; an expression is given with `.expression(..)`",
                index.name, index.table
            ))),
            _ => Ok(()),
        }
    }

    /// `sql`, with each foreign key it drops or validates and each index it drops under the name
    /// it has in this database (Rails reads it too): the migrations cannot know it when the
    /// key came from a loaded schema or was renamed by hand. `None` when `if_exists` finds none.
    async fn with_live_names<'s>(
        s: &Session,
        op: &Planned,
        at: usize,
        sql: &'s str,
    ) -> Result<Option<Cow<'s, str>>> {
        let mut out = Cow::Borrowed(sql);
        let clause = |name: &str| format!(" CONSTRAINT {}", quote(name));
        for (_, fk) in op.named_keys.iter().filter(|(i, _)| *i == at) {
            // A bulk step is several statements; the key is in one.
            if !out.contains(&clause(&fk.name)) {
                continue;
            }
            let held = super::reflect::SchemaReader::internal(Erased::new(&s.conn))
                .foreign_keys(&fk.table)
                .await?;
            let held: Vec<_> = held
                .iter()
                .map(|k| super::live::foreign_key(&fk.table, k))
                .collect();
            let Some(at) = super::catalog::find_foreign_key(&held, fk) else {
                if fk.if_exists && !super::catalog::foreign_key_is_there(&held, fk) {
                    return Ok(None);
                }
                return Err(Error::Configuration(super::catalog::no_foreign_key(fk)));
            };
            if held[at].name != fk.name {
                out = Cow::Owned(out.replace(&clause(&fk.name), &clause(&held[at].name)));
            }
        }
        for (_, list) in op.lists.iter().filter(|(i, _)| *i == at) {
            let derived = crate::render::ddl::column_check_name(&list.table, &list.column);
            let drop = |name: &str| format!("DROP CONSTRAINT IF EXISTS {}", quote(name));
            let add = format!("ADD CONSTRAINT {} CHECK", quote(&derived));
            if !out.contains(&drop(&derived)) && !out.contains(&add) {
                continue;
            }
            // A rename leaves the name of a check as it was.
            let held = super::live::held_checks(Erased::new(&s.conn), &list.table).await?;
            let mut found: Vec<&str> = held
                .iter()
                .filter(|c| c.column.as_deref() == Some(list.column.as_str()))
                .filter(|c| super::catalog::lists_values(&c.sql, &list.column))
                .map(|c| c.name.as_str())
                .filter(|name| {
                    let name = name.trim_end_matches(|c: char| c.is_ascii_digit());
                    name.ends_with("_check")
                })
                .filter(|name| *name == derived || !list.named.iter().any(|n| n == name))
                .collect();
            if found.contains(&derived.as_str()) {
                found = vec![&derived];
            }
            let taken =
                held.iter().any(|c| c.name == derived) && !found.contains(&derived.as_str());
            if taken {
                // Another check has the name: PostgreSQL gives this one the next.
                out = Cow::Owned(out.replace(&add, "ADD CHECK"));
            }
            let drops: Vec<String> = found.iter().map(|name| drop(name)).collect();
            if !drops.is_empty() {
                out = Cow::Owned(out.replace(&drop(&derived), &drops.join(", ")));
            } else if taken && out.ends_with(&drop(&derived)) {
                // Nothing to drop, and the statement says nothing else.
                return Ok(None);
            } else if taken {
                out = Cow::Owned(out.replace(&format!("{}, ", drop(&derived)), ""));
            }
        }
        let drop = |index: &IndexDef| crate::render::ddl::drop_index(index, s.dialect);
        for (_, index) in op.dropped_indexes.iter().filter(|(i, _)| *i == at) {
            if !out.contains(&drop(index)) {
                continue;
            }
            let held: Vec<_> = super::reflect::SchemaReader::internal(Erased::new(&s.conn))
                .indexes(&index.table)
                .await?
                .iter()
                .map(|i| super::live::index_def(&index.table, i, false))
                .collect();
            // One that is not there is the database's error to give.
            if let Ok(Some(at)) = super::catalog::find_index(&held, index) {
                let found = super::catalog::index_found(index, &held[at].name);
                out = Cow::Owned(out.replace(&drop(index), &drop(&found)));
            }
        }
        Ok(Some(out))
    }

    /// Run a data step, or write its message; `clocks` are the open `say_with_time` blocks.
    async fn run_step(
        &self,
        s: &Session,
        entry: &Entry,
        step: &DataStep,
        clocks: &mut Vec<Instant>,
    ) -> Result<()> {
        let line = match &step.work {
            Work::Run(run) => return run(&s.conn).await,
            Work::Say {
                message,
                subitem: false,
            } => comment(message),
            Work::Say { message, .. } => format!("   -> {message}"),
            Work::Start(message) => {
                clocks.push(Instant::now());
                comment(message)
            }
            Work::Finish => {
                let took = clocks.pop().map_or(Duration::ZERO, |c| c.elapsed());
                format!("   -> {:.4}s", took.as_secs_f64())
            }
            Work::Suppressed => return Ok(()),
        };
        self.emit(&Event::Message {
            version: entry.version,
            line,
        });
        Ok(())
    }

    /// Run `plan`, each part planned when the one before it has run.
    async fn run_plan(
        &self,
        s: &Session,
        entry: &Entry,
        plan: &mut Plan,
        dirty: bool,
    ) -> Result<Progress> {
        for question in &plan.unknown {
            self.emit(&Event::ObjectLeft {
                version: entry.version,
                name: entry.name.clone(),
                object: question.clone(),
                line: unknown_line(entry.version, &entry.name, question),
            });
        }
        let mut progress = Progress {
            outcomes: plan.answers.clone(),
            ..Progress::default()
        };
        if dirty && plan.kept && !plan.answers.is_empty() {
            s.set_outcomes(entry.version, &progress.outcomes).await?;
        }
        self.run_ops(s, entry, plan, dirty, &mut progress).await?;
        for ops in std::mem::take(&mut plan.later) {
            let before = plan.before.as_ref();
            plan.planned = self
                .plan_part(s, entry, &ops, &mut plan.catalog, before)
                .await?;
            self.run_ops(s, entry, plan, dirty, &mut progress).await?;
        }
        Ok(progress)
    }

    async fn run_ops(
        &self,
        s: &Session,
        entry: &Entry,
        plan: &Plan,
        dirty: bool,
        progress: &mut Progress,
    ) -> Result<()> {
        for op in &plan.planned {
            let index = progress.done;
            self.emit(&Event::OperationStarted {
                version: entry.version,
                index,
                description: op.description.clone(),
            });
            for object in &op.left {
                self.emit(&Event::ObjectLeft {
                    version: entry.version,
                    name: entry.name.clone(),
                    object: object.clone(),
                    line: left_line(entry.version, &entry.name, object),
                });
            }
            progress.outcomes.extend(op.outcomes.iter().cloned());
            progress.rebuilt |= !op.rebuilds.is_empty();
            if dirty && plan.kept && !op.outcomes.is_empty() {
                // Before it runs: one that stops half way may have done it.
                s.set_outcomes(entry.version, &progress.outcomes).await?;
            }
            let started = Instant::now();
            let mut statements = op.statements.len();
            let mut dependents = Dependents::default();
            for (at, sql) in op.statements.iter().enumerate() {
                for (_, step) in op.data.iter().filter(|(i, _)| *i == at) {
                    self.run_step(s, entry, step, &mut progress.clocks).await?;
                }
                if let Some(rebuild) = op.rebuilds.iter().find(|r| r.first == at) {
                    dependents = Dependents::of(Erased::new(&s.conn), &rebuild.table).await?;
                    statements += dependents.drops().len() + dependents.creates().len();
                    for sql in dependents.drops() {
                        s.execute(sql).await?;
                    }
                }
                for (_, index) in op.made_indexes.iter().filter(|(i, _)| *i == at) {
                    Self::refuse_expressions_as_columns(s, index).await?;
                }
                if let Some(sql) = Self::with_live_names(s, op, at, sql).await? {
                    s.execute(sql.as_ref()).await?;
                }
                if op.rebuilds.iter().any(|r| r.end == at + 1) {
                    for sql in dependents.creates() {
                        s.execute(sql).await?;
                    }
                }
            }
            for (_, step) in op.data.iter().filter(|(i, _)| *i >= op.statements.len()) {
                self.run_step(s, entry, step, &mut progress.clocks).await?;
            }
            let elapsed = started.elapsed();
            progress.done += 1;
            if dirty {
                s.set_progress(entry.version, progress.done, true).await?;
            }
            self.emit(&Event::OperationFinished {
                version: entry.version,
                index,
                statements: count(statements),
                elapsed,
            });
        }
        Ok(())
    }

    async fn run_transactional(
        &self,
        s: &Session,
        entry: &Entry,
        direction: Direction,
        plan: &mut Plan,
    ) -> Result<Ran> {
        s.begin().await?;
        let body = async {
            // A runner that waited for the lock finds the work done, or a database that is not the planned one.
            let recorded = s.recorded(entry.version).await?;
            if recorded != (direction == Direction::Down) {
                return Ok(Ran::Already);
            }
            if s.moved(plan.seen.as_ref()).await? {
                return Ok(Ran::Moved);
            }
            self.emit_started(entry, direction);
            let progress = self.run_plan(s, entry, plan, false).await?;
            match direction {
                Direction::Up => {
                    s.insert_row(entry, self.db.now().naive_utc(), false)
                        .await?;
                    if plan.kept {
                        s.set_outcomes(entry.version, &progress.outcomes).await?;
                    }
                }
                Direction::Down => s.delete_row(entry.version).await?,
            }
            if progress.rebuilt {
                s.foreign_key_check().await?;
            }
            Ok(Ran::Done)
        };
        match body.await {
            Ok(done) => {
                s.commit().await?;
                Ok(done)
            }
            Err(e) => {
                s.rollback().await;
                Err(e)
            }
        }
    }

    async fn run_dirty(
        &self,
        s: &Session,
        entry: &Entry,
        direction: Direction,
        plan: &mut Plan,
        stopped: &AtomicBool,
    ) -> Result<Ran> {
        // PostgreSQL's advisory lock keeps every other run away.
        let claim = plan.seen.is_some();
        if claim {
            s.begin().await?;
        }
        let claimed = self.record_half_way(s, entry, direction, plan).await;
        if claim {
            if matches!(claimed, Ok(Ran::Done)) {
                s.commit().await?;
            } else {
                s.rollback().await;
            }
        }
        let claimed = claimed?;
        if !matches!(claimed, Ran::Done) {
            return Ok(claimed);
        }
        self.emit_started(entry, direction);
        stopped.store(true, Ordering::Relaxed);
        let progress = self.run_plan(s, entry, plan, true).await?;
        if progress.rebuilt {
            s.foreign_key_check().await?;
        }
        match direction {
            Direction::Up => {
                s.set_progress(entry.version, progress.done, false).await?;
            }
            Direction::Down => s.delete_row(entry.version).await?,
        }
        stopped.store(false, Ordering::Relaxed);
        Ok(Ran::Done)
    }

    /// Record that `entry` has begun, unless another run was first.
    async fn record_half_way(
        &self,
        s: &Session,
        entry: &Entry,
        direction: Direction,
        plan: &Plan,
    ) -> Result<Ran> {
        if s.recorded(entry.version).await? != (direction == Direction::Down) {
            return Ok(Ran::Already);
        }
        if s.moved(plan.seen.as_ref()).await? {
            return Ok(Ran::Moved);
        }
        match direction {
            Direction::Up => s.insert_row(entry, self.db.now().naive_utc(), true).await?,
            Direction::Down => s.set_progress(entry.version, 0, true).await?,
        }
        Ok(Ran::Done)
    }

    /// The PostgreSQL schemas that the migrations applied here made and did not drop since. One
    /// that was there before (`create_schema_if_not_exists`) is not among them.
    async fn created_schemas(&self, s: &Session) -> Result<Vec<String>> {
        if s.dialect != Dialect::Postgres {
            return Ok(Vec::new());
        }
        // A reset also has to work on a ledger that can't be read.
        let rows = s.rows_if_any().await.unwrap_or_default();
        let entries = self.entries()?;
        let mut applied: Vec<_> = rows.iter().collect();
        applied.sort_by_key(|(version, row)| (row.applied_at, **version));
        let mut schemas = Vec::new();
        for (version, row) in applied {
            let Some(entry) = entries.iter().find(|e| e.version == *version) else {
                continue;
            };
            let record = row.conditional.as_deref();
            let mut outcomes = parsed(record.unwrap_or_default());
            // The body is told what it was told when it ran. One that can't be read fails in `up`.
            let probe = Probe::discovering(&entry.names).with_record(record, true);
            let ops = entry.record_with(Direction::Up, probe).unwrap_or_default();
            let here = ops
                .into_iter()
                .filter(|op| op.only.is_none() || op.only == Some(s.dialect))
                // One that stopped half way made what it got to.
                .take(if row.dirty {
                    row.completed_operations as usize
                } else {
                    usize::MAX
                });
            for step in here.flat_map(|op| op.steps) {
                match step {
                    DdlOp::CreateSchema {
                        name,
                        if_not_exists,
                        ..
                    } => {
                        let made = !if_not_exists
                            || outcomes
                                .get_mut(&format!("schema {name}"))
                                .and_then(std::collections::VecDeque::pop_front)
                                .unwrap_or(false);
                        if made && !schemas.contains(&name) {
                            schemas.push(name);
                        }
                    }
                    DdlOp::DropSchema { name, .. } => schemas.retain(|s| *s != name),
                    DdlOp::RenameSchema { from, to } => {
                        for name in schemas.iter_mut().filter(|s| **s == from) {
                            name.clone_from(&to);
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(schemas)
    }

    /// Drop what the current schema holds, and `schemas` with all they hold.
    async fn drop_everything(&self, s: &Session, schemas: Vec<String>) -> Result<()> {
        let sqlite = s.dialect == Dialect::Sqlite;
        let mut statements = if sqlite {
            Self::drops(s, SQLITE_DROPS, "").await?
        } else {
            Self::drops(s, POSTGRES_DROPS, " CASCADE").await?
        };
        for name in schemas {
            statements.push(format!("DROP SCHEMA IF EXISTS {} CASCADE", quote(&name)));
        }
        if sqlite {
            s.foreign_keys_off().await?;
        }
        s.begin().await?;
        let dropped = Self::run_drops(s, statements).await;
        if sqlite {
            s.foreign_keys(true).await?;
        }
        dropped?;
        s.execute(ledger_ddl(&self.ledger, s.dialect)).await?;
        Ok(())
    }

    /// `DROP <kind> IF EXISTS <name><suffix>` for each non-`NULL` quoted name each
    /// `(kind, query)` lists in its first column.
    async fn drops(s: &Session, queries: &[(&str, &str)], suffix: &str) -> Result<Vec<String>> {
        let mut statements = Vec::new();
        for (kind, sql) in queries {
            for row in s.fetch(*sql, Vec::new()).await? {
                if let Some(name) = row.get_string(0)? {
                    statements.push(format!("DROP {kind} IF EXISTS {name}{suffix}"));
                }
            }
        }
        Ok(statements)
    }

    /// Run the drops in the open transaction: committed when all succeed, else rolled back.
    async fn run_drops(s: &Session, statements: Vec<String>) -> Result<()> {
        let mut dropped = Ok(());
        for sql in statements {
            if let Err(e) = s.execute(sql).await {
                dropped = Err(e);
                break;
            }
        }
        match dropped {
            Ok(()) => s.commit().await,
            Err(e) => {
                s.rollback().await;
                Err(e)
            }
        }
    }
}
