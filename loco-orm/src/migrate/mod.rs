//! Migrations: a schema DSL that records operations, a list of
//! migrations, and the runner that applies them.
//!
//! ```
//! use loco_orm::migrate::prelude::*;
//!
//! pub struct Migration;
//! impl Change for Migration {
//!     fn change(&self, s: &mut Schema) {
//!         s.create_table("posts", |t| {
//!             t.id();
//!             t.string("title").limit(200);
//!             t.timestamps();
//!         });
//!     }
//! }
//! ```

mod blocks;
mod catalog;
mod data;
mod drift;
mod dump;
mod dump_objects;
pub use dump::range_schema_literal;
mod copy;
mod files;
mod internal_metadata;
mod ledger;
mod live;
mod names;
mod probe;
mod recorded;
mod recorder;
pub mod reflect;
mod runner;
mod schema;
mod schema_cache;
pub(crate) use schema_cache::{load_schema_file, schema_file_read};
pub use schema_cache::{CachedIndex, SchemaCache};
mod schema_migration;
mod spelling;
mod tasks;

use std::sync::Arc;

use crate::ast::ddl::{DdlOp, ForeignKeyDef, IndexDef};
use crate::error::{Dialect, Error, Result};
use catalog::Decided;

pub use crate::ast::ddl::{ColType, Precision};
pub use blocks::Reversible;
pub use catalog::{identifier_limit, index_name};
pub use copy::CopyTable;
pub use data::{DataFuture, DataStep};
pub use drift::{Drift, DriftKind};
pub use dump::{DumpOptions, DumpSchemas, SchemaDump};
pub use dump_objects::DumpObject;
pub use files::{
    class_name, copy_migrations, scan as scan_migration_files, CopyOptions, MigrationFile,
};
pub use internal_metadata::InternalMetadata;
pub(crate) use ledger::OwnTables;
pub use names::TableNames;
pub use recorded::{
    CheckSpec, ColumnSpec, ColumnType, Deferral, ExclusionSpec, ForeignKeySpec, IndexSpec,
    JoinTableSpec, MorphSpec, RecordedOp, ReferenceSpec, TableSpec, TimestampsSpec, UniqueSpec,
};
pub use recorder::{JoinTable, MorphBuilder};
pub use runner::{
    advisory_lock_id, AdvisoryLock, Applied, Event, ImportedMigration, Mark, MigrationImport,
    MigrationState, Migrator, Prepared, ReusedVersion, Status, StoppedMigration,
};
pub use schema::{
    create_unlogged_tables, datetime_type, exclusion_constraint_name, set_create_unlogged_tables,
    set_datetime_type, unique_constraint_name, ChangeColumnBuilder, ChangeNullBuilder, Collation,
    ColumnBuilder, Columns, Compat, DatetimeType, DefaultValue, EnumValueBuilder, ExclusionBuilder,
    ForeignKeyBuilder, IndexBuilder, OnDelete, PrimaryKeyPrefix, ReferenceBuilder, Schema,
    SelectSource, TableBuilder, UniqueBuilder,
};
pub use schema_migration::{normalize_migration_number, SchemaMigration};
pub use tasks::{
    AdapterTask, CreateReport, DatabaseTasks, DbConfig, EnvConfigs, MigrateOptions, MigrateOutcome,
    QueryCacheSetting, SchemaFile, SchemaFormat, TaskFuture, TaskMessage,
};

use probe::{Probe, TableState};
use schema::Op;

/// What a migration file imports.
pub mod prelude {
    pub use super::{
        Change, Collation, Columns, Compat, DefaultValue, Direction, MigrationState, Migrations,
        Migrator, OnDelete, Schema,
    };
    pub use crate::error::Dialect;
}

/// Which way a migration runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    /// Apply the migration (`db:migrate`): run `up`, or `change` forwards.
    Up,
    /// Revert the migration (`db:rollback`): run `down`, or `change` inverted.
    Down,
}

