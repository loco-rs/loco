//! `ar_internal_metadata` (Rails `InternalMetadata`): a small key/value table next to
//! `schema_migrations`. A [`Migrator`](super::Migrator) given an environment writes
//! `environment` there each time it runs, so a task that would destroy data can tell which
//! environment the database was made for.

use loco_orm_macros::boxed;

use crate::error::{Dialect, Error, Result};
use crate::exec::{AsPrimary, Erased, Executor, Primary};
use crate::raw;
use crate::render::ddl::quote;

/// Where the metadata lives and whether it is kept (Rails `use_metadata_table`). The table is
/// `ar_internal_metadata` unless [`table`](Self::table) says otherwise; a value, not a handle:
/// every call takes the executor to ask.
#[derive(Clone, Debug)]
pub struct InternalMetadata {
    pub(super) table: String,
    enabled: bool,
}

impl Default for InternalMetadata {
    fn default() -> Self {
        Self::new()
    }
}

impl InternalMetadata {
    /// `ar_internal_metadata`, enabled.
    #[must_use]
    pub fn new() -> Self {
        Self {
            table: "ar_internal_metadata".to_owned(),
            enabled: true,
        }
    }

    /// Another table name (Rails `internal_metadata_table_name`).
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

    pub(super) fn named_with_names(mut self, names: &super::TableNames) -> Self {
        self.table = names.table(&self.table);
        self
    }

