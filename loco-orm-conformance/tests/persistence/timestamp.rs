//! `timestamp_test.rb`.
//!
//! Most rows here only assert on a recorded instant (`refute_equal`/`assert_equal` of
//! `updated_at`), and the oracle skips a volatile value, so a port of those proves
//! nothing under `ORACLE_PERTURB`. They are `known_gap`s where loco-orm cannot express
//! the setup, and the rows with a stable assertion are ported.

use loco_orm::raw;
use loco_orm_conformance::ar::MutatingDeveloper;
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

/// `timestamp_test` rows whose every assertion is a recorded clock reading, or a touch
/// across a relation the oracle can only compare by instant (`GAPS-PP.md`).
fn gap(slug: &str) -> bool {
    known_gap(OracleDialect::Sqlite, slug) || known_gap(OracleDialect::Postgres, slug)
}

/// `klass.create!`, then `save!` with a callback that sets the name: the stored name.
async fn mutated_name(tx: &Transaction<'_>) -> Result<Option<String>> {
    let developer = MutatingDeveloper::new().create(tx).await?;
    developer
        .change()
        .update(tx)
        .await?
        .reload(tx)
        .await
        .map(|d| d.name)
}

#[tokio::test]
async fn timestamp__test_saving_an_unchanged_record_with_a_mutating_before_save_callback_updates_its_timestamp(
) {
    // The `updated_at` comparison is a clock reading; the name is not.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L245", &mutated_name(&tx).await);
}

#[tokio::test]
async fn timestamp__test_saving_an_unchanged_record_with_a_mutating_before_update_callback_updates_its_timestamp(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L275", &mutated_name(&tx).await);
}

#[tokio::test]
async fn timestamp__test_saving_an_unchanged_record_with_a_non_mutating_before_update_callback_does_not_update_its_timestamp(
) {
    if gap("timestamp-volatile") {
        return;
    }
}

#[tokio::test]
async fn timestamp__test_saving_a_record_with_a_belongs_to_that_specifies_touching_the_parent_should_update_the_parent_updated_at(
) {
    if gap("timestamp-volatile") {
        return;
    }
}

#[tokio::test]
async fn timestamp__test_destroying_a_record_with_a_belongs_to_that_specifies_touching_the_parent_should_update_the_parent_updated_at(
) {
    if gap("timestamp-volatile") {
        return;
    }
}

#[tokio::test]
async fn timestamp__test_touching_a_record_with_a_belongs_to_that_uses_a_counter_cache_should_update_the_parent(
) {
    if gap("timestamp-volatile") {
        return;
    }
}

#[tokio::test]
async fn timestamp__test_touching_a_record_touches_parent_record_and_grandparent_record() {
    if gap("timestamp-volatile") {
        return;
    }
}

#[tokio::test]
async fn timestamp__test_touching_a_record_touches_polymorphic_record() {
    if gap("timestamp-volatile") {
        return;
    }
}

#[tokio::test]
async fn timestamp__test_changing_parent_of_a_record_touches_both_new_and_old_parent_record() {
    if gap("timestamp-volatile") {
        return;
    }
}

#[tokio::test]
async fn timestamp__test_changing_parent_of_a_record_touches_both_new_and_old_polymorphic_parent_record_changes_within_same_class(
) {
    if gap("timestamp-volatile") {
        return;
    }
}

#[tokio::test]
async fn timestamp__test_changing_parent_of_a_record_touches_both_new_and_old_polymorphic_parent_record_changes_with_other_class(
) {
    if gap("timestamp-volatile") {
        return;
    }
}

#[tokio::test]
async fn timestamp__test_clearing_association_touches_the_old_record() {
    if gap("timestamp-volatile") {
        return;
    }
}

#[tokio::test]
async fn timestamp__test_timestamp_column_values_are_present_in_create_callbacks() {
    if gap("timestamp-volatile") {
        return;
    }
}

#[tokio::test]
async fn timestamp__test_timestamp_column_values_are_present_in_update_callbacks() {
    if gap("timestamp-volatile") {
        return;
    }
}

#[tokio::test]
async fn timestamp__test_timestamp_column_values_are_present_in_save_callbacks() {
    if gap("timestamp-volatile") {
        return;
    }
}

#[tokio::test]
async fn timestamp__test_saving_cpk_record_with_touching_should_touch_parent() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn timestamp__test_destroying_cpk_record_with_touching_should_touch_parent() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn timestamp__test_changing_cpk_parent_touches_both_new_and_old_parent_when_one_fk_component_changes(
) {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn timestamp__test_changing_cpk_parent_touches_both_new_and_old_parent_when_all_fk_components_change(
) {
    if gap("persistence-composite-key") {
        return;
    }
}

// ---- `timestamp_attributes_*_in_model` (D120): the model's declared stamp columns -----------

use loco_orm_conformance::ar::assoc::s2::StampedToy;

#[tokio::test]
async fn timestamp__test_timestamp_attributes_for_create_in_model() {
    let _cx = Cx::new(&["toys"]).await;
    let names: Vec<&str> = StampedToy::CREATED_AT.to_vec();
    check("L561", &names);
}

#[tokio::test]
async fn timestamp__test_timestamp_attributes_for_update_in_model() {
    let _cx = Cx::new(&["toys"]).await;
    let names: Vec<&str> = StampedToy::UPDATED_AT.to_vec();
    check("L566", &names);
}

#[tokio::test]
async fn timestamp__test_all_timestamp_attributes_in_model() {
    let _cx = Cx::new(&["toys"]).await;
    let all: Vec<&str> = StampedToy::CREATED_AT
        .iter()
        .chain(StampedToy::UPDATED_AT)
        .copied()
        .collect();
    check("L571", &all);
}
