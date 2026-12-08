# Open rows at verify 64 (KPI 2 non-passing)

## 1. How KPI 2 is computed (scripts/orm/kpi.py `kpi_rows` #2, `area_stats`)
- Rows with `scope="in"` and area != arel. `status` kind in {port, compile-fail} is applicable; na/deferred/untriaged are excluded.
- Applicable on each dialect in `row.dialects` (default both). Pass = `passed_on(id, runs)`: every `tests-conformance-<dialect>*.txt` run says `ok` (sqlite has TWO runs: plain and `-rev`), and the oracle jsonl for that run does not show checks==0 and failed==false (that turns `ok` into `skipped`).
- A known_gap test returns early (libtest `ok`) but `known_gap()` writes `{checks:0,gap:slug}` to the oracle report, so it is demoted to `skipped` = not passing.
- Reproduced: sqlite 3697/4342, postgres 3836/4406 (script: /tmp/claude-0/s/765457742273/scratchpad/open_rows.py, run `PYTHONPATH=. python3` from scripts/orm; data in open.json).

## 2. Buckets

| bucket | sqlite | postgres |
|---|---|---|
| (a) known_gap stub (oracle report has `gap` slug) | 472 | 472 |
| (b) FAILED in libtest | 0 | 0 |
| (c) ignored | 0 | 0 |
| (d) no result: no test fn exists for the port row | 56 | 60 |
| (e) compile-fail not passing | 0 | 0 |
| (f) other: ran but all-skip (`skipped`) | 117 | 38 |
| total | 645 | 570 |

Key findings: zero FAILED, zero ignored. Gaps (472 each) are 73% of the sqlite and 83% of the postgres remainder. 213 distinct gap slugs, 11 of them exist on one dialect only (sqlite-*, reflect-schema-qualified, oracle-sequence-id etc.). Long tail: ~120 slugs have 1 row each. Compile-fail: the single non-passing compile-fail row (scoping__named_scoping__test_eager_default_scope_relations_are_remove...) is in (d) (no ui probe/result found).

## 3. Bucket (a): top 40 gap slugs (rows per dialect s/p; shards = manifest shard (rows), `ar/` and `_test` dropped)

