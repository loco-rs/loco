# T2b triage audit: independent re-measurement after the t1e/recon re-judgement

Auditor: T2b. Read-only: no manifest was edited and nothing was committed. Reference: `loco-orm/SPEC.md` (authority), the Rails 8.1.4.1 test bodies, `manifest/reasons.toml`, D61. `SPEC-CAPS.md` was used as an index only.

## Method

- **Sample.** Same as T2, seed 62 (`random.Random(62)`). For each `area` in sorted order, the triaged rows are sorted by id and `min(n, max(30, ceil(0.1 n)))` are drawn with `rng.sample`. 736 rows; ids in `T2b-sample.txt`. The sampling script printed only id and src.
- **Blind judgement.** Each row was judged from its Rails body and the SPEC before the recorded `status`, `tags` or `decision` were loaded. Every body was read; near-identical rows were batched.
- **Disagreement.** A different class (port / compile-fail / deferred / na), or a different na reason. A different deferred slug does not count.
- **Post-blind corrections (disclosed).** After the comparison I corrected 12 of my own calls where I had broken a written rule, not where the manifest merely differed: 7 `scoping` rows I had marked na(R07) (R07 is an ambient *connection*; scoping is a missing feature, so deferred), 4 rows whose subject *is* an introspection API (`index_exists?`, `foreign_key_exists?`, `connection.views`, `check_constraint_exists?`; deferred(schema-reflection)), and 1 isolation row (`Isolation` has no `ReadUncommitted`, SPEC §7.3: compile-fail). Before these corrections the rate was 175/736 = 23.8%.
- **Borderline.** 31 of the disagreements are calls I marked borderline at judging time; the rate without them is given below.

## Rates

| Scope | T2b disagree | Sampled | T2b rate | T2 rate (seed 61) | Change |
|---|---|---|---|---|---|
| **Overall** | **171** | **736** | **23.2%** | 17.8% | +5.4 |
| arel | 12 | 71 | 16.9% | 18.3% | -1.4 |
| associations | 53 | 224 | 23.7% | 14.3% | +9.4 |
| callbacks | 7 | 30 | 23.3% | 20.0% | +3.3 |
| migrations | 29 | 96 | **30.2%** | 14.6% | +15.6 |
| persistence | 14 | 65 | 21.5% | 16.9% | +4.6 |
| querying | 41 | 190 | 21.6% | 18.9% | +2.7 |
| transactions | 6 | 30 | 20.0% | 36.7% | -16.7 |
| validations | 9 | 30 | **30.0%** | 26.7% | +3.3 |

By recorded class:

| Recorded | Disagree | Sampled | Rate | T2 rate |
|---|---|---|---|---|
| port | 20 | 185 | 10.8% | 19.0% |
| compile-fail | 3 | 29 | 10.3% | 19.2% |
| deferred | 98 | 366 | **26.8%** | 13.1% |
| na (any reason) | 50 | 156 | **32.1%** | 26.1% |

Recorded → mine:

| Recorded → mine | Count |
|---|---|
| deferred → port | **77** |
| na → port | 20 |
| deferred → na | 17 |
| na → na (different reason) | 14 |
| port → deferred | 12 |
| na → deferred | 12 |
| port → na | 4 |
| deferred → compile-fail | 4 |
| port → compile-fail | 4 |
| na → compile-fail | 4 |
| compile-fail → na / port / deferred | 1 / 1 / 1 |

Sub-rates and sensitivity:

| Subset | Disagree | Rows | Rate |
|---|---|---|---|
| rows tagged `t1e:was:*` (changed by the re-judgement) | 87 | 164 | **53.0%** |
| ...of which my call equals the pre-t1e status | 73 | 87 | — |
| rows with no t1e/recon tag (unchanged since T2) | 84 | 572 | 14.7% |
| rows tagged `recon:` | 0 | 2 | 0% |
| all rows, excluding my borderline calls | 140 | 736 | 19.0% |
| all rows, counting na→na reason swaps as agreement | 157 | 736 | 21.3% |
| all rows, if deferred(schema-reflection)/deferred(instrumentation) used only to *observe* a behaviour were accepted | 141 | 736 | 19.2% |

**Verdict.** The target (≤5%) is not met. The rate rose from 17.8% to 23.2%. The re-judgement fixed T2's over-porting (recorded `port` now disagrees 10.8% vs 19.0%), but it over-corrected: of the 164 sampled rows it changed, 87 disagree with an independent reading, and in 73 of those the status it replaced was the one I reached blind. Untouched rows are at 14.7%. Migrations and associations carry the regression.