/// One migration. Write `change` for a reversible migration; write `up` and `down`
/// when the inverse is not mechanical.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a migration",
    label = "expected a type that implements `Change`",
    note = "a migration is a type with `impl Change`; a closure cannot be reverted, declare the migration and pass `&MyMigration`"
)]
pub trait Change: Send + Sync + 'static {
    /// The reversible description.
    fn change(&self, s: &mut Schema) {
        s.no_change();
    }

    /// What `up` runs; `change` by default.
    fn up(&self, s: &mut Schema) {
        self.change(s);
    }

    /// What `down` runs; the inverse of `change` by default.
    fn down(&self, s: &mut Schema) {
        s.revert(|s| self.change(s));
    }

    /// The Rails release this migration was written for (`ActiveRecord::Migration[5.2]`):
    /// the schema DSL applies that release's defaults while it runs. The current release by default.
    fn compat(&self) -> Compat {
        Compat::Current
    }

    /// `false` runs the migration outside a transaction, recording progress in
    /// `schema_migrations` (the dirty state).
    fn transactional(&self) -> bool {
        true
    }
}

#[derive(Clone)]
struct Entry {
    version: i64,
    name: String,
    /// A migration that only runs when its scope is asked for (Rails `20240101_name.mysql.rb`).
    scope: Option<String>,
    migration: Arc<dyn Change>,
    /// Put around every table name.
    names: TableNames,
}

impl std::fmt::Debug for Entry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.version, self.name)
    }
}

impl Entry {
    fn record(&self, direction: Direction) -> Result<Vec<Op>> {
        self.record_with(direction, Probe::default())
    }

    /// The body recorded with `probe` answering `column_exists` / `index_exists`.
    fn record_with(&self, direction: Direction, probe: Probe) -> Result<Vec<Op>> {
        let mut s = Schema::with_probe(probe);
        s.compat(self.migration.compat());
        match direction {
            Direction::Up => self.migration.up(&mut s),
            Direction::Down => self.migration.down(&mut s),
        }
        let (ops, errors) = s.finish();
        if errors.is_empty() {
            Ok(ops.into_iter().map(|op| self.names.op(op)).collect())
        } else {
            Err(Error::Configuration(format!(
                "migration {} {}: {}",
                self.version,
                self.name,
                errors.join("; ")
            )))
        }
    }

    /// The operations for `dialect`, failing with `Irreversible` when one has no inverse.
    fn ops(&self, direction: Direction, dialect: Option<Dialect>) -> Result<Vec<Op>> {
        self.ops_with(direction, dialect, Probe::default())
    }

    fn ops_with(
        &self,
        direction: Direction,
        dialect: Option<Dialect>,
        probe: Probe,
    ) -> Result<Vec<Op>> {
        let ops = self.record_with(direction, probe)?;
        if let Some(op) = ops.iter().find(|op| op.irreversible) {
            return Err(Error::Irreversible {
                version: self.version,
                operation: op.description(),
                reason: op.recorded.irreversible_reason(),
            });
        }
        Ok(ops
            .into_iter()
            .filter(|op| dialect.is_none() || op.only.is_none() || op.only == dialect)
            .collect())
    }

    /// The operations for `dialect` with `column_exists` / `index_exists` answered from the
    /// live schema: the body is recorded once to learn which tables it asks
    /// about, those tables are read, and it is recorded again with the answers. `record` is what
    /// the ledger keeps of the migration: what it was told on the way up it is told on the way
    /// back. Also returns the probe of the recording.
    async fn live_ops(
        &self,
        conn: &crate::exec::Connection,
        direction: Direction,
        dialect: Dialect,
        record: Option<&str>,
    ) -> Result<(Vec<Op>, Probe)> {
        use crate::migrate::reflect::SchemaReader;
        let up = direction == Direction::Up;
        let discovery = Probe::discovering(&self.names).with_record(record, up);
        // The discovery recording's answers are all `false`; only the tables it names count.
        let first = self.ops_with(direction, Some(dialect), discovery.clone());
        let wanted = discovery.wanted();
        if wanted.is_empty() {
            // Nothing to read: the body ran once, exactly as without probes.
            return Ok((first?, discovery));
        }
        let reader = SchemaReader::internal(crate::exec::Erased::new(conn));
        let mut states = std::collections::BTreeMap::new();
        for table in wanted {
            let columns = reader.columns_if_exists(&table).await?;
            if columns.is_empty() {
                continue; // no such table
            }
            let indexes = reader.indexes(&table).await?;
            let foreign_keys = reader.foreign_keys(&table).await?;
            let checks = reader.check_constraints(&table).await?;
            states.insert(
                table,
                TableState {
                    columns: columns.into_iter().map(|c| c.name).collect(),
                    indexes,
                    foreign_keys: foreign_keys
                        .iter()
                        .map(|k| live::foreign_key(&k.from_table, k))
                        .collect(),
                    checks: checks.into_iter().filter_map(|c| c.name).collect(),
                },
            );
        }
        let probe = Probe::answering(&self.names, states).with_record(record, up);
        let ops = self.ops_with(direction, Some(dialect), probe.clone())?;
        Ok((ops, probe))
    }

