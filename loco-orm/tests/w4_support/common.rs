//! Shared by the `w4_*` tests: databases (SQLite always, Postgres when `ORM_PG_URL` is
//! set, each test in its own schema), migrations from plain functions, and a schema
//! snapshot to compare before and after.

#![allow(dead_code)]

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::{raw, Db, Dialect};

/// A migration whose `change` is a function.
pub struct F(pub fn(&mut Schema));
impl Change for F {
    fn change(&self, s: &mut Schema) {
        (self.0)(s);
    }
}

/// A migration with separate `up` and `down`.
pub struct UpDown(pub fn(&mut Schema), pub fn(&mut Schema));
impl Change for UpDown {
    fn up(&self, s: &mut Schema) {
        (self.0)(s);
    }
    fn down(&self, s: &mut Schema) {
        (self.1)(s);
    }
}

/// A migration that only defines `up`.
pub struct UpOnly(pub fn(&mut Schema));
impl Change for UpOnly {
    fn up(&self, s: &mut Schema) {
        (self.0)(s);
    }
}

/// A migration that runs outside a transaction.
pub struct NoTx(pub fn(&mut Schema));
impl Change for NoTx {
    fn change(&self, s: &mut Schema) {
        (self.0)(s);
    }
    fn transactional(&self) -> bool {
        false
    }
}

pub async fn sqlite() -> Db {
    Db::connect("sqlite::memory:").await.unwrap()
}

/// Whether loco-orm was built with its `sqlite` feature. Asked of the driver: the conformance crate mounts this file
/// and has no such feature of its own. Any other failure to open SQLite is one of the test.
pub async fn has_sqlite() -> bool {
    match Db::connect("sqlite::memory:").await {
        Ok(db) => {
            db.close().await;
            true
        }
        Err(e) if e.to_string().contains("built without the `sqlite` feature") => false,
        Err(e) => panic!("{e}"),
    }
}

/// A Postgres database whose `search_path` is a fresh schema named `name`.
pub async fn pg(name: &str) -> Option<Db> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("ORM_PG_URL not set: skipping the Postgres half of {name}");
        return None;
    };
    let admin = Db::connect(&url).await.unwrap();
    raw::execute(&format!("DROP SCHEMA IF EXISTS {name} CASCADE"))
        .run()
        .on(&admin)
        .await
        .unwrap();
    raw::execute(&format!("CREATE SCHEMA {name}"))
        .run()
        .on(&admin)
        .await
        .unwrap();
    admin.close().await;
    let sep = if url.contains('?') { '&' } else { '?' };
    Some(
        Db::connect(&format!("{url}{sep}options=-c%20search_path%3D{name}"))
            .await
            .unwrap(),
    )
}

/// A Postgres database of the test's own, fresh, named `orm_own_<name>`, and its URL. For a test of what a
/// database has one of: the migrator's lock, `public`, its enum types. Tests of other files and
/// other processes use those of the shared database at the same time.
pub async fn pg_database(name: &str) -> Option<(Db, String)> {
    let Ok(url) = pg_server_url() else {
        eprintln!("ORM_PG_URL not set: skipping the Postgres half of {name}");
        return None;
    };
    let (server, options) = match url.split_once('?') {
        Some((server, options)) => (server, format!("?{options}")),
        None => (url.as_str(), String::new()),
    };
    let (server, _) = server.rsplit_once('/').unwrap();
    let url = format!("{server}/orm_own_{name}{options}");
    Db::drop_database_forced(&url).await.unwrap();
    Db::create_database(&url, None).await.unwrap();
    Some((Db::connect(&url).await.unwrap(), url))
}

