//! Rows of unit A5 (D164) that need something loco-orm does not build: the port stops on both
//! dialects and the report records the gap (`research/orm-eval/state/GAPS-PP.md`).
#![allow(non_snake_case)]
use crate::common::gap;
use loco_orm_conformance::ar::au::{seed_next_id, take_ship_log, AuBird, AuParrot, AuPirate};
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

const CATCH: &str = "Don' botharrr talkin' like one, savvy?";

#[tokio::test]
async fn autosave_association__test_composite_primary_key_autosave() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

#[tokio::test]
async fn autosave_association__test_errors_details_with_error_on_base_should_be_indexed_when_passed_as_array(
) {
    if gap("nested-base-errors") {
        return;
    }
    unreachable!("known gap: nested-base-errors");
}

#[tokio::test]
async fn autosave_association__test_indexed_errors_should_be_properly_translated() {
    if gap("i18n-messages") {
        return;
    }
    unreachable!("known gap: i18n-messages");
}

#[tokio::test]
async fn autosave_association__test_indexed_errors_on_base_attribute_should_be_properly_translated()
{
    if gap("i18n-messages") {
        return;
    }
    unreachable!("known gap: i18n-messages");
}

#[tokio::test]
async fn autosave_association__test_assign_ids_with_belongs_to_cpk_model() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

#[tokio::test]
async fn autosave_association__test_assign_ids_with_cpk_for_two_models() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

#[tokio::test]
async fn autosave_association__test_has_one_cpk_has_one_autosave_with_id() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

#[tokio::test]
async fn autosave_association__test_assign_ids_for_through_a_belongs_to() {
    if gap("through-ids-new-owner") {
        return;
    }
    unreachable!("known gap: through-ids-new-owner");
}

#[tokio::test]
async fn autosave_association__test_autosave_cpk_association_should_destroy_parent_association_when_marked_for_destruction(
) {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

#[tokio::test]
async fn autosave_association__test_should_run_add_callback_callback_type_s_for_has_many() {
    // `Pirate.new(..).birds_with_method_callbacks.build(name:)`: both callbacks run at the attach
    // on the new owner, where the bird has no id (`<new>`), before anything is written (D209).
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    take_ship_log();
    Graph::create(AuPirate::new().catchphrase("Arr"))
        .has_many(
            AuPirate::birds_with_method_callbacks,
            AuBird::new().name("Crowe the One-Eyed"),
        )
        .save(&tx)
        .await
        .expect("saved");
    check("L1460", &take_ship_log());
}

#[tokio::test]
async fn autosave_association__test_should_run_remove_callback_callback_type_s_for_has_many() {
    // `pirate.birds_with_method_callbacks.each(&:mark_for_destruction); pirate.save`: the autosave
    // destroys the marked bird between `before_remove` and `after_remove` (D209).
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // The recorder's `birds` sequence stood at 2 on SQLite and at 1 on PostgreSQL.
    let next = if Dialect::current() == Dialect::Sqlite { 2 } else { 1 };
    seed_next_id(&tx, "birds", next).await;
    let pirate = AuPirate::new().catchphrase(CATCH).create(&tx).await.expect("ok");
    let bird = pirate
        .assoc(AuPirate::birds_with_method_callbacks)
        .create(AuBird::new().name("Crowe the One-Eyed"), &tx)
        .await
        .expect("ok");
    take_ship_log();
    Graph::of(&pirate)
        .has_many(AuPirate::birds_with_method_callbacks, Destroy(bird))
        .save(&tx)
        .await
        .expect("ok");
    check("L1478", &take_ship_log());
}

#[tokio::test]
async fn autosave_association__test_should_run_add_callback_callback_type_s_for_habtm() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    take_ship_log();
    Graph::create(AuPirate::new().catchphrase("Arr"))
        .habtm(
            AuPirate::parrots_with_method_callbacks,
            AuParrot::new().name("Crowe the One-Eyed"),
        )
        .save(&tx)
        .await
        .expect("saved");
    check("L1644", &take_ship_log());
}

#[tokio::test]
async fn autosave_association__test_should_run_remove_callback_callback_type_s_for_habtm() {
    // The marked parrot leaves the join table; the parrot row stays.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let pirate = AuPirate::new().catchphrase(CATCH).create(&tx).await.expect("ok");
    let parrot = pirate
        .assoc(AuPirate::parrots_with_method_callbacks)
        .create(AuParrot::new().name("Crowe the One-Eyed"), &tx)
        .await
        .expect("ok");
    take_ship_log();
    Graph::of(&pirate)
        .habtm(AuPirate::parrots_with_method_callbacks, Destroy(parrot))
        .save(&tx)
        .await
        .expect("ok");
    check("L1662", &take_ship_log());
}

#[tokio::test]
async fn autosave_association__test_recognizes_inverse_polymorphic_association_changes_with_same_foreign_key(
) {
    if gap("polymorphic-inverse-autosave") {
        return;
    }
    unreachable!("known gap: polymorphic-inverse-autosave");
}

#[tokio::test]
async fn autosave_association__test_should_default_invalid_error_from_i18n() {
    if gap("i18n-messages") {
        return;
    }
    unreachable!("known gap: i18n-messages");
}

#[tokio::test]
async fn autosave_association__test_validations_still_fire_on_unchanged_association_with_custom_validation_context(
) {
    if gap("validation-contexts-associated") {
        return;
    }
    unreachable!("known gap: validation-contexts-associated");
}

#[tokio::test]
async fn autosave_association__test_validations_still_fire_on_unchanged_association_with_custom_validation_context_2(
) {
    if gap("validation-contexts-associated") {
        return;
    }
    unreachable!("known gap: validation-contexts-associated");
}

#[tokio::test]
async fn autosave_association__test_should_update_children_when_association_redefined_in_subclass()
{
    if gap("sti-association-redefinition") {
        return;
    }
    unreachable!("known gap: sti-association-redefinition");
}

#[tokio::test]
async fn autosave_association__test_should_not_raise_error() {
    if gap("polymorphic-record-attachment") {
        return;
    }
    unreachable!("known gap: polymorphic-record-attachment");
}

#[tokio::test]
async fn autosave_association__test_should_be_invalid_when_nested_attributes_deletion_breaks_validation(
) {
    if gap("nested-destroy-validation") {
        return;
    }
    unreachable!("known gap: nested-destroy-validation");
}

