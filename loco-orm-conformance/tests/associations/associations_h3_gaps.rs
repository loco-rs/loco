//! Unit H3 (D166): the deferred rows of `has_many_associations_test`, `has_many_through_associations_test`
//! and `associations_test` that need a feature loco-orm does not have. Each stops on a `known_gap`
//! whose slug has a row in GAPS-PP.md; the KPIs count it as not passing.
use crate::common::gap;
use loco_orm_conformance::ar::au::{AuAuthor, StrictCategory};
use loco_orm_conformance::prelude::*;

const THROUGH_FIXTURES: &[&str] = &["authors", "categories", "categorizations"];

/// `Author.first`.
async fn first_author(tx: &Transaction<'_>) -> AuAuthor {
    AuAuthor::query()
        .order_by(AuAuthor::id)
        .first(tx)
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_default_scope_on_join_model(
) {
    if gap("default-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_create_has_many_through_with_default_scope_on_join_model(
) {
    if gap("default-scope-through-writer") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_deleting_from_has_many_through_a_belongs_to_should_not_try_to_update_counter(
) {
    if gap("in-memory-counter") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_create_should_not_raise_exception_when_join_record_has_errors(
) {
    // Rails asserts the unsaved record itself (`Category.create` answers the invalid draft, `c.categorizations.size` counts the unbuilt join records); a draft is not a record (D93), so only the save's outcome is expressible and that is another row.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn associations__has_many_through_associations__test_assign_array_to_new_record_builds_join_records(
) {
    // Rails asserts the unsaved record itself (`Category.create` answers the invalid draft, `c.categorizations.size` counts the unbuilt join records); a draft is not a record (D93), so only the save's outcome is expressible and that is another row.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn associations__has_many_through_associations__test_create_bang_should_raise_exception_when_join_record_has_errors() {
    // `Category.create!(name:, authors: [Author.first])` with an always-invalid join record:
    // one `Graph` carries the category and its author, the join's own rules fail the save (D209).
    let cx = Cx::new(THROUGH_FIXTURES).await;
    let tx = cx.tx().await;
    let author = first_author(&tx).await;
    let created = Graph::create(StrictCategory::new().name("Fishing"))
        .through(StrictCategory::authors, Graph::of(&author))
        .save(&tx)
        .await;
    check_err("L1278", &created);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_save_bang_should_raise_exception_when_join_record_has_errors() {
    // `c = Category.new(.., authors: [Author.first]); c.save!`.
    let cx = Cx::new(THROUGH_FIXTURES).await;
    let tx = cx.tx().await;
    let author = first_author(&tx).await;
    let graph = Graph::create(StrictCategory::new().name("Fishing"))
        .through(StrictCategory::authors, Graph::of(&author));
    check_err("L1288", &graph.save(&tx).await);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_save_returns_falsy_when_join_record_has_errors() {
    // `assert_not c.save`: the failed save is `false`.
    let cx = Cx::new(THROUGH_FIXTURES).await;
    let tx = cx.tx().await;
    let author = first_author(&tx).await;
    let saved = match Graph::create(StrictCategory::new().name("Fishing"))
        .through(StrictCategory::authors, Graph::of(&author))
        .save(&tx)
        .await
    {
        Ok(_) => true,
        Err(Error::Validation(_)) => false,
        Err(other) => panic!("unexpected: {other}"),
    };
    check("L1298", &saved);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_polymorphic_source(
) {
    if gap("through-polymorphic-source") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_polymorhic_join_model(
) {
    if gap("through-polymorphic-source") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_default_scope_on_the_target(
) {
    if gap("default-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_unscope_default_scope()
{
    if gap("unscope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_unscope_respects_join_model_default_scope(
) {
    if gap("unscope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_scope_that_should_not_be_fully_merged(
) {
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_do_not_cache_association_reader_if_the_though_method_has_default_scopes(
) {
    if gap("scope-thread") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_unscope_should_affect_to_through_scope(
) {
    if gap("unscope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_through_scope_is_affected_by_unscoping()
{
    if gap("scoping") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_through_scope_isnt_affected_by_scoping()
{
    if gap("scoping") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_update_ids_with_conditions(
) {
    if gap("association-scope-through-column") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_single_has_many_through_association_with_unpersisted_parent_instance(
) {
    // a through read from a `Post.new` whose `author` was assigned in memory: a through query starts at a stored owner's key.
    if gap("through-unsaved-owner") {
        return;
    }
    unreachable!("known gap: through-unsaved-owner");
}

#[tokio::test]
async fn associations__has_many_through_associations__test_nested_has_many_through_association_with_unpersisted_parent_instance(
) {
    // a through read from a `Post.new` whose `author` was assigned in memory: a through query starts at a stored owner's key.
    if gap("through-unsaved-owner") {
        return;
    }
    unreachable!("known gap: through-unsaved-owner");
}

#[tokio::test]
async fn associations__has_many_through_associations__test_child_is_visible_to_join_model_in_add_association_callbacks(
) {
    // `treasure.pets << pet` on a `SentientTreasure.new`: both add callbacks run at the `<<`, before the treasure is saved.
    if gap("association-callbacks-build") {
        return;
    }
    unreachable!("known gap: association-callbacks-build");
}

#[tokio::test]
async fn associations__has_many_through_associations__test_circular_autosave_association_correctly_saves_multiple_records(
) {
    // one new `Seminar` shared by two built sections, saved once through a circular graph: a graph holds one shape per attachment.
    if gap("shared-new-target") {
        return;
    }
    unreachable!("known gap: shared-new-target");
}

#[tokio::test]
async fn associations__has_many_through_associations__test_cpk_stale_target() {
    if gap("composite-keys") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_cpk_association_build_through_singular()
{
    if gap("composite-keys") {
        return;
    }
}

#[tokio::test]
async fn associations__test_loading_the_association_target_should_keep_child_records_marked_for_destruction(
) {
    // `part.mark_for_destruction` then `ship.parts[0].marked_for_destruction?`: the flag is the
    // state of one object held in the association target. `Destroy(part)` is the type-level
    // form of the flag, and a target to look it up in does not exist.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn associations__test_loading_cpk_association_when_persisted_and_in_memory_differ() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_belongs_to_a_model_with_composite_primary_key_sets_inverse_of() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_belongs_to_a_model_with_composite_association_primary_key_sets_inverse_of(
) {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_belongs_to_association_does_not_use_parent_query_constraints_if_not_configured_to(
) {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_append_composite_foreign_key_has_many_association() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_nullify_composite_foreign_key_has_many_association() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_assign_persisted_composite_foreign_key_belongs_to_association() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_nullify_composite_foreign_key_belongs_to_association() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_assign_composite_foreign_key_belongs_to_association() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_assign_belongs_to_cpk_model_by_id_attribute() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_append_composite_foreign_key_has_many_association_with_autosave() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_assign_composite_foreign_key_belongs_to_association_with_autosave() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_append_composite_has_many_through_association() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_append_composite_has_many_through_association_with_autosave() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_nullify_composite_has_many_through_association() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_save_on_parent_saves_children() {
    // `before_create { audit_logs.build .. }`: the callback builds a child that the same save
    // inserts. A chain callback is sync and returns a draft: it cannot add a record to the write.
    if gap("callback-built-children") {
        return;
    }
    unreachable!("known gap: callback-built-children");
}

#[tokio::test]
async fn associations__test_preload_groups_queries_with_same_scope() {
    if gap("preload-grouped-statements") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_grouped_queries_with_already_loaded_records() {
    if gap("no-queries-type-guaranteed") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_grouped_queries_of_through_records() {
    if gap("preload-grouped-statements") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_through_records_with_already_loaded_middle_record() {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_instance_dependent_scope() {
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_instance_dependent_through_scope() {
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_through_instance_dependent_scope() {
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__test_some_already_loaded_associations() {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_groups_queries_with_same_scope_at_second_level() {
    if gap("instrumentation") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_groups_queries_with_same_sql_at_second_level() {
    if gap("instrumentation") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_grouping_sets_inverse_association() {
    if gap("inverse-of") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_can_group_separate_levels() {
    if gap("instrumentation") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_available_records() {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_only_some_records_available() {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_some_records_already_loaded() {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_available_records_with_through_association() {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_only_some_records_available_with_through_associations() {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_available_records_with_multiple_classes() {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_available_records_queries_when_scoped() {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_available_records_queries_when_collection() {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_available_records_queries_when_incomplete() {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_unpersisted_records_with_composite_foreign_key_no_ops() {
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_loaded_belongs_to_association_with_composite_foreign_key() {
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_keeps_built_has_many_records_with_composite_key_no_ops() {
    if gap("collection-proxy") {
        return;
    }
}
