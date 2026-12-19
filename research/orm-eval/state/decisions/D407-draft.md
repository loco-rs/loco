# D407 draft: evidence table for the n/a candidates (unit SR, DRAFT, the coordinator rules)

Rule applied (D205): a missing loco-orm feature is `gap` (buildable later) or `build now`, never `n/a`.
`n/a` only where the test has no observable to compare, or the divergence is deliberate and already has a D row.
Evidence pointers: `GAPS-PP:<n>` is a line of `research/orm-eval/state/GAPS-PP.md`; rows are
`file:test` under `loco-orm-conformance/tests/`. I did not edit the manifest. Row counts are the
distinct test fns that name the slug in `gap("..")` / `known_gap`, so one fn can cover two dialect halves.
Where I could not find a row I say so instead of guessing.

## SR (my own candidates)

| slug | rows | dialect | unit's reason | evidence | rec |
|---|---|---|---|---|---|
| oracle-opaque-value | 13 rows named by D242 (the grep shows 20 fns, the extra ones are fns that also use a real check): deprecation `test_report_warns_in_warn_mode` + `_2`; bind_parameter `test_binds_are_logged`; migration__index `test_add_index_fallback_to_short_name`, `test_add_index_works_with_long_index_names`, `test_internal_index_with_name_matching_database_limit`; migration `test_create_table_with_if_not_exists_true`, `..with_indexes_and_if_not_exists_true`, `test_drop_index_from_table_named_values`, `test_drop_index_by_name`, `test_with_advisory_lock_closes_connection`; change_schema `test_drop_table(s)_if_exists_nothing_raised`; reflection `test_chain`; transaction_instrumentation x2; primary_keys `test_customized_primary_key_auto_assigns_on_save`; aggregations `..redefinition_reflections_should_differ..`; serialized_attribute x3 | both; the Postgres-only half (GAPS-PP:653,660) keeps real SQLite checks | the oracle trace holds an opaque object or a volatile value (a connection, a log line, a reflection chain), flagged `opaque` / `passed:false`, so the comparator skips it and a port compares nothing | GAPS-PP:635, 653, 660; D242, D254, D397, D408 | n/a for the Postgres-only halves and the rows whose recorded value is a connection/log/reflection object (no observable). **gap** for the index-name rows (3) and `test_binds_are_logged`: the name or the logged bind text is an observable if the oracle is re-recorded to keep the string |
| custom-attribute-type (a) | `at_types/types.rs types__test_attributes_which_are_invalid_for_database_can_still_be_reassigned` | both | needs a lazy typed writer: `Draft::get` decodes via `from_bind`, so a `Codec` is dumped at assignment, not at save | GAPS-PP:247, 674; D165, D219, D254 | gap (core redesign of the writer) |
| custom-attribute-type (b) | `at_attribute_methods/gaps.rs attribute_methods__test_time_zone_aware_custom_attributes` | both | a user type over a column of another type; `type_for_attribute` answers it; the row has no recorded assertion | GAPS-PP:247; D396 called it an n/a candidate | gap. The no-recorded-assertion half is an oracle fact: if the trace really holds nothing for it, n/a is allowed for that half only |
| sti-custom-attribute-type | `persistence/inheritance_i2.rs inheritance__test_sti_with_custom_type`, `inheritance__test_polymorphic_associations_custom_type` | both | `attribute :type, :omg_sti` rewrites the stored discriminator and the polymorphic type; the STI loader has no type-column codec seam | GAPS-PP:247; D165 | gap (a column type hook, §6.1) |
| sqlite-rebuild-statement-count | `migrations/migration__columns.rs migration__columns__test_remove_columns_single_statement`, `..test_add_timestamps_single_statement` | SQLite only | Rails counts the 14 statements of its table copy; loco-orm rebuilds with its own, and a bulk block runs one rebuild per step | GAPS-PP:574, 650, 654, 661; D229, D396, D401 | gap: build one rebuild for a bulk block. Caveat: even then the count will not equal Rails' 14, so the row may end up n/a (no observable shared with Rails) after the build. Coordinator's call |
| sqlite-remove-column-keeps-index | `migrations/migration__columns.rs migration__columns__test_remove_column_with_multi_column_index` | SQLite only (Postgres half asserts) | `remove_column` drops every index with the column on both dialects; Rails' SQLite keeps it | GAPS-PP:14, 712, 775; D263, D396, D401; SPEC §10.15 | n/a: deliberate divergence with a D row (D263) |

## QR

