//! Rails `adapters/{postgresql,sqlite3}/virtual_column_test.rb` rows (bucket generated-columns,
//! D1059): a generated column is read, never written, reflects as virtual or stored, can be
//! added by `change_table`, and does not make a regular column of another table skip inserts.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
#![allow(non_snake_case, reason = "test names mirror the Rails test ids")]

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::prelude::*;
use loco_orm::{raw, Db, Dialect};

use super::common;
use common::{UpOnly, F};

#[model(table_name = "qrv_virtual_columns")]
pub struct VirtualColumn {
    pub id: i64,
    pub name: Option<String>,
    pub column1: Option<i32>,
    #[column(generated)]
    pub upper_name: Option<String>,
}

#[model(table_name = "qrv_regular_columns")]
pub struct RegularColumn {
    pub id: i64,
    pub name: Option<String>,
}

fn pg_create(s: &mut Schema) {
    s.create_table("qrv_virtual_columns", |t| {
        t.id();
        t.string("name");
        t.string("upper_name").generated("UPPER(name)");
        t.integer("name_length").generated("LENGTH(name)");
        t.integer("name_octet_length")
            .generated("OCTET_LENGTH(name)");
        t.integer("column1");
        t.integer("column2").generated("column1 + 1");
    });
}

fn sqlite_create(s: &mut Schema) {
    s.create_table("qrv_virtual_columns", |t| {
        t.id();
        t.string("name");
        t.string("upper_name").generated("UPPER(name)");
        t.string("lower_name").virtual_as("LOWER(name)");
        t.integer("octet_name").virtual_as("LENGTH(name)");
        t.string("mutated_name")
            .virtual_as("REPLACE(name, 'l', 'L')");
        t.integer("column1");
    });
}

async fn setup(db: &Db) {
    try_setup(db, None).await.unwrap();
}

/// The table, then one more migration in the same run (the catalog knows only what this run
/// created), then the row.
async fn try_setup(db: &Db, more: Option<fn(&mut Schema)>) -> Result<()> {
    let create: fn(&mut Schema) = match db.dialect() {
        Dialect::Postgres => pg_create,
        _ => sqlite_create,
    };
    let mut migrations = Migrations::new().add(1, "create", UpOnly(create));
    if let Some(f) = more {
        migrations = migrations.add(2, "change", UpOnly(f));
    }
    Migrator::new(db, migrations).up().await?;
    VirtualColumn::new()
        .set(VirtualColumn::name, Some("Rails".to_owned()))
        .set(VirtualColumn::column1, Some(10))
        .create()
        .on(db)
        .await?;
    Ok(())
}

async fn setup_with(db: &Db, f: fn(&mut Schema)) {
    try_setup(db, Some(f)).await.unwrap();
}

async fn pg_version(db: &Db) -> i64 {
    let (v,) = raw::query::<(String,)>("SHOW server_version_num")
        .one()
        .on(db)
        .await
        .unwrap();
    v.parse().unwrap()
}

async fn read_string(db: &Db, column: &str) -> String {
    let (v,) = raw::query::<(String,)>(&format!(
        "SELECT CAST({column} AS TEXT) FROM qrv_virtual_columns ORDER BY id LIMIT 1"
    ))
    .one()
    .on(db)
    .await
    .unwrap();
    v
}

/// `(generated, virtual)` as the schema reader reports them.
async fn kind(db: &Db, column: &str) -> (bool, bool) {
    let cols = db.schema().columns("qrv_virtual_columns").await.unwrap();
    let c = cols.iter().find(|c| c.name == column).expect("column");
    (c.generated.is_some(), c.generated_virtual)
}

/// A Postgres schema of its own per call: the postgresql and sqlite3 wrappers share each body and
/// run in parallel, so a fixed name would let one drop the other's schema mid-test.
async fn pg(name: &str) -> Option<Db> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    common::pg(&format!("{name}_{n}")).await
}

async fn dbs(name: &str) -> Vec<Db> {
    let mut out = vec![common::sqlite().await];
    if let Some(pg) = pg(name).await {
        out.push(pg);
    }
    out
}

