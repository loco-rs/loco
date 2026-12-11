//! The schema cache's column reads (Rails `schema_cache.columns_hash`, `add_all`; D1906). They
//! live under `migrate` because they read through [`Reflect`](super::reflect::Reflect); `exec`
//! keeps the cache itself.

use std::sync::Arc;

use crate::error::Result;
use crate::exec::CachedColumn;
use crate::exec::Db;

impl Db {
    /// Rails `schema_cache.columns_hash(table)`: the table's columns, read once and kept until
    /// [`Db::reset_column_information`], a `create_table` / `drop_table` / `rename_table`, or
    /// [`Db::clear_schema_cache`]. An `ALTER TABLE .. ADD COLUMN` does not refresh it.
    ///
    /// # Errors
    /// The read of the table's columns failed.
    pub async fn columns_hash(&self, table: &str) -> Result<Arc<Vec<CachedColumn>>> {
        if let Some(hit) = self.cached_table_columns(table) {
            return Ok(hit);
        }
        let read = super::reflect::Reflect::schema(self).columns(table).await?;
        let columns: Vec<CachedColumn> = read
            .into_iter()
            .map(|c| CachedColumn {
                name: c.name,
                sql_type: c.sql_type,
                null: c.null,
                default: c.default.map(|d| match d {
                    super::reflect::DbDefault::Literal(t)
                    | super::reflect::DbDefault::Expression(t) => t,
                }),
                primary_key: c.primary_key,
            })
            .collect();
        let columns = Arc::new(columns);
        self.store_table_columns(table, Arc::clone(&columns));
        Ok(columns)
    }

    /// Rails `schema_cache.columns_hash?(table)`: whether [`Db::columns_hash`] has read `table` already
    /// (a `data_source_exists?` check does not).
    #[must_use]
    pub fn columns_hash_cached(&self, table: &str) -> bool {
        self.cached_table_columns(table).is_some()
    }

    /// Rails `schema_cache.add_all`, which `dump_to` runs first: read the columns of every table
    /// into the cache, so [`Db::dump_schema_cache`] holds the whole schema.
    ///
    /// # Errors
    /// A read of the table list or of a table's columns failed.
    pub async fn add_all_to_schema_cache(&self) -> Result<()> {
        for table in super::reflect::Reflect::schema(self).tables().await? {
            self.columns_hash(&table).await?;
        }
        Ok(())
    }

    /// Rails `Model.column_names` over a table: the names of [`Db::columns_hash`].
    ///
    /// # Errors
    /// The read of the table's columns failed.
    pub async fn column_names(&self, table: &str) -> Result<Vec<String>> {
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
    pub name: String,
    pub columns: Vec<String>,
    pub unique: bool,
}

/// The dump a [`SchemaCache`] reads and writes (Rails writes YAML or Marshal; this is the same content in JSON).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct CacheFile {
    version: u32,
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

    /// Rails `columns_hash?(table)`.
    #[must_use]
    pub fn columns_hash_cached(&self, table: &str) -> bool {
        self.cached(table)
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
            }));
        }
        let read = super::reflect::Reflect::schema(db).columns(table).await?;
        let columns: Vec<CachedColumn> = read.into_iter().map(cached_column).collect();
        self.file.columns.insert(table.to_owned(), columns.clone());
        Ok(columns)
    }

    /// Rails `primary_keys(table)`: the key columns, `None` for a table that does not exist or has none.
    ///
    /// # Errors
    /// The read failed.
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
    ///
    /// # Errors
    /// The read failed.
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
    ///
    /// # Errors
    /// The read failed.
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
    ///
    /// # Errors
    /// A read failed.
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
    ///
    /// # Errors
    /// A read failed.
    pub async fn add_all(&mut self, db: &Db) -> Result<()> {
        for table in super::reflect::Reflect::schema(db).data_sources().await? {
            self.add(db, &table).await?;
        }
        Ok(())
    }

    /// Rails `dump_to(filename)`: fill the cache from `db` ([`add_all`](Self::add_all)) and write it to `path`,
    /// creating the directory; gzip when the path ends in `.gz` (the same bytes every time).
    ///
    /// # Errors
    /// A read or the write failed.
    pub async fn dump_to(&mut self, db: &Db, path: &Path) -> Result<()> {
        self.add_all(db).await?;
        let mut file = self.file.clone();
        file.version = 1;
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

    /// Rails `load!` of a dump file (gunzipped when the path ends in `.gz`).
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
        let file: CacheFile = serde_json::from_slice(&text)
            .map_err(|e| crate::error::Error::Configuration(format!("schema cache: {e}")))?;
        Ok(Self {
            file,
            ignored: BTreeSet::new(),
        })
    }
}

fn is_gzip(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "gz")
}

fn cached_column(c: super::reflect::DbColumn) -> CachedColumn {
    CachedColumn {
        name: c.name,
        sql_type: c.sql_type,
        null: c.null,
        default: c.default.map(|d| match d {
            super::reflect::DbDefault::Literal(t) | super::reflect::DbDefault::Expression(t) => t,
        }),
        primary_key: c.primary_key,
    }
}
