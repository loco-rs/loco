//! Rails `quoting_test.rb`: `quote(Float::NAN)` is `'NaN'` and `quote(Float::INFINITY)` is
//! `'Infinity'` on PostgreSQL. Here the DDL literal of a float default does the same, and
//! SQLite (which has no such literal) still refuses.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use common::F;
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Direction, Migrations, Migrator};
use loco_orm::{raw, Db, Dialect};

fn make(s: &mut Schema) {
    s.create_table("beq_floats", |t| {
        t.double("nan").default(f64::NAN);
        t.double("inf").default(f64::INFINITY);
        t.double("ninf").default(f64::NEG_INFINITY);
        t.double("plain").default(1.5_f64);
    });
}

#[tokio::test]
async fn pg_renders_nonfinite_float_defaults_as_quoted_words() {
    let db = common::sqlite().await;
    let sql = Migrator::new(&db, Migrations::new().add(1, "q", F(make)))
        .plan(Direction::Up, Dialect::Postgres)
        .unwrap()
        .join("\n");
    assert!(sql.contains("DEFAULT 'NaN'"), "{sql}");
    assert!(sql.contains("DEFAULT 'Infinity'"), "{sql}");
    assert!(sql.contains("DEFAULT '-Infinity'"), "{sql}");
    assert!(sql.contains("DEFAULT 1.5"), "{sql}");
}

#[tokio::test]
async fn sqlite_still_refuses_a_nonfinite_default() {
    let db = common::sqlite().await;
    let err = Migrator::new(&db, Migrations::new().add(1, "q", F(make)))
        .plan(Direction::Up, Dialect::Sqlite)
        .unwrap_err();
    assert!(err.to_string().contains("non-finite"), "{err}");
}

#[tokio::test]
async fn pg_applies_them() {
    let Ok(url) = crate::common::pg_url() else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    raw::execute("DROP TABLE IF EXISTS beq_floats")
        .run()
        .on(&db)
        .await
        .unwrap();
    Migrator::new(&db, Migrations::new().add(1, "q", F(make)))
        .timestamped_migrations(false)
        .up()
        .await
        .unwrap();
    raw::execute("INSERT INTO beq_floats DEFAULT VALUES")
        .run()
        .on(&db)
        .await
        .unwrap();
    let (nan, inf, ninf): (f64, f64, f64) = raw::query("SELECT nan, inf, ninf FROM beq_floats")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert!(nan.is_nan());
    assert_eq!(inf, f64::INFINITY);
    assert_eq!(ninf, f64::NEG_INFINITY);
    raw::execute("DROP TABLE beq_floats")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DROP TABLE IF EXISTS schema_migrations")
        .run()
        .on(&db)
        .await
        .ok();
}
