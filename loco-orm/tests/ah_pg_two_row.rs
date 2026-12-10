//! Deferred two-row buckets (unit AH): `pg-oid`, `pg-sequence-ops`, `pg-constraint-ddl`.
//! These Rails files have no oracle trace (D885), so the behaviour is pinned here and the
//! manifest rows keep their status. Postgres only; skipped when `ORM_PG_URL` is not set.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

#[path = "w4_support/common.rs"]
mod common;

use common::F;
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::pg::Oid;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table = "ah_oids")]
pub struct OidRow {
    pub id: Id<OidRow>,
    pub obj_id: Option<Oid>,
}

// datatype_test.rb:54/58 — an oid column holds 1234 and 2147483648 (beyond `i32`).
#[tokio::test]
async fn oid_column_round_trips_beyond_i32() {
    let Some(db) = common::pg("ah_oid").await else {
        return;
    };
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "oids",
            F(|s| {
                s.create_table("ah_oids", |t| {
                    t.id();
                    t.oid("obj_id").null();
                });
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    let row = OidRow::new().obj_id(Oid(1234)).create(&db).await.unwrap();
    assert_eq!(
        OidRow::find(row.id, &db).await.unwrap().obj_id,
        Some(Oid(1234))
    );
    let updated = row
        .change()
        .obj_id(Oid(2_147_483_648))
        .update(&db)
        .await
        .unwrap();
    assert_eq!(updated.obj_id, Some(Oid(2_147_483_648)));
    assert_eq!(
        OidRow::find(updated.id, &db).await.unwrap().obj_id,
        Some(Oid(2_147_483_648))
    );
}

async fn scalar(db: &Db, sql: &str) -> i64 {
    let rows = raw::query::<(i64,)>(sql).all(db).await.unwrap();
    rows[0].0
}

// schema_test.rb:538/546 — reset_pk_sequence! and set_pk_sequence!, including a sequence whose
// name does not follow `<table>_<column>_seq`.
#[tokio::test]
async fn reset_and_set_pk_sequence() {
    let Some(db) = common::pg("ah_seq").await else {
        return;
    };
    for sql in [
        "CREATE SEQUENCE custom_seq",
        "CREATE TABLE unmatched (id integer PRIMARY KEY DEFAULT nextval('custom_seq'))",
        "ALTER SEQUENCE custom_seq OWNED BY unmatched.id",
        "CREATE TABLE serials (id serial PRIMARY KEY)",
    ] {
        raw::execute(sql).run(&db).await.unwrap();
    }
    let found = db
        .schema()
        .pk_and_sequence_for("unmatched")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.column, "id");
    let seq = found.qualified().replace('"', "");
    assert!(seq.ends_with("custom_seq"), "{seq}");

    raw::execute(&format!("SELECT setval('{seq}', 123)"))
        .run(&db)
        .await
        .unwrap();
    assert_eq!(scalar(&db, &format!("SELECT nextval('{seq}')")).await, 124);
    db.schema().reset_pk_sequence("unmatched").await.unwrap();
    assert_eq!(scalar(&db, &format!("SELECT nextval('{seq}')")).await, 1);

    let serial = db
        .schema()
        .pk_and_sequence_for("serials")
        .await
        .unwrap()
        .unwrap()
        .qualified()
        .replace('"', "");
    db.schema().set_pk_sequence("serials", 123).await.unwrap();
    assert_eq!(
        scalar(&db, &format!("SELECT nextval('{serial}')")).await,
        124
    );
    raw::execute("INSERT INTO serials DEFAULT VALUES")
        .run(&db)
        .await
        .unwrap();
    db.schema().reset_pk_sequence("serials").await.unwrap();
    assert_eq!(
        scalar(&db, &format!("SELECT nextval('{serial}')")).await,
        126
    );

    assert!(db.schema().pk_and_sequence_for("nope_table").await.is_err());
}

// invertible_migration_test.rb:117/128 — add a NOT VALID check / foreign key, validate it, and
// migrate down.
#[tokio::test]
async fn add_and_validate_constraints_are_invertible() {
    let Some(db) = common::pg("ah_constraints").await else {
        return;
    };
    let migrator = Migrator::new(
        &db,
        Migrations::new()
            .add(
                1,
                "base",
                F(|s| {
                    s.create_table("settings", |t| {
                        t.id();
                        t.integer("value").null();
                    });
                    s.create_table("foos", |t| {
                        t.id();
                    });
                    s.create_table("bars", |t| {
                        t.id();
                        t.big_integer("foo_id").null();
                    });
                }),
            )
            .add(
                2,
                "add_not_valid",
                F(|s| {
                    s.add_check_not_valid("settings", "positive_value", "value >= 0");
                    s.add_foreign_key_to("bars", "foos").validate(false);
                }),
            )
            .add(
                3,
                "validate",
                F(|s| {
                    s.validate_check("settings", "positive_value");
                    s.validate_foreign_key_to("bars", "foos");
                }),
            ),
    );
    migrator.up().await.unwrap();
    let checks = db.schema().check_constraints("settings").await.unwrap();
    assert!(
        checks
            .iter()
            .any(|c| c.name.as_deref() == Some("ck_settings_positive_value") && c.validated),
        "{checks:?}"
    );
    let keys = db.schema().foreign_keys("bars").await.unwrap();
    assert!(keys.len() == 1 && keys[0].validated, "{keys:?}");

    // Rails: validate_* has no inverse, so reverting it raises IrreversibleMigration.
    assert!(matches!(
        migrator.down(1).await,
        Err(loco_orm::Error::Irreversible { version: 3, .. })
    ));
}
