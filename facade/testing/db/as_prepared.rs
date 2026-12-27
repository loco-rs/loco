//! Whether the shared `PostgreSQL` test database is still as a test process left it.
//!
//! `dangerously_recreate` drops every table. A process that did so while the tests of another one
//! run would take their tables away, so a database whose schema and rows are what the migrations
//! and fixtures made is used as it is. Rails' `maintain_test_schema` loads the schema again only
//! when it changed, too.

use std::{
    fmt::Write as _,
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
};

use loco_orm::{
    migrate::{Direction, InternalMetadata, Migrator},
    raw, Db,
};

use crate::app::object::AnyApp;

const KEY: &str = "loco_test_database";

/// What the database is made from: the SQL of the migrations and the fixture files. `None` when
/// a migration can only be planned against a live database.
pub fn source(hooks: AnyApp, db: &Db, fixtures: &Path) -> Option<String> {
    let mut hash = DefaultHasher::new();
    env!("CARGO_PKG_VERSION").hash(&mut hash);
    Migrator::new(db, hooks.migrations())
        .plan(Direction::Up, db.dialect())
        .ok()?
        .hash(&mut hash);
    let mut files: Vec<_> = std::fs::read_dir(fixtures)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect();
    files.sort();
    for file in files {
        file.file_name().hash(&mut hash);
        std::fs::read(&file).ok()?.hash(&mut hash);
    }
    Some(format!("{:016x}", hash.finish()))
}

/// Whether `db` was made from `source` and nothing in it changed since.
pub async fn is_current(db: &Db, source: &str) -> bool {
    let Ok(stored) = InternalMetadata::new().get(db, KEY).await else {
        return false;
    };
    match (stored, content(db).await) {
        (Some(stored), Ok(content)) => stored == format!("{source} {content}"),
        _ => false,
    }
}

/// Note what `db` holds now, made from `source`.
pub async fn note(db: &Db, source: &str) {
    if let Ok(content) = content(db).await {
        let value = format!("{source} {content}");
        if let Err(error) = InternalMetadata::new().set(db, KEY, &value).await {
            tracing::debug!(%error, "the test database is prepared again by the next process");
        }
    }
}

/// A hash of the columns and the rows of every table on the search path.
#[allow(clippy::collection_is_never_read, reason = "read by its hash")]
async fn content(db: &Db) -> loco_orm::Result<String> {
    let mut hash = DefaultHasher::new();
    let columns: Vec<(String,)> = raw::query(
        "SELECT concat_ws(' ', table_name, column_name, data_type, is_nullable, column_default) \
         FROM information_schema.columns WHERE table_schema = ANY (current_schemas(false)) \
         ORDER BY table_name, ordinal_position",
    )
    .all()
    .on(db)
    .await?;
    columns.hash(&mut hash);
    let tables: Vec<(String,)> = raw::query(
        "SELECT quote_ident(schemaname) || '.' || quote_ident(tablename) FROM pg_tables \
         WHERE schemaname = ANY (current_schemas(false)) AND tablename <> 'ar_internal_metadata' \
         ORDER BY 1",
    )
    .all()
    .on(db)
    .await?;
    let mut rows = String::new();
    for (table,) in &tables {
        if !rows.is_empty() {
            rows.push_str(" UNION ALL ");
        }
        let _ = write!(
            rows,
            "SELECT md5(string_agg(md5(t::text), '' ORDER BY md5(t::text))) FROM {table} t"
        );
    }
    if !rows.is_empty() {
        let rows: Vec<(Option<String>,)> = raw::query(&rows).all().on(db).await?;
        rows.hash(&mut hash);
    }
    Ok(format!("{:016x}", hash.finish()))
}