| slug | s | p | shards |
|---|---|---|---|
| migration-files-runtime | 19 | 19 | migration(11), migrator(8) |
| composite-key-relations | 18 | 18 | associations(6), associations/belongs_to_associations(5), associations/has_many_associations(2), associations/has_one_associations(2) |
| persistence-composite-key | 17 | 17 | calculations(8), associations(5), relation/where_chain(2), associations/belongs_to_associations(1) |
| schema-cache | 11 | 11 | tasks/database_tasks(7), schema_loading(4) |
| default-scope-includes | 9 | 9 | associations/eager(8), associations/nested_through_associations(1) |
| no-queries-type-guaranteed | 9 | 9 | associations/eager(3), associations/has_many_associations(3), associations/has_many_through_associations(1), associations(1) |
| unsaved-owner-relation | 9 | 9 | associations/has_many_associations(2), associations/has_one_associations(2), associations(2), associations/belongs_to_associations(1) |
| partial-select | 8 | 8 | associations/has_many_associations(3), scoping/relation_scoping(2), associations/has_and_belongs_to_many_associations(1), associations/join_model(1) |
| composite-key-through | 7 | 7 | associations/has_many_through_associations(3), associations(3), associations/eager(1) |
| transient-decimal-cast | 7 | 7 | validations/numericality_validation(7) |
| association-callbacks | 6 | 6 | associations/callbacks(6) |
| prepared-statement-registry | 6 | 6 | bind_parameter(6) |
| result-object | 6 | 6 | result(5), column_alias(1) |
| serialized-attribute | 6 | 6 | finder(3), query_cache(2), scoping/named_scoping(1) |
| composite-key-nullable-component | 5 | 5 | associations(4), associations/has_one_associations(1) |
| eager-load-nested | 5 | 5 | associations/cascaded_eager_loading(2), associations/eager(2), finder(1) |
| inverse-of-polymorphic | 5 | 5 | associations/inverse_associations(5) |
| relation-unloaded-sql | 5 | 5 | associations/nested_through_associations(2), associations/join_model(1), autosave_association(1), locking(1) |
| scope-includes-filter | 5 | 5 | scoping/default_scoping(4), associations/has_many_associations(1) |
| scope-select | 5 | 5 | scoping/default_scoping(2), associations/has_many_associations(1), associations/has_one_through_associations(1), relation/select(1) |
| after-commit-dedupe | 4 | 4 | transaction_callbacks(4) |
| association-scope | 4 | 4 | associations(3), associations/nested_through_associations(1) |
| default-scope-join-on | 4 | 4 | associations/inner_join_association(3), associations/left_outer_join_association(1) |
| has-many-counter-live | 4 | 4 | associations/has_many_associations(4) |
| i18n-messages | 4 | 4 | autosave_association(3), associations/has_many_associations(1) |
| loaded-read-silent | 4 | 4 | scoping/named_scoping(4) |
| nested-error-objects | 4 | 4 | associations/nested_error(4) |
| owner-scope-preload | 4 | 4 | associations/eager(4) |
| preload-through-hops | 4 | 4 | associations(4) |
| association-write-statement-count | 3 | 3 | associations/has_one_associations(3) |
| before-hook-write | 3 | 3 | transactions(3) |
| callback-chain | 3 | 3 | associations/has_many_associations(2), associations/has_many_through_associations(1) |
| callback-writes | 3 | 3 | autosave_association(2), transaction_callbacks(1) |
| change-table-exists-queries | 3 | 3 | migration/change_table(3) |
| collection-proxy | 3 | 3 | associations/join_model(2), associations/extension(1) |
| commit-callback-writes | 3 | 3 | transaction_callbacks(3) |
| composite-key-polymorphic | 3 | 3 | associations/belongs_to_associations(1), associations/eager(1), associations(1) |
| composite-keys | 3 | 3 | insert_all(1), persistence(1), relations(1) |
| counter-cache-size | 3 | 3 | associations/belongs_to_associations(2), counter_cache(1) |
| default-scope-joins | 3 | 3 | scoping/relation_scoping(3) |

Remaining 173 slugs cover 235 sqlite / 235 postgres rows (full list in open.json). Top by shard (rows, both dialects max): 
sqlite gap rows by shard: associations 46, associations/has_many_associations 35, associations/eager 32, associations/belongs_to_associations 29, associations/has_one_associations 19, autosave_association 17, associations/has_many_through_associations 15, calculations 13, finder 12, associations/inverse_associations 11, inheritance 11, migration 11, scoping/default_scoping 10, associations/join_model 9

## 4. Buckets (b) and (d)

(b) FAILED: none on either dialect.

(d) 56 sqlite rows, 60 postgres rows: all `status=port` (one compile-fail), and NO `fn <row id>` exists anywhere in loco-orm-conformance/tests and no line in libtest or oracle output. Cause: ported-in-manifest, test never written (or id mismatch). The 56 are identical on both dialects; postgres adds 4 transaction_isolation rows (Postgres-only, also unwritten). Grouped by shard (test ids drop the shard prefix):