/// postgresql `test_virtual_column_with_full_inserts` and sqlite3's: an insert that names every
/// writable column still succeeds, the generated one is left to the database.
#[allow(non_snake_case)]
async fn adapters__virtual_column_test__test_virtual_column_with_full_inserts(tag: &str) {
    for db in dbs(&format!("qrv_full_{tag}")).await {
        setup(&db).await;
        VirtualColumn::new()
            .set(VirtualColumn::name, Some("Rails".to_owned()))
            .set(VirtualColumn::column1, Some(1))
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            VirtualColumn::query()
                .all_rows()
                .count()
                .on(&db)
                .await
                .unwrap(),
            2
        );
    }
}

/// postgresql `test_virtual_column` and sqlite3 `test_stored_column`: a stored column.
#[allow(non_snake_case)]
async fn adapters__virtual_column_test__test_virtual_column() {
    for db in dbs("qrv_virtual").await {
        setup(&db).await;
        assert_eq!(kind(&db, "upper_name").await, (true, false));
        let row = VirtualColumn::query()
            .all_rows()
            .first()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(row.unwrap().upper_name.as_deref(), Some("RAILS"));
    }
}

#[allow(non_snake_case)]
async fn adapters__virtual_column_test__test_stored_column() {
    for db in dbs("qrv_stored").await {
        setup(&db).await;
        match db.dialect() {
            Dialect::Postgres => {
                assert_eq!(kind(&db, "name_length").await, (true, false));
                assert_eq!(read_string(&db, "name_length").await, "5");
            }
            _ => {
                assert_eq!(kind(&db, "upper_name").await, (true, false));
                assert_eq!(read_string(&db, "upper_name").await, "RAILS");
            }
        }
    }
}

/// postgresql `test_change_table` and sqlite3 `test_change_table_with_stored_generated_column`.
#[allow(non_snake_case)]
async fn adapters__virtual_column_test__test_change_table() {
    for db in dbs("qrv_change").await {
        setup_with(&db, |s| {
            s.change_table("qrv_virtual_columns", |t| {
                t.string("lowered_name").generated("LOWER(name)");
                t.integer("decr_column1").generated("column1 - 1");
            });
        })
        .await;
        assert_eq!(kind(&db, "lowered_name").await, (true, false));
        assert_eq!(read_string(&db, "lowered_name").await, "rails");
        assert_eq!(read_string(&db, "decr_column1").await, "9");
    }
}

#[allow(non_snake_case)]
async fn adapters__virtual_column_test__test_change_table_with_stored_generated_column() {
    let db = common::sqlite().await;
    setup_with(&db, |s| {
        s.change_table("qrv_virtual_columns", |t| {
            t.integer("decr_column1").generated("column1 - 1");
        });
    })
    .await;
    assert_eq!(kind(&db, "decr_column1").await, (true, false));
    assert_eq!(read_string(&db, "decr_column1").await, "9");
}

/// postgresql `test_change_table_as_stored_false` and `_without_stored_option` (PostgreSQL 18
/// computes on read); `test_non_persisted_column` (before 18 the migration is refused).
#[allow(non_snake_case)]
async fn adapters__virtual_column_test__test_change_table_as_stored_false() {
    let Some(db) = pg("qrv_stored_false").await else {
        return;
    };
    let version = pg_version(&db).await;
    let added = try_setup(
        &db,
        Some(|s| {
            s.change_table("qrv_virtual_columns", |t| {
                t.string("reversed_name").virtual_as("REVERSE(name)");
            });
        }),
    )
    .await;
    if version >= 180_000 {
        added.unwrap();
        assert_eq!(kind(&db, "reversed_name").await, (true, true));
        assert_eq!(read_string(&db, "reversed_name").await, "sliaR");
    } else {
        assert!(added.is_err());
    }
}

#[allow(non_snake_case)]
async fn adapters__virtual_column_test__test_change_table_without_stored_option() {
    let Some(db) = pg("qrv_no_stored").await else {
        return;
    };
    let version = pg_version(&db).await;
    let added = try_setup(
        &db,
        Some(|s| {
            s.change_table("qrv_virtual_columns", |t| {
                t.string("ascii_name").virtual_as("ASCII(name)");
            });
        }),
    )
    .await;
    if version >= 180_000 {
        added.unwrap();
        assert_eq!(kind(&db, "ascii_name").await, (true, true));
        assert_eq!(read_string(&db, "ascii_name").await, "82");
    } else {
        assert!(added.is_err());
    }
}

