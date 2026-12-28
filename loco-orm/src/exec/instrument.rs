//! Statement instrumentation: every statement an executor sends is
//! reported to the hooks registered on its `Db`, with its binds, timing and outcome.

use std::panic::Location;
use std::sync::{Arc, LazyLock, RwLock};
use std::time::{Duration, Instant};

use crate::ast::{AssociationUse, SqlText, Statement};
use crate::error::{Dialect, Error, Result};
use crate::query::listed::{Key as ListKey, Positions};
use crate::types::Value;

const fn dialect_name(dialect: Dialect) -> &'static str {
    match dialect {
        Dialect::Postgres => "postgresql",
        _ => "sqlite",
    }
}

type Hook = Arc<dyn Fn(&StatementEvent<'_>) + Send + Sync>;
/// A subscriber whose error comes back to the caller of the statement (a Rails subscriber that raises).
type FallibleHook = Arc<dyn Fn(&StatementEvent<'_>) -> Result<()> + Send + Sync>;

type Wants = Arc<dyn Fn() -> bool + Send + Sync>;
type TxHook = Arc<dyn Fn(&TransactionEvent) + Send + Sync>;
type DepHook = Arc<dyn Fn(&AssociationUse, &str) + Send + Sync>;
type InstHook = Arc<dyn Fn(&InstantiationEvent<'_>) + Send + Sync>;
type StrictHook = Arc<dyn Fn(&StrictLoadingEvent<'_>) + Send + Sync>;
type CallbackErrorHook = Arc<dyn Fn(&crate::error::Error) + Send + Sync>;
type CarrierHook = Arc<dyn Fn() -> super::carry::Carrier + Send + Sync>;

/// What happens when a `deprecated` association is used (Rails
/// `ActiveRecord.deprecated_associations_options[:mode]`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeprecationMode {
    /// Hand the message to the hooks of `Db::on_deprecated_association`, or print it
    /// to standard error when there are none.
    #[default]
    Warn,
    /// The statement or load that uses the association fails with
    /// `Error::DeprecatedAssociation`.
    Raise,
    /// Hand the typed use to the hooks of `Db::on_deprecated_association` only.
    Notify,
}

/// `deprecated_associations_options`: the mode, and whether a warning lists the callers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeprecatedAssociations {
    /// What a use does.
    pub mode: DeprecationMode,
    /// Rails' `backtrace` flag: in `Warn` mode the message goes on with the functions of the app that led
    /// to the use, one per line, innermost first; a build without line tables has the names of the outer ones only. A hook of `Notify` mode runs in the call and can capture its own.
    pub backtrace: bool,
}

impl DeprecatedAssociations {
    /// The default (`Warn`, no backtrace) with `mode`.
    #[must_use]
    pub fn mode(mode: DeprecationMode) -> Self {
        Self {
            mode,
            ..Self::default()
        }
    }

    /// Set the backtrace flag.
    #[must_use]
    pub const fn backtrace(mut self, on: bool) -> Self {
        self.backtrace = on;
        self
    }
}

/// One column of `schema_cache.columns_hash`, as [`Db::columns_hash`](crate::exec::Db::columns_hash)
/// returns it and a schema cache dump keeps it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CachedColumn {
    /// The column's name as the table spells it (the key of `schema_cache.columns_hash`).
    pub name: String,
    /// The declared type text (`INTEGER`, `character varying(255)`).
    pub sql_type: String,
    /// Whether the column accepts NULL.
    pub null: bool,
    /// The default's text; `None` for no default.
    pub default: Option<String>,
    /// Whether the column is part of the primary key.
    pub primary_key: bool,
    /// The type symbol of the declared type (`string` for `varchar`; Rails keeps `cast_type`): `None` in a column of
    /// a dump written without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cast_type: Option<String>,
}

/// Which transaction event a `DynamicCallbacks` entry runs after.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallbackPhase {
    /// `set_callback(:commit, :after, ..)`.
    AfterCommit,
    /// `set_callback(:rollback, :after, ..)`.
    AfterRollback,
}

/// One named callback of the runtime registry.
#[derive(Clone)]
struct DynamicEntry {
    model: std::any::TypeId,
    phase: CallbackPhase,
    name: String,
    on: Option<crate::error::Op>,
    active: bool,
    run: Arc<dyn Fn(&dyn std::any::Any, crate::error::Op) + Send + Sync>,
}

/// A callback an entry of the registry resolved for one write: its `on:` filter and the closure.
pub type DynamicRun = (
    Option<crate::error::Op>,
    Arc<dyn Fn(&dyn std::any::Any, crate::error::Op) + Send + Sync>,
);

/// Rails' mutable callback chains (`set_callback`, `skip_callback`) for the commit and rollback events, per
/// pool and layered over the static [`Callbacks`](crate::Callbacks). Empty until a callback is set, and then a
/// write asks it once, not once per callback (`any`).
#[derive(Default)]
pub struct DynamicCallbacks {
    any: std::sync::atomic::AtomicBool,
    entries: std::sync::Mutex<Vec<DynamicEntry>>,
}

