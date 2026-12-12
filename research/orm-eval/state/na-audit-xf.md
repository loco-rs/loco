# na audit, XF share (queue 205): R17, R09, R12, R15 (XH: the rest)

Method: `research/orm-eval/state/na-audit/sample.py <R..> <n> <seed>` samples rows of a reason with the Rails test body; a row is wrongly na when loco-orm has the feature or a sensible typed equivalent (D205: a missing feature is never na) and a recorded trace exists to port against (`oracle/traces/{sqlite,postgres}`; adapter rows of `adapters/<db>/*_test.rb` that Rails was not run on have none).

Trace coverage of AR na rows (rows with a recorded sqlite/postgres trace / rows): R17 607/621, R09 491/519, R15 27/403 (MySQL/Trilogy: legit R15), R12 66/67.

## First pass (sampled, not yet fixed)
| reason | sampled | wrongly na (candidates) |
|---|---|---|
| R17 | 32 | ~6: `persistence__test_becomes_includes_changed_attributes`, `has_one_through ...test_building_works_with_has_one_through_belongs_to`, `habtm ...partial_inserts_false`, `primary_keys__test_primary_key_update_with_custom_key_name`, an encryption forced-encoding row, PG money `update_all` |
| R09 | 18 | ~3: DatabaseTasks `create_all` remote-host / drop_all local-host rows (D129 built them), record hash/equality across classes |
| R12 | 16 | ~1-2: `arel__visitors__to_sql__test_the_to_sql_visitor_nodes_union_squashes_parenthesis_on_multiple_unions` (observable SQL) |
| R15 | 14 | ~0-1 (MySQL/Trilogy visitor and adapter rows are outside the supported set) |

R10 (moved to XH, one batch done by XF): see D2514.

## Done
- D2514: 17 sqlite3_adapter R10 rows flipped to port.
- D2515: 10 DatabaseTasks create_all/drop_all rows (R09) -> port; `create_all` skips a configuration without a database.
- D2516: 4 PG quoting rows (R15) -> port. R15 verdict: 374 of 403 rows are MySQL/Trilogy with no recording (legit); of the 29 recorded, 4 wrong.

## Remaining DatabaseTasks R09 rows (~39) judged legit
`create_current` / `drop_current` / `truncate_all` / `purge` rows stub the per-environment selection (`ENV["RAILS_ENV"]`, dev+test pairing, `skip_test_database`); loco-orm's `DatabaseTasks` takes configs explicitly (D61), and the recorded value is only "the stub was called" (`assert true`).

## Rows tagged `spec-gap:*` while na (D205: a gap is never na), XF reasons
- na(R09) `transaction_callbacks__test_before_commit_exception_should_pop_transaction_stack` spec:no-ambient-current-transaction, spec-gap:12.16
- na(R09) `transaction_callbacks__test_saving_two_records_that_override_object_id_should_run_after_rollback_callbacks_for_both` spec-gap:12.16
- na(R17) `transaction_callbacks__test_set_callback_with_on` spec-gap:12.16
- na(R17) `locking__test_lock_raises_when_the_record_is_dirty` spec-gap:12.8, spec:12.8
- na(R17) `relations__test_to_sql_on_eager_join` spec-gap:12.5
- na(R17) `finder__test_condition_utc_time_interpolation_with_default_timezone_local` spec-gap:12.20, spec:12.20
- na(R17) `finder__test_hash_condition_utc_time_interpolation_with_default_timezone_local` spec-gap:12.20, spec:12.20
- na(R17) `quoting__test_quoted_true` spec-gap:12.35, spec:12.35
- na(R17) `quoting__test_quoted_false` spec-gap:12.35, spec:12.35
- na(R17) `quoting__test_quote_string` spec-gap:12.35, spec:12.35
- na(R17) `quoting__test_quote_true` spec-gap:12.35, spec:12.35
- na(R17) `quoting__test_quote_false` spec-gap:12.35, spec:12.35
- na(R17) `quoting__test_quote_string_no_column` spec-gap:12.35, spec:12.35
- na(R17) `active_record_schema__test_schema_without_version_is_the_current_version_schema` spec-gap:12.24, spec:12.24
- na(R17) `active_record_schema__test_schema_version_accessor` spec-gap:12.24, spec:12.24
- na(R17) `active_record_schema__test_schema_define` spec-gap:12.24, spec:12.24
- na(R17) `active_record_schema__test_schema_define_with_table_name_prefix` spec-gap:12.24, spec:12.24
- na(R17) `active_record_schema__test_schema_subclass` spec-gap:12.24, spec:12.24
- na(R17) `dirty__test_changed_attributes_should_be_preserved_if_save_failure` spec:12.91, spec-gap:12.8
- na(R17) `relation__test_create_with_value` spec-gap:12.7, spec:type-guaranteed:create-with-key
- na(R12) `relation__test_merging_an_empty_hash_into_a_relation` spec-gap:11:merge
- na(R17) `calculations__test_minimum_and_maximum_on_tz_aware_attributes` spec-gap:12.20, spec:12.20
- na(R09) `relation__mutation__test_extending` spec-gap:11:extending
- na(R09) `relation__mutation__test_extending_with_empty_args` spec-gap:11:extending
- na(R09) `relation__mutation__test_create_with` spec-gap:12.7
- na(R09) `relation__mutation__test_regroup` spec-gap:11:regroup
- na(R09) `tasks__database_tasks__test_k_structure_dump` spec-gap:12.24
- na(R09) `tasks__database_tasks__test_k_structure_load` spec-gap:12.24
- na(R09) `tasks__database_tasks__test_check_schema_file` spec-gap:12.24
- na(R12) `scoping__default_scoping__test_unscope_merging` spec-gap:11:unscope
- na(R17) `associations__extension__test_proxy_association_after_scoped` spec-gap:11:association-extensions, spec:type-guaranteed:proxy-identity

D2517 flipped the four boolean quoting rows. The rest need a library feature or a harness change (default_timezone local needs TZ in the Cx; schema define/version; transaction callback `on:`; relation `extending`, `regroup`, `create_with` value, `unscope` merging).

## 12.5 eager_load rows: finding (not yet built)
Porting `relations__test_to_sql_on_eager_join` on an explicit `eager_load` (draft: `na-audit/relations_eager.rs.draft`, full-column `EPost` / `EComment` with `has_one :last_comment`) shows two real divergences from Rails:
1. `Query::to_sql` of an `eager_load` query prints only the root table's columns and no JOIN columns; Rails' `to_sql` is the statement `all` sends (root and joined columns, `LEFT OUTER JOIN`).
2. The statement `all` sends writes plain `"posts"."id"`; Rails writes `"posts"."id" AS t0_r0`, `"comments"."id" AS t1_r0` (table index, column index).
The fix is in `render/select.rs` (alias the columns of an `EagerLoad` statement by table group) and in `Query::to_sql` (bound `L: LoadSet<M>`, add the eager columns). Blast radius: 19 test files pin eager SQL (`LEFT OUTER JOIN`) and the corpus query-log comparisons; asked the coordinator before building.
