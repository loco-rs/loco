//! Deferred audit XC (D1834), `pg-deferred-constraints`: Rails `deferred_constraints_test.rb`.
//! Rails asserts *where* the violation surfaces: the insert under `set_constraints(:deferred)` is
//! accepted (`assert_nothing_raised`), the error is raised by `set_constraints(:immediate)`. The
//! earlier ports (`qr_pg_connection`) `?`-chain the whole block, so a no-op `SET CONSTRAINTS
//! DEFERRED` (the insert failing at once) also passes them. These pin each step separately.
//! PostgreSQL only (`ORM_PG_URL`).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::Mutex;

use loco_orm::constraints::{set_constraints, ConstraintMode};
use loco_orm::prelude::*;
use loco_orm::raw;

#[allow(
    clippy::struct_field_names,
    reason = "the column name is part of the table under test"
)]
#[model(table_name = "xc_dc_authors")]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub author_address_id: Option<i64>,
}

async fn setup(db: &Db) {
    for sql in [
        "DROP TABLE IF EXISTS xc_dc_authors, xc_dc_lessons_students, xc_dc_addresses",
        "CREATE TABLE xc_dc_addresses (id bigint PRIMARY KEY)",
        "CREATE TABLE xc_dc_authors (id bigserial PRIMARY KEY, name text NOT NULL, \
         author_address_id bigint CONSTRAINT xc_dc_authors_fk REFERENCES xc_dc_addresses(id) DEFERRABLE INITIALLY IMMEDIATE)",
        "CREATE TABLE xc_dc_lessons_students (id bigint PRIMARY KEY, \
         a bigint CONSTRAINT xc_dc_lessons_students_fk REFERENCES xc_dc_addresses(id) DEFERRABLE INITIALLY IMMEDIATE)",
    ] {
        raw::execute(sql).run().on(db).await.unwrap();
    }
}

async fn teardown(db: &Db) {
    raw::execute("DROP TABLE xc_dc_authors, xc_dc_lessons_students, xc_dc_addresses")
        .run()
        .on(db)
        .await
        .unwrap();
}

/// Defer `names`, insert an author whose address does not exist, then make `names` immediate.
/// Returns the outcome of each of the three steps.
async fn run(db: &Db, names: &[&str]) -> (bool, bool, Result<()>) {
    let steps = Mutex::new((false, false));
    let out = db
        .transaction(async |tx| {
            set_constraints(tx, ConstraintMode::Deferred, names).await?;
            let created = Author::new()
                .set(Author::name, "John Doe")
                .set(Author::author_address_id, -1)
                .create()
                .on(tx)
                .await;
            steps.lock().unwrap().0 = created.is_ok();
            created?;
            let immediate = set_constraints(tx, ConstraintMode::Immediate, names).await;
            steps.lock().unwrap().1 = immediate.is_ok();
            immediate
        })
        .await;
    let (created, immediate_ok) = *steps.lock().unwrap();
    (created, immediate_ok, out)
}

#[tokio::test]
async fn postgres_deferred_violation_surfaces_at_set_constraints_immediate() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    setup(&db).await;

    // test_defer_constraints: ALL deferred.
    let (created, immediate_ok, out) = run(&db, &[]).await;
    assert!(
        created,
        "the insert is accepted while constraints are deferred"
    );
    assert!(!immediate_ok);
    assert!(matches!(out, Err(Error::ForeignKeyViolation(_))), "{out:?}");

    // test_defer_constraints_with_specific_fk
    let (created, immediate_ok, out) = run(&db, &["xc_dc_authors_fk"]).await;
    assert!(created && !immediate_ok);
    assert!(matches!(out, Err(Error::ForeignKeyViolation(_))), "{out:?}");

    // test_defer_constraints_with_multiple_fks
    let (created, immediate_ok, out) =
        run(&db, &["xc_dc_lessons_students_fk", "xc_dc_authors_fk"]).await;
    assert!(created && !immediate_ok);
    assert!(matches!(out, Err(Error::ForeignKeyViolation(_))), "{out:?}");

    // test_defer_constraints_only_defers_single_fk: the other constraint is deferred, this one
    // is not, so the insert itself is refused.
    let steps = Mutex::new(None);
    let out: Result<()> = db
        .transaction(async |tx| {
            set_constraints(tx, ConstraintMode::Deferred, &["xc_dc_lessons_students_fk"]).await?;
            let created = Author::new()
                .set(Author::name, "John Doe")
                .set(Author::author_address_id, -1)
                .create()
                .on(tx)
                .await;
            *steps.lock().unwrap() = Some(created.is_ok());
            created.map(|_| ())
        })
        .await;
    assert_eq!(
        *steps.lock().unwrap(),
        Some(false),
        "the insert fails at once"
    );
    assert!(matches!(out, Err(Error::ForeignKeyViolation(_))), "{out:?}");

    // Nothing was stored by any of the four.
    assert_eq!(Author::query().count().on(&db).await.unwrap(), 0);

    // A deferred violation repaired before COMMIT is no violation (all deferred).
    raw::execute("INSERT INTO xc_dc_addresses (id) VALUES (7)")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DELETE FROM xc_dc_addresses WHERE id = 7")
        .run()
        .on(&db)
        .await
        .unwrap();
    let repaired: Result<()> = db
        .transaction(async |tx| {
            set_constraints(tx, ConstraintMode::Deferred, &[]).await?;
            Author::new()
                .set(Author::name, "late parent")
                .set(Author::author_address_id, 7)
                .create()
                .on(tx)
                .await?;
            raw::execute("INSERT INTO xc_dc_addresses (id) VALUES (7)")
                .run()
                .on(tx)
                .await?;
            Ok(())
        })
        .await;
    repaired.unwrap();
    assert_eq!(Author::query().count().on(&db).await.unwrap(), 1);
    teardown(&db).await;
}
