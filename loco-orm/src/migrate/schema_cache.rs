//! The schema cache's column reads (Rails `schema_cache.columns_hash`, `add_all`). They
//! live under `migrate` because they read through [`Reflect`](super::reflect::Reflect); `exec`
//! keeps the cache itself.

use std::sync::Arc;

use loco_orm_macros::boxed;

use super::ledger::LEDGER;
use crate::ast::Statement;
use crate::error::Result;
use crate::exec::{CachedColumn, Db, Erased, Executor, SchemaCacheDump};

/// Rails `connection.schema_version`: the newest migration the database has, `0` when none ran.
async fn schema_version(db: &Erased<'_>) -> Result<i64> {
    async fn number(db: &Erased<'_>, sql: &str) -> Result<i64> {
        let rows = db
            .__fetch(Statement {
                skip_cache: true,
                internal: true,
                ..Statement::raw(sql.to_owned(), Vec::new())
            })
            .await?;
        let first = rows.first().map(|row| row.get_i64(0)).transpose()?;
        Ok(first.flatten().unwrap_or(0))
    }
    let ledgers = db.__hooks().map_or_else(
        || vec![LEDGER.to_owned()],
        |hooks| hooks.own_tables.ledgers(),
    );
    let postgres = db.dialect() == crate::error::Dialect::Postgres;
    for ledger in ledgers {
        let (name, table) = (
            crate::render::quote::text(&ledger),
            crate::render::ddl::quote(&ledger),
        );
        let exists = if postgres {
            format!("SELECT count(*)::int8 FROM information_schema.tables WHERE table_name = {name} AND table_schema = ANY (current_schemas(false))")
        } else {
            format!("SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = {name}")
        };
        if number(db, &exists).await? > 0 {
            let version = if postgres {
                "version::int8"
            } else {
                "CAST(version AS INTEGER)"
            };
            return number(db, &format!("SELECT MAX({version}) FROM {table}")).await;
        }
    }
    Ok(0)
}

/// Whether a dump made at `version` is of the schema the database has now. A warning says why not. A dump
/// without a version is taken as current.
async fn is_current(db: &Erased<'_>, version: Option<i64>, name: &str) -> bool {
    let Some(version) = version else {
        return true;
    };
    match schema_version(db).await {
        Ok(current) if current == version => true,
        Ok(current) => {
            tracing::warn!(
                "Ignoring {name} because it has expired. The current schema version is {current}, but the one in the schema cache file is {version}."
            );
            false
        }
        Err(e) => {
            tracing::warn!("Failed to validate the schema cache because of {e}");
            false
        }
    }
}

/// Load the pool's `schema_cache_path`, unless that was done: a missing, blank, unreadable or expired
/// file leaves the cache to fill from the database.
pub async fn load_schema_file(db: &Erased<'_>) {
    let Some(hooks) = db.__hooks() else { return };
    let Some(path) = hooks.schema_file.take() else {
        return;
    };
    let name = path.display().to_string();
    let text = match std::fs::read_to_string(path) {
        Ok(text) if text.trim().is_empty() => return,
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
        Err(e) => return tracing::warn!("Ignoring {name}: {e}"),
    };
    let dump = match SchemaCacheDump::read(&text) {
        Ok(dump) => dump,
        Err(e) => return tracing::warn!("Ignoring {name}: {e}"),
    };
    if hooks.schema_file.checked() && !is_current(db, dump.version, &name).await {
        return;
    }
    hooks.load_schema_cache(dump);
    let changed = std::mem::take(&mut *hooks.schema_file.forgotten());
    for table in changed {
        hooks.forget_table(&table);
    }
}

/// After a miss: load the schema cache's file when that was not done yet, and say whether to look again.
#[inline]
pub async fn schema_file_read<E: Executor>(db: &E) -> bool {
    if db.__hooks().is_none_or(|hooks| hooks.schema_file.loaded()) {
        return false;
    }
    Box::pin(load_schema_file(&Erased::new(db))).await;
    true
}

