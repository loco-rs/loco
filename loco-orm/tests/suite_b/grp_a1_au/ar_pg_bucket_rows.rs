//! Id-named rows for the small PostgreSQL buckets (unit AR, D2024): `serial_test`, `enum_test`
//! (`drop_enum`, schema scoping), `invertible_migration_test` (enum revert) and both
//! `collation_test` files. Each test is named after its manifest id and asks the question the
//! Rails test asked. PostgreSQL rows run when `ORM_PG_URL` is set; the SQLite collation rows
//! always run.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
#![allow(non_snake_case)]

use super::common;
use super::scratch;

use common::{two, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Change, Collation, Migrations, Migrator};
use loco_orm::prelude::*;
use loco_orm::raw;

static PG_LOCK: scratch::Serial = scratch::Serial::new("ar_pg_bucket_rows_PG_LOCK");

async fn pg() -> Option<Db> {
    let url = crate::common::pg_server_url().ok()?;
    Some(Db::connect(&url).await.unwrap())
}

async fn exec(db: &Db, sql: &str) {
    let _ = raw::execute(sql).run().on(db).await;
}

// ---- serial_test ------------------------------------------------------------------------
async fn serial_flags(db: &Db, table: &str) -> Vec<(String, String, bool)> {
    db.schema()
        .table(table)
        .await
        .unwrap()
        .unwrap()
        .columns
        .iter()
        .map(|c| (c.name.clone(), c.sql_type.clone(), c.serial))
        .collect()
}

async fn serial_table(db: &Db, table: &str, ddl: &str) -> Vec<(String, String, bool)> {
    exec(db, &format!("DROP TABLE IF EXISTS \"{table}\"")).await;
    raw::execute(ddl).run().on(db).await.unwrap();
    let out = serial_flags(db, table).await;
    exec(db, &format!("DROP TABLE \"{table}\"")).await;
    out
}

#[tokio::test]
async fn adapters__postgresql__serial__test_serial_column() {
    let Some(db) = pg().await else { return };
    let f = serial_table(
        &db,
        "arb_serials",
        "CREATE TABLE arb_serials (seq serial, serials_id integer DEFAULT nextval('arb_serials_seq_seq'))",
    )
    .await;
    assert_eq!(f[0], ("seq".into(), "integer".into(), true));
}

#[tokio::test]
async fn adapters__postgresql__serial__test_not_serial_column() {
    let Some(db) = pg().await else { return };
    let f = serial_table(
        &db,
        "arb_serials2",
        "CREATE TABLE arb_serials2 (seq serial, serials_id integer DEFAULT nextval('arb_serials2_seq_seq'))",
    )
    .await;
    assert_eq!(f[1], ("serials_id".into(), "integer".into(), false));
}

#[tokio::test]
async fn adapters__postgresql__serial__test_bigserial_column() {
    let Some(db) = pg().await else { return };
    let f = serial_table(
        &db,
        "arb_big",
        "CREATE TABLE arb_big (seq bigserial, serials_id bigint DEFAULT nextval('arb_big_seq_seq'))",
    )
    .await;
    assert_eq!(f[0], ("seq".into(), "bigint".into(), true));
}

#[tokio::test]
async fn adapters__postgresql__serial__test_not_bigserial_column() {
    let Some(db) = pg().await else { return };
    let f = serial_table(
        &db,
        "arb_big2",
        "CREATE TABLE arb_big2 (seq bigserial, serials_id bigint DEFAULT nextval('arb_big2_seq_seq'))",
    )
    .await;
    assert_eq!(f[1], ("serials_id".into(), "bigint".into(), false));
}

/// `CollidedSequenceNameTest`: `foo_bar.baz_id` and `foo.bar_baz_id` would both be `foo_bar_baz_id_seq`.
#[tokio::test]
async fn adapters__postgresql__serial__test_serial_columns() {
    let Some(db) = pg().await else { return };
    let _l = PG_LOCK.lock().await;
    exec(&db, "DROP TABLE IF EXISTS arb_foo, arb_foo_bar").await;
    exec(&db, "CREATE TABLE arb_foo_bar (baz_id serial)").await;
    exec(
        &db,
        "CREATE TABLE arb_foo (bar_id serial, bar_baz_id bigserial)",
    )
    .await;
    let foo = serial_flags(&db, "arb_foo").await;
    assert_eq!(
        foo,
        [
            ("bar_id".into(), "integer".into(), true),
            ("bar_baz_id".into(), "bigint".into(), true)
        ]
    );
    assert!(serial_flags(&db, "arb_foo_bar").await.iter().all(|c| c.2));
    exec(&db, "DROP TABLE arb_foo, arb_foo_bar").await;
}