#[allow(non_snake_case)]
async fn adapters__virtual_column_test__test_non_persisted_column() {
    let Some(db) = pg("qrv_non_persisted").await else {
        return;
    };
    if pg_version(&db).await >= 180_000 {
        return;
    }
    let refused = try_setup(
        &db,
        Some(|s| {
            s.change_table("qrv_virtual_columns", |t| {
                t.string("invalid_definition").virtual_as("LOWER(name)");
            });
        }),
    )
    .await;
    assert!(refused.is_err());
}

/// sqlite3 `test_explicit_virtual_column` and `test_implicit_virtual_column`.
#[allow(non_snake_case)]
async fn adapters__virtual_column_test__test_explicit_virtual_column() {
    let db = common::sqlite().await;
    setup(&db).await;
    assert_eq!(kind(&db, "lower_name").await, (true, true));
    assert_eq!(read_string(&db, "lower_name").await, "rails");
}

#[allow(non_snake_case)]
async fn adapters__virtual_column_test__test_implicit_virtual_column() {
    let db = common::sqlite().await;
    setup(&db).await;
    assert_eq!(kind(&db, "octet_name").await, (true, true));
    assert_eq!(read_string(&db, "octet_name").await, "5");
}

#[allow(non_snake_case)]
async fn adapters__virtual_column_test__test_virtual_column_with_comma_in_definition() {
    let db = common::sqlite().await;
    setup(&db).await;
    assert_eq!(kind(&db, "mutated_name").await, (true, true));
    assert_eq!(read_string(&db, "mutated_name").await, "RaiLs");
}

#[allow(non_snake_case)]
async fn adapters__virtual_column_test__test_change_table_with_explicit_virtual_generated_column() {
    let db = common::sqlite().await;
    setup_with(&db, |s| {
        s.change_table("qrv_virtual_columns", |t| {
            t.integer("incr_column1").virtual_as("column1 + 1");
        });
    })
    .await;
    assert_eq!(kind(&db, "incr_column1").await, (true, true));
    assert_eq!(read_string(&db, "incr_column1").await, "11");
}

#[allow(non_snake_case)]
async fn adapters__virtual_column_test__test_change_table_with_implicit_virtual_generated_column() {
    let db = common::sqlite().await;
    setup_with(&db, |s| {
        s.change_table("qrv_virtual_columns", |t| {
            t.integer("sqr_column1").virtual_as("column1 * column1");
        });
    })
    .await;
    assert_eq!(kind(&db, "sqr_column1").await, (true, true));
    assert_eq!(read_string(&db, "sqr_column1").await, "100");
}

/// A regular column is not reflected as generated, and inserts into its table keep writing it.
#[allow(non_snake_case)]
async fn adapters__virtual_column_test__test_virtual_column_does_not_deduplicate_with_regular_column(
) {
    for db in dbs("qrv_dedup").await {
        setup_with(&db, |s| {
            s.create_table("qrv_regular_columns", |t| {
                t.id();
                t.string("name");
            });
        })
        .await;
        let cols = db.schema().columns("qrv_regular_columns").await.unwrap();
        let regular = cols.iter().find(|c| c.name == "name").unwrap();
        assert!(regular.generated.is_none());
        let virtual_cols = db.schema().columns("qrv_virtual_columns").await.unwrap();
        let generated = virtual_cols
            .iter()
            .find(|c| c.name == "upper_name")
            .unwrap();
        assert!(generated.generated.is_some());
        assert_ne!(regular.generated, generated.generated);
        let rec = RegularColumn::new()
            .set(RegularColumn::name, Some("hello".to_owned()))
            .create()
            .on(&db)
            .await
            .unwrap();
        let again = RegularColumn::find(rec.id).on(&db).await.unwrap();
        assert_eq!(again.name.as_deref(), Some("hello"));
    }
}

// ---- manifest ids (unit AR, D2023) -----------------------------------------------------
// One shared body per Rails pair runs on SQLite always and PostgreSQL with `ORM_PG_URL`; each
// manifest id (the dialect-qualified Rails test) is a test that runs that body.