impl Db {
    /// Rails `schema_cache.columns_hash(table)`: the table's columns, read once and kept until
    /// [`Db::reset_column_information`], a `create_table` / `drop_table` / `rename_table`, or
    /// [`Db::clear_schema_cache`]. An `ALTER TABLE .. ADD COLUMN` does not refresh it.
    pub async fn columns_hash(&self, table: impl AsRef<str>) -> Result<Arc<Vec<CachedColumn>>> {
        let table = table.as_ref();
        if let Some(hit) = self.cached_table_columns(table) {
            return Ok(hit);
        }
        if schema_file_read(self).await
            && let Some(hit) = self.cached_table_columns(table)
        {
            return Ok(hit);
        }
        let read = super::reflect::Reflect::schema(self).columns(table).await?;
        let dialect = self.dialect();
        let columns = read.into_iter().map(|c| cached_column(c, dialect));
        let columns: Vec<CachedColumn> = columns.collect();
        let columns = Arc::new(columns);
        self.store_table_columns(table, Arc::clone(&columns));
        Ok(columns)
    }

    /// Rails `schema_cache.version`: reading the cache loads it (from `schema_cache_path` when there is a file), then
    /// answers the schema version the database is at (`0` when no migration ran).
    #[boxed]
    pub async fn schema_cache_version(&self) -> Result<i64> {
        schema_file_read(self).await;
        schema_version(&Erased::new(self)).await
    }

    /// Rails `schema_cache.dump_to`: the schema this pool has read for itself (the columns, the unique
    /// indexes a validation checks and the column defaults `unsaved` reads) as JSON text, to keep in a
    /// file and hand to [`Db::load_schema_cache`] at boot, or to name as `ConnectOptions::schema_cache_path`.
    /// It is marked with the schema version the database is at.
    #[boxed]
    pub async fn dump_schema_cache(&self) -> Result<String> {
        let version = schema_version(&Erased::new(self)).await?;
        Ok(self
            .__hooks()
            .map(|hooks| hooks.dump_schema_cache(version))
            .unwrap_or_default())
    }

    /// Rails `schema_cache` loaded from a dump (`config.active_record.schema_cache_path`): the
    /// tables in `text` are answered from it, so the first write to each sends no reflection
    /// statement. `false`, with a warning in the log, when the dump is of another schema version than the
    /// database's: nothing is loaded then. `ConnectOptions::check_schema_cache_dump_version(false)`
    /// loads it unseen.
    ///
    /// # Errors
    /// `Error::Configuration` when `text` is not a dump.
    #[boxed]
    pub async fn load_schema_cache(&self, text: &str) -> Result<bool> {
        let dump = SchemaCacheDump::read(text)?;
        let Some(hooks) = self.__hooks() else {
            return Ok(false);
        };
        if hooks.schema_file.checked()
            && !is_current(&Erased::new(self), dump.version, "a schema cache dump").await
        {
            return Ok(false);
        }
        // This is the pool's cache now: a file it was to be read from is not looked at any more.
        hooks.schema_file.take();
        hooks.load_schema_cache(dump);
        Ok(true)
    }

    /// Rails `schema_cache.columns_hash?(table)`: whether [`Db::columns_hash`] has read `table` already
    /// (a `data_source_exists?` check does not).
    #[must_use]
    pub fn columns_hash_cached(&self, table: impl AsRef<str>) -> bool {
        let table = table.as_ref();
        self.cached_table_columns(table).is_some()
    }

    /// Rails `schema_cache.add_all`, which `dump_to` runs first: read the columns of every table
    /// into the cache, so [`Db::dump_schema_cache`] holds the whole schema.
    #[boxed]
    pub async fn add_all_to_schema_cache(&self) -> Result<()> {
        for table in super::reflect::Reflect::schema(self).tables().await? {
            self.columns_hash(&table).await?;
        }
        Ok(())
    }

    /// Rails `Model.column_names` over a table: the names of [`Db::columns_hash`].
    pub async fn column_names(&self, table: impl AsRef<str>) -> Result<Vec<String>> {
        let table = table.as_ref();
        Ok(self
            .columns_hash(table)
            .await?
            .iter()
            .map(|c| c.name.clone())
            .collect())
    }
}