    /// The operations of its `up`, which ran and kept `record` in the ledger.
    fn ran_ops(&self, dialect: Dialect, record: Option<&str>) -> Result<Vec<Op>> {
        let probe = Probe::discovering(&self.names).with_record(record, true);
        self.ops_with(Direction::Up, Some(dialect), probe)
    }

    /// `concurrently()` forces a non-transactional migration on PostgreSQL and is
    /// ignored on SQLite.
    fn transactional(&self, ops: &[Op], dialect: Dialect) -> bool {
        self.migration.transactional()
            && !(dialect == Dialect::Postgres && ops.iter().any(Op::concurrently))
    }
}

/// The ordered list of an app's migrations; `migrations!` builds it.
#[derive(Clone, Debug, Default)]
pub struct Migrations {
    entries: Vec<Entry>,
    names: TableNames,
    encrypted: &'static [&'static str],
}

impl Migrations {
    /// An empty list.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a migration. The list is sorted by version when it runs; a repeated version is
    /// `Error::Configuration` there (`migrations!` rejects it at compile time).
    pub fn add(mut self, version: i64, name: &str, migration: impl Change) -> Self {
        self.entries.push(Entry {
            version,
            name: name.to_owned(),
            scope: None,
            migration: Arc::new(migration),
            names: self.names.clone(),
        });
        self
    }

    /// Put `names`' prefix and suffix around every table the migrations name (Rails
    /// `table_name_prefix` / `table_name_suffix`): `create_table("horses")` makes
    /// `p_horses_s`, a foreign key to `schools` points at `p_schools_s`, and an index or key
    /// named by default follows the table. A name given stays.
    #[must_use]
    pub fn table_names(mut self, names: &TableNames) -> Self {
        self.names = names.clone();
        for entry in &mut self.entries {
            entry.names = names.clone();
        }
        self
    }

    /// [`add`](Self::add) for a migration in a scope: `DatabaseTasks::migrate` runs it
    /// only when that scope is given, and an unscoped run skips it.
    pub fn add_scoped(
        mut self,
        version: i64,
        name: &str,
        scope: &str,
        migration: impl Change,
    ) -> Self {
        self.entries.push(Entry {
            version,
            name: name.to_owned(),
            scope: Some(scope.to_owned()),
            migration: Arc::new(migration),
            names: self.names.clone(),
        });
        self
    }

    /// The migrations of one scope (`None`: the unscoped ones), in the order they were added.
    #[must_use]
    pub fn in_scope(&self, scope: Option<&str>) -> Self {
        Self {
            entries: self
                .entries
                .iter()
                .filter(|e| e.scope.as_deref() == scope)
                .cloned()
                .collect(),
            names: self.names.clone(),
            encrypted: self.encrypted,
        }
    }