- explain_test (11): relation_explain; relation_explain_with_average; relation_explain_with_count; relation_explain_with_count_and_argument; relation_explain_with_minimum; relation_explain_with_maximum; relation_explain_with_sum; relation_explain_with_first; relation_explain_with_last; relation_explain_with_pluck; relation_explain_with_pluck_with_args
- unsafe_raw_sql_test (10): order_allows_symbol_column_name; order_allows_downcase_symbol_direction; order_allows_upcase_symbol_direction; order_allows_string_direction; order_allows_multiple_columns; order_allows_mixed; pluck_allows_symbol_column_name; pluck_allows_multiple_column_names; pluck_allows_column_names_with_includes; pluck_allows_auto_generated_attributes
- relation/select_test (7): select_with_hash_argument; select_with_reserved_words_aliases; select_with_one_level_hash_argument; select_with_hash_and_table_alias; select_with_hash_argument_with_few_tables; type_casted_extra_select_with_eager_loading; enumerate_columns_in_select_statements
- associations/eager_singularization_test (5): eager_no_extra_singularization_belongs_to; eager_no_extra_singularization_has_one; eager_no_extra_singularization_has_many; eager_no_extra_singularization_has_many_through_; eager_no_extra_singularization_has_many_through_
- relation/order_test (4): order_asc; order_desc; order_with_association; order_with_association_alias
- transaction_isolation_test (4): pool_transaction_isolation_level_cannot_be_set_w; with_transaction_isolation_level_cannot_be_set_w; with_transaction_isolation_level_cannot_be_chang; invalid_isolation_level_raises_transactionisolat
- reflection_test (3): scope_chain_does_not_interfere_with_hmt_with_pol; scope_chain_of_polymorphic_association_does_not_; includes_accepts_symbols
- associations/bidirectional_destroy_dependencies_test (2): bidirectional_dependence_when_destroying_item_wi; bidirectional_dependence_when_destroying_item_wi
- associations/eager_load_nested_include_test (2): include_query; missing_data_in_a_nested_include_should_not_caus
- associations/required_test (2): belongs_to_associations_can_be_optional_by_defau; has_one_associations_are_not_required_by_default
- bind_parameter_test (2): too_many_binds; too_many_binds_with_query_cache
- migration/command_recorder_test (2): invert_remove_index_with_positional_column; invert_remove_index_with_column
- defaults_test (1): default_positive_integer
- migration_test (1): add_table_with_decimals
- relation/and_test (1): and
- sanitize_test (1): sanitize_sql_like
- scoping/named_scoping_test (1): eager_default_scope_relations_are_remove
- touch_later_test (1): touching_three_deep

(c)/(e) empty. (f) all-skip rows, 117 sqlite / 38 postgres: oracle shows `skips>=1, checks==0`. In 107 sqlite and 23 postgres of them `rails_skipped` is set: Rails itself did not run the test on that dialect (e.g. sqlite has no exclusion/check/foreign-key-alter support), so these rows are mis-triaged: add `dialects = [...]` to the manifest (or na) and they leave the denominator. By shard (sqlite): comment_test 17, schema_dumper_test 16, migration_test 14, migration/exclusion_constraint_test 12, migration/foreign_key_test 12, migration/check_constraint_test 5, migration/command_recorder_test 5, relations_test 5, invertible_migration_test 3, migration/index_test 3, primary_keys_test 3, associations/deprecation_test 2. Postgres: tasks/database_tasks_test 9, migration_test 6, relations_test 5, migration/pending_migrations_test 4, associations/deprecation_test 2, migration/change_schema_test 2, transaction_instrumentation_test 2, bind_parameter_test 1. The remaining non-rails_skipped skips (10 sqlite, 15 postgres) need per-row look (e.g. deprecation warn-mode, bind logging, database_tasks).

## 5. Deferred rows (304, in-scope) by slug

signed-id 37, disable-joins 34, association-scope 27, association-callbacks 23, autosave 22, dirty-tracking 21, token-for 18, delegated-type 13, instrumentation 8, async-load 7, batches-custom-columns 6, rename-index 6, batches-order-check 5, enum-rename 5, migration-timestamp-validation 5, polymorphic 5, check-validate 4, eager-load-join 4, pg-extensions 4, pg-schemas 4, primary-key-prefix-type 4, virtual-table 4, batches-order 3, batches-range 3, index-include 3, multi-db 3, create-table-as 2, explain 2, from-subquery 2, inverse-of 2, like-escape-char 2, optimizer-hints 2, query-constraints 2, raw-connection 2, reference-key-type 2, composed-of 1, create-table-force-cascade 1, database-tasks 1, migration-filter 1, serialized-json 1, time-zone-aware 1, timestamps-index 1, xml-column 1. Total 304, 43 slugs.