| slug | rows | dialect | unit's reason | evidence | rec |
|---|---|---|---|---|---|
| deprecation L38 x2, L152 | not found. I grepped `L38` / `L152` in the manifest and tests and found no deprecation row with those keys; the `association-deprecation` rows are GAPS-PP:98 and the `oracle-opaque-value` deprecation rows are `associations__deprecation test_report_warns_in_warn_mode` (+`_2`) | unknown | unknown | GAPS-PP:98 (`association-deprecation`: "no deprecation reporter, none, Rails-only"), 163, 165 | gap by D205 (a deprecation reporter is buildable). QR must give the file:line before this can be ruled |

## AG

| slug | rows | dialect | unit's reason | evidence | rec |
|---|---|---|---|---|---|
| inverse-of-identity | `associations_h3_gaps.rs` `test_belongs_to_a_model_with_composite_primary_key_sets_inverse_of`, `..composite_association_primary_key_sets_inverse_of` | both | `assert_same` compares Ruby object identity of two loaded records; a loaded row owns its data (SPEC §12), the inverse is carried by value | GAPS-PP:440; D206 | n/a: no observable (object identity), deliberate, D206 + SPEC §12 |
| create-with-nested-attributes | `querying/q3_gaps.rs relations__test_create_with_nested_attributes`; `associations/nested_attributes.rs nested_attributes__test_should_not_create_duplicates_with_create_with` | both | nested attributes are a `Graph` on a model, not part of a relation's create shape | GAPS-PP:183, 604, 834; D124, D162 | gap (`Query::create_with` taking a graph) |
| deprecated-build | `associations/deprecated_z1.rs` belongs_to / has_one `test_build_association` | both | `build_<assoc>` is a pure value with no handle to report a deprecation to | GAPS-PP:163; D131 | gap (`build` taking `&impl Executor` for deprecated relations only) |

## D93-blocked

| slug | rows | dialect | unit's reason | evidence | rec |
|---|---|---|---|---|---|
| association-target-memory | 14 rows (the grep shows 15 fns across `associations_au_gaps`, `associations_h3_gaps`, `associations_hb_gaps`, `associations_t4`, `associations__inverse_associations`, `callbacks/nested_attributes_with_callbacks`): a value only an in-memory loaded target holds | both | no in-memory association target on a loaded owner | GAPS-PP:425, 520, 550, 552, 641, 643, 762, 787, 815, 822, 824; D209 | gap, blocked on D93 |
| association-writers-memory | `associations__has_and_belongs_to_many_associations test_updating_attributes_on_non_rich_associations`; `associations/b2.rs test_should_set_foreign_key_on_create_association_with_unpersisted_owner` | both | recorded keys are only in-memory state | GAPS-PP:68, 91; D111 | gap, blocked on D93 |
| association-callbacks-build | `associations_h3_gaps.rs ..test_child_is_visible_to_join_model_in_add_association_callbacks`; `associations_t4.rs ..test_association_callback_ordering` (autosave `test_should_run_add_callback..` rows are named by GAPS-PP:427 but I did not find them under this slug) | both | Rails runs `before_add` / `after_add` at `build`, where loco-orm has no callback | GAPS-PP:427, 429, 549, 553, 636, 758, 836; D209 | gap, blocked on D93 |

## AH

| slug | rows | evidence | rec |
|---|---|---|---|
| L142 | not identifiable: five files have an `L142` key (filter_attributes, locking, migration__exclusion_constraint, attributes.rs comment) and none is tagged as an AH candidate. AH must give the file | none | no recommendation until the file is named; by D205, gap unless there is no observable |

## IN

