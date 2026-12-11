//! `migration_test.rb` rows about the connection a migration runs on (D2945). A migration records
//! into a `Schema` and the `Migrator` sends its statements on the `Db` it was built with, so "the
//! migration's connection" is the pool its statements went to; Rails' connection objects are
//! compared as [`Db::pool_id`] values.
use loco_orm::raw;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;
use std::sync::{Arc, Mutex, PoisonError};

#[tokio::test]
async fn migration__test_migration_instance_has_connection() {
    let mut m = Mig::new().await;
    let pools: Arc<Mutex<Vec<u64>>> = Arc::default();
    let sink = Arc::clone(&pools);
    m.db().on_statement(move |event| {
        sink.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event.connection_pool());
    });
    m.apply(|s| {
        s.create_table("md_connection", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("migrate: {e}"));
    let own = m.db().pool_id(loco_orm::Role::Writing);
    let seen = pools.lock().unwrap_or_else(PoisonError::into_inner).clone();
    // `assert_equal ActiveRecord::Base.lease_connection, migration.connection`: every statement the
    // migration sent went to the pool of the database it ran on.
    check_held(
        "L454",
        &["assert_equal"],
        !seen.is_empty() && seen.iter().all(|pool| *pool == own),
    );
}

#[tokio::test]
async fn migration__test_create_table_with_force_true_does_not_drop_nonexisting_table() {
    let m = Mig::new().await;
    // `temp_conn = Person.lease_connection.dup`: another connection, not the leased one.
    let mut temp = m.secondary().await;
    check_held(
        "L239",
        &["refute_equal"],
        temp.db().pool_id(loco_orm::Role::Writing) != m.db().pool_id(loco_orm::Role::Writing),
    );
    // `temp_conn.create_table :testings2, force: true`: the table is not there to drop, and no error.
    let created = temp
        .apply(|s| {
            s.create_table_force("testings2", |t| {
                t.string("foo").null();
            });
        })
        .await;
    assert!(
        created.is_ok(),
        "create_table force on a missing table: {created:?}"
    );
    let _ = raw::execute("DROP TABLE IF EXISTS testings2")
        .run(temp.db())
        .await;
}