## 6. Proposed work packages (gap slugs grouped by feature; rows = s/p)

Plus Package 0 (cheap, first): manifest/test hygiene, no framework work: (d) write the missing 56/60 test fns (explain 11, unsafe_raw_sql 10, select 7, eager_singularization 5, order 4, transaction_isolation 4 pg-only ...) = 56 s / 60 p; (f) 107 s / 23 p rails_skipped rows get `dialects`/na triage (then drop out of the denominator rather than pass).

### P1 composite-keys: 66 sqlite / 67 postgres rows, 16 slugs
Composite primary keys end-to-end: multi-column pk/fk in find, where, destroy, belongs_to/has_many/through/polymorphic, batches, uniqueness validation, query_constraints, to_sql for large key sets.
Slugs: composite-key-relations 18, persistence-composite-key 17, composite-key-through 7, composite-key-nullable-component 5, composite-keys 3, composite-key-polymorphic 3, composite-key-field-order 2, query-constraints 2, relation-primary-key 2, relation-primary-key-through 2, persistence-key-update 1, validations-composite-key 1, composite-key-key-change-cascade 1, composite-key-writer 1, batches-composite-key 1, composite-key-large-to-sql 0

### P2 scoping-merge-select: 91 sqlite / 91 postgres rows, 46 slugs
Relation scoping and composition: default_scope with includes/joins/select/on-conditions, merge (CTE, raw order, through scope, from, select, readonly), create_with, string join/select fragments, scope extensions. Splittable: default-scope-*/scope-*/where-clause (~35) vs merge-*/select-fragment (~50).
Slugs: default-scope-includes 9, partial-select 8, scope-includes-filter 5, scope-select 5, default-scope-join-on 4, merge-cte-raw 3, default-scope-joins 3, raw-sql-fragment 3, reflection-scope-proc 3, merge-raw-order 2, from-derived-columns 2, create-with-nested-attributes 2, string-select-alias 2, alias-loaded-relation 2, string-join-fragment 2, unloaded-relation-value 2, create-with 2, merge-through-scope 2, where-clause-opaque 2, extension-override 2, merge-foreign-preload 1, blank-args 1, group-by-association 1, merge-through-proc-scope 1, default-scope-closure-state 1, none-to-sql 1, merge-select 1, relation-extending 1, lazy-schema-load 1, association-extension-methods 1 ...

### P3 eager-preload-through: 95 sqlite / 95 postgres rows, 39 slugs
Association loading engine: eager_load/preload shape (nested, grouped statements, limit/order joins, self joins), query-count guarantees on loaded/unsaved owners, through-association statement shape, counter-cache live reads, collection-proxy memory semantics. Splittable into loading vs write/memory.
Slugs: no-queries-type-guaranteed 9, unsaved-owner-relation 9, relation-unloaded-sql 5, eager-load-nested 5, owner-scope-preload 4, has-many-counter-live 4, association-scope 4, preload-through-hops 4, counter-cache-size 3, morph-nested-preload 3, preload-grouped-statements 3, association-write-statement-count 3, ids-writer-string-keys 3, collection-proxy 3, through-annotation-sql 2, eager-load-order-limit 2, association-scope-includes 2, association-target-memory 2, association-writers-memory 2, replace-failure 2, habtm-preload-order 2, eager-load-limit-joins 2, counter-cache-reflection 1, through-table-condition 1, through-record-unsaved 1, association-scope-limit 1, preload-available-records 1, self-join-alias 1, eager-load-join 1, has-many-delete-many 1 ...