/// `LongerSequenceNameDetectionTest`: a sequence name over 63 bytes is cut by PostgreSQL.
#[tokio::test]
async fn adapters__postgresql__serial__test_serial_columns_2() {
    let Some(db) = pg().await else { return };
    let long = "long_table_name_to_test_sequence_name_detection_for_serial_cols";
    let f = serial_table(
        &db,
        long,
        &format!("CREATE TABLE \"{long}\" (seq serial, bigseq bigserial)"),
    )
    .await;
    assert_eq!(
        f,
        [
            ("seq".into(), "integer".into(), true),
            ("bigseq".into(), "bigint".into(), true)
        ]
    );
}

// ---- enum_test / invertible_migration_test ----------------------------------------------
struct Step(fn(&mut Schema));
impl Change for Step {
    fn change(&self, s: &mut Schema) {
        (self.0)(s);
    }
}

async fn up(db: &Db, version: i64, f: fn(&mut Schema)) -> Result<()> {
    Migrator::new(db, Migrations::new().add(version, "step", Step(f)))
        .up()
        .await
        .map(|_| ())
}

async fn enum_types(db: &Db) -> Vec<(String, Vec<String>)> {
    db.schema()
        .enums()
        .await
        .unwrap()
        .into_iter()
        .map(|e| (e.name, e.values))
        .collect()
}

fn pair(name: &str, values: &[&str]) -> (String, Vec<String>) {
    (
        name.to_owned(),
        values.iter().map(|v| (*v).to_owned()).collect(),
    )
}

fn create_enum_migration(s: &mut Schema) {
    s.create_enum("color", ["blue", "green"]);
    s.create_table("enums", |t| {
        t.id();
        t.enum_native("best_color", "color").default("blue");
    });
}
fn drop_enum_migration(s: &mut Schema) {
    s.drop_enum_if_exists("color", ["blue", "green"]);
}
fn rename_enum_value_migration(s: &mut Schema) {
    s.rename_enum_value("color", "blue", "red");
}

async fn enum_clean(db: &Db) {
    for sql in [
        "DROP TABLE IF EXISTS enums",
        "DROP TABLE IF EXISTS test_schema.postgresql_enums_in_other_schema",
        "DROP SCHEMA IF EXISTS test_schema CASCADE",
        "DROP TYPE IF EXISTS color",
        "DROP TYPE IF EXISTS unused",
        "DELETE FROM schema_migrations",
    ] {
        exec(db, sql).await;
    }
}

#[tokio::test]
async fn adapters__postgresql__enum__test_drop_enum() {
    let _l = PG_LOCK.lock().await;
    let Some(db) = pg().await else { return };
    enum_clean(&db).await;
    up(&db, 1, |s| s.create_enum("unused", Vec::<String>::new()))
        .await
        .unwrap();
    assert!(enum_types(&db).await.contains(&pair("unused", &[])));
    up(&db, 2, |s| s.drop_enum("unused", Vec::<String>::new()))
        .await
        .unwrap();
    up(&db, 3, |s| {
        s.drop_enum_if_exists("unused", Vec::<String>::new());
    })
    .await
    .unwrap();
    assert!(up(&db, 4, |s| s.drop_enum("unused", Vec::<String>::new()))
        .await
        .is_err());
    enum_clean(&db).await;
}

