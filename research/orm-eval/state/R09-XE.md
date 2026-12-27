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

## Update (XE, restart)
- **type/adapter_specific_registry_test (11) -> port.** `TypeRegistry` gained `add_modifier`, `lookup_kw`, `force_override` (Rails' three-way `override`
  priority) and Rails' `Unknown type :foo`; `TypeConflictError` is mapped (D1999).
- **type/type_map_test (18) -> 17 port + 1 compile-fail.** New `types::type_map::{TypeMap, HashLookupTypeMap, Matcher, Key}` (matchers, parent fallback, memoised
  `fetch`, aliasing that keeps `(20)` metadata, lookup arguments). The shared rows run against both classes in Rails; the trace holds the first class's assertions only,
  so the second run is exercised and not compared. `register_type(key)` with neither value nor block is a compile-fail probe (`register` needs the value).
- **persistence_test (7) -> 4 compile-fail (delete/destroy of new and stored records: the record is consumed or has no `delete`) + 3 port.**
- **primary_keys_test:** 3 `to_key` rows ported (persisted halves); `primary_key_values_present` rows stay R09 (they ask a *new* record whether its key is set).
- **nested_attributes_test (21) stay R09:** `nested_attributes_options` hash/proc storage, `respond_to?(:x_attributes=)`, a subclass overriding the generated writer and calling `super`,
  `@ship.stub(:id, ..)` composite-id stubs, `assert_same` on an in-memory built record, `attr_accessor` on a child read by a callback, assigning into the in-memory
  `association.target` array. The typed counterpart (`Graph`, D114) is covered by the ported nested/autosave rows.
- **yaml_serialization_test (17) and message_pack_test (6) stay R09:** Psych YAML dumps/loads of records, Rails v1/v2/4.1/4.2 YAML fixtures, `to_yaml` of a TimeWithZone, `Marshal` binary,
  and ActiveSupport's MessagePack extension with enshrined wire type IDs 118-120 and `MissingClassError` on a class name that no longer exists. Loco records serialise with serde (D980).
- **autosave (24) re-checked:** `assignment_before_parent_saved` / `before_either_saved` (x2 each) assert Ruby in-memory state (`persisted?`/`new_record?` flags, record equality
  with sequence ids, `association(:x).reload`); the persisted outcome is already ported through the `Graph::create(..).has_one/.belongs_to` rows.