    /// `migrations!` passes the names of the application's encrypted columns, read from its
    /// source: the list every application gives the framework at boot, before any model is used.
    #[doc(hidden)]
    #[must_use]
    pub const fn __encrypted_columns(mut self, names: &'static [&'static str]) -> Self {
        self.encrypted = names;
        self
    }

    /// The names [`__encrypted_columns`](Self::__encrypted_columns) was given.
    #[doc(hidden)]
    #[must_use]
    pub const fn __encrypted(&self) -> &'static [&'static str] {
        self.encrypted
    }

    /// `(version, name)` of every migration, in version order.
    #[must_use]
    pub fn list(&self) -> Vec<(i64, String)> {
        let mut all: Vec<(i64, String)> = self
            .entries
            .iter()
            .map(|e| (e.version, e.name.clone()))
            .collect();
        all.sort_by_key(|e| e.0);
        all
    }

    /// Number of migrations.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when there are none.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Check, without a database, that every migration's `down` can run: the first
    /// operation without an inverse is `Error::Irreversible`.
    pub fn check_reversible(&self) -> Result<()> {
        for entry in self.sorted()? {
            entry.ops(Direction::Down, None)?;
        }
        Ok(())
    }

    /// The recorded operations of one migration (`add_column posts.title`, …).
    pub fn operations(&self, version: i64, direction: Direction) -> Result<Vec<String>> {
        Ok(self
            .entry(version)?
            .record(direction)?
            .iter()
            .map(Op::description)
            .collect())
    }

    /// The recorded operations of one migration with their arguments.
    pub fn recorded(&self, version: i64, direction: Direction) -> Result<Vec<RecordedOp>> {
        Ok(self
            .entry(version)?
            .record(direction)?
            .into_iter()
            .map(|op| op.recorded)
            .collect())
    }

    /// The type each column has after every migration, by table and column, read from the
    /// recorded operations: no database is asked. A table that raw SQL changed is left out.
    pub fn column_types(
        &self,
        dialect: Dialect,
    ) -> Result<std::collections::BTreeMap<(String, String), ColType>> {
        Ok(self
            .catalog_before(i64::MAX, dialect, &Past::default())?
            .column_types())
    }

    fn entry(&self, version: i64) -> Result<&Entry> {
        self.entries
            .iter()
            .find(|e| e.version == version)
            .ok_or(Error::UnknownMigrationVersion { version })
    }

    fn sorted(&self) -> Result<Vec<&Entry>> {
        let mut sorted: Vec<&Entry> = self.entries.iter().collect();
        sorted.sort_by_key(|e| e.version);
        if let Some(pair) = sorted.windows(2).find(|w| w[0].version == w[1].version) {
            return Err(Error::Configuration(format!(
                "Multiple migrations have the version number {}.",
                pair[0].version
            )));
        }
        Ok(sorted)
    }

    /// The migrations that ran before `version` and those that ran after it, each in the order they
    /// ran, which is not always that of their versions: a branch merged late brings an older one.
    /// Without a database, all of them by version.
    fn around(&self, version: i64, past: &Past) -> Result<(Vec<&Entry>, Vec<&Entry>)> {
        let mut ran = self.sorted()?;
        let Some(applied) = &past.applied else {
            ran.retain(|e| e.version < version);
            return Ok((ran, Vec::new()));
        };
        let at = |version| applied.iter().position(|v| *v == version);
        ran.retain(|e| e.version != version && at(e.version).is_some());
        ran.sort_by_key(|e| at(e.version));
        let own = at(version).unwrap_or(applied.len());
        let after = ran.partition_point(|e| at(e.version) < Some(own));
        let after = ran.split_off(after);
        Ok((ran, after))
    }

    /// The catalog after the `up` of every migration that ran before `version`.
    fn catalog_before(
        &self,
        version: i64,
        dialect: Dialect,
        past: &Past,
    ) -> Result<catalog::Catalog> {
        let mut catalog = catalog::Catalog::default();
        Self::replay(&mut catalog, self.around(version, past)?.0, dialect, past)?;
        Ok(catalog)
    }

    /// Record the `up` of each of `entries` in `catalog`.
    fn replay(
        catalog: &mut catalog::Catalog,
        entries: Vec<&Entry>,
        dialect: Dialect,
        past: &Past,
    ) -> Result<()> {
        for entry in entries {
            let record = past.record(entry.version);
            catalog.read_record(record);
            for op in entry.ran_ops(dialect, record)? {
                for step in &op.steps {
                    catalog.replay(&op, step, dialect);
                }
            }
        }
        catalog.read_record(None);
        Ok(())
    }

    /// The catalog one run of `entry` resolves `ops` against: SQLite rebuilds, derived index names
    /// and `if_exists` / `if_not_exists` read it. It is built only when an operation has steps;
    /// otherwise it is empty and no other migration is recorded.
    ///
    /// `Up` starts from the `up` of every migration that ran. `Down` does not record this
    /// migration's `up` (Rails runs only `down`): it starts from the catalog before this migration
    /// and applies the inverse of each `down` operation in reverse order, which rebuilds the state
    /// `up` left, and then the `up` of those that ran later. A `down` written by hand with an operation that has no inverse (raw `execute`,
    /// `drop_table`) falls back to recording `up`.
    fn catalog_for(
        &self,
        entry: &Entry,
        direction: Direction,
        ops: &[Op],
        dialect: Dialect,
        past: &Past,
    ) -> Result<catalog::Catalog> {
        if ops.iter().all(|op| op.steps.is_empty()) {
            return Ok(catalog::Catalog::default());
        }
        let (before, after) = self.around(entry.version, past)?;
        let mut catalog = catalog::Catalog::default();
        Self::replay(&mut catalog, before, dialect, past)?;
        if direction == Direction::Down {
            catalog.read_record(past.record(entry.version));
            if ops
                .iter()
                .all(|op| op.inverse.is_some() || op.steps.is_empty())
            {
                for op in ops.iter().rev() {
                    for step in op.inverse.iter().flat_map(|(_, steps)| steps) {
                        catalog.replay_inverse(step, dialect);
                    }
                }
            } else {
                for op in entry.ran_ops(dialect, past.record(entry.version))? {
                    for step in &op.steps {
                        catalog.replay(&op, step, dialect);
                    }
                }
            }
            catalog.read_record(None);
        }
        Self::replay(&mut catalog, after, dialect, past)?;
        if let Some(applied) = &past.applied {
            catalog.incomplete = applied.iter().any(|version| !self.contains(*version));
        }
        Ok(catalog)
    }

    /// True when `version` is one of the migrations in the code.
    fn contains(&self, version: i64) -> bool {
        self.entries.iter().any(|e| e.version == version)
    }
}

