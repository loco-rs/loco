//! Deferred audit XC (D1859a): `dependent: :restrict_with_error` and `:restrict_with_exception` are
//! different outcomes, as in Rails. The error form refuses the delete and files a base error
//! ("Cannot delete record because dependent locks exist"; `try_destroy` answers `Ok(false)`, Rails
//! `destroy` returns false). The exception form is `Error::DeleteRestricted` (Rails raises
//! `ActiveRecord::DeleteRestrictionError`, "Cannot delete record because of dependent docks").
//! SQLite always, PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "xc_dr_yards")]
#[has_many(locks: Lock, foreign_key = yard_id, dependent = restrict_with_error)]
#[has_many(docks: Dock, foreign_key = yard_id, dependent = restrict_with_exception)]
pub struct Yard {
    pub id: Id<Yard>,
    pub name: String,
}

#[model(table_name = "xc_dr_locks")]
pub struct Lock {
    pub id: Id<Lock>,
    pub yard_id: Option<Id<Yard>>,
}

#[model(table_name = "xc_dr_docks")]
pub struct Dock {
    pub id: Id<Dock>,
    pub yard_id: Option<Id<Yard>>,
}

async fn run(db: &Db, ddl: &[&str]) {
    for s in ddl {
        raw::execute(s).run().on(db).await.unwrap();
    }
    let locked = Yard::new()
        .set(Yard::name, "locked")
        .create()
        .on(db)
        .await
        .unwrap();
    Lock::new()
        .set(Lock::yard_id, locked.id)
        .create()
        .on(db)
        .await
        .unwrap();
    let docked = Yard::new()
        .set(Yard::name, "docked")
        .create()
        .on(db)
        .await
        .unwrap();
    Dock::new()
        .set(Dock::yard_id, docked.id)
        .create()
        .on(db)
        .await
        .unwrap();

    // restrict_with_error: `destroy` is false, the base error names the relation, the row stays.
    assert!(!locked.try_destroy().on(db).await.unwrap());
    let err = locked.clone().destroy().on(db).await.unwrap_err();
    let Error::Validation(errors) = &err else {
        panic!("{err:?}");
    };
    assert_eq!(
        errors.iter().collect::<Vec<_>>(),
        [("base", "Cannot delete record because dependent locks exist")]
    );
    assert_eq!(Yard::query().count().on(db).await.unwrap(), 2);

    // restrict_with_exception: an exception, with Rails' own text; `try_destroy` does not swallow it.
    for r in [
        docked.clone().destroy().on(db).await.map(|()| true),
        docked.try_destroy().on(db).await,
    ] {
        let err = r.unwrap_err();
        assert!(
            matches!(err, Error::DeleteRestricted { relation: "docks" }),
            "{err:?}"
        );
        assert_eq!(err.label(), "delete_restricted");
        assert_eq!(
            err.to_string(),
            "Cannot delete record because of dependent docks"
        );
    }
    assert_eq!(Yard::query().count().on(db).await.unwrap(), 2);

    // Without the dependents both go.
    Lock::filter(Lock::id.gt(Id::new(0)))
        .delete_all()
        .on(db)
        .await
        .unwrap();
    Dock::filter(Dock::id.gt(Id::new(0)))
        .delete_all()
        .on(db)
        .await
        .unwrap();
    assert!(locked.try_destroy().on(db).await.unwrap());
    docked.clone().destroy().on(db).await.unwrap();
    assert_eq!(Yard::query().count().on(db).await.unwrap(), 0);
}

#[tokio::test]
async fn sqlite_restrict() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    run(
        &db,
        &[
            "CREATE TABLE xc_dr_yards (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE xc_dr_locks (id INTEGER PRIMARY KEY AUTOINCREMENT, yard_id INTEGER)",
            "CREATE TABLE xc_dr_docks (id INTEGER PRIMARY KEY AUTOINCREMENT, yard_id INTEGER)",
        ],
    )
    .await;
}

#[tokio::test]
async fn postgres_restrict() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS xc_dr_locks, xc_dr_docks, xc_dr_yards",
            "CREATE TABLE xc_dr_yards (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE xc_dr_locks (id bigserial PRIMARY KEY, yard_id bigint)",
            "CREATE TABLE xc_dr_docks (id bigserial PRIMARY KEY, yard_id bigint)",
        ],
    )
    .await;
    raw::execute("DROP TABLE xc_dr_locks, xc_dr_docks, xc_dr_yards")
        .run()
        .on(&db)
        .await
        .unwrap();
}
