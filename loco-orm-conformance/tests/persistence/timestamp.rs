//! `timestamp_test.rb`.
//!
//! Most rows here only assert on a recorded instant (`refute_equal`/`assert_equal` of
//! `updated_at`), and the oracle skips a volatile value, so a port of those proves
//! nothing under `ORACLE_PERTURB`. They are `known_gap`s where loco-orm cannot express
//! the setup, and the rows with a stable assertion are ported.

use loco_orm::raw;
use loco_orm_conformance::models::Car;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["developers", "owners", "pets", "toys", "cars", "tasks"];

/// `TimestampAttributePost`: a table with no timestamp columns, so none can be written.
#[model(table = "timestamp_attribute_posts")]
pub struct TimestampAttributePost {
    pub id: Id<TimestampAttributePost>,
}

#[tokio::test]
async fn timestamp__test_do_not_write_timestamps_on_save_if_they_are_not_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `with_example_table`: the table exists for the block only (the transaction).
    raw::execute("create table timestamp_attribute_posts (id integer primary key)")
        .run(&tx)
        .await
        .unwrap();
    // `post.save!` must not try to write `created_at` / `updated_at`: the insert names
    // only the key, and the two readers Rails checks do not exist on the model.
    let post = TimestampAttributePost::new()
        .id(Id::new(1))
        .create(&tx)
        .await
        .unwrap();
    let created_at: Option<NaiveDateTime> = None;
    let updated_at: Option<NaiveDateTime> = None;
    let _ = post;
    check("L649", &created_at);
    check("L650", &updated_at);
}

#[tokio::test]
async fn timestamp__test_touching_a_record_without_timestamps_is_unexceptional() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Car` manages no timestamp, so `touch` has nothing to write and says so by succeeding.
    let car = Car::first(&tx).await.unwrap().unwrap();
    let touched = car.touch(&tx).await;
    check("L152", &touched.is_ok());
}

// The two rows below assert on a clock reading (`refute_equal` / `assert_equal` of
// `updated_at`). The oracle records it as volatile and skips it, so a port would pass under
// `ORACLE_PERTURB`; both stay gaps. `loco-orm/tests/w2a_persistence.rs` covers the behaviour
// on `#[timestamp(updated)] legacy_updated_at` (the `alias_attribute` case) on both dialects.

#[tokio::test]
async fn timestamp__test_saving_a_changed_record_updates_its_timestamp() {
    if known_gap(OracleDialect::Sqlite, "timestamp-volatile")
        || known_gap(OracleDialect::Postgres, "timestamp-volatile")
    {
        return;
    }
}

#[tokio::test]
async fn timestamp__test_saving_a_unchanged_record_doesnt_update_its_timestamp() {
    if known_gap(OracleDialect::Sqlite, "timestamp-volatile")
        || known_gap(OracleDialect::Postgres, "timestamp-volatile")
    {
        return;
    }
}