/// What the database says of the migrations that ran in it. The default is no database.
#[derive(Default)]
struct Past {
    /// Their versions, in the order they ran.
    applied: Option<Vec<i64>>,
    /// What each recorded of its conditional operations (see [`catalog::lines`]), by version.
    records: std::collections::BTreeMap<i64, String>,
}

impl Past {
    fn record(&self, version: i64) -> Option<&str> {
        self.records.get(&version).map(String::as_str)
    }
}

/// One operation as the dialect runs it: its description and its statements.
#[derive(Debug, Default)]
struct Planned {
    description: String,
    statements: Vec<String>,
    /// The SQLite table rebuilds among the statements.
    rebuilds: Vec<TableRebuild>,
    /// Data steps, each with the index of the statement it runs before.
    data: Vec<(usize, DataStep)>,
    /// The indexes it adds or removes `CONCURRENTLY`.
    concurrent_indexes: Vec<String>,
    /// The foreign keys it removes or validates on PostgreSQL, each with the index of its
    /// statement: the database may hold the key under another name.
    named_keys: Vec<(usize, ForeignKeyDef)>,
    /// The columns it changes on PostgreSQL, the same way: the check with a column's values may
    /// have the name of before a rename.
    lists: Vec<(usize, ListCheck)>,
    /// The indexes it drops, the same way, on both databases.
    dropped_indexes: Vec<(usize, IndexDef)>,
    /// The indexes it makes on SQLite, the same way.
    made_indexes: Vec<(usize, IndexDef)>,
    /// Its conditional steps: the object of each, and whether the step has something to do.
    outcomes: Vec<(String, bool)>,
    /// What it leaves in place, because nobody knows whether the migration made it.
    left: Vec<String>,
    /// Without a database: the objects it may have nothing to do for, each with the index of the
    /// first statement about it.
    unsure: Vec<(usize, String)>,
}

