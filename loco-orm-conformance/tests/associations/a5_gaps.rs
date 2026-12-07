//! Rows of unit A5 (D164) that need something loco-orm does not build: the port stops on both
//! dialects and the report records the gap (`research/orm-eval/state/GAPS-PP.md`).
#![allow(non_snake_case)]
use crate::common::gap;
use loco_orm_conformance::ar::cr::{CrBook, CrOrder};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn autosave_association__test_composite_primary_key_autosave() {
    let cx = Cx::new(&["cpk_orders", "cpk_books"]).await;
    let tx = cx.tx().await;
    // `Cpk::Order.create!(id: [1, 2], book: Cpk::Book.new(title: "Book", id: [3, 4]))`: the child
    // takes the owner's whole key, `(shop_id, order_id)`, and the counter cache counts it.
    let order = Graph::create(CrOrder::new().shop_id(1).id(2))
        .has_one(
            CrOrder::book,
            CrBook::new().author_id(Id::new(3)).id(4).title("Book"),
        )
        .save(&tx)
        .await
        .unwrap();
    let order = order.reload(&tx).await.unwrap();
    check("L570", &order);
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
    if gap("unloaded-relation-value") {
        return;
    }
    unreachable!("known gap: unloaded-relation-value");
}

#[tokio::test]
async fn autosave_association__test_assign_ids_with_cpk_for_two_models() {
    if gap("unloaded-relation-value") {
        return;
    }
    unreachable!("known gap: unloaded-relation-value");
}

#[tokio::test]
async fn autosave_association__test_has_one_cpk_has_one_autosave_with_id() {
    let cx = Cx::new(&["cpk_orders", "cpk_books"]).await;
    let tx = cx.tx().await;
    // `OrderWithPrimaryKeyAssociatedBook.create!(book: book, shop_id: 2)`: `has_one :book,
    // foreign_key: :order_id` reads the owner's `id` column; the order's `id` is generated.
    let book = CrBook::new()
        .author_id(Id::new(1))
        .id(3)
        .shop_id(Some(2))
        .create(&tx)
        .await
        .unwrap();
    let order = CrOrder::new().shop_id(2).create(&tx).await.unwrap();
    order.assoc(CrOrder::book_by_id).set(&book, &tx).await.unwrap();
    let book = book.reload(&tx).await.unwrap();
    let owner = book.related(CrBook::order).first(&tx).await.unwrap().unwrap();
    check("L1018", &vec![i64::from(owner.shop_id), owner.id]);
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
    if gap("marked-for-destruction-flag") {
        return;
    }
    unreachable!("known gap: marked-for-destruction-flag");
}

#[tokio::test]
async fn autosave_association__test_should_run_add_callback_callback_type_s_for_has_many() {
    if gap("association-callbacks") {
        return;
    }
    unreachable!("known gap: association-callbacks");
}

#[tokio::test]
async fn autosave_association__test_should_run_remove_callback_callback_type_s_for_has_many() {
    if gap("association-callbacks") {
        return;
    }
    unreachable!("known gap: association-callbacks");
}

#[tokio::test]
async fn autosave_association__test_should_run_add_callback_callback_type_s_for_habtm() {
    if gap("association-callbacks") {
        return;
    }
    unreachable!("known gap: association-callbacks");
}

#[tokio::test]
async fn autosave_association__test_should_run_remove_callback_callback_type_s_for_habtm() {
    if gap("association-callbacks") {
        return;
    }
    unreachable!("known gap: association-callbacks");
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

