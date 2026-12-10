//! Deferred two-row buckets (unit AH): `pg-constraint-ddl` (the oid and pk-sequence rows landed in pg_oid.rs / pg_sequences.rs).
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
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::prelude::*;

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

    // Rails: validate_* inverts to nothing, then undoing the add removes the constraints.
    migrator.down(1).await.unwrap();
    migrator.down(1).await.unwrap();
    assert!(db
        .schema()
        .check_constraints("settings")
        .await
        .unwrap()
        .is_empty());
    assert!(db.schema().foreign_keys("bars").await.unwrap().is_empty());
}
