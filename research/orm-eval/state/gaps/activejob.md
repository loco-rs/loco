# Gaps, group activejob

All rows are in `activejob__destroy_association_async` (`activerecord/test/activejob/destroy_association_async_test.rb`).

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| associations | test_destroying_a_record_destroys_the_has_many_through_records_using_a_job, test_destroying_a_record_destroys_has_many_through_associated_by_composite_primary_key_using_a_job, test_destroying_a_scoped_has_many_through_only_deletes_within_the_scope_deleted, test_enqueues_the_has_many_through_to_be_deleted_with_custom_primary_key, test_rollback_prevents_jobs_from_being_enqueued | `destroy-async-through`: a `has_many` with `through` and `dependent = destroy_async` gives an `Error::Configuration` when the owner is destroyed; Rails destroys the join rows by a job | none: the declared option works | - |
| associations | test_belongs_to, test_belongs_to_associated_by_composite_primary_key, test_enqueues_belongs_to_to_be_deleted_with_custom_primary_key, test_polymorphic_belongs_to, test_enqueues_belongs_to_to_be_deleted_with_ensuring_function | `destroy-async-belongs-to`: `belongs_to` takes only `dependent = delete` | `#[belongs_to(.., dependent = destroy_async)]` | - |
| associations | test_enqueues_multiple_jobs_if_count_of_dependent_records_to_destroy_is_greater_than_batch_size | `destroy-async-batch-size`: one job takes all the dependents of an owner (Rails `destroy_association_async_batch_size`) | `ConnectOptions::destroy_async_batch_size(n)` | - |
| associations | test_has_many_ensures_function_for_parent, test_has_one_ensures_function_for_parent | `destroy-async-owner-check`: a job whose owner still exists does not fail; in Rails it raises `DestroyAssociationAsyncError`, unless `ensuring_owner_was` says the owner is gone | an error of its own from `DestroyJob::run`, and an `ensuring_owner_was` option | - |