#[tokio::test]
async fn adapters__postgresql__enum__test_enum_type_explicit_schema() {
    let _l = PG_LOCK.lock().await;
    let Some(db) = pg().await else { return };
    enum_clean(&db).await;
    up(&db, 5, |s| {
        s.create_schema("test_schema");
        s.create_enum("test_schema.mood_in_other_schema", ["sad", "ok", "happy"]);
        s.create_table("test_schema.postgresql_enums_in_other_schema", |t| {
            t.id();
            t.enum_native("current_mood", "test_schema.mood_in_other_schema");
        });
    })
    .await
    .unwrap();
    assert!(db
        .schema()
        .table_exists("test_schema.postgresql_enums_in_other_schema")
        .await
        .unwrap());
    up(&db, 6, |s| {
        s.drop_table("test_schema.postgresql_enums_in_other_schema");
        s.drop_enum("test_schema.mood_in_other_schema", ["sad", "ok", "happy"]);
    })
    .await
    .unwrap();
    enum_clean(&db).await;
}

#[tokio::test]
async fn adapters__postgresql__enum__test_enum_type_scoped_to_schemas() {
    let _l = PG_LOCK.lock().await;
    let Some(db) = pg().await else { return };
    let url = crate::common::pg_server_url().unwrap();
    enum_clean(&db).await;
    exec(&db, "CREATE SCHEMA test_schema").await;
    let scoped = Db::connect(&format!("{url}?options=-csearch_path%3Dtest_schema"))
        .await
        .unwrap();
    up(&scoped, 7, |s| {
        s.create_enum("mood_in_other_schema", ["sad", "ok", "happy"]);
        s.create_table("postgresql_enums_in_other_schema", |t| {
            t.id();
            t.enum_native("current_mood", "mood_in_other_schema")
                .default("happy");
        });
    })
    .await
    .unwrap();
    assert!(scoped
        .schema()
        .table_exists("postgresql_enums_in_other_schema")
        .await
        .unwrap());
    assert_eq!(
        enum_types(&scoped).await,
        [pair("mood_in_other_schema", &["sad", "ok", "happy"])]
    );
    enum_clean(&db).await;
}

#[tokio::test]
async fn adapters__postgresql__invertible_migration__test_migrate_revert_create_enum() {
    let _l = PG_LOCK.lock().await;
    let Some(db) = pg().await else { return };
    enum_clean(&db).await;
    let m = || {
        Migrator::new(
            &db,
            Migrations::new().add(10, "create", Step(create_enum_migration)),
        )
    };
    m().up().await.unwrap();
    assert!(db
        .schema()
        .column_exists("enums", "best_color")
        .await
        .unwrap());
    assert_eq!(enum_types(&db).await, [pair("color", &["blue", "green"])]);
    m().down(1).await.unwrap();
    assert!(!db.schema().table_exists("enums").await.unwrap());
    assert!(enum_types(&db).await.is_empty());
    enum_clean(&db).await;
}

#[tokio::test]
async fn adapters__postgresql__invertible_migration__test_migrate_revert_drop_enum() {
    let _l = PG_LOCK.lock().await;
    let Some(db) = pg().await else { return };
    enum_clean(&db).await;
    let m = || {
        Migrator::new(
            &db,
            Migrations::new().add(11, "drop", Step(drop_enum_migration)),
        )
    };
    m().up().await.unwrap();
    assert!(enum_types(&db).await.is_empty());
    m().down(1).await.unwrap();
    assert_eq!(enum_types(&db).await, [pair("color", &["blue", "green"])]);
    enum_clean(&db).await;
}

#[tokio::test]
async fn adapters__postgresql__invertible_migration__test_migrate_revert_rename_enum_value() {
    let _l = PG_LOCK.lock().await;
    let Some(db) = pg().await else { return };
    enum_clean(&db).await;
    up(&db, 12, |s| s.create_enum("color", ["blue", "green"]))
        .await
        .unwrap();
    let m = || {
        Migrator::new(
            &db,
            Migrations::new().add(13, "rename", Step(rename_enum_value_migration)),
        )
    };
    m().up().await.unwrap();
    assert_eq!(enum_types(&db).await, [pair("color", &["red", "green"])]);
    m().down(1).await.unwrap();
    assert_eq!(enum_types(&db).await, [pair("color", &["blue", "green"])]);
    enum_clean(&db).await;
}

// ---- collation_test ---------------------------------------------------------------------
fn named(n: &str) -> Collation {
    Collation::Named(n.into())
}

async fn collation(db: &Db, column: &str) -> (Option<String>, String) {
    let c = db
        .schema()
        .columns("collations")
        .await
        .unwrap()
        .into_iter()
        .find(|c| c.name == column)
        .unwrap_or_else(|| panic!("no column {column}"));
    (c.collation, c.sql_type.to_lowercase())
}

