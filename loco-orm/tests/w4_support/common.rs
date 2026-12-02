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

/// A Postgres database whose `search_path` is a fresh schema named `name`.
pub async fn pg(name: &str) -> Option<Db> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("ORM_PG_URL not set: skipping the Postgres half of {name}");
        return None;
    };
    let admin = Db::connect(&url).await.unwrap();
    raw::execute(&format!("DROP SCHEMA IF EXISTS {name} CASCADE"))
        .run(&admin)
        .await
        .unwrap();
    raw::execute(&format!("CREATE SCHEMA {name}"))
        .run(&admin)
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

/// SQLite, then Postgres when configured.
pub async fn dbs(name: &str) -> Vec<Db> {
    let mut out = vec![sqlite().await];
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

const PG_SNAPSHOT: &str = "\
SELECT 'col|' || table_name || '|' || column_name || '|' || data_type || '|' || is_nullable \
       || '|' || coalesce(column_default, '') || '|' || is_identity \
  FROM information_schema.columns \
 WHERE table_schema = current_schema() AND table_name <> 'schema_migrations' \
UNION ALL \
SELECT 'idx|' || tablename || '|' || indexname || '|' || indexdef FROM pg_indexes \
 WHERE schemaname = current_schema() AND tablename <> 'schema_migrations' \
UNION ALL \
SELECT 'con|' || c.conrelid::regclass::text || '|' || c.conname || '|' \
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
    let rows: Vec<(String,)> = raw::query(sql).all(db).await.unwrap();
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
