# R09 audit, XE half (the "unsure" rows)

Classified by what the recorded Rails test checks. `port` = built and ported; `R09` = Ruby object protocol, stays.

## tasks/database_tasks_test (39 rows)
- **Ported (28):** `create_current` / `drop_current` by environment (19 rows, one-tier and three-tier: development also covers test unless
  `SKIP_TEST_DATABASE`), `purge_current`, `purge_all`, `truncate_all(environment)` (4), `charset` / `collation` of a current config, `check_schema_file`.
  Built: `EnvConfigs`, `DatabaseTasks::{current_environments, create_current, drop_current, purge_current, purge_all, truncate_current, charset, collation, check_schema_file}`;
  ports in `loco-orm-conformance/tests/misc/database_tasks_current.rs` (real SQLite files; the assertion is which files exist or are emptied).
- **Stay R09 (11):** `register_task` ×2 (a Ruby class registry keyed by adapter regex), `test_k_{create,drop,purge,charset,collation,structure_dump,structure_load}` (a stubbed
  adapter class receives the call: dispatch by Ruby class; Loco dispatches by URL scheme and is covered by the per-dialect rows), `migrate_raise_error_on_failed_check_target_version`
  and `migrate_clears_schema_cache_afterward` (a stubbed method raising / a stubbed cache counting calls).

## autosave_association_test (24 rows) — classified, not ported
- Ruby callback registration internals (stay R09, D127): `*_callbacks_get_called_once` ×3, `should_not_add_the_same_callbacks_multiple_times_*` ×3.
- Ruby object graph / reflection (stay R09, D114): `cyclic_autosaves_*`, `circular_autosave_*`, `a_marked_for_destruction_record_should_not_be_marked_after_reload`,
  `should_(not_)generate_validation_methods_*` ×5.
- `should_rollback_*_if_an_exception_occurred_while_saving` ×8: the test stubs `save` on one instance to raise. The observable (a failing child takes the whole write back) is ported through
  the other autosave rollback rows (D114 §2); a stub that raises has no Rust form. Stay R09.
- `assignment_before_parent_saved` / `before_either_saved` ×4: the observable is the child's key after the parent saves, ported by the `Graph` rows; the rest is `assert_equal a, firm.account`
  object identity. Candidates for a port through `Graph::create(..).has_one(.., existing)` once Graph can attach a persisted child; not done.
