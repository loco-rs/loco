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