// ----------------------------------------------------------------------------- SchemaCache

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// One index of a [`SchemaCache`]: what `schema_cache.indexes(table)` keeps of an `IndexDefinition`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CachedIndex {
    /// The index name.
    pub name: String,
    /// The indexed columns, in key order.
    pub columns: Vec<String>,
    /// A unique index.
    pub unique: bool,
}

/// The dump a [`SchemaCache`] reads and writes (Rails writes YAML or Marshal; this is the same content in JSON).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct CacheFile {
    #[serde(default)]
    version: Option<i64>,
    columns: BTreeMap<String, Vec<CachedColumn>>,
    primary_keys: BTreeMap<String, Option<Vec<String>>>,
    data_sources: BTreeMap<String, bool>,
    indexes: BTreeMap<String, Vec<CachedIndex>>,
}

/// Rails `ConnectionAdapters::SchemaCache` with its `BoundSchemaReflection`: a standalone cache of what a pool
/// reads of its tables (columns, primary keys, indexes, which data sources exist). Every read goes to the
/// database once, then comes from the cache; [`dump_to`](Self::dump_to) writes it to a file (gzip when the
/// path ends in `.gz`) and [`load`](Self::load) reads one, after which the tables in it answer with no
/// statement sent.
#[derive(Clone, Debug, Default)]
pub struct SchemaCache {
    file: CacheFile,
    ignored: BTreeSet<String>,
}

impl SchemaCache {
    /// An empty cache.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Rails `schema_cache.schema_version`: the schema version the cache was dumped at, for one that came from
    /// a file or was written to one.
    #[must_use]
    pub const fn version(&self) -> Option<i64> {
        self.file.version
    }

    /// Rails `ActiveRecord.schema_cache_ignored_tables`: tables a dump leaves out and the cache answers as if
    /// they did not exist.
    #[must_use]
    pub fn ignoring(mut self, tables: &[&str]) -> Self {
        self.ignored = tables.iter().map(|t| (*t).to_owned()).collect();
        self
    }

    /// Rails `schema_cache_ignored_table?`.
    #[must_use]
    pub fn ignored_table(&self, table: &str) -> bool {
        self.ignored.contains(table)
    }

    /// Rails `cached?(table)`: whether the cache holds the table's columns.
    #[must_use]
    pub fn cached(&self, table: &str) -> bool {
        self.file.columns.contains_key(table)
    }

    /// Rails `column.fetch_cast_type(connection)` of a cached column: the type symbol the adapter's type map gives its
    /// declared type (`string` for `varchar`). A dump holds it. For a column of a dump written without it (Rails 8.0's),
    /// PostgreSQL resolves the declared type against the catalog (one `SCHEMA` statement, as Rails' `lookup_cast_type`
    /// does); SQLite needs no statement.
    #[boxed]
    pub async fn fetch_cast_type(
        &mut self,
        db: &Db,
        table: &str,
        column: &str,
    ) -> Result<Option<String>> {
        let columns = self.columns(db, table).await?;
        let Some(found) = columns.iter().find(|c| c.name == column) else {
            return Ok(None);
        };
        if found.cast_type.is_some() {
            return Ok(found.cast_type.clone());
        }
        if db.dialect() == crate::error::Dialect::Postgres {
            crate::raw::query::<(i64,)>("SELECT $1::text::regtype::oid::int8")
                .bind(found.sql_type.clone())
                .__in_first(db)
                .await?;
        }
        Ok(cast_type(&found.sql_type, db.dialect()))
    }

    /// Rails `size`: how many entries the cache holds.
    #[must_use]
    pub fn size(&self) -> usize {
        self.file.columns.len()
            + self.file.primary_keys.len()
            + self.file.data_sources.len()
            + self.file.indexes.len()
    }

    /// Rails `clear!`.
    pub fn clear(&mut self) {
        self.file = CacheFile::default();
    }