/// `ORM_PG_URL` with its `search_path` set to a fresh schema of this call's own, then `public`
/// (where the extensions live). Tests read Postgres through this, never the variable itself, so
/// nothing they create lands in `public`; `no_test_reads_orm_pg_url_directly` enforces it.
/// The schema is `orm_iso_<pid>`, one per test process (as `public` was shared before); the first
/// call drops those whose process is gone and puts the shared extensions back in `public`.
pub fn pg_url() -> Result<String, std::env::VarError> {
    static URL: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let url = pg_server_url()?;
    Ok(URL.get_or_init(|| make_iso_schema(url)).clone())
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "the signature matches its callers, which pass owned values"
)]
fn make_iso_schema(url: String) -> String {
    let pid = std::process::id();
    let name = format!("orm_iso_{pid}");
    let admin_url = url.clone();
    let schema = name.clone();
    // The caller may be inside a runtime that must not block on itself: do the DDL on a
    // thread with a runtime of its own.
    std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async move {
                let admin = Db::connect(&admin_url).await.unwrap();
                let stale: Vec<(String,)> = raw::query(
                    "SELECT nspname FROM pg_namespace WHERE nspname LIKE 'orm\\_iso\\_%'",
                )
                .all()
                .on(&admin)
                .await
                .unwrap_or_default();
                for (s,) in stale {
                    let owner = s.split('_').nth(2).and_then(|p| p.parse::<u32>().ok());
                    if owner.is_some_and(|p| {
                        p == pid || !std::path::Path::new(&format!("/proc/{p}")).exists()
                    }) {
                        // Another process may be sweeping it too.
                        let _ = raw::execute(&format!("DROP SCHEMA IF EXISTS {s} CASCADE"))
                            .run()
                            .on(&admin)
                            .await;
                    }
                }
                // A test that drops and re-enables an extension re-creates it in its own schema;
                // the sweep above dropped those, so later processes find them in `public` again.
                for ext in ["hstore", "ltree", "citext", "pgcrypto", "uuid-ossp"] {
                    let _ = raw::execute(&format!(
                        "CREATE EXTENSION IF NOT EXISTS \"{ext}\" SCHEMA public"
                    ))
                    .run()
                    .on(&admin)
                    .await;
                }
                raw::execute(&format!("CREATE SCHEMA {schema}"))
                    .run()
                    .on(&admin)
                    .await
                    .unwrap();
                admin.close().await;
            });
    })
    .join()
    .unwrap();
    let sep = if url.contains('?') { '&' } else { '?' };
    format!("{url}{sep}options=-c%20search_path%3D{name}%2Cpublic")
}

/// [`pg_url`] narrowed to the calling test: libtest runs each test on a thread named after it, and
/// this gives that thread a schema of its own, `orm_iso_<pid>_t<n>` (swept with the process's
/// schemas). Tests in different files then never meet in one `schema_migrations` or table, which
/// their per-file `Serial` locks alone did not prevent. A test on an unnamed or `main` thread
/// (`--test-threads=1`) gets the process schema, as with [`pg_url`]. A test that creates an extension
/// keeps [`pg_url`]: `CREATE EXTENSION` puts the extension's types in the first schema on the path,
/// and an extension exists once per database, so in a test's own schema the next test could not see it.
#[allow(
    clippy::significant_drop_tightening,
    reason = "the guard is held for the whole body on purpose"
)]
pub fn pg_test_url() -> Result<String, std::env::VarError> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static URLS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    let process = pg_url()?;
    let thread = std::thread::current();
    let Some(test) = thread.name().filter(|n| *n != "main") else {
        return Ok(process);
    };
    let mut urls = URLS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let urls = urls.get_or_insert_with(HashMap::new);
    if let Some(url) = urls.get(test) {
        return Ok(url.clone());
    }
    let base = pg_server_url()?;
    let name = format!("orm_iso_{}_t{}", std::process::id(), urls.len());
    let admin_url = base.clone();
    let schema = name.clone();
    std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async move {
                let admin = Db::connect(&admin_url).await.unwrap();
                raw::execute(&format!("CREATE SCHEMA {schema}"))
                    .run()
                    .on(&admin)
                    .await
                    .unwrap();
                admin.close().await;
            });
    })
    .join()
    .unwrap();
    let sep = if base.contains('?') { '&' } else { '?' };
    let url = format!("{base}{sep}options=-c%20search_path%3D{name}%2Cpublic");
    urls.insert(test.to_owned(), url.clone());
    Ok(url)
}

/// The bare `ORM_PG_URL`, for a test that makes its own database or schema and writes nothing
/// to `public`.
pub fn pg_server_url() -> Result<String, std::env::VarError> {
    std::env::var("ORM_PG_URL")
}

/// SQLite when it is built in, then Postgres when configured.
pub async fn dbs(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    if has_sqlite().await {
        out.push(sqlite().await);
    }
    out.extend(pg(name).await);
    out
}

pub fn two(base: impl Change, op: impl Change) -> Migrations {
    Migrations::new().add(1, "base", base).add(2, "op", op)
}