#[tokio::test]
#[allow(non_snake_case)]
async fn adapters__postgresql__virtual_column__test_change_table() {
    adapters__virtual_column_test__test_change_table().await;
}

#[tokio::test]
#[allow(non_snake_case)]
async fn adapters__postgresql__virtual_column__test_change_table_as_stored_false() {
    adapters__virtual_column_test__test_change_table_as_stored_false().await;
}

#[tokio::test]
#[allow(non_snake_case)]
async fn adapters__postgresql__virtual_column__test_change_table_without_stored_option() {
    adapters__virtual_column_test__test_change_table_without_stored_option().await;
}

#[tokio::test]
#[allow(non_snake_case)]
async fn adapters__postgresql__virtual_column__test_non_persisted_column() {
    adapters__virtual_column_test__test_non_persisted_column().await;
}

#[tokio::test]
#[allow(non_snake_case)]
async fn adapters__postgresql__virtual_column__test_stored_column() {
    adapters__virtual_column_test__test_stored_column().await;
}

#[tokio::test]
#[allow(non_snake_case)]
async fn adapters__postgresql__virtual_column__test_virtual_column() {
    adapters__virtual_column_test__test_virtual_column().await;
}

#[tokio::test]
#[allow(non_snake_case)]
async fn adapters__postgresql__virtual_column__test_virtual_column_does_not_deduplicate_with_regular_column(
) {
    adapters__virtual_column_test__test_virtual_column_does_not_deduplicate_with_regular_column()
        .await;
}

#[tokio::test]
#[allow(non_snake_case)]
async fn adapters__postgresql__virtual_column__test_virtual_column_with_full_inserts() {
    adapters__virtual_column_test__test_virtual_column_with_full_inserts("pg").await;
}

#[tokio::test]
#[allow(non_snake_case)]
async fn adapters__sqlite3__virtual_column__test_change_table_with_explicit_virtual_generated_column(
) {
    adapters__virtual_column_test__test_change_table_with_explicit_virtual_generated_column().await;
}

#[tokio::test]
#[allow(non_snake_case)]
async fn adapters__sqlite3__virtual_column__test_change_table_with_implicit_virtual_generated_column(
) {
    adapters__virtual_column_test__test_change_table_with_implicit_virtual_generated_column().await;
}

#[tokio::test]
#[allow(non_snake_case)]
async fn adapters__sqlite3__virtual_column__test_change_table_with_stored_generated_column() {
    adapters__virtual_column_test__test_change_table_with_stored_generated_column().await;
}

#[tokio::test]
#[allow(non_snake_case)]
async fn adapters__sqlite3__virtual_column__test_explicit_virtual_column() {
    adapters__virtual_column_test__test_explicit_virtual_column().await;
}

#[tokio::test]
#[allow(non_snake_case)]
async fn adapters__sqlite3__virtual_column__test_implicit_virtual_column() {
    adapters__virtual_column_test__test_implicit_virtual_column().await;
}

#[tokio::test]
#[allow(non_snake_case)]
async fn adapters__sqlite3__virtual_column__test_stored_column() {
    adapters__virtual_column_test__test_virtual_column().await;
}

#[tokio::test]
#[allow(non_snake_case)]
async fn adapters__sqlite3__virtual_column__test_virtual_column_does_not_deduplicate_with_regular_column(
) {
    adapters__virtual_column_test__test_virtual_column_does_not_deduplicate_with_regular_column()
        .await;
}

#[tokio::test]
#[allow(non_snake_case)]
async fn adapters__sqlite3__virtual_column__test_virtual_column_with_comma_in_definition() {
    adapters__virtual_column_test__test_virtual_column_with_comma_in_definition().await;
}

#[tokio::test]
#[allow(non_snake_case)]
async fn adapters__sqlite3__virtual_column__test_virtual_column_with_full_inserts() {
    adapters__virtual_column_test__test_virtual_column_with_full_inserts("lite").await;
}

/// `F` keeps the shared helper import used when no test needs a `change` migration.
#[allow(dead_code)]
fn _keep(_: F) {}