    /// Rails `clear_data_source_cache!(name)`: forget what is known of one table (the next read asks again).
    pub fn clear_data_source_cache(&mut self, table: &str) {
        self.file.columns.remove(table);
        self.file.primary_keys.remove(table);
        self.file.data_sources.remove(table);
        self.file.indexes.remove(table);
    }

    /// Rails `columns(table)` / `columns_hash(table)`.
    ///
    /// # Errors
    /// The table does not exist (Rails `StatementInvalid`) or is ignored.
    #[boxed]
    pub async fn columns(&mut self, db: &Db, table: &str) -> Result<Vec<CachedColumn>> {
        if let Some(hit) = self.file.columns.get(table) {
            return Ok(hit.clone());
        }
        if self.ignored_table(table) {
            // As the database answers for a table that is not there (Rails: `Table 'professors' doesn't exist`).
            return Err(crate::error::Error::Database(crate::error::DatabaseError {
                code: None,
                message: format!("Table '{table}' doesn't exist"),
                dialect: db.dialect(),
                statement: None,
                connection_pool: None,
                binds: None,
            }));
        }
        let read = super::reflect::Reflect::schema(db).columns(table).await?;
        let columns = read.into_iter().map(|c| cached_column(c, db.dialect()));
        let columns: Vec<CachedColumn> = columns.collect();
        self.file.columns.insert(table.to_owned(), columns.clone());
        Ok(columns)
    }

    /// Rails `primary_keys(table)`: the key columns, `None` for a table that does not exist or has none.
    #[boxed]
    pub async fn primary_keys(&mut self, db: &Db, table: &str) -> Result<Option<Vec<String>>> {
        if let Some(hit) = self.file.primary_keys.get(table) {
            return Ok(hit.clone());
        }
        if self.ignored_table(table) {
            return Ok(None);
        }
        let keys = super::reflect::Reflect::schema(db)
            .primary_key(table)
            .await?;
        let keys = (!keys.is_empty()).then_some(keys);
        self.file
            .primary_keys
            .insert(table.to_owned(), keys.clone());
        Ok(keys)
    }

    /// Rails `indexes(table)`: empty for a table that does not exist or is ignored.
    #[boxed]
    pub async fn indexes(&mut self, db: &Db, table: &str) -> Result<Vec<CachedIndex>> {
        if let Some(hit) = self.file.indexes.get(table) {
            return Ok(hit.clone());
        }
        if self.ignored_table(table) {
            return Ok(Vec::new());
        }
        let read = super::reflect::Reflect::schema(db)
            .indexes(table)
            .await
            .unwrap_or_default();
        let indexes: Vec<CachedIndex> = read
            .into_iter()
            .map(|i| CachedIndex {
                name: i.name,
                columns: i.columns,
                unique: i.unique,
            })
            .collect();
        self.file.indexes.insert(table.to_owned(), indexes.clone());
        Ok(indexes)
    }

    /// Rails `data_source_exists?(name)`: `None` for an ignored table.
    #[boxed]
    pub async fn data_source_exists(&mut self, db: &Db, table: &str) -> Result<Option<bool>> {
        if self.ignored_table(table) {
            return Ok(None);
        }
        if let Some(hit) = self.file.data_sources.get(table) {
            return Ok(Some(*hit));
        }
        let exists = super::reflect::Reflect::schema(db)
            .data_source_exists(table)
            .await?;
        self.file.data_sources.insert(table.to_owned(), exists);
        Ok(Some(exists))
    }

    /// Rails `add(table)`: read everything about one table into the cache.
    #[boxed]
    pub async fn add(&mut self, db: &Db, table: &str) -> Result<()> {
        if self.ignored_table(table) {
            return Ok(());
        }
        self.columns(db, table).await?;
        self.primary_keys(db, table).await?;
        self.indexes(db, table).await?;
        self.data_source_exists(db, table).await?;
        Ok(())
    }

    /// Rails `add_all`: [`add`](Self::add) every table the database has.
    #[boxed]
    pub async fn add_all(&mut self, db: &Db) -> Result<()> {
        for table in super::reflect::Reflect::schema(db).data_sources().await? {
            self.add(db, &table).await?;
        }
        Ok(())
    }