/// A changed column whose check with the values goes, or comes.
#[derive(Clone, Debug)]
struct ListCheck {
    table: String,
    column: String,
    /// The checks the migrations named themselves, which stay.
    named: Vec<String>,
}

/// The columns `step` changes.
fn changed_columns(step: &DdlOp) -> Vec<(&String, &String)> {
    match step {
        DdlOp::ChangeColumn { table, column, .. } => vec![(table, &column.name)],
        DdlOp::Bulk { ops, .. } => ops.iter().flat_map(changed_columns).collect(),
        _ => Vec::new(),
    }
}

/// The foreign keys `step` removes or validates.
fn named_keys(step: &DdlOp) -> Vec<&ForeignKeyDef> {
    match step {
        DdlOp::RemoveForeignKey(fk) | DdlOp::ValidateForeignKey(fk) => vec![fk],
        DdlOp::Bulk { ops, .. } => ops.iter().flat_map(named_keys).collect(),
        _ => Vec::new(),
    }
}

/// The indexes `step` drops.
fn dropped_indexes(step: &DdlOp) -> Vec<&IndexDef> {
    match step {
        DdlOp::RemoveIndex(index) => vec![index],
        DdlOp::Bulk { ops, .. } => ops.iter().flat_map(dropped_indexes).collect(),
        _ => Vec::new(),
    }
}

/// The indexes `step` makes, each in a statement of its own on SQLite, after any other.
fn made_indexes(step: &DdlOp) -> &[IndexDef] {
    match step {
        DdlOp::AddIndex(index) => std::slice::from_ref(index),
        DdlOp::CreateTable { indexes, .. } => indexes,
        _ => &[],
    }
}

/// The statements that rebuild one SQLite table: `statements[first..end]` of a [`Planned`].
#[derive(Debug)]
struct TableRebuild {
    table: String,
    first: usize,
    end: usize,
}

/// `steps` with the operations of each bulk step in its place. PostgreSQL keeps a bulk step
/// whole: it runs as one `ALTER TABLE`.
fn flat_steps(steps: Vec<DdlOp>, dialect: Dialect, out: &mut Vec<DdlOp>) {
    for step in steps {
        match step {
            DdlOp::Bulk { ops, .. } if dialect == Dialect::Sqlite => {
                flat_steps(ops, dialect, out);
            }
            step => out.push(step),
        }
    }
}

/// `step` as it is resolved: without the foreign keys it adds when the connection has
/// `foreign_keys: false` (`None` when nothing is left), and with a restored foreign key under
/// the name it had (see [`plan_entry`]). A bulk step is prepared operation by operation.
fn prepared_step(
    step: &DdlOp,
    before: Option<&catalog::Catalog>,
    foreign_keys: bool,
) -> Option<DdlOp> {
    match step {
        DdlOp::AddForeignKey(_) if !foreign_keys => None,
        DdlOp::AddForeignKey(fk) => Some(
            before
                .and_then(|before| before.restored_foreign_key(fk))
                .unwrap_or_else(|| step.clone()),
        ),
        DdlOp::Bulk { table, ops } => Some(DdlOp::Bulk {
            table: table.clone(),
            ops: ops
                .iter()
                .filter_map(|op| prepared_step(op, before, foreign_keys))
                .collect(),
        }),
        _ => Some(step.clone()),
    }
}

