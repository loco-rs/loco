//! Rows of unit A3 (D127) that need something loco-orm does not build: the port stops on both
//! dialects and the report records the gap (`research/orm-eval/state/GAPS-PP.md`).
#![allow(non_snake_case)]
use crate::common::gap;

#[tokio::test]
async fn autosave_association__test_autosave_works_even_when_other_callbacks_update_the_parent_model(
) {
    if gap("callback-writes") {
        return;
    }
    unreachable!("known gap: callback-writes");
}

#[tokio::test]
async fn autosave_association__test_parent_should_save_children_record_with_foreign_key_validation_set_in_before_save_callback(
) {
    if gap("callback-writes") {
        return;
    }
    unreachable!("known gap: callback-writes");
}

#[tokio::test]
async fn autosave_association__test_callbacks_firing_order_on_create() {
    if gap("autosave-callback-interleave") {
        return;
    }
    unreachable!("known gap: autosave-callback-interleave");
}

#[tokio::test]
async fn autosave_association__test_callbacks_firing_order_on_update() {
    if gap("autosave-callback-interleave") {
        return;
    }
    unreachable!("known gap: autosave-callback-interleave");
}

#[tokio::test]
async fn autosave_association__test_callbacks_firing_order_on_save() {
    if gap("autosave-callback-interleave") {
        return;
    }
    unreachable!("known gap: autosave-callback-interleave");
}

#[tokio::test]
async fn autosave_association__test_autosave_new_record_with_after_create_callback() {
    if gap("autosave-callback-interleave") {
        return;
    }
    unreachable!("known gap: autosave-callback-interleave");
}

#[tokio::test]
async fn autosave_association__test_callbacks_on_child_when_parent_autosaves_polymorphic_child_with_inverse_of(
) {
    if gap("polymorphic-inverse-callbacks") {
        return;
    }
    unreachable!("known gap: polymorphic-inverse-callbacks");
}

#[tokio::test]
async fn autosave_association__test_callbacks_on_child_when_polymorphic_child_with_inverse_of_autosaves_parent(
) {
    if gap("polymorphic-inverse-callbacks") {
        return;
    }
    unreachable!("known gap: polymorphic-inverse-callbacks");
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_counter_after_touch() {
    if gap("belongs-to-touch-counter") {
        return;
    }
    unreachable!("known gap: belongs-to-touch-counter");
}

#[tokio::test]
async fn associations__belongs_to_associations__test_dependency_should_halt_parent_destruction() {
    if gap("belongs-to-dependent") {
        return;
    }
    unreachable!("known gap: belongs-to-dependent");
}

#[tokio::test]
async fn associations__belongs_to_associations__test_dependency_should_halt_parent_destruction_with_cascaded_three_levels(
) {
    if gap("belongs-to-dependent") {
        return;
    }
    unreachable!("known gap: belongs-to-dependent");
}

#[tokio::test]
async fn associations__has_one_associations__test_association_attributes_are_available_to_after_initialize(
) {
    if gap("after-initialize-association-attrs") {
        return;
    }
    unreachable!("known gap: after-initialize-association-attrs");
}

#[tokio::test]
async fn associations__has_one_associations__test_destroyed_by_association_set_in_child_destroy_callback_on_parent_destroy(
) {
    if gap("destroyed-by-association") {
        return;
    }
    unreachable!("known gap: destroyed-by-association");
}

#[tokio::test]
async fn associations__has_one_associations__test_destroyed_by_association_set_in_child_destroy_callback_on_replace(
) {
    if gap("destroyed-by-association") {
        return;
    }
    unreachable!("known gap: destroyed-by-association");
}