const SQLITE_SNAPSHOT: &str = "\
SELECT 'col|' || m.name || '|' || p.name || '|' || p.type || '|' || p.\"notnull\" || '|' \
       || coalesce(p.dflt_value, '') || '|' || p.pk \
  FROM sqlite_master m, pragma_table_info(m.name) p \
 WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite_%' AND m.name <> 'schema_migrations' \
UNION ALL \
SELECT 'idx|' || m.name || '|' || il.name || '|' || il.\"unique\" || '|' || il.partial || '|' \
       || coalesce((SELECT group_concat(ii.name) FROM pragma_index_info(il.name) ii), '') \
  FROM sqlite_master m, pragma_index_list(m.name) il \
 WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite_%' AND m.name <> 'schema_migrations' \
UNION ALL \
SELECT 'fk|' || m.name || '|' || f.\"table\" || '|' || f.\"from\" || '|' || coalesce(f.\"to\", '') \
       || '|' || f.on_delete \
  FROM sqlite_master m, pragma_foreign_key_list(m.name) f \
 WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite_%' \
UNION ALL \
SELECT 'checks|' || name || '|' || ((length(sql) - length(replace(sql, 'CHECK', ''))) / 5) \
  FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' \
UNION ALL \
SELECT 'view|' || name FROM sqlite_master WHERE type = 'view' \
ORDER BY 1";

// PostgreSQL 18 lists NOT NULL as a constraint and names it itself; the name keeps the column's old one
// through a rename, so it is left out.
const PG_SNAPSHOT: &str = "\
SELECT 'col|' || table_name || '|' || column_name || '|' || data_type || '|' || is_nullable \
       || '|' || coalesce(column_default, '') || '|' || is_identity \
  FROM information_schema.columns \
 WHERE table_schema = current_schema() AND table_name <> 'schema_migrations' \
UNION ALL \
SELECT 'idx|' || tablename || '|' || indexname || '|' || indexdef FROM pg_indexes \
 WHERE schemaname = current_schema() AND tablename <> 'schema_migrations' \
UNION ALL \
SELECT 'con|' || c.conrelid::regclass::text || '|' \
       || CASE c.contype WHEN 'n' THEN '' ELSE c.conname END || '|' \
       || pg_get_constraintdef(c.oid) \
  FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace \
 WHERE n.nspname = current_schema() AND c.conrelid::regclass::text <> 'schema_migrations' \
UNION ALL \
SELECT 'enum|' || t.typname || '|' || string_agg(e.enumlabel, ',' ORDER BY e.enumsortorder) \
  FROM pg_type t JOIN pg_enum e ON e.enumtypid = t.oid \
  JOIN pg_namespace n ON n.oid = t.typnamespace \
 WHERE n.nspname = current_schema() GROUP BY t.typname \
UNION ALL \
SELECT 'view|' || table_name || '|' || view_definition FROM information_schema.views \
 WHERE table_schema = current_schema() \
ORDER BY 1";

/// Tables, columns, indexes, constraints, enum types and views, one line each.
pub async fn snapshot(db: &Db) -> Vec<String> {
    let sql = match db.dialect() {
        Dialect::Postgres => PG_SNAPSHOT,
        _ => SQLITE_SNAPSHOT,
    };
    let rows: Vec<(String,)> = raw::query(sql).all().on(db).await.unwrap();
    rows.into_iter().map(|(line,)| line).collect()
}

/// Apply `base`, snapshot, apply `op`, check that it changed the schema, revert it,
/// and check the schema is back to the snapshot (§10.2).
pub async fn round_trip(db: &Db, base: impl Change, op: impl Change) {
    round_trip_if(db, base, op, true).await;
}

/// `round_trip`, where `changes` says whether the operation is visible in the
/// snapshot on this database (enum types are not, on SQLite).
pub async fn round_trip_if(db: &Db, base: impl Change, op: impl Change, changes: bool) {
    let migrator = Migrator::new(db, two(base, op));
    migrator.up_to(1).await.unwrap();
    let before = snapshot(db).await;
    let applied = migrator.up().await.unwrap();
    assert_eq!(applied.len(), 1, "{:?}", db.dialect());
    let during = snapshot(db).await;
    if changes {
        assert_ne!(
            before,
            during,
            "the operation changed nothing on {:?}",
            db.dialect()
        );
    }
    let reverted = migrator.down(1).await.unwrap();
    assert_eq!(reverted.len(), 1);
    let after = snapshot(db).await;
    assert_eq!(
        before,
        after,
        "down did not restore the schema on {:?}",
        db.dialect()
    );
}