| slug | rows | dialect | unit's reason | evidence | rec |
|---|---|---|---|---|---|
| relation-to-sql-value | `associations__eager.rs` `test_loading_from_an_association_that_has_a_hash_of_conditions` | both | the recorded value carries the relation's own SQL text | GAPS-PP:134, 419; D203 | gap (render a relation as a value) |
| query-cache-event-payload | `query_cache__test_cache_notifications_can_be_overridden` | both | the hit event is typed and closed; no Rails-style payload keys | GAPS-PP:122 ("none suggested") | gap, unless the coordinator writes a D row recording the closed event as deliberate, which makes it n/a |
| query-cache-async | `querying/calculations.rs calculations__test_calculation_with_query_cache` | both | `async_count` returns a promise; no deferred load | GAPS-PP:125, 380 | gap (with async-load) |
| schema-cache-queries | `persistence/primary_keys_pk.rs primary_keys__test_create_without_primary_key_no_extra_query` (the `gap()` call is not by slug string, so I did not trace the fn name) | both | `assert_queries_count(include_schema: true)`; loco-orm has no schema cache | GAPS-PP:85, 90, 650, 654, 661; sibling `schema-cache` closed na(R10) by D278 | n/a if D278's ruling is extended (no schema queries exist to count); otherwise gap |
| in-list-bind-limit | bind_parameter `test_too_many_binds`, `..with_query_cache` | both | Rails inlines a long IN list; loco-orm always binds | GAPS-PP:633, 715, 774, 778; D242 | n/a: deliberate divergence with a D row (D242). Open point: the real limits (32766 SQLite, 65535 Postgres) are an observable loco-orm could test itself |
| engine-row-order | `relation__update_all_r4.rs relation__update_all__test_dynamic_update_all_with_two_joins_on_the_target` | SQLite and Postgres traces disagree | the unordered read gives id order on SQLite and heap order on Postgres; no one order matches both | GAPS-PP:274; D175 | n/a: no stable observable (engine row order) |
| async-load | `associations__has_many_hm.rs test_async_load_has_many` | both | no async relation load (D61 excludes ambient pools) | GAPS-PP:225 | gap |
| async-multi-db | relation__load_async `test_scheduled_4`, `test_simple_query_4` | both | needs a second database in the harness | GAPS-PP:170, 650, 654, 661; D130 | gap (a second `Cx`) |
| prepared-statement-registry | bind_parameter `test_statement_cache`, `..with_query_cache`, `..with_find`, `..with_find_by`, `..with_in_clause`, `..with_sql_string_literal` (6 rows; the task lists 2) | both | the rows assert on the adapter's own statement registry (`statement_cache.key?`, `clear_cache!`) | GAPS-PP:584, 650, 651, 654, 655, 661, 662, 767; D230 | n/a: no observable beyond Rails' internal registry, D230 |

## BE

| slug | rows | dialect | unit's reason | evidence | rec |
|---|---|---|---|---|---|
| sti-default-kind | inheritance `test_inheritance_new_with_subclass_as_default`, `_2` | both | `Company.new` takes its class from the column default of `type` | GAPS-PP:250; D165, D406 | gap (a model-level default kind on the base's create) |
| sti-association-redefinition | autosave_association `test_should_update_children_when_association_redefined_in_subclass` | both | an STI subclass redefines a relation; STI is a closed enum (D61) | GAPS-PP:235; D164, D61 | n/a: deliberate, D61 |
| attribute-writer-override | `persistence/rr.rs secure_token__test_token_calls_the_setter_method` (+ the `build_bulb` row of GAPS-PP:96) | both | no attribute writers to override | GAPS-PP:96, 469; D122 | gap (a `before_assign` hook) |
| unsaved-record-state | base `test_new_record_returns_boolean` | both | a create draft has no `persisted?`; a row read back is always persisted | GAPS-PP:691; D255, D66 | n/a: Ruby record state, same ruling as the D66 `persisted?` rows |
| destroy-returns-false | `associations__has_many_hm.rs test_destroy_does_not_raise_when_association_errors_on_destroy` | both | `delete` answers `Result`; there is no halted-false state | GAPS-PP:223; D166 | n/a only if a D row records "errors are `Err`" as deliberate; D166 is the nearest. Otherwise gap |
| before-committed-all-records | touch_later `test_touching_through_nested_attributes_with/without_before_committed_on_all_records` | both | a process-wide flag that changes which record copies get `before_commit` | GAPS-PP:463, 769; D219 | n/a: no observable on a value record (D219) |
| becomes-dirty | inheritance `test_becomes_and_change_tracking_for_inheritance_columns` | both | `becomes_as` returns a new row with no pending changes | GAPS-PP:244; D165 | gap (a changeset carrying the discriminator change) |
| keyless-callbacks | `transactions.rs transactions__test_transaction_rollback_with_primarykeyless_tables` | both | `#[model(key = none, callbacks)]` does not compile; `Callbacks` needs a `Keyed` record | GAPS-PP:383; D192 | gap (commit callbacks over a keyless row) |
| keyless-insert-returning | `associations__join_model.rs test_add_to_join_table_with_no_id` | both | loco-orm sends `INSERT .. RETURNING` for a keyless table; Rails sends a bare `INSERT` | GAPS-PP:138 | gap (a bare INSERT for a keyless table is buildable); the statement text is the only observable |

## Summary of recommendations

* n/a (no observable, or deliberate with a D row): inverse-of-identity, sqlite-remove-column-keeps-index, in-list-bind-limit, engine-row-order, prepared-statement-registry, sti-association-redefinition, unsaved-record-state, before-committed-all-records, and the Postgres-only / opaque-object halves of oracle-opaque-value.
* n/a only if the coordinator confirms a D row: schema-cache-queries (extend D278), destroy-returns-false (D166), query-cache-event-payload.
* gap (buildable): everything else. D93 holds the three association-*-memory/build slugs.
* Not resolvable by me: QR's deprecation L38 x2 / L152 and AH's L142 (rows not found; the owners must name the files).