    /// Rails `dump_to(filename)`: fill a fresh cache from `db` ([`add_all`](Self::add_all)) and write it to `path`
    /// with the schema version the database is at, creating the directory; gzip when the path ends in `.gz` (the
    /// same bytes every time).
    #[boxed]
    pub async fn dump_to(&mut self, db: &Db, path: &Path) -> Result<()> {
        self.clear();
        self.file.version = Some(schema_version(&Erased::new(db)).await?);
        self.add_all(db).await?;
        self.write_to(path)
    }

    /// Write what the cache holds now to `path`, as [`dump_to`](Self::dump_to) does after filling it.
    ///
    /// # Errors
    /// The file cannot be written.
    pub fn write_to(&self, path: &Path) -> Result<()> {
        let mut file = self.file.clone();
        for table in &self.ignored {
            file.columns.remove(table);
            file.primary_keys.remove(table);
            file.data_sources.remove(table);
            file.indexes.remove(table);
        }
        let text = serde_json::to_vec_pretty(&file)
            .map_err(|e| crate::error::Error::Configuration(format!("schema cache: {e}")))?;
        let bytes = if is_gzip(path) {
            use std::io::Write as _;
            let mut enc = flate2::GzBuilder::new()
                .mtime(0)
                .write(Vec::new(), flate2::Compression::default());
            enc.write_all(&text)
                .map_err(|e| super::files::io(path, &e))?;
            enc.finish().map_err(|e| super::files::io(path, &e))?
        } else {
            text
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| super::files::io(dir, &e))?;
        }
        std::fs::write(path, bytes).map_err(|e| super::files::io(path, &e))
    }

    /// [`load`](Self::load) for `db`, as Rails' `load!` with `check_schema_cache_dump_version`: `None`, with a
    /// warning in the log, when the file was dumped at another schema version than the database is at.
    ///
    /// # Errors
    /// The file cannot be read or is not a schema cache dump.
    #[boxed]
    pub async fn load_current(db: &Db, path: &Path) -> Result<Option<Self>> {
        let cache = Self::load(path)?;
        let name = path.display().to_string();
        let current = is_current(&Erased::new(db), cache.file.version, &name).await;
        Ok(current.then_some(cache))
    }

    /// Rails `load!` of a dump file (gunzipped when the path ends in `.gz`), whatever schema version it was
    /// dumped at ([`version`](Self::version), [`load_current`](Self::load_current)).
    ///
    /// # Errors
    /// The file cannot be read or is not a schema cache dump.
    pub fn load(path: &Path) -> Result<Self> {
        let raw = std::fs::read(path).map_err(|e| super::files::io(path, &e))?;
        let text = if is_gzip(path) {
            use std::io::Read as _;
            let mut out = Vec::new();
            flate2::read::GzDecoder::new(raw.as_slice())
                .read_to_end(&mut out)
                .map_err(|e| super::files::io(path, &e))?;
            out
        } else {
            raw
        };
        let file: CacheFile = if text.starts_with(b"---") {
            rails_yaml(&text)?
        } else {
            serde_json::from_slice(&text)
                .map_err(|e| crate::error::Error::Configuration(format!("schema cache: {e}")))?
        };
        Ok(Self {
            file,
            ignored: BTreeSet::new(),
        })
    }
}

fn is_gzip(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "gz")
}

/// The type symbol the adapter's type map gives a declared type.
fn cast_type(declared: &str, dialect: crate::error::Dialect) -> Option<String> {
    match dialect {
        crate::error::Dialect::Postgres => Some(super::reflect::rails_type_of(declared)),
        crate::error::Dialect::Sqlite => {
            super::reflect::sqlite_lookup_type(declared).map(str::to_owned)
        }
    }
}

fn cached_column(c: super::reflect::DbColumn, dialect: crate::error::Dialect) -> CachedColumn {
    CachedColumn {
        cast_type: cast_type(&c.sql_type, dialect),
        name: c.name,
        sql_type: c.sql_type,
        null: c.null,
        default: c.default.map(|d| match d {
            super::reflect::DbDefault::Literal(t) | super::reflect::DbDefault::Expression(t) => t,
        }),
        primary_key: c.primary_key,
    }
}