impl Planned {
    /// Add the statements of one resolved step.
    fn push(&mut self, step: &DdlOp, dialect: Dialect, catalog: &catalog::Catalog) -> Result<()> {
        let first = self.statements.len();
        self.statements
            .extend(crate::render::ddl::render(step, dialect)?);
        let end = self.statements.len();
        if dialect == Dialect::Postgres {
            for fk in named_keys(step) {
                self.named_keys
                    .extend((first..end).map(|at| (at, fk.clone())));
            }
            for (table, column) in changed_columns(step) {
                let list = ListCheck {
                    table: table.clone(),
                    column: column.clone(),
                    named: catalog.named_checks(table),
                };
                self.lists.extend((first..end).map(|at| (at, list.clone())));
            }
        }
        if dialect == Dialect::Sqlite {
            let made = made_indexes(step);
            self.made_indexes
                .extend((end - made.len()..end).zip(made.iter().cloned()));
        }
        for index in dropped_indexes(step) {
            self.dropped_indexes
                .extend((first..end).map(|at| (at, index.clone())));
        }
        match step {
            DdlOp::AddIndex(index) | DdlOp::RemoveIndex(index) => {
                if index.concurrently {
                    self.concurrent_indexes.push(index.name.clone());
                }
            }
            DdlOp::Rebuild { def, .. } => self.rebuilds.push(TableRebuild {
                table: def.name.clone(),
                first,
                end,
            }),
            _ => {}
        }
        Ok(())
    }
}

/// Whether `step` is a conditional `create_schema` or `drop_schema` on the way up. Its statement
/// says `IF [NOT] EXISTS`, and is sent also when it has nothing to do, as in Rails.
const fn guarded_schema(step: &DdlOp) -> bool {
    matches!(
        step,
        DdlOp::CreateSchema {
            if_not_exists: true,
            undo: false,
            ..
        } | DdlOp::DropSchema {
            if_exists: true,
            undo: false,
            ..
        }
    )
}

/// Resolve and render one migration's operations against the catalog.
///
/// `before` is the catalog from before the migration when it is run down: a foreign key a
/// `remove_foreign_key` took out is restored under the name it had (Rails' revert re-adds the
/// constraint it found), not the name its columns derive today.
fn plan_entry(
    entry: &Entry,
    ops: &[Op],
    catalog: &mut catalog::Catalog,
    before: Option<&catalog::Catalog>,
    dialect: Dialect,
    foreign_keys: bool,
) -> Result<Vec<Planned>> {
    let mut out = Vec::with_capacity(ops.len());
    for op in ops {
        let mut planned = Planned {
            description: op.description(),
            ..Planned::default()
        };
        for step in &op.steps {
            if let DdlOp::Data { id } = step {
                let found = op.data.iter().find(|d| d.id == *id).ok_or_else(|| {
                    Error::Configuration(format!(
                        "migration {} {}: a data step lost its closure",
                        entry.version, entry.name
                    ))
                })?;
                planned.data.push((planned.statements.len(), found.clone()));
                continue;
            }
            let in_migration = |e| match e {
                Error::Configuration(message) => Error::Configuration(format!(
                    "migration {} {}: {message}",
                    entry.version, entry.name
                )),
                other => other,
            };
            let Some(prepared) = prepared_step(step, before, foreign_keys) else {
                if let Some(object) = catalog.not_run(op, step) {
                    planned.outcomes.push((object, false));
                }
                continue;
            };
            let runs = match catalog.decide(step, catalog::is_asked(op, step)) {
                Decided::Run => true,
                Decided::Skip => false,
                Decided::Recorded(object, acts) => {
                    planned.outcomes.push((object, acts));
                    acts || guarded_schema(step)
                }
                Decided::Leave(object) => {
                    planned.left.push(object);
                    false
                }
                Decided::Unsure(object) => {
                    planned.unsure.push((planned.statements.len(), object));
                    true
                }
            };
            if !runs {
                catalog::validate(&prepared, dialect, op.long_names).map_err(in_migration)?;
                continue;
            }
            let resolved = catalog
                .resolve_names(&prepared, dialect, op.long_names)
                .map_err(in_migration)?;
            let mut flat = Vec::with_capacity(resolved.len());
            flat_steps(resolved, dialect, &mut flat);
            for step in &flat {
                planned.push(step, dialect, catalog)?;
            }
        }
        out.push(planned);
    }
    Ok(out)
}

/// Rails `connection.type_to_sql(type)`: the column type as `dialect` spells it, with the default precision. A
/// [`ColType::Raw`] (a type the dialect has no name for) is returned as given.
pub fn type_to_sql(ty: &ColType, dialect: Dialect) -> Result<String> {
    crate::render::ddl::type_sql(ty, Precision::Default, dialect)
}
