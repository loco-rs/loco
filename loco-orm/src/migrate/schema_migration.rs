//! A ledger of text versions (Rails `ActiveRecord::SchemaMigration`, D1832): the Rails
//! `schema_migrations` table is `version varchar NOT NULL PRIMARY KEY`, and a caller creates it
//! and writes it on whatever executor it holds, a transaction included. Like
//! [`InternalMetadata`](super::InternalMetadata) it is a value: every call takes the executor.
//!
//! The [`Migrator`](super::Migrator)'s own ledger keeps a numeric version with the progress
//! columns loco-orm adds (`name`, `dirty`, `completed_operations`); this one is the plain Rails
//! shape, for tools that read or write versions as text.

use crate::error::{Dialect, Result};
use crate::exec::{Executor, Primary};
use crate::raw;
use crate::render::ddl::quote;

/// Where the text versions live: `schema_migrations` unless [`table`](Self::table) says otherwise.
#[derive(Clone, Debug)]
pub struct SchemaMigration {
    table: String,
}

impl Default for SchemaMigration {
    fn default() -> Self {
        Self::new()
    }
}

impl SchemaMigration {
    /// `schema_migrations`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            table: "schema_migrations".to_owned(),
        }
    }

    /// Another table name (Rails `schema_migrations_table_name`).
    #[must_use]
    pub fn table(mut self, name: &str) -> Self {
        name.clone_into(&mut self.table);
        self
    }

    /// Table name with `prefix` and `suffix` around it (Rails `table_name_prefix` /
    /// `table_name_suffix`).
    #[must_use]
    pub fn named_with(mut self, prefix: &str, suffix: &str) -> Self {
        self.table = format!("{prefix}{}{suffix}", self.table);
        self
    }

    /// The table's name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.table
    }

    fn ph(dialect: Dialect) -> &'static str {
        if dialect == Dialect::Postgres {
            "$1"
        } else {
            "?"
        }
    }

    /// `CREATE TABLE IF NOT EXISTS (version varchar NOT NULL PRIMARY KEY)`.
    ///
    /// # Errors
    /// The database error.
    pub async fn create_table<E: Primary>(&self, db: &E) -> Result<()> {
        raw::execute(&format!(
            "CREATE TABLE IF NOT EXISTS {} (version varchar NOT NULL PRIMARY KEY)",
            quote(&self.table)
        ))
        .__in_run(db)
        .await
        .map(|_| ())
    }

    /// `DROP TABLE IF EXISTS`.
    ///
    /// # Errors
    /// The database error.
    pub async fn drop_table<E: Primary>(&self, db: &E) -> Result<()> {
        raw::execute(&format!("DROP TABLE IF EXISTS {}", quote(&self.table)))
            .__in_run(db)
            .await
            .map(|_| ())
    }

    /// Whether the table is there.
    ///
    /// # Errors
    /// The database error.
    pub async fn table_exists<E: Executor>(&self, db: &E) -> Result<bool> {
        use crate::migrate::reflect::Reflect;
        db.schema().table_exists(&self.table).await
    }

    /// Record `version` (Rails `create_version`) and return it. Recording a version twice is
    /// an error, as the primary key says.
    ///
    /// # Errors
    /// The database error.
    pub async fn create_version<E: Primary>(&self, db: &E, version: &str) -> Result<String> {
        raw::execute(&format!(
            "INSERT INTO {} (version) VALUES ({})",
            quote(&self.table),
            Self::ph(db.dialect())
        ))
        .bind(version.to_owned())
        .__in_run(db)
        .await?;
        Ok(version.to_owned())
    }

    /// Forget `version` (Rails `delete_version`): whether a row went.
    ///
    /// # Errors
    /// The database error.
    pub async fn delete_version<E: Primary>(&self, db: &E, version: &str) -> Result<bool> {
        let removed = raw::execute(&format!(
            "DELETE FROM {} WHERE version = {}",
            quote(&self.table),
            Self::ph(db.dialect())
        ))
        .bind(version.to_owned())
        .__in_run(db)
        .await?;
        Ok(removed > 0)
    }

    /// Whether `version` is recorded (Rails `exists?(version:)`).
    ///
    /// # Errors
    /// The database error.
    pub async fn version_exists<E: Executor>(&self, db: &E, version: &str) -> Result<bool> {
        let row: Option<(String,)> = raw::query(&format!(
            "SELECT version FROM {} WHERE version = {}",
            quote(&self.table),
            Self::ph(db.dialect())
        ))
        .bind(version.to_owned())
        .__in_first(db)
        .await?;
        Ok(row.is_some())
    }

    /// Every recorded version, as text, in version order (Rails `versions`).
    ///
    /// # Errors
    /// The database error.
    pub async fn versions<E: Executor>(&self, db: &E) -> Result<Vec<String>> {
        let rows: Vec<(String,)> = raw::query(&format!(
            "SELECT version FROM {} ORDER BY version",
            quote(&self.table)
        ))
        .__in_all(db)
        .await?;
        Ok(rows.into_iter().map(|r| r.0).collect())
    }
}

/// `schema_migration.normalize_migration_number(number)` (`ActiveRecord::Schema`): the number read
/// as an integer (Ruby's `String#to_i`: leading zeros and a stray suffix dropped) and written with at
/// least three digits (`"%.3d"`), so `"2"` is `"002"` and `"0000118"` is `"118"`.
#[must_use]
pub fn normalize_migration_number(number: &str) -> String {
    let n = crate::types::cast::integer(number).unwrap_or(0);
    format!("{n:03}")
}

#[cfg(test)]
mod normalize_tests {
    use super::normalize_migration_number as normalize;

    #[test]
    fn pads_to_three_and_keeps_long_versions() {
        assert_eq!(normalize("0000118"), "118");
        assert_eq!(normalize("2"), "002");
        assert_eq!(normalize("20131219224947"), "20131219224947");
    }
}