impl DynamicCallbacks {
    fn entries(&self) -> std::sync::MutexGuard<'_, Vec<DynamicEntry>> {
        self.entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(crate) fn any(&self) -> bool {
        self.any.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// `set_callback(.., name, on: ..)`: add the callback last in the chain, or turn a skipped one of that name
    /// back on (a repeated name replaces the earlier entry, as Rails does).
    pub(crate) fn set(
        &self,
        model: std::any::TypeId,
        phase: CallbackPhase,
        name: &str,
        on: Option<crate::error::Op>,
        run: Arc<dyn Fn(&dyn std::any::Any, crate::error::Op) + Send + Sync>,
    ) {
        {
            let mut entries = self.entries();
            entries.retain(|e| !(e.model == model && e.phase == phase && e.name == name));
            entries.push(DynamicEntry {
                model,
                phase,
                name: name.to_owned(),
                on,
                active: true,
                run,
            });
        }
        self.any.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// `skip_callback(.., name)`: the callback stays in the chain but does not run.
    pub(crate) fn skip(&self, model: std::any::TypeId, phase: CallbackPhase, name: &str) {
        for e in self.entries().iter_mut() {
            if e.model == model && e.phase == phase && e.name == name {
                e.active = false;
            }
        }
    }

    /// `reset_callbacks`: forget every entry.
    pub(crate) fn clear(&self) {
        self.entries().clear();
        self.any.store(false, std::sync::atomic::Ordering::Relaxed);
    }

    /// The active callbacks of one model and phase, in the order they will run.
    pub(crate) fn resolve(
        &self,
        model: std::any::TypeId,
        phase: CallbackPhase,
        in_order: bool,
    ) -> Vec<DynamicRun> {
        let mut out: Vec<DynamicRun> = self
            .entries()
            .iter()
            .filter(|e| e.model == model && e.phase == phase && e.active)
            .map(|e| (e.on, e.run.clone()))
            .collect();
        if !in_order {
            out.reverse();
        }
        out
    }
}

/// A subscriber of statements.
#[derive(Clone)]
struct Listener {
    hook: Hook,
    /// Asked before a statement, whether the hook wants its details; without it, always.
    wants: Option<Wants>,
}

/// The hooks of one `Db`, shared by every executor it hands out.
#[derive(Default)]
pub struct Hooks {
    /// The pool these hooks belong to ([`Db::pool_id`](crate::Db::pool_id)), named on every event.
    pool: std::sync::atomic::AtomicU64,
    /// The executor scopes open per task ([`Db::with_executor`](crate::Db::with_executor)): `true` while the scope runs.
    sessions: std::sync::Mutex<std::collections::HashMap<u64, Arc<std::sync::atomic::AtomicBool>>>,
    /// The transactions each task opened on this pool, with their state (`0` is open) and whether they are joinable.
    task_txns: std::sync::Mutex<
        std::collections::HashMap<u64, Vec<(Arc<std::sync::atomic::AtomicU8>, bool)>>,
    >,
    /// The query caches over this pool: a write through one empties them all.
    pub caches: crate::exec::cache::CacheGroup,
    /// Runtime-set callbacks (`set_callback` / `skip_callback`).
    pub dynamic: DynamicCallbacks,
    /// Shared, so that a statement takes the hooks it calls along without copying the list.
    list: RwLock<Arc<Vec<Listener>>>,
    fallible: RwLock<Arc<Vec<FallibleHook>>>,
    /// Whether `list` or `fallible` holds a subscriber: read on every statement, so it is kept beside them
    /// instead of taking both locks (the fast path when nothing listens).
    listening: std::sync::atomic::AtomicBool,
    /// Hooks that also see query-cache answers (`cached() == true`); a subset of `list`'s
    /// callbacks registered through `add_with_cached`, so plain hooks never count them.
    cached_list: RwLock<Vec<Hook>>,
    tx_list: RwLock<Vec<TxHook>>,
    dep_list: RwLock<Vec<DepHook>>,
    inst_list: RwLock<Vec<InstHook>>,
    /// Whether `inst_list` has one: asked by every read.
    counting: std::sync::atomic::AtomicBool,
    /// `ActiveRecord.action_on_strict_loading_violation = :log`: a lazy read on a strict row
    /// runs and is reported to `strict_list` instead of failing.
    strict_log: std::sync::atomic::AtomicBool,
    strict_list: RwLock<Vec<StrictHook>>,
    /// Who hears the errors of transaction callbacks no caller gets.
    callback_errors: RwLock<Vec<CallbackErrorHook>>,
    /// Takes the framework's task-locals along to callbacks that run on a task of their own.
    carrier: RwLock<Option<CarrierHook>>,
    dep_config: RwLock<DeprecatedAssociations>,
    /// `ActiveRecord.error_on_ignored_order`: a batch walk over an ordered query fails.
    error_on_ignored_order: std::sync::atomic::AtomicBool,
    /// `ActiveRecord.run_after_transaction_callbacks_in_order_defined` is true unless this is set
    /// (stored inverted so the `Default` is the new-app value).
    commit_reverse: std::sync::atomic::AtomicBool,
    /// `ActiveRecord.run_commit_callbacks_on_first_saved_instances_in_transaction`.
    commit_first: std::sync::atomic::AtomicBool,
    /// Upsert conflict targets already checked against the table's unique indexes:
    /// a target is read once per pool, and only a target that passed is kept.
    verified_targets: std::sync::Mutex<std::collections::HashSet<String>>,
    /// Rails' `schema_cache.indexes`: a table's indexes, read once per pool.
    /// The pool's query-log configuration.
    query_logs: RwLock<Option<Arc<crate::query_logs::Active>>>,
    /// Whether `query_logs` holds a configuration: read first, so a pool without one never
    /// touches the lock on a statement.
    query_logs_on: std::sync::atomic::AtomicBool,
    /// The column lists of a table's unique, non-partial, non-expression indexes.
    index_cache: std::sync::Mutex<std::collections::HashMap<String, Arc<Vec<Vec<String>>>>>,
    /// Rails' `schema_cache.columns_hash` reduced to what `unsaved` reads: each column's
    /// literal default text, per table.
    default_cache: std::sync::Mutex<std::collections::HashMap<String, ColumnTexts>>,
    /// Rails' `schema_cache.columns_hash`: a table's columns as the pool last read them, kept
    /// until `reset_column_information`, a `create_table` / `drop_table` / `rename_table`, or
    /// `clear_schema_cache` (an `add_column` does not clear it, as in Rails).
    column_cache: std::sync::Mutex<std::collections::HashMap<String, Arc<Vec<CachedColumn>>>>,
    /// The file the schema cache starts from.
    pub schema_file: SchemaFile,
    /// The names of the migrator's tables.
    pub(crate) own_tables: crate::migrate::OwnTables,
    /// Where each column of a model stands in its table (`query/listed.rs`).
    column_positions: std::sync::RwLock<std::collections::HashMap<ListKey, Positions>>,
    /// The pool's signing verifiers.
    verifiers: RwLock<Arc<super::MessageVerifiers>>,
    /// The statements the pool has sent, least recently used first (Rails' adapter
    /// `@statements`); bounded by `statement_cache_capacity`.
    prepared: std::sync::RwLock<Vec<String>>,
    prepared_capacity: Capacity,
    /// The pool's dialect, to write values into a statement when it is not prepared.
    dialect: std::sync::OnceLock<super::Dialect>,
    /// `default_timezone(Local)`.
    local: std::sync::atomic::AtomicBool,
}

/// The file the pool's schema cache is loaded from (`ConnectOptions::schema_cache_path`): once, when a
/// table's schema is first looked for and not held.
#[derive(Default)]
pub struct SchemaFile {
    path: std::sync::Mutex<Option<std::path::PathBuf>>,
    /// `check_schema_cache_dump_version(false)`.
    unchecked: std::sync::atomic::AtomicBool,
    /// Whether the cache was read, or cleared: the file is not looked at again.
    loaded: std::sync::atomic::AtomicBool,
    /// Tables whose schema changed before the file was read.
    forgotten: std::sync::Mutex<Vec<String>>,
}

impl SchemaFile {
    pub fn set(&self, path: Option<std::path::PathBuf>, checked: bool) {
        *self.path() = path;
        self.unchecked
            .store(!checked, std::sync::atomic::Ordering::Relaxed);
    }

    /// Another file from here on, not read yet.
    fn replace(&self, path: std::path::PathBuf) {
        *self.path() = Some(path);
        self.forgotten().clear();
        self.loaded
            .store(false, std::sync::atomic::Ordering::SeqCst);
    }

    fn path(&self) -> std::sync::MutexGuard<'_, Option<std::path::PathBuf>> {
        self.path
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn checked(&self) -> bool {
        !self.unchecked.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn loaded(&self) -> bool {
        self.loaded.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// The file, for the one caller that is to load it.
    pub fn take(&self) -> Option<std::path::PathBuf> {
        if self.loaded.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return None;
        }
        self.path().clone()
    }

    /// The schema of `table` is not what the file says.
    fn forget(&self, table: &str) {
        if !self.loaded() && self.path().is_some() {
            self.forgotten().push(table.to_owned());
        }
    }

    pub fn forgotten(&self) -> std::sync::MutexGuard<'_, Vec<String>> {
        self.forgotten
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// A dump of the pool's schema cache ([`Db::dump_schema_cache`](crate::exec::Db::dump_schema_cache)).
#[derive(serde::Deserialize)]
pub struct SchemaDump {
    /// The schema version of the database it was read from.
    #[serde(default)]
    pub version: Option<i64>,
    indexes: std::collections::BTreeMap<String, Vec<Vec<String>>>,
    defaults: std::collections::BTreeMap<String, Vec<(String, String)>>,
    #[serde(default)]
    columns: std::collections::BTreeMap<String, Vec<CachedColumn>>,
    #[serde(default)]
    verified_targets: Vec<String>,
}

impl SchemaDump {
    pub fn read(text: &str) -> Result<Self> {
        serde_json::from_str(text).map_err(|e| Error::Configuration(format!("schema cache: {e}")))
    }
}

/// The registry's bound: sqlx's default statement cache size until `Db` sets the pool's.
struct Capacity(std::sync::atomic::AtomicUsize);

impl Default for Capacity {
    fn default() -> Self {
        Self(std::sync::atomic::AtomicUsize::new(100))
    }
}

impl Hooks {
    pub(crate) fn new(own_tables: crate::migrate::OwnTables) -> Self {
        Self {
            own_tables,
            ..Self::default()
        }
    }

    fn task() -> u64 {
        tokio::task::try_id().map_or(0, |id| id.to_string().parse().unwrap_or(0))
    }

    /// Begin this task's executor scope; `None` when it already has one (a nested wrap only runs its block).
    pub(crate) fn open_session(&self) -> Option<Arc<std::sync::atomic::AtomicBool>> {
        let task = Self::task();
        let flag = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let mut sessions = self
            .sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if sessions.contains_key(&task) {
            return None;
        }
        sessions.insert(task, Arc::clone(&flag));
        drop(sessions);
        Some(flag)
    }

    /// The scope this task is inside, if any.
    pub(crate) fn current_session(&self) -> Option<Arc<std::sync::atomic::AtomicBool>> {
        self.sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&Self::task())
            .cloned()
    }

    /// End this task's scope: queries started in it are cancelled.
    pub(crate) fn close_session(&self, flag: &std::sync::atomic::AtomicBool) {
        flag.store(false, std::sync::atomic::Ordering::Relaxed);
        self.sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&Self::task());
    }

    /// Remember a transaction this task began on the pool.
    pub(crate) fn note_transaction(&self, state: Arc<std::sync::atomic::AtomicU8>, joinable: bool) {
        self.task_txns
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entry(Self::task())
            .or_default()
            .push((state, joinable));
    }

    /// Whether this task has a transaction open on the pool that is joinable (Rails: the lease is kept then).
    pub(crate) fn task_open_joinable_txn(&self) -> bool {
        let mut txns = self
            .task_txns
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let task = Self::task();
        let Some(list) = txns.get_mut(&task) else {
            return false;
        };
        list.retain(|(state, _)| state.load(std::sync::atomic::Ordering::Relaxed) == 0);
        let open = list.iter().any(|(_, joinable)| *joinable);
        if list.is_empty() {
            txns.remove(&task);
        }
        open
    }

    pub(crate) fn set_pool(&self, id: u64) {
        self.pool.store(id, std::sync::atomic::Ordering::Relaxed);
    }

    pub(crate) fn pool(&self) -> u64 {
        self.pool.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn set_verifiers(&self, verifiers: super::MessageVerifiers) {
        let verifiers = Arc::new(verifiers);
        match self.verifiers.write() {
            Ok(mut slot) => *slot = verifiers,
            Err(poisoned) => *poisoned.into_inner() = verifiers,
        }
    }

    pub fn verifiers(&self) -> Arc<super::MessageVerifiers> {
        match self.verifiers.read() {
            Ok(slot) => slot.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    /// Whether `after_commit` / `after_rollback` callbacks of one event run in the order they were
    /// written (Rails `run_after_transaction_callbacks_in_order_defined`).
    pub fn commit_in_order(&self) -> bool {
        !self
            .commit_reverse
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn set_commit_in_order(&self, on: bool) {
        self.commit_reverse
            .store(!on, std::sync::atomic::Ordering::Relaxed);
    }

    /// Whether a row saved several times in a transaction runs the first instance's commit callbacks.
    pub fn commit_first(&self) -> bool {
        self.commit_first.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn set_commit_first(&self, on: bool) {
        self.commit_first
            .store(on, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn error_on_ignored_order(&self) -> bool {
        self.error_on_ignored_order
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn set_error_on_ignored_order(&self, on: bool) {
        self.error_on_ignored_order
            .store(on, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn target_verified(&self, key: &str) -> bool {
        match self.verified_targets.lock() {
            Ok(set) => set.contains(key),
            Err(poisoned) => poisoned.into_inner().contains(key),
        }
    }

    pub fn verify_target(&self, key: String) {
        match self.verified_targets.lock() {
            Ok(mut set) => set.insert(key),
            Err(poisoned) => poisoned.into_inner().insert(key),
        };
    }

    pub fn cached_indexes(&self, table: &str) -> Option<Arc<Vec<Vec<String>>>> {
        match self.index_cache.lock() {
            Ok(map) => map.get(table).cloned(),
            Err(poisoned) => poisoned.into_inner().get(table).cloned(),
        }
    }

    pub fn cached_defaults(&self, table: &str) -> Option<Arc<Vec<(String, String)>>> {
        match self.default_cache.lock() {
            Ok(map) => map.get(table).cloned(),
            Err(poisoned) => poisoned.into_inner().get(table).cloned(),
        }
    }

    pub fn store_defaults(&self, table: &str, defaults: Arc<Vec<(String, String)>>) {
        match self.default_cache.lock() {
            Ok(mut map) => map.insert(table.to_owned(), defaults),
            Err(poisoned) => poisoned.into_inner().insert(table.to_owned(), defaults),
        };
    }

    pub(crate) fn column_positions(&self, list: ListKey) -> Option<Positions> {
        self.column_positions
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&list)
            .cloned()
    }

    pub(crate) fn keep_column_positions(&self, list: ListKey, positions: Positions) {
        self.column_positions
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(list, positions);
    }

    pub fn cached_columns(&self, table: &str) -> Option<Arc<Vec<CachedColumn>>> {
        self.column_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(table)
            .cloned()
    }

    pub fn store_columns(&self, table: &str, columns: Arc<Vec<CachedColumn>>) {
        self.column_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(table.to_owned(), columns);
    }

    /// Rails `schema_cache.clear_data_source_cache!(table)`: what the pool read of one table.
    pub fn forget_table(&self, table: &str) {
        self.schema_file.forget(table);
        self.column_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(table);
        self.column_positions
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|(_, listed), _| *listed != table);
        self.default_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(table);
        self.index_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(table);
    }

    pub fn store_indexes(&self, table: &str, indexes: Arc<Vec<Vec<String>>>) {
        match self.index_cache.lock() {
            Ok(mut map) => map.insert(table.to_owned(), indexes),
            Err(poisoned) => poisoned.into_inner().insert(table.to_owned(), indexes),
        };
    }

    pub fn set_query_logs(&self, logs: Option<crate::query_logs::QueryLogs>) {
        let active = logs.map(|l| Arc::new(crate::query_logs::Active::new(l)));
        let on = active.is_some();
        match self.query_logs.write() {
            Ok(mut slot) => *slot = active,
            Err(poisoned) => *poisoned.into_inner() = active,
        }
        self.query_logs_on
            .store(on, std::sync::atomic::Ordering::Release);
    }

    /// Whether statements carry the query-log comment.
    pub(crate) fn query_logs_on(&self) -> bool {
        self.query_logs_on
            .load(std::sync::atomic::Ordering::Acquire)
    }

    /// The most statements the registry keeps (the driver's cache capacity).
    pub fn set_prepared_capacity(&self, n: usize) {
        self.prepared_capacity
            .0
            .store(n, std::sync::atomic::Ordering::Relaxed);
    }

    /// Whether the pool prepares and caches statements (a capacity above zero).
    pub fn prepares_statements(&self) -> bool {
        self.prepared_capacity
            .0
            .load(std::sync::atomic::Ordering::Relaxed)
            > 0
            && !crate::unprepared::active()
    }

    /// Note that `sql` is being sent: it becomes the most recently used entry.
    pub fn note_prepared(&self, sql: &str) {
        let cap = self
            .prepared_capacity
            .0
            .load(std::sync::atomic::Ordering::Relaxed);
        // A pool with no statement cache (`statement_cache_capacity(0)`) remembers nothing.
        if cap == 0 {
            return;
        }
        // The same statement again and again (a hot loop, or many tasks on one query) changes nothing: it is
        // already the most recently used, so no entry moves and nothing is allocated. Readers share the lock,
        // so threads sending the same statement do not queue behind each other.
        if self
            .prepared
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .last()
            .is_some_and(|last| last == sql)
        {
            return;
        }
        let mut list = self
            .prepared
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if list.last().is_some_and(|last| last == sql) {
            return;
        }
        // A statement seen before moves to the end as the string it already is; a new one is copied once.
        let entry = match list.iter().rposition(|s| s == sql) {
            Some(at) => list.remove(at),
            None => sql.to_owned(),
        };
        list.push(entry);
        let excess = list.len().saturating_sub(cap);
        list.drain(..excess);
        drop(list);
    }

    /// The registry, least recently used first.
    pub fn prepared(&self) -> Vec<String> {
        match self.prepared.read() {
            Ok(list) => list.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    pub fn clear_prepared(&self) {
        match self.prepared.write() {
            Ok(mut list) => list.clear(),
            Err(poisoned) => poisoned.into_inner().clear(),
        }
    }

    /// Write the query-log comment on `statement` (nothing when none is configured).
    pub(crate) fn tag(
        &self,
        statement: &mut Statement,
        context: Option<&crate::query_logs::ContextSlot>,
    ) {
        // `default_timezone :local`: the statement says so, and a timestamp is local wall time in
        // the text SQLite stores and in a literal written into the SQL.
        let local = self.local();
        statement.local = local;
        let dialect = self.dialect.get().copied();
        if local
            && (dialect == Some(super::Dialect::Sqlite)
                || (!self.prepares_statements() && !statement.binds.is_empty()))
        {
            for bind in &mut statement.binds {
                if let crate::types::Bind::Timestamp(v) = bind {
                    *bind = crate::types::Bind::NaiveDateTime(
                        v.with_timezone(&chrono::Local).naive_local(),
                    );
                }
            }
        }
        // `prepared_statements: false`: Rails writes the values into the SQL.
        if !self.prepares_statements()
            && !statement.binds.is_empty()
            && let Some(dialect) = self.dialect.get().copied()
            && let Ok(inline) =
                crate::render::inline_binds(statement.sql.as_str(), &statement.binds, dialect)
        {
            statement.sql = inline.into();
            statement.binds.clear();
        }
        // After the values, so that what the comment holds is never read for a place of one.
        // Borrowed, not cloned: the common case is no query-log configuration at all, and then
        // the flag alone answers.
        if self
            .query_logs_on
            .load(std::sync::atomic::Ordering::Acquire)
            && let Some(active) = self
                .query_logs
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .as_ref()
        {
            active.tag(statement, context);
        }
        if crate::driver::is_cached_read(statement.sql.as_str())
            && (statement.binds.len() < 2 || !has_in_list_of_binds(statement.sql.as_str()))
        {
            self.note_prepared(statement.sql.as_str());
        }
    }

    pub fn set_dialect(&self, dialect: super::Dialect) {
        let _ = self.dialect.set(dialect);
    }

    pub fn set_local(&self, local: bool) {
        self.local
            .store(local, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn local(&self) -> bool {
        self.local.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Rails `schema_cache.dump_to`: what the pool has read of the schema, as JSON text (the
    /// unique indexes and column defaults per table), marked with the schema `version`.
    pub fn dump_schema_cache(&self, version: i64) -> String {
        let indexes: std::collections::BTreeMap<String, Vec<Vec<String>>> = {
            let map = self
                .index_cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            map.iter()
                .map(|(t, v)| (t.clone(), v.as_ref().clone()))
                .collect()
        };
        let defaults: std::collections::BTreeMap<String, Vec<(String, String)>> = {
            let map = self
                .default_cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            map.iter()
                .map(|(t, v)| (t.clone(), v.as_ref().clone()))
                .collect()
        };
        let columns: std::collections::BTreeMap<String, Vec<CachedColumn>> = {
            let map = self
                .column_cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            map.iter()
                .map(|(t, v)| (t.clone(), v.as_ref().clone()))
                .collect()
        };
        let targets: std::collections::BTreeSet<String> = self
            .verified_targets
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .cloned()
            .collect();
        serde_json::json!({"version": version, "indexes": indexes, "defaults": defaults, "columns": columns, "verified_targets": targets})
            .to_string()
    }

    /// Rails `schema_cache` loaded from a dump: the tables in it are answered without reading
    /// the database.
    pub fn load_schema_cache(&self, dump: SchemaDump) {
        for (table, indexes) in dump.indexes {
            self.store_indexes(&table, Arc::new(indexes));
        }
        for (table, defaults) in dump.defaults {
            self.store_defaults(&table, Arc::new(defaults));
        }
        for (table, columns) in dump.columns {
            self.store_columns(&table, Arc::new(columns));
        }
        self.verified_targets
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .extend(dump.verified_targets);
    }

    /// Rails' `schema_cache.size`: how many tables the cache holds something for.
    pub fn schema_cache_size(&self) -> usize {
        let columns = self
            .column_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len();
        let indexes = self
            .index_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len();
        let defaults = self
            .default_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len();
        columns + indexes + defaults
    }

    /// Rails' `pool.schema_reflection = SchemaReflection.new(path)`.
    pub fn set_schema_cache_path(&self, path: std::path::PathBuf) {
        self.clear_schema_cache();
        self.schema_file.replace(path);
    }

    /// Rails' `schema_cache.clear!`: what the file holds is out of date too, so it is not read any more.
    pub fn clear_schema_cache(&self) {
        self.schema_file.take();
        self.verified_targets
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
        match self.default_cache.lock() {
            Ok(mut map) => map.clear(),
            Err(poisoned) => poisoned.into_inner().clear(),
        }
        match self.index_cache.lock() {
            Ok(mut map) => map.clear(),
            Err(poisoned) => poisoned.into_inner().clear(),
        }
        self.column_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
        self.column_positions
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }

    /// Take `hook` off again (a scoped subscription, Rails `Notifications.subscribed`).
    pub fn remove(&self, hook: &Hook) {
        let none_left = {
            let mut list = self
                .list
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            Arc::make_mut(&mut *list).retain(|listener| !Arc::ptr_eq(&listener.hook, hook));
            list.is_empty()
        };
        let any = !none_left
            || !self
                .fallible
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .is_empty();
        self.listening
            .store(any, std::sync::atomic::Ordering::Release);
    }

    pub fn add(&self, hook: Hook) {
        self.listen(Listener { hook, wants: None });
    }

    /// Register a hook that gets a statement's details only when `wants` says so.
    pub fn add_when(&self, wants: Wants, hook: Hook) {
        self.listen(Listener {
            hook,
            wants: Some(wants),
        });
    }

    fn listen(&self, listener: Listener) {
        super::erased::track_sources();
        Arc::make_mut(
            &mut *self
                .list
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
        .push(listener);
        self.listening
            .store(true, std::sync::atomic::Ordering::Release);
    }

    /// Register a subscriber whose `Err` is returned by the statement it saw (Rails does not
    /// translate an exception a `sql.active_record` subscriber raises).
    pub fn add_fallible(&self, hook: FallibleHook) {
        super::erased::track_sources();
        Arc::make_mut(
            &mut *self
                .fallible
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
        .push(hook);
        self.listening
            .store(true, std::sync::atomic::Ordering::Release);
    }

    /// Register `hook` for sent statements and for query-cache answers.
    pub fn add_with_cached(&self, hook: Hook) {
        match self.cached_list.write() {
            Ok(mut list) => list.push(hook.clone()),
            Err(poisoned) => poisoned.into_inner().push(hook.clone()),
        }
        self.add(hook);
    }

    pub fn add_transaction(&self, hook: TxHook) {
        match self.tx_list.write() {
            Ok(mut list) => list.push(hook),
            Err(poisoned) => poisoned.into_inner().push(hook),
        }
    }

    pub fn has_transaction_hooks(&self) -> bool {
        match self.tx_list.read() {
            Ok(list) => !list.is_empty(),
            Err(poisoned) => !poisoned.into_inner().is_empty(),
        }
    }

    pub fn set_strict_log(&self, log: bool) {
        self.strict_log
            .store(log, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn strict_log(&self) -> bool {
        self.strict_log.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn add_callback_error(&self, hook: CallbackErrorHook) {
        match self.callback_errors.write() {
            Ok(mut list) => list.push(hook),
            Err(poisoned) => poisoned.into_inner().push(hook),
        }
    }

    /// Report the error of a transaction callback; `false` when nobody listens.
    pub fn callback_failed(&self, error: &crate::error::Error) -> bool {
        let list = match self.callback_errors.read() {
            Ok(list) => list.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        for hook in &list {
            hook(error);
        }
        !list.is_empty()
    }

    pub fn set_carrier(&self, hook: CarrierHook) {
        match self.carrier.write() {
            Ok(mut slot) => *slot = Some(hook),
            Err(poisoned) => *poisoned.into_inner() = Some(hook),
        }
    }

    /// The framework's context here, to run a callback in.
    pub fn carrier(&self) -> Option<super::carry::Carrier> {
        let hook = match self.carrier.read() {
            Ok(slot) => slot.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        hook.map(|capture| capture())
    }

    pub fn add_strict(&self, hook: StrictHook) {
        match self.strict_list.write() {
            Ok(mut list) => list.push(hook),
            Err(poisoned) => poisoned.into_inner().push(hook),
        }
    }

    /// Report a lazy read on a strict row that ran because the action is `:log`.
    pub fn strict_violated(
        &self,
        owner: &'static str,
        association: &'static str,
        target: &'static str,
    ) {
        let event = StrictLoadingEvent {
            owner,
            association,
            target,
        };
        let list = match self.strict_list.read() {
            Ok(list) => list.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        for hook in list {
            hook(&event);
        }
    }

    pub fn add_instantiation(&self, hook: InstHook) {
        match self.inst_list.write() {
            Ok(mut list) => list.push(hook),
            Err(poisoned) => poisoned.into_inner().push(hook),
        }
        self.counting
            .store(true, std::sync::atomic::Ordering::Release);
    }

    /// Report that a result set was turned into `record_count` records of `model` (Rails
    /// `instantiation.active_record`). `record_count` is the rows read, so an eager load that
    /// joins reports every joined row.
    pub fn instantiated(&self, model: &'static str, record_count: usize) {
        // Rails publishes nothing for an empty result set.
        if record_count == 0 || !self.counting.load(std::sync::atomic::Ordering::Acquire) {
            return;
        }
        let hooks = match self.inst_list.read() {
            Ok(list) => list.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        if hooks.is_empty() {
            return;
        }
        let event = InstantiationEvent {
            model,
            record_count,
        };
        for hook in hooks {
            hook(&event);
        }
    }

    pub fn add_deprecation(&self, hook: DepHook) {
        match self.dep_list.write() {
            Ok(mut list) => list.push(hook),
            Err(poisoned) => poisoned.into_inner().push(hook),
        }
    }

    pub fn deprecation_config(&self) -> DeprecatedAssociations {
        match self.dep_config.read() {
            Ok(c) => *c,
            Err(poisoned) => *poisoned.into_inner(),
        }
    }

    pub fn set_deprecation_config(&self, config: DeprecatedAssociations) {
        match self.dep_config.write() {
            Ok(mut c) => *c = config,
            Err(poisoned) => *poisoned.into_inner() = config,
        }
    }

    /// Report the deprecated associations a statement or load used.
    pub fn report(&self, uses: &[AssociationUse]) -> Result<()> {
        if uses.is_empty() {
            return Ok(());
        }
        let DeprecatedAssociations { mode, backtrace } = self.deprecation_config();
        let location = super::erased::current_source();
        let hooks = match self.dep_list.read() {
            Ok(list) => list.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        for given in uses {
            let association = &AssociationUse {
                location: given.location.or(location),
                ..*given
            };
            let mut message = association.message();
            if backtrace && mode == DeprecationMode::Warn {
                for frame in crate::error::app_frames(association.location) {
                    message.push_str("\n\t");
                    message.push_str(&frame);
                }
            }
            match mode {
                DeprecationMode::Raise => return Err(Error::DeprecatedAssociation(*association)),
                DeprecationMode::Warn if hooks.is_empty() => {
                    tracing::warn!(target: "loco_orm::deprecation", "{message}");
                }
                DeprecationMode::Warn | DeprecationMode::Notify => {
                    for hook in &hooks {
                        hook(association, &message);
                    }
                }
            }
        }
        Ok(())
    }

    fn emit_transaction(&self, event: &TransactionEvent) {
        let hooks = match self.tx_list.read() {
            Ok(list) => list.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        for hook in hooks {
            hook(event);
        }
    }

    fn snapshot(&self) -> Arc<Vec<Listener>> {
        match self.list.read() {
            Ok(list) => list.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    fn snapshot_fallible(&self) -> Arc<Vec<FallibleHook>> {
        match self.fallible.read() {
            Ok(list) => list.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    /// Whether a hook wants the details of the statement about to be sent.
    fn wants_details(&self) -> bool {
        let wanted = |listener: &Listener| listener.wants.as_ref().is_none_or(|wants| wants());
        self.snapshot().iter().any(wanted) || !self.snapshot_fallible().is_empty()
    }

    fn active(&self) -> bool {
        self.listening.load(std::sync::atomic::Ordering::Acquire)
    }

    /// Start timing `statement`; `None` when nothing listens (the fast path) or a
    /// bind cannot be encoded (the driver refuses the statement before sending it).
    pub fn start(self: &Arc<Self>, statement: &Statement, dialect: Dialect) -> Option<Pending> {
        if !self.active() || statement.internal {
            return None;
        }
        let detailed = self.wants_details();
        let binds = if detailed {
            statement
                .binds
                .iter()
                .map(crate::types::Bind::to_value)
                .collect::<Option<Vec<_>>>()?
        } else if statement.binds.iter().all(crate::types::Bind::has_value) {
            Vec::new()
        } else {
            return None;
        };
        let span = tracing::info_span!(
            target: "loco_orm::span",
            "sql.orm",
            otel.kind = "client",
            db.system = dialect_name(dialect),
            db.statement = &*crate::driver::literals::loggable(&statement.sql, Some(dialect)),
        );
        let trace = (detailed || !span.is_disabled()).then(|| {
            // The span is there for a tracing subscriber too, the source only for a hook.
            let source = detailed.then(super::erased::current_source).flatten();
            Box::new(Trace { source, span })
        });
        Some(Pending {
            hooks: Arc::clone(self),
            sql: statement.sql.clone(),
            binds,
            dialect,
            started: Instant::now(),
            asynchronous: statement.asynchronous,
            detailed,
            lock_wait: None,
            label: statement.label,
            transaction: None,
            receiver: statement.receiver.clone(),
            trace,
        })
    }

    /// Report a read the query cache answered (Rails' `sql.active_record` with
    /// `cached: true`): same shape as a sent statement, no elapsed time, flagged cached.
    pub fn cache_hit(&self, statement: &Statement, rows: usize, dialect: Dialect) {
        let hooks = match self.cached_list.read() {
            Ok(list) => list.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        if hooks.is_empty() || statement.internal {
            return;
        }
        let Some(binds) = statement
            .binds
            .iter()
            .map(crate::types::Bind::to_value)
            .collect::<Option<Vec<_>>>()
        else {
            return;
        };
        let event = StatementEvent {
            sql: &statement.sql,
            binds: &binds,
            dialect,
            elapsed: Duration::ZERO,
            asynchronous: false,
            lock_wait: None,
            outcome: Outcome::Returned(u64::try_from(rows).unwrap_or(u64::MAX)),
            label: statement.label,
            cached: true,
            transaction: None,
            pool: self.pool(),
            source: super::erased::current_source(),
        };
        for hook in hooks {
            hook(&event);
        }
    }

    /// Start timing a transaction-control statement the driver sends itself
    /// (`BEGIN`, `COMMIT`, `ROLLBACK`).
    pub fn start_control(self: &Arc<Self>, sql: &str, dialect: Dialect) -> Option<Pending> {
        if !self.active() {
            return None;
        }
        let detailed = self.wants_details();
        Some(Pending {
            hooks: Arc::clone(self),
            sql: control_text(sql),
            binds: Vec::new(),
            dialect,
            started: Instant::now(),
            asynchronous: false,
            detailed,
            lock_wait: None,
            label: None,
            transaction: None,
            receiver: None,
            trace: (detailed.then(super::erased::current_source).flatten()).map(|at| {
                Box::new(Trace {
                    source: Some(at),
                    span: tracing::Span::none(),
                })
            }),
        })
    }
}

/// `sql`, a transaction-control statement, without a copy of the ones every transaction sends.
fn control_text(sql: &str) -> SqlText {
    static KEPT: LazyLock<[SqlText; 3]> =
        LazyLock::new(|| ["BEGIN", "COMMIT", "ROLLBACK"].map(SqlText::from));
    KEPT.iter()
        .find(|kept| kept.as_str() == sql)
        .map_or_else(|| sql.into(), SqlText::kept)
}

/// A statement in flight.
pub struct Pending {
    hooks: Arc<Hooks>,
    sql: SqlText,
    binds: Vec<Value>,
    dialect: Dialect,
    started: Instant,
    asynchronous: bool,
    detailed: bool,
    lock_wait: Option<Duration>,
    label: Option<&'static crate::ast::Label>,
    transaction: Option<u64>,
    receiver: Option<super::receive::Receiver>,
    /// Boxed, so a statement's future grows by one pointer whether or not anything listens.
    trace: Option<Box<Trace>>,
}

struct Trace {
    source: Option<&'static Location<'static>>,
    /// Open from the send to the last row, so an exporter sees the statement's duration.
    span: tracing::Span,
}

impl Pending {
    /// The transaction the statement runs in (see [`StatementEvent::transaction`]).
    #[must_use]
    pub const fn in_transaction(mut self, id: Option<u64>) -> Self {
        self.transaction = id;
        self
    }

    /// Whether a hook wants the statement's details, its wait for a connection among them.
    #[must_use]
    pub const fn is_detailed(&self) -> bool {
        self.detailed
    }

    /// How long the statement waited for a pooled connection before it was sent.
    #[must_use]
    pub const fn with_lock_wait(mut self, wait: Duration) -> Self {
        self.lock_wait = Some(wait);
        self
    }

    fn emit(&self, outcome: Outcome<'_>) -> Option<Error> {
        let event = StatementEvent {
            sql: &self.sql,
            binds: &self.binds,
            dialect: self.dialect,
            elapsed: self.started.elapsed(),
            asynchronous: self.asynchronous,
            lock_wait: self.lock_wait,
            transaction: self.transaction,
            outcome,
            label: self.label,
            cached: false,
            pool: self.hooks.pool(),
            source: self.trace.as_ref().and_then(|trace| trace.source),
        };
        let span = self
            .trace
            .as_ref()
            .map_or_else(tracing::Span::none, |trace| trace.span.clone());
        span.in_scope(|| {
            for listener in self.hooks.snapshot().iter() {
                (listener.hook)(&event);
            }
            self.hooks
                .snapshot_fallible()
                .iter()
                .find_map(|hook| hook(&event).err())
        })
    }

    pub fn fetched<T>(self, result: &Result<Vec<T>>) -> Option<Error> {
        self.emit(match result {
            Ok(rows) => {
                let taken = self
                    .receiver
                    .as_ref()
                    .map_or(0, super::receive::Receiver::taken);
                Outcome::Returned(u64::try_from(taken + rows.len()).unwrap_or(u64::MAX))
            }
            Err(error) => Outcome::Failed(error),
        })
    }

    /// A statement whose rows were handed over one at a time: how many, and what ended it.
    pub fn streamed(self, rows: u64, error: Option<&Error>) -> Option<Error> {
        self.emit(error.map_or(Outcome::Returned(rows), Outcome::Failed))
    }

    pub fn executed(self, result: &Result<u64>) -> Option<Error> {
        self.emit(match result {
            Ok(n) => Outcome::Affected(*n),
            Err(error) => Outcome::Failed(error),
        })
    }

    pub fn finished(self, result: &Result<()>) -> Option<Error> {
        self.emit(match result {
            Ok(()) => Outcome::Done,
            Err(error) => Outcome::Failed(error),
        })
    }
}

/// Report the outcome of `pending`, if any, and hand `result` back.
pub fn fetched<T>(pending: Option<Pending>, result: Result<Vec<T>>) -> Result<Vec<T>> {
    match pending.and_then(|p| p.fetched(&result)) {
        Some(error) if result.is_ok() => Err(error),
        _ => result,
    }
}

/// [`fetched`] for a read of at most one row.
pub fn fetched_first<T>(pending: Option<Pending>, result: Result<Option<T>>) -> Result<Option<T>> {
    let error = pending.and_then(|p| {
        p.emit(match &result {
            Ok(row) => Outcome::Returned(u64::from(row.is_some())),
            Err(error) => Outcome::Failed(error),
        })
    });
    match error {
        Some(error) if result.is_ok() => Err(error),
        _ => result,
    }
}

/// Report `pending`, if any, when `result`, a stream and how long it waited for its connection, ends.
pub fn streaming(
    pending: Option<Pending>,
    result: Result<(crate::driver::RowCursor, Duration)>,
) -> Result<crate::driver::RowCursor> {
    match result {
        Ok((rows, waited)) => Ok(rows.tell(pending.map(|p| p.with_lock_wait(waited)))),
        Err(error) => {
            if let Some(pending) = pending {
                pending.streamed(0, Some(&error));
            }
            Err(error)
        }
    }
}

/// Report the outcome of `pending`, if any, and hand `result` back.
pub fn executed(pending: Option<Pending>, result: Result<u64>) -> Result<u64> {
    match pending.and_then(|p| p.executed(&result)) {
        Some(error) if result.is_ok() => Err(error),
        _ => result,
    }
}

/// Report the outcome of `pending`, if any, and hand `result` back.
pub fn finished(pending: Option<Pending>, result: Result<()>) -> Result<()> {
    match pending.and_then(|p| p.finished(&result)) {
        Some(error) if result.is_ok() => Err(error),
        _ => result,
    }
}

/// Report a `BEGIN`, if traced, and hand the opened transaction back.
pub fn opened<T>(pending: Option<Pending>, result: Result<T>) -> Result<T> {
    let error = pending.and_then(|p| {
        p.emit(match &result {
            Ok(_) => Outcome::Done,
            Err(error) => Outcome::Failed(error),
        })
    });
    match error {
        Some(error) if result.is_ok() => Err(error),
        _ => result,
    }
}

#[derive(Clone, Copy, Debug)]
enum Outcome<'a> {
    Returned(u64),
    Affected(u64),
    /// Transaction control: no rows either way.
    Done,
    Failed(&'a Error),
}

/// One statement the ORM sent, reported to the hooks of [`Db::on_statement`]
/// after it finished.
///
/// [`Db::on_statement`]: crate::exec::Db::on_statement
pub struct StatementEvent<'a> {
    sql: &'a str,
    binds: &'a [Value],
    dialect: Dialect,
    elapsed: Duration,
    asynchronous: bool,
    lock_wait: Option<Duration>,
    transaction: Option<u64>,
    outcome: Outcome<'a>,
    label: Option<&'static crate::ast::Label>,
    cached: bool,
    pool: u64,
    source: Option<&'static Location<'static>>,
}

/// The kind of statement an event reports (Rails' `payload[:name]` suffix: `Load`, `Create`,
/// `Update`, `Destroy`), read from the statement's leading keyword.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Operation {
    /// `SELECT` (and `WITH`).
    Select,
    /// `INSERT`.
    Insert,
    /// `UPDATE`.
    Update,
    /// `DELETE`.
    Delete,
    /// `BEGIN`, `COMMIT`, `ROLLBACK` and the savepoint statements.
    Transaction,
    /// Anything else: DDL, pragmas, `COPY`.
    Other,
}

/// A lazy association read on a strict-loading row that ran because the action is `Log`
/// (Rails `strict_loading_violation.active_record`: `owner`, `reflection`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StrictLoadingEvent<'a> {
    owner: &'a str,
    association: &'a str,
    target: &'a str,
}

impl StrictLoadingEvent<'_> {
    /// The model whose row was strict (Rails `owner`).
    #[must_use]
    pub const fn owner(&self) -> &str {
        self.owner
    }

    /// The association it read (Rails `reflection.name`).
    #[must_use]
    pub const fn association(&self) -> &str {
        self.association
    }

    /// The model the association reaches.
    #[must_use]
    pub const fn target(&self) -> &str {
        self.target
    }

    /// The text Rails logs for it (`StrictLoadingViolationError#message`):
    /// "`Developer` is marked for `strict_loading`. The `AuditLog` association named `:audit_logs` cannot be lazily loaded."
    #[must_use]
    pub fn message(&self) -> String {
        crate::error::strict_loading_message(self.owner, self.association, self.target)
    }
}

/// A result set turned into records (Rails `instantiation.active_record`): the model
/// and how many rows were instantiated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InstantiationEvent<'a> {
    model: &'a str,
    record_count: usize,
}

impl InstantiationEvent<'_> {
    /// The model's name (Rails `class_name`).
    #[must_use]
    pub const fn model(&self) -> &str {
        self.model
    }

    /// The rows instantiated (Rails `record_count`): an eager load that joins counts every
    /// joined row, not only the distinct parents.
    #[must_use]
    pub const fn record_count(&self) -> usize {
        self.record_count
    }
}

impl StatementEvent<'_> {
    /// What kind of statement this is.
    #[must_use]
    pub fn operation(&self) -> Operation {
        let first = self.sql.split_whitespace().next().unwrap_or("");
        let is = |keywords: &[&str]| keywords.iter().any(|k| first.eq_ignore_ascii_case(k));
        if is(&["SELECT", "WITH"]) {
            Operation::Select
        } else if is(&["INSERT"]) {
            Operation::Insert
        } else if is(&["UPDATE"]) {
            Operation::Update
        } else if is(&["DELETE"]) {
            Operation::Delete
        } else if self.is_transaction_control() {
            Operation::Transaction
        } else {
            Operation::Other
        }
    }

    /// Rails' `payload[:name]`: the model and verb (`Book Load`, `Book Exists?`, `Book Count`,
    /// `Book Sum`, `Book Pluck`, `Book Create`, `Book Update`, `Book Destroy`, `Book Update All`,
    /// `Book Delete All`, `Book Eager Load`); `SCHEMA` for introspection; `TRANSACTION` for
    /// transaction control; `None` when no model owns the statement (raw SQL).
    #[must_use]
    pub fn name(&self) -> Option<String> {
        let Some(label) = self.label else {
            return self
                .is_transaction_control()
                .then(|| "TRANSACTION".to_owned());
        };
        match name_part(label.kind) {
            NamePart::Verb(verb) => Some(format!("{} {verb}", label.model)),
            NamePart::Whole(name) => Some(name.into()),
            NamePart::Model => Some(label.model.into()),
        }
    }

    /// Whether the ORM read the schema with this statement (Rails' `SCHEMA`).
    #[must_use]
    pub fn is_schema(&self) -> bool {
        self.kind() == Some(crate::ast::StatementKind::Schema)
    }

    /// The statement's verb, when a model owns it.
    #[must_use]
    pub fn kind(&self) -> Option<crate::ast::StatementKind> {
        self.label.map(|l| l.kind)
    }

    /// Whether a connection error may be retried for this statement (Rails `payload[:allow_retry]`):
    /// true for reads (`select_all` passes `allow_retry: true`, so do the `SCHEMA` lookups), false for
    /// writes and transaction control.
    #[must_use]
    pub fn allow_retry(&self) -> bool {
        self.operation() == Operation::Select && self.label.is_none_or(|l| l.retryable)
    }

    /// The pool the statement went to (Rails `payload[:connection]`, compared with
    /// [`Db::pool_id`](crate::Db::pool_id)).
    #[must_use]
    pub const fn connection_pool(&self) -> u64 {
        self.pool
    }

    /// Whether the query cache answered the read (Rails `payload[:cached]`): no SQL was sent.
    #[must_use]
    pub const fn cached(&self) -> bool {
        self.cached
    }

    /// Whether the statement ran for a [`load_async`](crate::Query::load_async) handle (Rails
    /// `payload[:async]`).
    #[must_use]
    pub const fn is_async(&self) -> bool {
        self.asynchronous
    }

    /// How long the statement waited for a pooled connection (Rails `payload[:lock_wait]`);
    /// `None` on a connection the caller already holds: a transaction, a savepoint.
    #[must_use]
    pub const fn lock_wait(&self) -> Option<Duration> {
        self.lock_wait
    }

    /// The transaction the statement ran in (Rails `payload[:transaction]`): the `id` of the
    /// [`TransactionEvent::Started`] of the innermost open block, `None` outside a transaction.
    /// A nested block that sent nothing before this statement shares its parent's id, as in
    /// Rails. Carried only while an [`on_transaction`](crate::exec::Db::on_transaction) hook is
    /// registered (the ids come from that tracking), `None` otherwise.
    #[must_use]
    pub const fn transaction(&self) -> Option<u64> {
        self.transaction
    }

    /// Where the program called the terminal that sent this statement; `None` for a statement
    /// no terminal sent (transaction control, a statement built by hand).
    #[must_use]
    pub const fn source(&self) -> Option<&'static Location<'static>> {
        self.source
    }

    /// The SQL text, with the dialect's placeholders (`?` or `$n`).
    #[must_use]
    pub const fn sql(&self) -> &str {
        self.sql
    }

    /// [`sql`](Self::sql) for a log: a string or number written in it shows as `[FILTERED]`
    /// where the values of any column are hidden (a Loco app, `logger.filter_parameters`).
    #[must_use]
    pub fn loggable_sql(&self) -> std::borrow::Cow<'_, str> {
        crate::driver::literals::loggable(self.sql, Some(self.dialect))
    }

    /// The bound values, one per placeholder, in order.
    #[must_use]
    pub const fn binds(&self) -> &[Value] {
        self.binds
    }

    /// The dialect it ran on.
    #[must_use]
    pub const fn dialect(&self) -> Dialect {
        self.dialect
    }

    /// How long the statement took, from just before it was sent until its result
    /// (every row, for a read) arrived.
    #[must_use]
    pub const fn elapsed(&self) -> Duration {
        self.elapsed
    }

    /// The rows a read returned; `None` for a statement run for its effect, or one
    /// that failed.
    #[must_use]
    pub const fn rows_returned(&self) -> Option<u64> {
        match self.outcome {
            Outcome::Returned(n) => Some(n),
            _ => None,
        }
    }

    /// The rows a write changed, as the database counts them; `None` for a read or
    /// a failed statement.
    #[must_use]
    pub const fn rows_affected(&self) -> Option<u64> {
        match self.outcome {
            Outcome::Affected(n) => Some(n),
            _ => None,
        }
    }

    /// The error the statement failed with.
    #[must_use]
    pub const fn error(&self) -> Option<&Error> {
        match self.outcome {
            Outcome::Failed(error) => Some(error),
            _ => None,
        }
    }

    /// True for `BEGIN`, `COMMIT`, `ROLLBACK`, `SAVEPOINT`, `RELEASE SAVEPOINT` and
    /// `ROLLBACK TO SAVEPOINT`.
    #[must_use]
    pub fn is_transaction_control(&self) -> bool {
        let first = self.sql.split_whitespace().next().unwrap_or("");
        ["BEGIN", "COMMIT", "ROLLBACK", "SAVEPOINT", "RELEASE", "END"]
            .iter()
            .any(|k| first.eq_ignore_ascii_case(k))
    }
}

/// Whether a transaction event is a real transaction or a savepoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransactionKind {
    /// The `BEGIN` .. `COMMIT` transaction.
    Real,
    /// A `SAVEPOINT` inside it.
    Savepoint,
}

/// How a transaction ended (Rails' `transaction.active_record` `:outcome`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransactionOutcome {
    /// It committed (a savepoint was released).
    Commit,
    /// It rolled back.
    Rollback,
    /// A nested block that restarts its parent rolled back: the parent's work so far
    /// was undone and the parent continues as a new event.
    Restart,
    /// The end could not be completed (the `COMMIT` or `ROLLBACK` failed, or the
    /// handle was dropped half way).
    Incomplete,
}

/// A typed transaction event, delivered to the hooks of
/// `Db::on_transaction`. A transaction is reported once it is *materialized*: when
/// the first statement runs inside it (or inside a block nested in it). A block that
/// sent nothing is never reported, as in Rails' lazy transactions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransactionEvent {
    /// The transaction materialized (Rails `start_transaction.active_record`).
    Started {
        /// Identifies the transaction within its `Db`; a [`Started`](Self::Started)
        /// and the [`Finished`](Self::Finished) that ends it carry the same id.
        id: u64,
        /// Real transaction or savepoint.
        kind: TransactionKind,
    },
    /// The transaction ended (Rails `transaction.active_record`). It is delivered
    /// before the transaction's `after_commit` / `after_rollback` callbacks run.
    Finished {
        /// See [`Started`](Self::Started).
        id: u64,
        /// Real transaction or savepoint.
        kind: TransactionKind,
        /// How it ended.
        outcome: TransactionOutcome,
    },
}

#[derive(Debug)]
struct Frame {
    id: u64,
    kind: TransactionKind,
    /// A nested block opened while its parent had written nothing: it shares the
    /// parent's event instead of having its own.
    restart_of: Option<usize>,
    materialized: bool,
    dirty: bool,
}

#[derive(Debug, Default)]
struct Frames {
    stack: Vec<Frame>,
    next: u64,
}

/// The event-level view of one open transaction: which blocks are materialized.
///
/// Tracking exists only when an `on_transaction` hook was registered as the transaction began;
/// without one, a statement costs nothing here.
pub struct TxEvents {
    track: Option<Tracked>,
}

struct Tracked {
    hooks: Arc<Hooks>,
    frames: std::sync::Mutex<Frames>,
}

fn first_word(sql: &str) -> &str {
    sql.split_whitespace().next().unwrap_or("")
}

fn is_one_of(word: &str, names: &[&str]) -> bool {
    names.iter().any(|name| word.eq_ignore_ascii_case(name))
}

impl TxEvents {
    /// The real transaction (frame 0).
    pub fn new(hooks: Arc<Hooks>) -> Self {
        if !hooks.has_transaction_hooks() {
            return Self { track: None };
        }
        let frames = Frames {
            stack: vec![Frame {
                id: 0,
                kind: TransactionKind::Real,
                restart_of: None,
                materialized: false,
                dirty: false,
            }],
            next: 1,
        };
        Self {
            track: Some(Tracked {
                hooks,
                frames: std::sync::Mutex::new(frames),
            }),
        }
    }

    fn with<R: Default>(&self, f: impl FnOnce(&mut Frames, &mut Vec<TransactionEvent>) -> R) -> R {
        let Some(track) = &self.track else {
            return R::default();
        };
        let mut out = Vec::new();
        let result = {
            let mut guard = match track.frames.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            f(&mut guard, &mut out)
        };
        for event in out {
            track.hooks.emit_transaction(&event);
        }
        result
    }

    /// A statement is about to run: materialize every open block, and note a write.
    pub fn statement(&self, sql: &str) {
        if self.track.is_none() {
            return;
        }
        let word = first_word(sql);
        if is_one_of(
            word,
            &[
                "BEGIN",
                "COMMIT",
                "ROLLBACK",
                "SAVEPOINT",
                "RELEASE",
                "END",
                "SET",
            ],
        ) {
            return;
        }
        let write = is_one_of(word, &["INSERT", "UPDATE", "DELETE", "REPLACE"]);
        self.with(|f, out| {
            for frame in &mut f.stack {
                if frame.restart_of.is_none() && !frame.materialized {
                    frame.materialized = true;
                    out.push(TransactionEvent::Started {
                        id: frame.id,
                        kind: frame.kind,
                    });
                }
            }
            if write && let Some(top) = f.stack.last_mut() {
                top.dirty = true;
            }
        });
    }

    /// The id of the transaction event a statement sent now belongs to: the innermost open
    /// block, or the block it restarts. Call it after [`statement`](Self::statement).
    pub fn current(&self) -> Option<u64> {
        let track = self.track.as_ref()?;
        let guard = match track.frames.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        let mut at = guard.stack.len().checked_sub(1)?;
        while let Some(parent) = guard.stack[at].restart_of {
            at = parent;
        }
        Some(guard.stack[at].id)
    }

    /// A savepoint opened. Rails does not create a second one when the block it nests
    /// in has written nothing yet: the nested block restarts the parent instead.
    pub fn open_savepoint(&self, may_restart: bool) -> u64 {
        self.with(|f, _| {
            let id = f.next;
            f.next += 1;
            let restart_of = match f.stack.last() {
                Some(parent) if may_restart && !parent.dirty => Some(f.stack.len() - 1),
                _ => None,
            };
            f.stack.push(Frame {
                id,
                kind: TransactionKind::Savepoint,
                restart_of,
                materialized: false,
                dirty: false,
            });
            id
        })
    }

    /// A block ended. `frame` is its id (`0` for the real transaction).
    pub fn close(&self, frame: u64, outcome: TransactionOutcome) {
        self.with(|f, out| {
            let Some(at) = f.stack.iter().position(|x| x.id == frame) else {
                return;
            };
            // Anything still open above it is abandoned.
            let mut closing = f.stack.split_off(at);
            let mine = closing.remove(0);
            while let Some(inner) = closing.pop() {
                if inner.restart_of.is_none() && inner.materialized {
                    out.push(TransactionEvent::Finished {
                        id: inner.id,
                        kind: inner.kind,
                        outcome: TransactionOutcome::Incomplete,
                    });
                }
            }
            if let Some(parent) = mine.restart_of {
                if outcome == TransactionOutcome::Rollback {
                    if let Some(p) = f.stack.get_mut(parent)
                        && p.materialized
                    {
                        out.push(TransactionEvent::Finished {
                            id: p.id,
                            kind: p.kind,
                            outcome: TransactionOutcome::Restart,
                        });
                        out.push(TransactionEvent::Started {
                            id: p.id,
                            kind: p.kind,
                        });
                    }
                } else if mine.dirty
                    && let Some(p) = f.stack.get_mut(parent)
                {
                    p.dirty = true;
                }
            } else {
                if mine.materialized {
                    out.push(TransactionEvent::Finished {
                        id: mine.id,
                        kind: mine.kind,
                        outcome,
                    });
                }
                if outcome == TransactionOutcome::Commit
                    && mine.dirty
                    && let Some(p) = f.stack.last_mut()
                {
                    p.dirty = true;
                }
            }
        });
    }
}

impl Drop for TxEvents {
    /// A transaction handle dropped open rolls back.
    fn drop(&mut self) {
        self.close(0, TransactionOutcome::Rollback);
    }
}

/// A table's `(column, text)` pairs.
type ColumnTexts = Arc<Vec<(String, String)>>;

/// Rails marks a statement with a homogeneous `IN` list (`WHERE id IN (?, ?)`) as not preparable: the list's length
/// would make a statement of its own for every size, so it is not kept in the adapter's registry.
fn has_in_list_of_binds(mut rest: &str) -> bool {
    while let Some(at) = rest.find('(') {
        let after = &rest[at + 1..];
        if rest[..at].ends_with(" IN ")
            && after.starts_with(['?', '$'])
            && let Some(close) = after.find(')')
            && after[..close].contains(", ")
        {
            return true;
        }
        rest = after;
    }
    false
}

/// How a statement's name is made from its label.
enum NamePart {
    /// The model, then this verb (`Book Load`).
    Verb(&'static str),
    /// A name of its own, with no model (`SCHEMA`).
    Whole(&'static str),
    /// The model alone (raw SQL run through a model).
    Model,
}

/// The part of `payload[:name]` that a statement kind decides.
const fn name_part(kind: crate::ast::StatementKind) -> NamePart {
    use crate::ast::StatementKind as K;
    match kind {
        K::Schema => NamePart::Whole("SCHEMA"),
        K::Explain => NamePart::Whole("EXPLAIN"),
        K::Raw => NamePart::Model,
        K::Load
        | K::EagerLoad
        | K::Exists
        | K::Count
        | K::Sum
        | K::Average
        | K::Minimum
        | K::Maximum
        | K::Pluck
        | K::Ids => NamePart::Verb(read_verb(kind)),
        _ => NamePart::Verb(write_verb(kind)),
    }
}

/// The verb of a statement that reads.
const fn read_verb(kind: crate::ast::StatementKind) -> &'static str {
    use crate::ast::StatementKind as K;
    match kind {
        K::EagerLoad => "Eager Load",
        K::Exists => "Exists?",
        K::Count => "Count",
        K::Sum => "Sum",
        K::Average => "Average",
        K::Minimum => "Minimum",
        K::Maximum => "Maximum",
        K::Pluck => "Pluck",
        K::Ids => "Ids",
        _ => "Load",
    }
}

/// The verb of a statement that writes.
const fn write_verb(kind: crate::ast::StatementKind) -> &'static str {
    use crate::ast::StatementKind as K;
    match kind {
        K::Insert => "Insert",
        K::BulkInsert => "Bulk Insert",
        K::Upsert => "Upsert",
        K::BulkUpsert => "Bulk Upsert",
        K::Update => "Update",
        K::Destroy => "Destroy",
        K::UpdateAll => "Update All",
        K::DeleteAll => "Delete All",
        _ => "Create",
    }
}