    /// Keep no metadata (Rails `use_metadata_table: false`): nothing is created or
    /// written, and every read is `None`.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// The table's name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.table
    }

    /// Whether the metadata is kept.
    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// `CREATE TABLE IF NOT EXISTS`: `key`, `value`, `created_at`, `updated_at`. Nothing when
    /// the metadata is disabled.
    pub async fn create_table<E: Primary>(&self, db: &E) -> Result<()> {
        if !self.enabled {
            return Ok(());
        }
        self.note(db.__hooks());
        let timestamp = if db.dialect() == Dialect::Postgres {
            "timestamp(6)"
        } else {
            "datetime(6)"
        };
        raw::execute(&format!(
            "CREATE TABLE IF NOT EXISTS {} (key varchar NOT NULL PRIMARY KEY, value varchar, \
             created_at {timestamp} NOT NULL, updated_at {timestamp} NOT NULL)",
            quote(&self.table)
        ))
        .__in_run(db)
        .await
        .map(|_| ())
    }

    /// `DROP TABLE IF EXISTS`.
    pub async fn drop_table<E: Primary>(&self, db: &E) -> Result<()> {
        raw::execute(&format!("DROP TABLE IF EXISTS {}", quote(&self.table)))
            .__in_run(db)
            .await
            .map(|_| ())
    }

    /// Whether the table is there. `false` when the metadata is disabled.
    pub async fn table_exists<E: Executor>(&self, db: &E) -> Result<bool> {
        self.table_exists_on(Erased::new(db)).await
    }

    #[boxed]
    async fn table_exists_on(&self, db: Erased<'_>) -> Result<bool> {
        use crate::migrate::reflect::Reflect;

        if !self.enabled {
            return Ok(false);
        }
        db.schema().table_exists(&self.table).await
    }

    /// The value stored under `key` (Rails `metadata[:key]`). `None` when there is none, the
    /// table is missing, or the metadata is disabled.
    pub async fn get<E: Executor>(&self, db: &E, key: &str) -> Result<Option<String>> {
        self.get_on(Erased::new(db), key).await
    }

    #[boxed]
    async fn get_on(&self, db: Erased<'_>, key: &str) -> Result<Option<String>> {
        if !self.table_exists_on(db).await? {
            return Ok(None);
        }
        let ph = super::runner::placeholder(db.dialect(), 1);
        let row: Option<(Option<String>,)> = raw::query(&format!(
            "SELECT value FROM {} WHERE key = {ph}",
            quote(&self.table)
        ))
        .bind(key.to_owned())
        .__in_first(&db)
        .await?;
        Ok(row.and_then(|r| r.0))
    }

    /// Store `value` under `key` (Rails `metadata[:key] = value`): added, changed, or left
    /// alone when it is already that value (`updated_at` stays). Nothing when disabled.
    pub async fn set<E: Primary>(&self, db: &E, key: &str, value: &str) -> Result<()> {
        self.set_on(Erased::new(db), key, value).await
    }

    /// The tasks on the database leave the table alone from now on, whatever its name.
    fn note(&self, hooks: Option<&std::sync::Arc<crate::exec::Hooks>>) {
        if let Some(hooks) = hooks {
            hooks.own_tables.note_written(&self.table);
        }
    }

    #[boxed]
    async fn set_on(&self, db: Erased<'_>, key: &str, value: &str) -> Result<()> {
        if !self.enabled {
            return Ok(());
        }
        self.note(db.__hooks());
        let dialect = db.dialect();
        let table = quote(&self.table);
        let now = chrono::Utc::now().naive_utc();
        let mut held = self.get_on(db, key).await?;
        if held.is_none() {
            let added = raw::execute(&format!(
                "INSERT INTO {table} (key, value, created_at, updated_at) VALUES ({}, {}, {}, {})",
                super::runner::placeholder(dialect, 1),
                super::runner::placeholder(dialect, 2),
                super::runner::placeholder(dialect, 3),
                super::runner::placeholder(dialect, 4)
            ))
            .bind(key.to_owned())
            .bind(value.to_owned())
            .bind(now)
            .bind(now)
            .__in_run(&AsPrimary::over(&db))
            .await;
            match added {
                // SQLite has no lock for a whole run: another one has added it meanwhile.
                Err(Error::UniqueViolation(_)) if dialect == Dialect::Sqlite => {
                    held = self.get_on(db, key).await?;
                }
                added => return added.map(|_| ()),
            }
        }
        if held.as_deref() == Some(value) {
            return Ok(());
        }
        raw::execute(&format!(
            "UPDATE {table} SET value = {}, updated_at = {} WHERE key = {}",
            super::runner::placeholder(dialect, 1),
            super::runner::placeholder(dialect, 2),
            super::runner::placeholder(dialect, 3)
        ))
        .bind(value.to_owned())
        .bind(now)
        .bind(key.to_owned())
        .__in_run(&AsPrimary::over(&db))
        .await
        .map(|_| ())
    }

    /// When `key` was last written (`updated_at`).
    pub async fn updated_at<E: Executor>(
        &self,
        db: &E,
        key: &str,
    ) -> Result<Option<chrono::NaiveDateTime>> {
        if !self.table_exists(db).await? {
            return Ok(None);
        }
        let ph = super::runner::placeholder(db.dialect(), 1);
        let row: Option<(chrono::NaiveDateTime,)> = raw::query(&format!(
            "SELECT updated_at FROM {} WHERE key = {ph}",
            quote(&self.table)
        ))
        .bind(key.to_owned())
        .__in_first(db)
        .await?;
        Ok(row.map(|r| r.0))
    }

    /// `delete_all_entries`: every key.
    pub async fn delete_all_entries<E: Primary>(&self, db: &E) -> Result<()> {
        if !self.table_exists(db).await? {
            return Ok(());
        }
        raw::execute(&format!("DELETE FROM {}", quote(&self.table)))
            .__in_run(db)
            .await
            .map(|_| ())
    }

    /// What a run does when it starts: create the table and store the environment. A stored one
    /// that `kept` names is left alone and returned.
    pub(super) async fn record_environment<E: Primary>(
        &self,
        db: &E,
        environment: &str,
        kept: &[String],
    ) -> Result<Option<String>> {
        self.create_table(db).await?;
        if !kept.is_empty()
            && let Some(stored) = self.get(db, "environment").await?
        {
            if stored == environment {
                return Ok(None);
            }
            if kept.contains(&stored) {
                return Ok(Some(stored));
            }
        }
        self.set(db, "environment", environment).await?;
        Ok(None)
    }
}