async fn run(db: &Db, base: fn(&mut Schema), op: fn(&mut Schema)) {
    Migrator::new(db, two(F(base), F(op))).up().await.unwrap();
}

fn base_sqlite(s: &mut Schema) {
    s.create_table("collations", |t| {
        t.id();
        t.string("string_nocase").collation(named("NOCASE")).null();
        t.text("text_rtrim").collation(named("RTRIM")).null();
    });
}
fn base_pg(s: &mut Schema) {
    s.create_table("collations", |t| {
        t.id();
        t.string("string_c").collation(named("C")).null();
        t.text("text_posix").collation(named("POSIX")).null();
    });
}
const fn nothing(_: &mut Schema) {}
fn add_sqlite(s: &mut Schema) {
    s.add_column("collations", "title", |c| {
        c.string().collation(named("RTRIM")).null();
    });
}
fn add_pg(s: &mut Schema) {
    s.add_column("collations", "title", |c| {
        c.string().collation(named("C")).null();
    });
}
fn change_sqlite(s: &mut Schema) {
    s.add_column("collations", "description", |c| {
        c.string().null();
    });
    s.change_column("collations", "description", |c| {
        c.text().collation(named("RTRIM")).null();
    });
}
fn change_pg(s: &mut Schema) {
    s.add_column("collations", "description", |c| {
        c.string().null();
    });
    s.change_column("collations", "description", |c| {
        c.text().collation(named("POSIX")).null();
    });
}

async fn sqlite_rows(op: fn(&mut Schema), column: &str) -> (Option<String>, String) {
    let db = common::sqlite().await;
    run(&db, base_sqlite, op).await;
    collation(&db, column).await
}

async fn pg_rows(tag: &str, op: fn(&mut Schema), column: &str) -> Option<(Option<String>, String)> {
    let db = common::pg(tag).await?;
    run(&db, base_pg, op).await;
    Some(collation(&db, column).await)
}

#[tokio::test]
async fn adapters__sqlite3__collation__test_string_column_with_collation() {
    let (c, _) = sqlite_rows(nothing, "string_nocase").await;
    assert_eq!(c.as_deref(), Some("NOCASE"));
}
#[tokio::test]
async fn adapters__sqlite3__collation__test_text_column_with_collation() {
    let (c, _) = sqlite_rows(nothing, "text_rtrim").await;
    assert_eq!(c.as_deref(), Some("RTRIM"));
}
#[tokio::test]
async fn adapters__sqlite3__collation__test_add_column_with_collation() {
    let (c, _) = sqlite_rows(add_sqlite, "title").await;
    assert_eq!(c.as_deref(), Some("RTRIM"));
}
#[tokio::test]
async fn adapters__sqlite3__collation__test_change_column_with_collation() {
    let (c, ty) = sqlite_rows(change_sqlite, "description").await;
    assert_eq!(c.as_deref(), Some("RTRIM"));
    assert_eq!(ty, "text");
}

#[tokio::test]
async fn adapters__postgresql__collation__test_string_column_with_collation() {
    if let Some((c, _)) = pg_rows("arb_col_s", nothing, "string_c").await {
        assert_eq!(c.as_deref(), Some("C"));
    }
}
#[tokio::test]
async fn adapters__postgresql__collation__test_text_column_with_collation() {
    if let Some((c, ty)) = pg_rows("arb_col_t", nothing, "text_posix").await {
        assert_eq!(c.as_deref(), Some("POSIX"));
        assert_eq!(ty, "text");
    }
}
#[tokio::test]
async fn adapters__postgresql__collation__test_add_column_with_collation() {
    if let Some((c, _)) = pg_rows("arb_col_a", add_pg, "title").await {
        assert_eq!(c.as_deref(), Some("C"));
    }
}
#[tokio::test]
async fn adapters__postgresql__collation__test_change_column_with_collation() {
    if let Some((c, ty)) = pg_rows("arb_col_c", change_pg, "description").await {
        assert_eq!(c.as_deref(), Some("POSIX"));
        assert_eq!(ty, "text");
    }
}