### P4 callbacks-hooks-touch: 75 sqlite / 75 postgres rows, 42 slugs
Callback and hook capabilities: hooks that read/write (before-hook-write, hook-writes, callback-writes, commit-callback-writes), association callbacks, after_commit dedupe, touch/touch_later, destroyed_by_association, dependent options, deprecated associations, marked_for_destruction.
Slugs: association-callbacks 6, loaded-read-silent 4, after-commit-dedupe 4, callback-chain 3, relation-update-callbacks 3, hook-reads-association 3, callback-writes 3, commit-callback-writes 3, instrumentation 3, before-hook-write 3, deprecated-build 2, marked-for-destruction-flag 2, association-callbacks-build 2, restrict-with-error 2, belongs-to-default 2, before-committed-all-records 2, destroyed-by-association 2, association-deprecation 2, callback-built-children 1, touch-relation 1, keyless-callbacks 1, belongs-to-required-fk 1, touch-later-belongs-to 1, touch-later 1, assoc-account-wide-column 1, after-initialize-association-attrs 1, callback-chain-mutation 1, readonly-records 1, destroy-returns-false 1, attribute-writer-override 1 ...

### P5 polymorphic-inverse-sti: 46 sqlite / 44 postgres rows, 28 slugs
Polymorphic (morph-*) with custom type/pk/columns, inverse_of (polymorphic/identity/through/namespace), STI edge cases (default kind, blank discriminator, namespaced, unscoped), custom attribute types and serialized attributes.
Slugs: serialized-attribute 6, inverse-of-polymorphic 5, morph-string-key 3, sti-unique-defining-class 2, inverse-of-identity 2, sti-custom-attribute-type 2, polymorphic-optional-morph 2, sti-family-record-compare 2, sti-default-kind 2, morph-optional 2, polymorphic-inverse-autosave 1, virtual-json-attribute 1, sti-association-redefinition 1, sti-inherited-scope 1, custom-attribute-type 1, morph-custom-columns 1, morph-primary-key 1, polymorphic-record-attachment 1, inverse-of-reflection-namespace 1, sti 1, morph-custom-type 1, inverse-of-through 1, morph-second-relation 1, integer-enum 1, sti-blank-discriminator 1, inverse-of 1, sti-namespaced-record 1, morph-to-optional 1

### P6 validations-i18n-errors: 30 sqlite / 30 postgres rows, 14 slugs
Validation and errors surface: I18n messages/locale/generate_message hook, nested error objects, validation contexts on associated records, associated-validation options, transient decimal cast for numericality.
Slugs: transient-decimal-cast 7, nested-error-objects 4, i18n-messages 4, i18n-generate-message-hook 2, validation-contexts-associated 2, record-not-found-message 2, associated-validation-options 2, validation-contexts 1, draft-no-readers 1, i18n-restrict-attribute-name 1, nested-base-errors 1, empty-list-false 1, associated-duck-typed 1, i18n-locale 1

### P7 migrations-schema-infra: 69 sqlite / 70 postgres rows, 28 slugs
Infrastructure: runtime migration files (migrator), schema cache, prepared-statement registry, query cache events/async, result object, query-log control statements, sqlite rebuild/count specifics, change_table existence queries.
Slugs: migration-files-runtime 19, schema-cache 11, result-object 6, prepared-statement-registry 6, change-table-exists-queries 3, query-log-control-statements 3, async-multi-db 2, sqlite-rebuild-statement-count 2, timestamp-second-pair 2, sequence-order 1, oracle-mixed-timestamp-mask 1, insert-returning-expr 1, schema-cache-queries 1, upsert-expression-target 1, sqlite-remove-column-keeps-index 1, engine-row-order 1, sqlite-bigint-declared-type 1, unconstrained-numeric-column 1, async-load 1, query-cache-event-payload 1, sqlite-row-lock 1, query-cache-async 1, query-cache-exec-query 1, single-connection-memory 1, reflect-schema-qualified 0, oracle-sequence-id 0, created-record-sequence-id 0, fixture-date-postgres 0

Note: packages are slug-name heuristics; many 1-row slugs are really independent small fixes. Deferred slugs (signed-id 37, disable-joins 34, association-scope 27, association-callbacks 23, autosave 22, dirty-tracking 21, token-for 18, delegated-type 13) are separate features that would raise the applicable count when un-deferred.