/// Without the `yaml` feature a dump Rails wrote as YAML cannot be read: the answer says which feature to turn on.
#[cfg(not(feature = "yaml"))]
fn rails_yaml(_text: &[u8]) -> crate::error::Result<CacheFile> {
    Err(crate::error::Error::Configuration(
        "schema cache: a YAML dump needs the `yaml` feature of loco-orm".to_owned(),
    ))
}

/// A dump Rails wrote as YAML (`!ruby/object:ActiveRecord::ConnectionAdapters::SchemaCache`): the object tags are
/// dropped and the members read as plain data. `columns_hash` is ignored (a 5.1 dump has no indexes;
/// that table then misses the cache and is read from the database).
#[cfg(feature = "yaml")]
#[allow(clippy::too_many_lines, reason = "one flat sequence of steps")]
fn rails_yaml(text: &[u8]) -> crate::error::Result<CacheFile> {
    use serde_yaml::Value;
    fn plain(v: Value) -> Value {
        match v {
            Value::Tagged(t) => plain(t.value),
            Value::Sequence(items) => Value::Sequence(items.into_iter().map(plain).collect()),
            Value::Mapping(m) => {
                Value::Mapping(m.into_iter().map(|(k, v)| (plain(k), plain(v))).collect())
            }
            other => other,
        }
    }
    fn text_of(v: Option<&Value>) -> Option<String> {
        match v {
            Some(Value::String(s)) => Some(s.clone()),
            Some(Value::Number(n)) => Some(n.to_string()),
            Some(Value::Bool(b)) => Some(b.to_string()),
            _ => None,
        }
    }
    let bad = |e: String| crate::error::Error::Configuration(format!("schema cache: {e}"));
    let root: Value = serde_yaml::from_slice(text).map_err(|e| bad(e.to_string()))?;
    let root = plain(root);
    let member = |name: &str| {
        root.get(name)
            .and_then(Value::as_mapping)
            .cloned()
            .unwrap_or_default()
    };
    let mut file = CacheFile {
        version: text_of(root.get("version")).and_then(|v| v.parse().ok()),
        ..CacheFile::default()
    };
    for (table, v) in member("primary_keys") {
        let Some(table) = text_of(Some(&table)) else {
            continue;
        };
        file.primary_keys
            .insert(table, text_of(Some(&v)).map(|k| vec![k]));
    }
    for (table, v) in member("data_sources") {
        if let Some(table) = text_of(Some(&table)) {
            file.data_sources
                .insert(table, v.as_bool().unwrap_or(false));
        }
    }
    for (table, v) in member("columns") {
        let Some(table) = text_of(Some(&table)) else {
            continue;
        };
        let key = file
            .primary_keys
            .get(&table)
            .cloned()
            .flatten()
            .unwrap_or_default();
        let columns = v
            .as_sequence()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|c| {
                        let name = text_of(c.get("name"))?;
                        Some(CachedColumn {
                            primary_key: key.contains(&name),
                            sql_type: text_of(
                                c.get("sql_type_metadata").and_then(|m| m.get("sql_type")),
                            )
                            .unwrap_or_default(),
                            null: c.get("null").and_then(Value::as_bool).unwrap_or(true),
                            default: text_of(c.get("default")),
                            cast_type: None,
                            name,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        file.columns.insert(table, columns);
    }
    for (table, v) in member("indexes") {
        let Some(table) = text_of(Some(&table)) else {
            continue;
        };
        let indexes = v
            .as_sequence()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|i| {
                        Some(CachedIndex {
                            name: text_of(i.get("name"))?,
                            unique: i.get("unique").and_then(Value::as_bool).unwrap_or(false),
                            columns: i
                                .get("columns")
                                .and_then(Value::as_sequence)
                                .map(|cs| cs.iter().filter_map(|c| text_of(Some(c))).collect())
                                .unwrap_or_default(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        file.indexes.insert(table, indexes);
    }
    Ok(file)
}