## Disagreement patterns

The 171 disagreements fall into seven patterns (A–G). The counts add to 171.

**A. deferred → port: the SPEC already has the feature (77 rows; new over-correction).** In the sample, t1e moved 92 rows from `port` to `deferred`. 62 of them (67%) disagree with a blind reading. Sub-clusters:

| # | Cluster | Count | Examples |
|---|---|---|---|
| A1 | `deferred(schema-reflection)` where catalog introspection only *observes* a DDL effect or a DB default read back (SPEC §10, §2.3). The asserted behaviour is the migration or insert. The harness can read the catalog with `raw::query`, and `check_schema` exists. Rows whose subject *is* the introspection API were accepted as deferred. | 23 | `migration__change_schema__test_create_table_without_id`, `migration__columns__test_rename_column_using_symbol_arguments`, `defaults__test_default_varbinary_string` |
| A2 | `deferred(instrumentation)` where `assert_queries_count` or `capture_sql` only observes statement count or SQL shape. T2 counted these as port. | 7 | `associations__belongs_to_associations__test_belongs_to_counter_after_save`, `associations__test_belongs_to_a_model_with_composite_primary_key_uses_composite_pk_in_sql`, `associations__belongs_to_associations__test_belongs_to_with_touch_option_on_destroy` |
| A3 | `deferred(sti)` where the STI subclass is only a fixture model (setup). The asserted behaviour is FK create, `count`, `exists`, `NotFound` or `after_write` rollback. | 8 | `associations__has_many_associations__test_create_many`, `associations__has_many_associations__test_create_children_could_be_rolled_back_by_after_save`, `associations__has_many_associations__test_find_one_message_on_primary_key` |
| A4 | Association and callback features the SPEC has. Association scopes and extensions become call-site refinements (§11.3). `counter_cache` and `touch` are covered, as are `after_write` rollback, `after_commit` (which cannot fail), nested `with()` through `has_one`, and `morph_to` with a custom stored name. | 18 | `associations__join_model__test_distinct_has_many_through_should_retain_order`, `associations__belongs_to_associations__test_counter_cache`, `associations__has_one_through_associations__test_has_one_through_with_conditions_eager_loading` |
| A5 | Other SPEC features: `batches` with a key filter, limit or an empty filter (§4.10); `with()` + filter on the joined table; `rel.any(cond)`; UTC binds (§12 #20); typed projections; `in_order_of`; `change_table`/multi-migrator. | 21 | `batches__test_find_in_batches_should_end_at_the_finish_option`, `batches__test_in_batches_should_return_limit_records_when_limit_is_greater_than_batch_size_with_use_ranges_and_load_is_load`, `migration__pending_migrations__test_with_multiple_database` |

**B. port → deferred: a feature the SPEC lacks is still recorded `port` (12 rows; T2 pattern 1 remnant).** The remaining rows involve `after_commit` dedupe across instances, saves inside `after_commit`, dirty tracking (`saved_changes`, reverted changes), association writers (`create_association!`), callback chains, dependent hooks on children, automatic scope inversing, joinable nested transactions (no savepoint), and column-to-column `IS NOT DISTINCT FROM`. Examples: `transaction_callbacks__test_created_callback_called_on_last_to_save_of_separate_instances_in_a_transaction`, `persistence__test_update_columns_with_one_changed_and_one_updated`, `associations__has_one_associations__test_create_association_with_bang_failing`.

**C. na used for a real missing feature (12 rows; forbidden by D61).** The re-judgement moved some rows *into* na: `nested_attributes` rows from `deferred(nested-attributes)` to na(R09)/na(R04), and the acceptance validator to na(R17) citing D61. Other na rows here cover `annotate` (na(R12)) and query-cache, default-isolation and pool-isolation configuration (na(R07)). Also: `after_initialize` on dup, composed_of uniqueness, and `Migration[x]` callback-order config. Examples: `nested_attributes__test_should_define_an_attribute_writer_method_for_the_association_2`, `validations__test_acceptance_validator_doesnt_require_db_connection`, `arel__select_manager__test_comment_appends_a_comment_to_the_generated_query`.

**D. na → port: a typed equivalent exists (20 rows).** The string or Arel spelling is incidental. Examples: `group/having/sum` (na(R03)), `in_order_of` over a CTE or expression, `Expr::raw` with binds, `UNION ALL` / `CASE WHEN` SQL output (na(R12) although the SPEC renders them), `with_lock`, `take(5)` returning a Vec. Examples: `calculations__test_should_group_by_summed_field_having_condition`, `unsafe_raw_sql__test_order_allows_arel_sql_with_binds`, `arel__visitors__to_sql__test_the_to_sql_visitor_nodes_case_allows_chaining_multiple_conditions`.

**E. deferred → na: the subject is Ruby protocol or string SQL (17 rows; T2 pattern 3, partly fixed).** These are `Reflection.create` with Struct stubs, `respond_to?`, `model_name.human`, generate_message mocks, and string joins or `where` that are the subject (R03). A string id coerced to an integer is R04. Examples: `reflection__test_join_table_can_be_overridden`, `associations__join_model__test_eager_association_with_scope_with_string_joins`, `associations__has_many_associations__test_destroying_by_string_id`.

**F. na reason differs (14 rows; T2 pattern 5, not fixed).** Four Arel node equality and clone rows are recorded R09; T2 had already said an Arel node subject is R12. The others are `Table.new(Arel.sql)` (R03 vs R12), predicate-builder string keys (R03 vs R12), `respond_to?` (R02 vs R09), the `Relation#reorder!` internals and the MySQL-only vs mock row. Examples: `arel__nodes__sum__test_equality_is_not_equal_with_different_ivars`, `relations__test_relation_with_private_kernel_method`, `finder_respond_to__test_should_preserve_normal_respond_to_behavior_on_base`.

**G. compile-fail boundary, and port → na (19 rows; T2 pattern 6, not fixed).** T2 named two of these explicitly, and both are still wrong: insert into a `#[model(view)]` is still `port`, and `Isolation::ReadUncommitted` is still na(R09). Other compile-fail rows: `drop_enum` without values (`port`), lock or `with_lock` on a replica (na(R07)), a literal out of the `i64` range, a malformed migration version, a HABTM type mismatch, `last` on a keyless model (na(R16)), and changing a key in a changeset. Examples: `view__test_insert_record`, `migration__command_recorder__test_invert_drop_enum_without_values`, `locking__test_lock_when_preventing_writes`.

### Status of the T2 patterns

| T2 pattern | T2 count | T2b status |
|---|---|---|
| 1. Over-porting missing features | 37 port→deferred | **Mostly fixed**: 12 remain (B). |
| 2. Deferred rows the SPEC covers | 22 deferred→port | **Not fixed; worse**: 77 (A). The rows T2 named are still deferred: uniqueness on changed columns (`deferred(unique-validation-index)`, 3 rows), DB defaults read back (`deferred(schema-reflection)`) and batches (`deferred(in-batches-relation)`, `batches-range`). |
| 3. Ruby protocol recorded port/deferred | 29 →na | **Partly fixed**: port→na fell to 4; deferred→na is 17. |
| 4. Rollback state restoration | 4 →compile-fail | **Fixed** (transactions 36.7% → 20.0%). |
| 5. na reason confusion | 10 | **Not fixed**: 14 (F). |
| 6. Small compile-fail gaps | ~10 | **Not fixed**: the view insert and `ReadUncommitted` rows T2 named are unchanged (G). |

### New over-corrections, as asked

- **port → deferred where the SPEC has the feature.** This is the dominant error: A, 77 rows, including the 62 t1e `port→deferred` moves that disagree.
- **na for real features.** 12 rows (C). The acceptance validator row uses na(R17) citing D61, but D61 does not cover acceptance.
- **Setup-only use of a missing feature.** At least 38 rows (A1 23 + A2 7 + A3 8). An STI fixture, a catalog read or a query counter used to observe the behaviour made the row deferred, although the asserted behaviour is expressible.

## SPEC-CAPS vs SPEC contradictions (SPEC wins)

1. **average of decimal.** SPEC-CAPS marks it `deferred`, but SPEC §3.1 says `avg` returns `Decimal`.
2. **Uniqueness query count with an index.** SPEC-CAPS marks it `deferred(unique-validation-index)`. SPEC §6.8 validates changed columns only (no SELECT for an unchanged unique column), which is what those tests assert. The manifest follows SPEC-CAPS here (rows 721, 723, 725).
3. **RIGHT/FULL join, `RightOuterJoin`.** SPEC-CAPS has `deferred(full-join)`, but SPEC §4.4 expresses RIGHT as LEFT with the sides swapped. FULL is genuinely absent.
4. **`dependent: :destroy`.** SPEC-CAPS marks it IN (as delete). The SPEC (§6.6) leaves open whether children's hooks run, so tests that assert child callbacks are not covered. This is an internal tension, not a direct contradiction.
5. **`find_by!`.** SPEC-CAPS maps it to `.filter().one()`, but SPEC §11.1 has `find_by_or_not_found` / `.required()`. `one()` raises on multiple rows, which `find_by!` does not.
6. Not a contradiction: `readonly`, `merge`, `unscope`, `extending` are "not provided" in SPEC §11.1, and SPEC-CAPS defers them, consistent with D61.

## Every disagreeing row

| id | recorded | T2b | reason |
|---|---|---|---|
| `arel__select_manager__test_clone_makes_updates_to_the_correct_copy` | na(R09) | na(R12) | manager clone |
| `arel__visitors__to_sql__test_the_to_sql_visitor_nodes_unionall_encloses_select_statements_with_parentheses` | na(R12) | port | union all with limits parenthesised |
| `arel__visitors__sqlite__test_nodes_isnotdistinctfrom_should_handle_column_names_on_both_sides` | port | deferred(is-distinct-from) | column-to-column IS NOT DISTINCT |
| `arel__nodes__sum__test_equality_is_not_equal_with_different_ivars` | na(R09) | na(R12) | node equality |
| `arel__select_manager__test_join_raises_emptyjoinerror_on_empty` | compile-fail | na(R12) | string join EmptyJoinError |
| `arel__nodes__distinct__test_equality_is_not_equal_with_other_nodes` | na(R09) | na(R12) | node equality |
| `arel__visitors__to_sql__test_the_to_sql_visitor_nodes_case_allows_chaining_multiple_conditions` | na(R12) | port | CASE WHEN |
| `arel__nodes__bin__test_inequality_with_different_ivars` | na(R09) | na(R12) | node equality |
| `arel__table__test_new_should_accept_literal_sql` | na(R12) | na(R03) | Table named by Arel.sql |
| `arel__visitors__to_sql__test_the_to_sql_visitor_constants_should_handle_false` | port | na(R12) | Table.create_false factory [borderline] |
| `arel__select_manager__test_comment_appends_a_comment_to_the_generated_query` | na(R12) | deferred(annotate) | query comment |
| `arel__visitors__postgres__test_nodes_matches_should_know_how_to_visit_case_sensitive` | na(R12) | port | case-sensitive like |
| `associations__join_model__test_distinct_has_many_through_should_retain_order` | deferred(association-scope) | port | distinct+ordered through via call-site refinement |
| `associations__belongs_to_associations__test_counter_cache` | deferred(association-writers) | port | counter cache moved via fk change |
| `associations__test_preload_does_not_group_same_scope_different_key_name` | deferred(instrumentation) | port | two preloads = two statements [borderline] |
| `associations__nested_through_associations__test_has_many_through_polymorphic_with_scope` | deferred(association-scope) | port | join nested through + call-site filter |
| `associations__has_many_associations__test_create_many` | deferred(sti) | port | creates with FK |
| `associations__join_model__test_eager_association_with_scope_with_string_joins` | deferred(association-scope) | na(R03) | string joins in association scope |
| `associations__join_model__test_include_has_many_through` | na(R03) | port | preload through |
| `associations__has_many_associations__test_default_select` | port | na(R09) | attributes.keys vs column_names [borderline] |
| `reflection__test_join_table_can_be_overridden` | deferred(habtm) | na(R09) | Reflection.create with Struct stubs |
| `reflection__test_human_name` | deferred(i18n-messages) | na(R09) | model_name.human [borderline] |
| `associations__nested_through_associations__test_has_many_through_has_many_with_has_many_through_source_reflection_preload` | port | deferred(automatic-scope-inversing) | - |
| `associations__test_should_construct_new_finder_sql_after_create` | deferred(collection-proxy) | port | readers of saved person; unsaved empty part trivially |
| `associations__nested_through_associations__test_nested_has_many_through_with_conditions_on_source_associations_preload_via_joins` | deferred(association-scope) | na(R03) | string where + references |
| `associations__left_outer_join_association__test_left_outer_joins_with_arel_join` | na(R12) | port | typed left joins + join |
| `associations__has_one_associations__test_create_association_with_bang_failing` | port | deferred(association-writers) | create_account! failing leaves built record on parent |
| `associations__belongs_to_associations__test_belongs_to_with_touch_option_on_destroy` | deferred(instrumentation) | port | touch on destroy query count |
| `associations__test_belongs_to_a_model_with_composite_primary_key_uses_composite_pk_in_sql` | deferred(instrumentation) | port | composite belongs_to SQL |
| `associations__join_model__test_polymorphic_has_many_going_through_join_model_with_find` | port | deferred(inverse-of) | through record attached to target without query |
| `associations__has_many_associations__test_create_children_could_be_rolled_back_by_after_save` | deferred(sti) | port | after_write error in transaction rolls back create |
| `reflection__test_join_table` | deferred(habtm) | na(R09) | Reflection.create Struct stubs |
| `associations__has_many_associations__test_calling_one_should_return_false_if_more_than_one` | deferred(sti) | port | count==1 |
| `associations__bidirectional_destroy_dependencies__test_bidirectional_dependence_when_destroying_item_with_has_one_association` | port | deferred(dependent-destroy) | child hooks under dependent |
| `associations__has_many_associations__test_delete_all_on_association_is_the_same_as_not_loaded` | deferred(association-scope) | port | delete_all SQL |
| `associations__cascaded_eager_loading__test_preloading_across_has_one_constrains_loaded_records` | deferred(callback-chain) | port | has_one with order_by preload nested |
| `associations__inner_join_association__test_construct_finder_sql_ignores_empty_joins_hash` | na(R04) | na(R03) | hash joins [borderline] |
| `associations__has_and_belongs_to_many_associations__test_adding_type_mismatch` | deferred(habtm) | compile-fail | type mismatch |
| `associations__has_many_associations__test_first_or_create_adds_the_record_to_the_association_2` | deferred(sti) | port | first_or_create filtered by fk |
| `autosave_association__test_should_not_generate_validation_methods_for_belongs_to_associations_without_validate_true` | deferred(autosave) | na(R09) | respond_to |
| `associations__belongs_to_associations__test_belongs_to_counter_after_save` | deferred(instrumentation) | port | counter cache query count |
| `associations__eager__test_nested_loading_through_has_one_association_with_conditions` | port | na(R03) | string where |
| `associations__has_many_associations__test_include_returns_false_for_non_matching_record_to_verify_scoping` | deferred(collection-proxy) | port | exists check scoped |
| `associations__cascaded_eager_loading__test_eager_association_loading_with_recursive_cascading_four_levels_has_and_belongs_to_many` | deferred(habtm) | port | 4-level nested preload through |
| `associations__has_many_associations__test_calling_first_nth_or_last_on_association_should_not_load_association` | deferred(collection-proxy) | port | first/second/last are queries |
| `associations__has_many_associations__test_destroying_by_string_id` | deferred(association-collection-writes) | na(R04) | string id coerced |
| `nested_attributes__test_should_define_an_attribute_writer_method_for_the_association_2` | na(R09) | deferred(nested-attributes) | - |
| `associations__belongs_to_associations__test_polymorphic_with_custom_name_counter_cache` | deferred(polymorphic) | port | counter cache over morph_to with custom stored name [borderline] |
| `autosave_association__test_should_not_load_the_associated_model_5` | deferred(autosave) | port | update query count |
| `associations__inverse_associations__test_recursive_inverse_on_recursive_model_has_many_inversing` | deferred(inverse-of) | compile-fail | recursive inverse rejected at compile time [borderline deferred(inverse-of)] |
| `associations__has_many_associations__test_find_scoped_grouped` | deferred(association-scope) | port | grouped call-site query |
| `associations__test_using_limitable_reflections_helper` | na(R12) | na(R09) | private helper via send |
| `associations__has_many_associations__test_included_in_collection` | deferred(sti) | port | exists in relation |
| `associations__belongs_to_associations__test_belongs_to_with_out_of_range_value_assigning` | port | compile-fail | literal out of i64 range |
| `associations__belongs_to_associations__test_belongs_to_with_touch_option_on_touch_and_removed_parent` | deferred(instrumentation) | port | touch query count [borderline] |
| `associations__has_one_through_associations__test_has_one_through_with_conditions_eager_loading` | deferred(association-scope) | port | refined has_one through preload |
| `associations__has_one_associations__test_save_of_record_with_loaded_has_one` | deferred(autosave) | port | update with preload loaded |
| `associations__has_many_associations__test_find_all` | deferred(sti) | na(R03) | string where |
| `associations__test_loading_cpk_association_when_persisted_and_in_memory_differ` | deferred(collection-proxy) | port | cpk key unchanged [borderline R09] |
| `associations__eager__test_preconfigured_includes_with_has_one` | deferred(association-scope) | port | call-site with() on related query |
| `associations__has_many_associations__test_find_one_message_on_primary_key` | deferred(sti) | port | NotFound error |
| `nested_attributes__test_should_also_work_with_a_hashwithindifferentaccess` | na(R04) | deferred(nested-attributes) | - |
| `associations__belongs_to_associations__test_belongs_to_with_touch_option_on_update` | deferred(instrumentation) | port | touch query count |
| `associations__test_model_with_composite_query_constraints_has_many_association_sql` | deferred(instrumentation) | port | composite has_many SQL |
| `associations__has_many_associations__test_finding_with_foreign_key` | deferred(sti) | port | - |
| `transaction_callbacks__test_created_callback_called_on_last_to_save_of_separate_instances_in_a_transaction` | port | deferred(after-commit-dedupe) | - |
| `transaction_callbacks__test_after_commit_callback_should_not_rollback_state_that_already_been_succeeded` | deferred(transaction-callbacks) | port | after_commit cannot fail write |
| `transaction_callbacks__test_updated_callback_called_on_first_to_save_when_followed_in_transaction_by_destroy_from_separate_instance_with_old_configuration` | na(R16) | deferred(after-commit-dedupe) | - |
| `transaction_callbacks__test_updated_callback_called_on_last_to_save_of_separate_instances_in_a_transaction` | port | deferred(after-commit-dedupe) | - |
| `transaction_callbacks__test_callbacks_run_in_reverse_order_defined_in_model_if_not_using_run_after_transaction_callbacks_in_order_defined` | na(R16) | deferred(callback-chains) | - |
| `transaction_callbacks__test_trigger_once_on_multiple_deletions` | compile-fail | port | second delete affects 0 rows -> one after_commit [borderline] |
| `transaction_callbacks__test_save_in_after_create_commit_wont_invoke_extra_after_create_commit` | port | deferred(after-commit-writes) | save inside after_commit |
| `migration__compatibility__test_create_join_table_with_polymorphic_reference_uses_all_column_names_in_index` | na(R16) | port | create_join_table + morph index |
| `migration__test_migration_raises_if_timestamp_greater_than_14_digits` | deferred(migration-timestamp-validation) | compile-fail | version parsed from module name at compile time |
| `view__test_insert_record` | port | compile-fail | #[model(view)] has no create |
| `migration__test_removing_index` | deferred(change-table-bulk) | port | bulk change_table statements [borderline] |
| `migration__foreign_key__test_rename_reference_column_of_child_table` | deferred(schema-reflection) | port | rename fk column |
| `migration__change_schema__test_create_table_without_id` | deferred(schema-reflection) | port | table without id |
| `migration__pending_migrations__test_with_multiple_database` | deferred(multi-db) | port | two migrators |
| `migration__change_table__test_primary_key_creates_primary_key_column` | na(R15) | na(R09) | mock expect |
| `migration__rename_table__test_rename_table_with_long_table_name_and_index` | deferred(schema-reflection) | port | rename table with index |
| `migration__references_index__test_creates_polymorphic_index_with_custom_name` | deferred(schema-reflection) | port | morph + named index |
| `migration__change_schema__test_add_column_with_array` | deferred(schema-reflection) | port | array column |
| `migration__change_schema__test_change_column_with_timestamp_type` | deferred(schema-reflection) | port | change column timestamp |
| `migration__references_foreign_key__test_multiple_foreign_keys_can_be_removed_to_the_selected_one` | deferred(schema-reflection) | port | remove_reference |
| `migration__references_statements__test_creates_reference_type_column_with_not_null` | deferred(schema-reflection) | port | morph not null default |
| `migration__foreign_key__test_remove_foreign_key_by_symbol_column` | deferred(schema-reflection) | port | remove fk by column |
| `migration__pending_migrations__test_with_stdlib_logger` | deferred(instrumentation) | na(R09) | CheckPending with logger [borderline] |
| `migration__column_attributes__test_add_column_without_limit` | deferred(schema-reflection) | port | string no limit |
| `migration__command_recorder__test_invert_drop_enum_without_values` | port | compile-fail | drop_enum requires values |
| `migration__rename_table__test_rename_table_with_an_index` | deferred(schema-reflection) | port | rename table keeps index [borderline: index name] |
| `migration__columns__test_change_column` | deferred(schema-reflection) | port | change_column type/default |
| `migration__references_foreign_key__test_foreign_keys_accept_options_when_changing_the_table` | deferred(change-table) | port | fk to non-pk column |
| `migration__change_table__test_references_column_type_with_polymorphic_and_type` | deferred(change-table) | na(R09) | mock expect |
| `migration__index__test_add_index` | deferred(schema-reflection) | port | index add/remove variants |
| `migration__check_constraint__test_remove_constraint` | deferred(schema-reflection) | port | remove check |
| `schema_loading__test_basic_model_is_loaded_once` | deferred(schema-reflection) | na(R09) | schema load memoization |
| `migration__references_statements__test_creates_named_index` | deferred(schema-reflection) | port | named reference index |
| `comment__test_rename_column_preserves_comment` | deferred(schema-reflection) | port | rename keeps comment |
| `migration__foreign_key__test_remove_foreign_key_by_name` | deferred(schema-reflection) | port | remove fk by name |
| `migration__columns__test_rename_column_using_symbol_arguments` | deferred(schema-reflection) | port | rename column |
| `persistence__test_populates_autoincremented_id_pk_regardless_of_its_position_in_columns_list` | deferred(schema-reflection) | port | autoincrement pk read back |
| `dup__test_dup_after_initialize_callbacks` | na(R09) | deferred(after-find) | after_initialize on dup |
| `locking__test_touch_existing_lock_without_default_should_work_with_null_in_the_database` | na(R04) | deferred(dirty-tracking) | saved_changes + NULL lock |
| `persistence__test_update_columns_with_one_changed_and_one_updated` | port | deferred(dirty-tracking) | - |
| `dirty__test_partial_insert_off_with_changed_default_function_attribute` | deferred(dirty-tracking) | port | explicit default function column saved |
| `locking__test_lock_when_preventing_writes` | na(R07) | compile-fail | lock on replica / prevent writes |
| `dirty__test_reverted_changes_are_not_dirty` | port | deferred(dirty-tracking) | [borderline changeset no-op] |
| `defaults__test_default_varbinary_string` | deferred(schema-reflection) | port | db default read back |
| `defaults__test_default_positive_integer` | deferred(schema-reflection) | port | default 7 [before_type_cast incidental, borderline R04] |
| `locking__test_with_lock_when_preventing_writes` | na(R07) | compile-fail | with_lock on replica |
| `persistence__test_persist_inherited_class_with_different_table_name` | deferred(sti) | port | model with explicit table |
| `primary_keys__test_to_key_with_primary_key_after_destroy` | na(R09) | port | key after delete |
| `persistence__test_update_attribute_in_before_validation_respects_callback_chain` | port | deferred(callbacks) | before_validation + saved_change |
| `locking__test_with_lock_sets_isolation` | na(R09) | compile-fail | Isolation has no ReadUncommitted [revised per SPEC 7.3] |
| `batches__test_each_should_execute_if_id_is_in_select` | na(R03) | port | batches |
| `relations__test_automatically_added_order_references` | deferred(eager-load-join) | na(R03) | string order references |
| `relation__test_relation_merging_with_merged_joins_as_strings` | deferred(relation-merge) | na(R03) | merge string joins |
| `calculations__test_should_calculate_grouped_association_with_invalid_field` | deferred(group-by-association) | port | group by fk count [borderline keys are records] |
| `relation__update_all__test_touch_all_with_aliased_for_update_timestamp` | deferred(alias-attribute) | port | update_all updated_at [borderline alias] |
| `batches__test_in_batches_should_return_limit_records_when_limit_is_greater_than_batch_size_with_use_ranges_and_load_is_load` | deferred(in-batches-relation) | port | batches limit |
| `relations__test_finding_with_asc_order_with_string` | na(R04) | port | - |
| `finder__test_condition_local_time_interpolation_with_default_timezone_utc` | deferred(time-zone-aware) | port | UTC bind [borderline R03] |
| `unsafe_raw_sql__test_order_allows_arel_sql_with_binds` | na(R03) | port | Expr::raw with binds |
| `calculations__test_should_perform_joined_include_when_referencing_included_tables` | deferred(eager-load-join) | port | - |
| `relation__select__test_aliased_select_using_as_with_joins_and_includes` | deferred(virtual-attributes) | na(R03) | string select alias [borderline port projection] |
| `finder__test_last_without_order_columns_and_raise_on_missing_required_finder_order_columns_disabled` | na(R16) | compile-fail | last needs Keyed or order |
| `finder__test_take_and_first_and_last_with_integer_should_return_an_array` | na(R09) | port | - |
| `batches__test_find_in_batches_should_end_at_the_finish_option` | deferred(batches-range) | port | batches with key filter |
| `relation__predicate_builder__test_build_from_hash_with_schema` | na(R12) | na(R03) | - |
| `calculations__test_count_for_a_composite_primary_key_model_with_includes_and_references` | deferred(eager-load-join) | port | - |
| `batches__test_in_batches_delete_all_returns_zero_when_no_batches` | deferred(in-batches-relation) | port | - |
| `calculations__test_should_group_by_summed_field_having_condition` | na(R03) | port | - |
| `relations__test_finding_with_sanitized_order` | na(R03) | port | Expr::raw binds [borderline R03] |
| `relations__test_order_doesnt_trigger_eager_loading_when_ordering_using_the_owner_table_and_hash_syntax` | deferred(eager-load-join) | port | with() never joins [borderline] |
| `relation__field_ordered_values__test_in_order_of_with_column_from_cte` | na(R03) | port | - |
| `relations__test_loading_with_one_association_with_non_preload` | na(R03) | port | - |
| `relation__mutation__test_reorder` | na(R09) | na(R12) | - |
| `relations__test_doesnt_add_having_values_if_options_are_blank` | na(R12) | na(R03) | - |
| `relation__where_chain__test_associated_merged_with_scope_on_association` | deferred(relation-merge) | port | rel.any(cond) [borderline merge] |
| `finder__test_hash_condition_local_time_interpolation_with_default_timezone_utc` | deferred(time-zone-aware) | port | - |
| `relation__select__test_enumerate_columns_in_select_statements` | deferred(schema-reflection) | port | columns always enumerated [borderline] |
| `relation__field_ordered_values__test_in_order_of_expression` | na(R03) | port | - |
| `calculations__test_should_sum_with_qualified_name_on_loaded` | na(R03) | port | - |
| `relation__field_ordered_values__test_in_order_of_with_out_of_bound_integer` | deferred(schema-reflection) | port | - |
| `query_cache__test_query_cache_is_enabled_on_all_connection_pools` | na(R07) | deferred(query-cache) | - |
| `batches__test_in_batches_touch_all_returns_zero_when_no_batches` | deferred(in-batches-relation) | port | - |
| `relations__test_relation_with_private_kernel_method` | na(R02) | na(R09) | - |
| `finder__test_exists_with_nil_arg` | port | na(R04) | exists?(nil) [borderline] |
| `finder__test_with_limiting_with_custom_select` | deferred(eager-load-join) | na(R03) | - |
| `calculations__test_async_pluck_on_loaded_relation` | deferred(async-load) | port | - |
| `finder__test_find_by_on_relation_with_large_number` | port | compile-fail | - |
| `relations__test_group_with_subquery_in_from_does_not_use_original_table_name` | na(R03) | port | - |
| `relation__where_chain__test_associated_with_enum` | deferred(association-scope) | port | - |
| `relation__select__test_type_casted_extra_select_with_eager_loading` | deferred(virtual-attributes) | port | projection expr [borderline R03] |
| `finder_respond_to__test_should_preserve_normal_respond_to_behavior_on_base` | na(R09) | na(R02) | - |
| `transaction_isolation__test_with_transaction_isolation_level_explicit_transaction` | na(R07) | deferred(default-isolation) | - |
| `transactions__test_mark_transaction_state_as_rolledback` | na(R09) | na(R12) | tx manager internals [borderline R09] |
| `transactions__test_rollback_dirty_changes` | compile-fail | deferred(dirty-tracking) | changes after rollback |
| `transaction_isolation__test_pool_transaction_isolation_level_cannot_be_set_within_open_transaction` | na(R07) | deferred(pool-isolation) | - |
| `transactions__test_no_automatic_savepoint_for_inner_transaction` | port | deferred(joinable-transactions) | no-savepoint nesting [borderline] |
| `transactions__test_throw_from_transaction_commits` | na(R09) | port | early Ok return commits [borderline R09] |
| `validations__numericality_validation__test_aliased_attribute` | deferred(alias-attribute) | na(R04) | string to number |
| `validations__test_acceptance_validator_doesnt_require_db_connection` | na(R17) | deferred(acceptance) | - |
| `validations__uniqueness_validation__test_changing_non_unique_attribute_and_unique_attribute_is_nil` | deferred(unique-validation-index) | port | changed-cols uniqueness [borderline] |
| `validations__uniqueness_validation__test_validate_uniqueness_with_composed_attribute_scope` | na(R09) | deferred(composed-of) | - |
| `validations__uniqueness_validation__test_new_record` | deferred(unique-validation-index) | port | - |
| `validations__uniqueness_validation__test_index_of_sublist_of_columns` | deferred(unique-validation-index) | port | - |
| `validations__uniqueness_validation__test_validate_uniqueness_ignores_itself_when_primary_key_changed` | deferred(validate-changeset) | compile-fail | key not changeable [borderline] |
| `validations__numericality_validation__test_on_abstract_class` | na(R09) | port | [borderline abstract] |
| `validations__i18n_validation__test_validates_associated_on_generated_message_name` | deferred(i18n-messages) | na(R09) | - |
