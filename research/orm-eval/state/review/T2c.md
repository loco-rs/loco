# T2c: third independent audit of the test triage

Auditor T2c, read-only. Sample in `T2c-sample.txt`.

## Method

- **Sample.** I used seed 63 (`random.Random(63)`). Areas were taken in sorted order and rows sorted by id within each area. Each area drew `k = min(n, max(30, ceil(0.1 n)))` rows with `rng.sample`, and untriaged rows were excluded. That gives 736 rows: arel 71, associations 224, callbacks 30, migrations 96, persistence 65, querying 190, transactions 30, validations 30.
- **Blind judgement.** I judged every row from its Rails test body alone, using SPEC.md, DECISIONS D61/D66 and the addendum. Only then did I compare with the manifest. SPEC-CAPS.md was used as an index only.
- **Disagreement.** A disagreement means a different class (port / compile-fail / deferred / na), or the same class `na` with a different reason. Two different deferred slugs count as agreement.
- **Borderline.** At judging time I marked 204 rows `b` because the call could reasonably go either way.
- **Post-blind corrections (disclosed).** The comparison sent me back to SPEC §6.9 and to SPEC-CAPS lines 106, 163, 449, 453 and 470–484. Those show that 23 of my blind calls broke a written rule. In each of them the recorded status is correct.
  - 10 callback and transaction-callback rows: 296, 298, 305, 307, 309, 311, 313, 314, 318, 320. I called these port. `after_rollback`, `before_commit`, `after_find`/`after_validation` and callback-order chains are NOT, so they are deferred(transaction-callbacks) or deferred(callback-chain). Row 318 is arguable.
  - 2 lazy-BEGIN rows: 682, 693. These are deferred(lazy-transactions).
  - 4 `in_batches`-yields-relation rows: 528, 617, 646, 653. These are deferred(in-batches-relation).
  - 7 scoping rows: 553, 616, 623, 625, 628, 698, 730. I wrote na(R07) for these, but R07 covers an ambient *connection*. Ambient scoping is a missing feature, so they are deferred.

  The raw blind rate is shown alongside the adjusted one. The headline is the **adjusted** rate. T2b made the same scoping error and the same correction.

## Rates

The "borderline excluded" column removes the 204 borderline rows from both the numerator and the denominator. T2b's sensitivity row ("excluding borderline", 19.0%) kept them in the denominator as agreements. On that basis T2c is 55/736 = **7.5%**, or 67/736 = 9.1% raw.

| Scope | Raw (blind) | Adjusted (auditor errors removed) | Adjusted, borderline rows excluded | T2 (seed 61) | T2b (seed 62) |
|---|---|---|---|---|---|
| **Overall** | 160/736 = 21.7% | **137/736 = 18.6%** | 55/532 = 10.3% | 17.8% | 23.2% |
| arel | 8/71 = 11.3% | **8/71 = 11.3%** | 5/65 = 7.7% | 18.3% | 16.9% |
| associations | 31/224 = 13.8% | **31/224 = 13.8%** | 19/194 = 9.8% | 14.3% | 23.7% |
| callbacks | 15/30 = 50.0% | **5/30 = 16.7%** | 4/25 = 16.0% | 20.0% | 23.3% |
| migrations | 23/96 = 24.0% | **23/96 = 24.0%** | 7/68 = 10.3% | 14.6% | 30.2% |
| persistence | 15/65 = 23.1% | **15/65 = 23.1%** | 5/40 = 12.5% | 16.9% | 21.5% |
| querying | 44/190 = 23.2% | **35/190 = 18.4%** | 12/115 = 10.4% | 18.9% | 21.6% |
| transactions | 18/30 = 60.0% | **15/30 = 50.0%** | 2/10 = 20.0% | 36.7% | 20.0% |
| validations | 6/30 = 20.0% | **5/30 = 16.7%** | 1/15 = 6.7% | 26.7% | 30.0% |

By tag group. A row is t1f if any tag starts with `t1f:`, otherwise t1e if any tag starts with `t1e:`, otherwise untouched.

| Group | Raw | Adjusted | Adjusted, borderline excluded |
|---|---|---|---|
| t1f-tagged (`t1f:was:*`) | 5/62 = 8.1% | **5/62 = 8.1%** | 3/49 = 6.1% |
| t1e-only (`t1e:was:*`, no t1f) | 42/103 = 40.8% | **41/103 = 39.8%** | 16/66 = 24.2% |
| untouched (no t1e/t1f tag) | 113/571 = 19.8% | **91/571 = 15.9%** | 36/417 = 8.6% |

- **t1f rows (the T1f fix set) agree well.** The rate is 8.1%, or 6.1% without borderline rows. All 5 disagreements are na(R09) vs deferred, port vs deferred, or a joinable-transactions question (rows 276, 297, 301, 642, 699).
- **t1e-only rows are still the problem.** They make up 14% of the sample and 30% of the disagreements, at 39.8% (24.2% without borderline). In 28 of the 41 disagreements, my blind call matches the status recorded in the row's `t1e:was:*` tag. In other words, t1e changed a status that independent readings keep returning to. T2b found the same thing (73 of 87).
- **Untouched rows** are at 15.9%, or 8.6% without borderline. That is close to T2b's 14.7% for the same group.

By recorded class (adjusted):

| Recorded class | Adjusted disagree | Sampled | Rate |
|---|---|---|---|
| port | 20 | 247 | 8.1% |
| compile-fail | 18 | 39 | 46.2% |
| deferred | 59 | 326 | 18.1% |
| na | 40 | 124 | 32.3% |

| Recorded → mine (adjusted) | Count |
|---|---|
| deferred → port | 33 |
| deferred → na | 25 |
| na → port | 18 |
| port → deferred | 16 |
| na → na (other reason) | 9 |
| na → deferred | 8 |
| compile-fail → deferred | 8 |
| compile-fail → na | 7 |
| na → compile-fail | 5 |
| compile-fail → port | 3 |
| port → na | 3 |
| deferred → compile-fail | 1 |
| port → compile-fail | 1 |

## Verdict

The adjusted overall rate is **18.6%** (137/736). Without borderline rows it is **10.3%** (55/532). That sits between T2 (17.8%) and T2b (23.2%). The ≤5% target is not met on any basis. What drives the rate is clear-cut rows, not judgement calls:

- the t1e-changed rows (39.8%);
- the `compile-fail` class (18 of 39, 46%);
- `na` rows (32%);
- migrations (24%), where schema dump, database tasks and compat-version rows follow different rules than SPEC states.

Where the recorded status follows a SPEC-CAPS "NOT" row literally, it was right every time I checked. Those checks are the 23 auditor errors above.

## Disagreement patterns

Counts are adjusted, with auditor errors removed. Example ids are sample indices; full ids are in the table at the end.

**P1. t1e recorded `compile-fail` for Rails in-memory record-state restoration after rollback.** 8 rows: 681, 685, 691, 701, 702, 705, 300, 686.
- The Rails body asserts that `id`, `new_record?`, `previously_new_record?` and the dirty changes are restored on the Ruby object after a rollback.
- Loco has no unsaved-object state to restore, and the asserting code (`save` inside a transaction, then `rollback`) compiles. The type system rejects nothing.
- 300 (`after_commit` once on a double destroy) and 686 (`after_create` raise rolls back) are expressible with §6.9 hooks plus `Error`. That makes them port.
- *Gap:* D66 only says "compile-fail when the type system rejects the call".

**P2. t1e over-corrected to `na(R03)` / `na(R12)` where a string or Arel spelling only builds a SPEC-expressible query.** 8 rows.
- na(R03): 169, 559, 603, 604, 606.
- na(R12): arel 0, 47, 69. Also 384 (untouched, na(R12)).
- Examples: a `GROUP BY ... HAVING SUM(...)` written as a string, `pluck(Arel.sql(...))`, and `InsertManager` inserting a timestamp. In each case the asserted rows or SQL can be reached with the typed builder. The string is setup.

**P3. `compile-fail` vs `na(R03)` for run-time rejection of raw SQL.** 4 rows: 530, 591, 602, 138.
- These tests assert that a dangerous string in `order`/`pluck` raises `UnknownAttributeReference` at run time.
- In Loco the string cannot be passed at all. Recorded is compile-fail; mine is na(R03).
- These are borderline. The class follows from which of the two the reader treats as the subject.

**P4. Fixture-only use of a deferred feature recorded deferred.** 13 rows. This breaks the D66 instrument rule.
- STI as a fixture only: 130, 158, 267, 287, 652. The assertion is a preload count or a polymorphic type column, and the STI subclass is just the fixture.
- Others: 424 (scoping around a `delete`), 129 and 193 (autosave named but not exercised), 294 (dirty-tracking named, but a `belongs_to` required validation is asserted), 187 (collection-proxy around `update_all`), 109, 246, 141.

**P5. A SPEC verb exists but the row is recorded deferred.** 6 rows.
- 117, 119, 216: association `delete_all` / `destroy_all`. SPEC-CAPS line 290 itself says `related(r).delete_all` is IN.
- 439, 447: `record_timestamps = false` is §6 `no_touch`.
- 285: `update_counters ... touch:` is `change().col(Col + n)` plus `touch`.
- Also 614 (cpk `in_batches` with `finish`), 655 (`merge` of IN clauses that is just a conjunction), 670 (`update_all` on a grouped scope).

**P6. Migrations: rules diverge from SPEC.** 20 of 23 migration disagreements.
- **(a) Schema dump.** 362, 405, 408, 448, recorded deferred(schema-dump). SPEC §11.4 says "schema.rb … not provided: migrations are the schema". That is a design exclusion, so I said na(R17). SPEC-CAPS line 642 cites §11.4 yet records deferred. **This is a contradiction between SPEC and SPEC-CAPS. SPEC wins, so na(R17).** Row 374 is MySQL-only, so na(R15).
- **(b) Database-task tests.** 347, 392, 400, 403, recorded deferred(database-tasks). These assert only that `DatabaseTasks.create` was called (`assert_called` on a Ruby singleton method). By the D66 addendum that is na(R09). The tasks have a Loco CLI counterpart, but the mock does not.
- **(c) Compatibility-version tests.** 348, 351, 417, recorded na(R16). Their assertion (invert of `rename_table`, `remove_foreign_key`, polymorphic reference index names) also holds for current behaviour. The `Migration[7.0]` wrapper is incidental, so port.
- **(d) Reflection used only to observe.** 399, 453, plus 426 (querying), recorded deferred(schema-reflection). The catalog read only observes a migration or `on_conflict` result. T2b raised the same point.
- **(e) Ops missing from SPEC §10 but recorded port.** 329 (`up_only`) and 352 (`add_timestamps` op): I said deferred. 386 (column positioning) is recorded na(R15). I said port, but this one is borderline.

**P7. Recorded port where the subject is a missing feature.** 16 rows, port → deferred.
- Commit-callback config knob (`run_commit_callbacks_on_first_saved_instances_in_transaction` and similar): 315, 324.
- `query_constraints`: 102.
- `strict_loading` association option: 270.
- Loaded-ids caching: 276. Reader caching on an unsaved record: 219.
- Automatic scope inversing: 210.
- `LIKE ... ESCAPE`: 61. `explain` with aggregate: 579. `enumerate_columns_in_select_statements`: 642.
- Prefetched pk: 472. `first_or_create!` with array: 662. CTE with array: 663.
- Plus 329 and 352 (see P6e).

**P8. na reason swaps.** 9 rows.
- R09 vs R12 for relation and statement-cache internals: 524, 525, 647, 154.
- R09 vs R07 for thread/pool and `current_transaction` ambient state: 679, 689.
- R02 vs R09: 233. R09 vs R17 for savepoint names: 696.
- R04 recorded where the subject is expressible: 474 (`lock_version` starts at 0, §6 `Error::Stale`) and 716 (decimal numericality via `range`). In both I said port.

## Rule gaps (proposed one-line rules)

1. **Rollback state restore.** "A test asserting Rails in-memory record state after rollback (`id`, `new_record?`, `changes` restored) → deferred(transaction-callbacks). Use compile-fail only if the asserting Loco call itself does not type-check." (P1)
2. **Strings and Arel as spelling.** "A string fragment or Arel node that only spells a query the typed builder can build is setup → port. na(R03)/na(R12) apply only when the string or Arel API *itself* is what is asserted (parsing, quoting, node identity)." (P2)
3. **Run-time raw-SQL rejection.** "A test asserting that a raw string is rejected at run time → na(R03). Do not use compile-fail, because the string is the subject and Loco has no string entry point." (P3)
4. **Fixture-only features.** "A deferred feature (STI, autosave, scoping, dirty tracking) that only builds the fixture does not set the status. Classify the assertion." The addendum's instrument rule should name STI and scoping explicitly. (P4)
5. **A SPEC verb trumps a SPEC-CAPS NOT row.** "If SPEC §6/§11 gives a spelling (`no_touch`, `change().col(c+n)`, `related(r).delete_all`), the row is port even when SPEC-CAPS indexes the Rails name under a deferred slug." (P5)
6. **Schema dump.** "`schema.rb`/`structure.sql` dump or load → na(R17) per SPEC §11.4." Fix SPEC-CAPS line 642, or amend SPEC to say the feature is deferred, not excluded. (P6a)
7. **Database-task mocks.** "A database-task test that only asserts a Ruby method was called (`assert_called*`) → na(R09). Use deferred(database-tasks) only when it asserts a database effect." (P6b)
8. **Compat version.** "A `Migration[x.y]` test whose assertion also holds for current behaviour → port. Use na(R16) only for version-specific legacy behaviour." (P6c)
9. **Unlisted slug.** `deferred(joinable-transactions)` (row 699) has no SPEC-CAPS row. Either add one, or treat `requires_new: false` nesting as §7 savepoint semantics (port).

## SPEC vs SPEC-CAPS contradictions noted

- **Schema dump.** SPEC §11.4 calls it "not provided" (design), but SPEC-CAPS line 642 says deferred(schema-dump).
- **Association `delete_all` / `destroy_all`.** SPEC-CAPS line 290 marks them PART with `related(r).delete_all` IN, yet rows 117, 119 and 216 are recorded deferred(association-collection-writes).
- **`update_counters` with `touch`, and `record_timestamps: false`.** SPEC §6 / §11 spells these (`change().col(Col+n)`, `no_touch`). SPEC-CAPS lines 249, 336 and 355 index them as deferred(touch-columns/record-timestamps). Line 249 is the `touch: :column` *option*, which is a different thing from the verb.

## All disagreeing rows

All 160 blind disagreements are listed. Rows marked **auditor error** are the 23 post-blind corrections; the adjusted rate drops them. `B` marks rows I called borderline when judging.

| # | Area | Group | Id | Recorded | Mine | B | Auditor error? | Reason |
|---|---|---|---|---|---|---|---|---|
| 0 | arel | t1e | `arel__table__test_group_should_create_a_group` | na(R12) | port |  |  | GROUP BY rendering of a typed group_by |
| 7 | arel | t1e | `arel__select_manager__test_project_takes_multiple_args` | na(R03) | na(R12) | b |  | SelectManager project arity with SqlLiterals, no FROM |
| 31 | arel | untouched | `arel__visitors__postgres__test_should_escape_limit` | na(R12) | compile-fail | b |  | string LIMIT cannot be passed to typed limit |
| 40 | arel | untouched | `arel__attributes__attribute__test_eq_all_should_not_eat_input` | na(R12) | na(R09) |  |  | Ruby input array not mutated |
| 47 | arel | t1e | `arel__insert_manager__test_insert_inserts_time` | na(R12) | port | b |  | typed insert of a timestamp (InsertManager spelling) |
| 61 | arel | untouched | `arel__visitors__postgres__test_nodes_matches_can_handle_escape` | port | deferred |  |  | LIKE custom ESCAPE char |
| 63 | arel | untouched | `arel__visitors__postgres__test_nodes_groupingset_should_know_how_to_visit_with_array_arguments` | na(R12) | deferred |  |  | GROUPING SETS |
| 69 | arel | t1e | `arel__select_manager__test_update_copies_where_clauses_when_nesting_is_triggered` | na(R12) | port |  |  | update with limit -> key IN subquery (D51) |
| 84 | associations | untouched | `associations__has_and_belongs_to_many_associations__test_join_with_group` | deferred(habtm) | na(R03) | b |  | string GROUP BY list over HABTM include |
| 102 | associations | untouched | `associations__eager__test_preloading_has_many_association_associated_by_a_composite_query_constraints` | port | deferred |  |  | query_constraints |
| 109 | associations | t1e | `associations__test_pick_uses_loaded_target` | deferred(collection-proxy) | port | b |  | pick on loaded Vec, memoised result |
| 111 | associations | untouched | `associations__eager__test_has_and_belongs_to_many_should_not_instantiate_same_records_multiple_times` | deferred(habtm) | na(R09) |  |  | same-instance identity across preloads |
| 117 | associations | t1e | `associations__has_many_through_associations__test_destroy_all_on_composite_primary_key_model` | deferred(association-collection-writes) | port |  |  | destroy_all join rows on cpk through |
| 119 | associations | t1e | `associations__has_many_through_associations__test_update_counter_caches_on_delete` | deferred(association-collection-writes) | port | b |  | through delete decrements counter cache via join-row delete |
| 129 | associations | untouched | `autosave_association__test_should_still_work_without_an_associated_model_2` | deferred(autosave) | port |  |  | plain update with no associated record |
| 130 | associations | untouched | `associations__cascaded_eager_loading__test_eager_association_loading_with_has_many_sti_and_subclasses` | deferred(sti) | port |  |  | STI subclass only fixture; preload counts |
| 138 | associations | untouched | `associations__left_outer_join_association__test_left_outer_joins_forbids_to_use_string_as_argument` | compile-fail | na(R03) |  |  | string join argument is the subject |
| 141 | associations | t1e | `associations__test_nullify_composite_foreign_key_belongs_to_association` | deferred(association-writers) | port |  |  | nullify composite fk via change |
| 150 | associations | t1e | `associations__has_one_through_associations__test_uninitialized_has_one_through_should_return_nil_for_unsaved_record` | compile-fail | na(R09) | b |  | association reader on an unsaved record |
| 154 | associations | t1e | `associations__has_many_through_associations__test_has_many_through_with_scope_that_should_not_be_fully_merged` | deferred(association-scope) | na(R09) | b |  | relation distinct_value internals |
| 155 | associations | untouched | `associations__test_prepend_is_not_defined` | compile-fail | na(R09) |  |  | NoMethodError for prepend |
| 158 | associations | untouched | `associations__join_model__test_polymorphic_has_one_create_model_with_inheritance` | deferred(sti) | port |  |  | polymorphic has_one create stores type |
| 163 | associations | t1e | `associations__belongs_to_associations__test_polymorphic_with_custom_name_touch_old_belongs_to_model` | deferred(polymorphic) | port |  |  | touch old polymorphic parent on fk change |
| 169 | associations | t1e | `associations__join_model__test_has_many_through_has_many_find_all` | na(R03) | port |  |  | through ordered |
| 182 | associations | untouched | `associations__required__test_has_one_associations_are_not_required_by_default` | port | deferred | b |  | has_one not required; needs in-memory child assignment |
| 187 | associations | untouched | `associations__has_many_associations__test_update_all_on_association_accessed_before_save` | deferred(collection-proxy) | port |  |  | update_all on association after setup |
| 193 | associations | untouched | `autosave_association__test_has_one_cpk_has_one_autosave_with_id` | deferred(autosave) | port |  |  | create with persisted cpk parent = fk set |
| 195 | associations | t1e | `associations__belongs_to_associations__test_polymorphic_assignment_foreign_type_field_updating` | deferred(association-writers) | port | b |  | morph_to assignment sets type |
| 210 | associations | untouched | `associations__nested_through_associations__test_has_many_through_has_many_through_with_belongs_to_source_reflection_preload` | port | deferred |  |  | automatic scope inversing query count |
| 216 | associations | t1e | `associations__has_many_associations__test_delete_all_with_option_delete_all` | deferred(association-collection-writes) | port |  |  | association delete_all |
| 219 | associations | untouched | `associations__belongs_to_associations__test_setting_foreign_key_after_nil_target_loaded` | port | deferred | b |  | reader caching on unsaved record |
| 233 | associations | untouched | `associations__join_model__test_has_many_array_methods_called_by_method_missing` | na(R02) | na(R09) |  |  | Enumerable via method_missing |
| 246 | associations | untouched | `associations__has_many_associations__test_association_with_or_doesnt_set_inverse_instance_key` | deferred(inverse-of) | port |  |  | related / is_null |
| 267 | associations | untouched | `associations__eager__test_load_with_sti_sharing_association` | deferred(sti) | port |  |  | STI preload statement count |
| 270 | associations | untouched | `strict_loading__test_does_not_raise_on_eager_loading_a_strict_loading_has_many_relation` | port | deferred | b |  | strict_loading association option |
| 276 | associations | t1f | `associations__has_many_associations__test_get_ids_for_loaded_associations` | port | deferred |  |  | loaded collection ids caching |
| 285 | associations | t1e | `counter_cache__test_update_counters_with_touch_i_updated_at_written_on` | deferred(touch-columns) | port | b |  | update_counters with touch (SPEC: change().col+n) |
| 287 | associations | untouched | `associations__eager__test_eager_with_has_many_through_an_sti_join_model` | deferred(sti) | port | b |  | preload through STI-scoped join model |
| 294 | associations | untouched | `associations__belongs_to_associations__test_validates_composite_foreign_key_belongs_to_when_foreign_key_column_changes` | deferred(dirty-tracking) | port | b |  | belongs_to required validation on cpk |
| 296 | callbacks | untouched | `transaction_callbacks__test_only_call_after_rollback_on_update_after_transaction_rollsback_for_existing_record_on_touch` | deferred(transaction-callbacks) | port |  | **yes**: recorded is right | after_rollback on touch |
| 297 | callbacks | t1f | `transaction_callbacks__test_call_after_rollback_when_commit_fails` | deferred(transaction-callbacks) | na(R09) | b |  | singleton-method mock of tx.commit |
| 298 | callbacks | untouched | `callbacks__test_create` | deferred(callback-chain) | port |  | **yes**: recorded is right | callback order full lifecycle |
| 300 | callbacks | t1e | `transaction_callbacks__test_trigger_once_on_multiple_deletions_in_a_transaction` | compile-fail | port |  |  | after_commit once on double destroy |
| 301 | callbacks | t1f | `transaction_callbacks__test_saving_two_records_that_override_object_id_should_run_after_rollback_callbacks_for_both` | deferred(transaction-callbacks) | na(R09) |  |  | object_id override is subject |
| 305 | callbacks | untouched | `transaction_callbacks__test_only_call_after_rollback_on_create_after_transaction_rollsback_for_new_record` | deferred(transaction-callbacks) | port |  | **yes**: recorded is right | after_rollback on create |
| 307 | callbacks | untouched | `transaction_callbacks__test_only_call_after_rollback_on_update_after_transaction_rollsback_for_existing_record` | deferred(transaction-callbacks) | port |  | **yes**: recorded is right | after_rollback on update |
| 309 | callbacks | untouched | `callbacks__test_validate_on_create` | deferred(callback-chain) | port |  | **yes**: recorded is right | validation callback order on create |
| 311 | callbacks | untouched | `transaction_callbacks__test_call_after_rollback_after_transaction_rollsback` | deferred(transaction-callbacks) | port |  | **yes**: recorded is right | after_rollback after rollback |
| 313 | callbacks | untouched | `transaction_callbacks__test_only_call_after_rollback_on_records_rolled_back_to_a_savepoint` | deferred(transaction-callbacks) | port |  | **yes**: recorded is right | savepoint rollback callbacks |
| 314 | callbacks | untouched | `callbacks__test_existing_valid` | deferred(callback-chain) | port |  | **yes**: recorded is right | after_find/validation callback order |
| 315 | callbacks | untouched | `transaction_callbacks__test_destroyed_callback_called_on_destroyed_instance_when_preceded_in_transaction_by_save_from_separate_instance` | port | deferred |  |  | commit-callback config knob |
| 318 | callbacks | untouched | `callbacks__test_delete` | deferred(callback-chain) | port |  | **yes**: recorded is right | delete skips callbacks |
| 320 | callbacks | untouched | `transaction_callbacks__test_before_commit_update_in_same_transaction` | deferred(transaction-callbacks) | port |  | **yes**: recorded is right | before_commit update |
| 324 | callbacks | untouched | `transaction_callbacks__test_destroyed_callbacks_called_on_destroyed_instance_even_when_followed_by_update_from_separate_instances_in_a_transaction` | port | deferred |  |  | commit-callback config knob |
| 329 | migrations | untouched | `invertible_migration__test_up_only` | port | deferred | b |  | up_only |
| 341 | migrations | untouched | `migrator__test_migrator_with_duplicate_names` | compile-fail | port | b |  | duplicate migration name |
| 343 | migrations | untouched | `multi_db_migrator__test_internal_metadata_stores_environment` | deferred(internal-metadata) | na(R17) | b |  | internal metadata environment |
| 347 | migrations | untouched | `tasks__database_tasks__test_creates_configurations_with_local_host` | deferred(database-tasks) | na(R09) | b |  | assert_called mock on DatabaseTasks.create |
| 348 | migrations | untouched | `migration__compatibility__test_invert_rename_table_on_7_0` | na(R16) | port | b |  | rename_table invert (compat version incidental) |
| 351 | migrations | untouched | `migration__compatibility__test_remove_foreign_key_on_8_1` | na(R16) | port | b |  | remove_foreign_key in change_table |
| 352 | migrations | untouched | `migration__command_recorder__test_invert_add_timestamps` | port | deferred | b |  | add_timestamps op |
| 355 | migrations | untouched | `tasks__database_tasks__test_check_target_version_raises_error_on_invalid_version_format` | deferred(database-tasks) | compile-fail | b |  | typed target version |
| 358 | migrations | untouched | `migration__compatibility__test_change_column_comment_can_be_reverted` | na(R16) | deferred |  |  | change_column_comment |
| 362 | migrations | untouched | `schema_dumper__test_schema_dumps_index_columns_in_right_order` | deferred(schema-dump) | na(R17) |  |  | schema dump |
| 370 | migrations | untouched | `migration__references_foreign_key__test_foreign_keys_are_not_added_by_default_when_changing_the_table` | deferred(change-table) | port | b |  | references FK default in change_table |
| 374 | migrations | untouched | `schema_dumper__test_schema_dump_expression_indices_escaping` | deferred(schema-dump) | na(R15) |  |  | MySQL expression index dump |
| 378 | migrations | untouched | `migration__test_with_advisory_lock_raises_the_right_error_when_it_fails_to_release_lock` | na(R07) | na(R09) | b |  | private advisory lock internals via send |
| 382 | migrations | untouched | `migration__test_create_table_with_force_and_if_not_exists` | compile-fail | deferred |  |  | force/if_not_exists option |
| 384 | migrations | untouched | `migration__schema_definitions__test_build_create_join_table_definition_without_block` | na(R12) | port | b |  | join table default naming |
| 386 | migrations | untouched | `migration__column_positioning__test_add_column_with_positioning` | na(R15) | port |  |  | add_column order |
| 392 | migrations | untouched | `tasks__database_tasks__test_charset_current` | deferred(database-tasks) | na(R09) | b |  | assert_called_with mock |
| 399 | migrations | untouched | `migration__change_schema__test_column_exists_with_type` | deferred(schema-reflection) | port | b |  | column types after create_table |
| 400 | migrations | untouched | `tasks__database_tasks__test_ignores_remote_databases` | deferred(database-tasks) | na(R09) | b |  | assert_not_called mock |
| 403 | migrations | untouched | `tasks__database_tasks__test_creates_test_and_development_databases_when_rails_env_is_development_2` | deferred(database-tasks) | na(R09) | b |  | assert_called_for_configs mock |
| 405 | migrations | untouched | `migration__foreign_key__test_schema_dumping_with_defferable_initially_immediate` | deferred(schema-dump) | na(R17) |  |  | schema dump |
| 408 | migrations | untouched | `migration__foreign_key__test_schema_dumping_with_disabled_defferable` | deferred(schema-dump) | na(R17) |  |  | schema dump |
| 417 | migrations | untouched | `migration__compatibility__test_polymorphic_add_reference_uses_all_column_names_in_index` | na(R16) | port | b |  | polymorphic reference index names (compat incidental) |
| 424 | persistence | untouched | `persistence__test_delete_isnt_affected_by_scoping` | deferred(scoping) | port | b |  | delete ignores scoping |
| 426 | persistence | t1e | `insert_all__test_insert_all_and_upsert_all_with_index_finding_options` | deferred(schema-reflection) | port | b |  | unique_by on_conflict targets |
| 428 | persistence | untouched | `insert_all__test_insert_logs_message_including_model_name_from_anonymous_class` | deferred(instrumentation) | na(R09) | b |  | log of anonymous class name |
| 432 | persistence | untouched | `timestamp__test_timestamp_attributes_for_update_in_model` | deferred(schema-reflection) | na(R09) |  |  | private send timestamp attributes |
| 439 | persistence | untouched | `timestamp__test_saving_when_instance_record_timestamps_is_false_doesnt_update_its_timestamp` | deferred(record-timestamps) | port | b |  | record_timestamps false = no_touch |
| 447 | persistence | t1e | `insert_all__test_upsert_all_does_not_implicitly_set_timestamps_on_create_when_model_record_timestamps_is_true_but_overridden` | deferred(record-timestamps) | port | b |  | upsert record_timestamps:false = no_touch |
| 448 | persistence | untouched | `primary_keys__test_schema_dump_primary_key_with_serial_integer` | deferred(schema-dump) | na(R17) |  |  | schema dump |
| 453 | persistence | untouched | `defaults__test_multiline_default_text` | deferred(schema-reflection) | port | b |  | multiline text default |
| 463 | persistence | untouched | `dirty__test_dup_objects_should_not_copy_dirty_flag_from_creator` | na(R09) | deferred |  |  | dirty tracking dup |
| 467 | persistence | t1e | `dirty__test_float_zero_to_string_zero_not_marked_as_changed` | na(R04) | deferred |  |  | dirty tracking |
| 472 | persistence | untouched | `persistence__test_create_prefetched_pk` | port | deferred | b |  | prefetched pk |
| 473 | persistence | untouched | `dirty__test_attributes_assigned_but_not_selected_are_dirty` | compile-fail | deferred |  |  | dirty tracking |
| 474 | persistence | t1e | `locking__test_lock_without_default_sets_version_to_zero` | na(R04) | port | b |  | lock_version starts 0 |
| 478 | persistence | untouched | `persistence__test_destroy_record_with_associations` | na(R09) | compile-fail | b |  | use after destroy |
| 483 | persistence | t1e | `primary_keys__test_read_attribute_with_custom_primary_key_does_not_return_it_when_reading_the_id_attribute` | compile-fail | na(R09) | b |  | read_attribute(:id) custom pk |
| 493 | querying | untouched | `relations__test_loaded_relations_cannot_be_mutated_by_merge` | na(R09) | compile-fail | b |  | mutating loaded relation |
| 500 | querying | untouched | `batches__test_in_batches_each_record_should_return_enumerator_if_no_block_given` | na(R09) | port | b |  | in_batches each_record statement count |
| 503 | querying | untouched | `null_relation__test_null_relation_method_async_2` | deferred(async-load) | port | b |  | none() aggregates no query |
| 516 | querying | untouched | `finder__test_count_by_sql` | port | na(R03) | b |  | count_by_sql |
| 517 | querying | untouched | `statement_cache__test_find_does_not_use_statement_cache_if_table_name_is_changed` | deferred(statement-cache) | na(R09) | b |  | runtime table_name change |
| 522 | querying | untouched | `relation__mutation__test_order` | na(R09) | na(R12) | b |  | order! mutation internals |
| 524 | querying | untouched | `statement_cache__test_statement_cache_id` | deferred(statement-cache) | na(R12) | b |  | StatementCache internals |
| 525 | querying | untouched | `relation__merging__test_merging_with_from_clause` | deferred(relation-merge) | na(R12) | b |  | from_clause internals |
| 528 | querying | untouched | `batches__test_in_batches_should_yield_relation_if_block_given` | deferred(in-batches-relation) | port | b | **yes**: recorded is right | in_batches statement count |
| 530 | querying | untouched | `unsafe_raw_sql__test_pluck_disallows_invalid_column_name` | compile-fail | na(R03) | b |  | pluck raw string rejected |
| 549 | querying | untouched | `finder__test_select_value` | port | na(R03) | b |  | select_value raw SQL |
| 553 | querying | untouched | `scoping__relation_scoping__test_current_scope_does_not_pollute_sibling_subclasses` | deferred(scoping) | na(R07) | b | **yes**: recorded is right | ambient scoping across STI siblings |
| 554 | querying | untouched | `relations__test_using_a_custom_table_with_joins_affects_the_joins` | na(R12) | deferred | b |  | custom table relation |
| 559 | querying | t1e | `unsafe_raw_sql__test_pluck_always_allows_arel` | na(R03) | port | b |  | pluck with SQL expression |
| 564 | querying | untouched | `statement_cache__test_find_association_does_not_use_statement_cache_if_table_name_is_changed` | deferred(statement-cache) | na(R09) | b |  | runtime table_name change |
| 565 | querying | untouched | `finder__test_find_by_one_attribute_that_is_an_aggregate_with_one_attribute_difference` | na(R02) | deferred | b |  | composed_of aggregate finder |
| 574 | querying | t1e | `batches__test_in_batches_enumerator_should_quote_batch_order_with_desc_order` | deferred(in-batches-relation) | port |  |  | in_batches desc order |
| 579 | querying | untouched | `explain__test_relation_explain_with_average` | port | deferred |  |  | explain |
| 589 | querying | untouched | `relation__mutation__test_lock` | na(R09) | na(R12) | b |  | lock! mutation internals |
| 591 | querying | untouched | `unsafe_raw_sql__test_order_disallows_invalid_column_with_direction` | compile-fail | na(R03) |  |  | raw order string rejected |
| 598 | querying | untouched | `relations__test_automatically_added_reorder_references` | deferred(eager-load-join) | na(R03) |  |  | references inferred from string |
| 602 | querying | untouched | `unsafe_raw_sql__test_order_disallows_dangerous_query_method` | compile-fail | na(R03) |  |  | raw order string rejected |
| 603 | querying | t1e | `relations__test_find_with_included_associations` | na(R03) | port |  |  | preload statement counts |
| 604 | querying | t1e | `relations__test_multiple_selects` | na(R03) | port | b |  | multiple selects |
| 606 | querying | t1e | `calculations__test_should_group_by_summed_field_with_conditions_and_having` | na(R03) | port |  |  | group having sum |
| 614 | querying | untouched | `batches__test_in_batches_should_end_at_the_finish_option_when_using_composite_primary_key_with_multiple_column_ordering` | deferred(batches-custom-columns) | port |  |  | cpk in_batches finish |
| 616 | querying | untouched | `scoping__default_scoping__test_joins_not_affected_by_scope_other_than_default_or_unscoped` | deferred(unscope) | na(R07) | b | **yes**: recorded is right | ambient scoping vs joins |
| 617 | querying | untouched | `batches__test_in_batches_when_loaded_can_return_an_enum` | deferred(in-batches-relation) | port | b | **yes**: recorded is right | in_batches on loaded relation |
| 623 | querying | untouched | `scoping__relation_scoping__test_scoped_count` | deferred(scoping) | na(R07) | b | **yes**: recorded is right | ambient scoping count |
| 624 | querying | t1e | `relation__where__test_where_with_invalid_value` | na(R04) | compile-fail |  |  | where with wrong-typed value |
| 625 | querying | untouched | `scoping__relation_scoping__test_scope_select_concatenates` | deferred(scoping) | na(R07) | b | **yes**: recorded is right | ambient scoping select |
| 628 | querying | untouched | `scoping__relation_scoping__test_scoped_create_with_where_with_range` | deferred(create-with) | na(R07) | b | **yes**: recorded is right | ambient scoping create |
| 631 | querying | untouched | `relations__test_to_sql_on_eager_join` | deferred(eager-load-join) | port | b |  | to_sql matches executed eager SQL |
| 642 | querying | t1f | `relation__select__test_enumerate_columns_in_select_statements` | port | deferred |  |  | enumerate_columns config |
| 646 | querying | untouched | `batches__test_in_batches_update_all_returns_rows_affected` | deferred(in-batches-relation) | port |  | **yes**: recorded is right | in_batches update_all |
| 647 | querying | untouched | `relation__mutation__test_extending` | deferred(relation-extending) | na(R12) | b |  | extending! internals |
| 652 | querying | untouched | `relations__test_eager_association_loading_of_stis_with_multiple_references` | deferred(sti) | port | b |  | nested eager load STI refs |
| 653 | querying | untouched | `batches__test_in_batches_delete_all_returns_rows_affected` | deferred(in-batches-relation) | port |  | **yes**: recorded is right | in_batches delete_all |
| 655 | querying | untouched | `relation__merging__test_merge_in_clause` | deferred(relation-merge) | port |  |  | merge IN clauses |
| 661 | querying | t1e | `relation__where__test_type_casting_nested_joins` | na(R04) | compile-fail |  |  | string value for integer key |
| 662 | querying | untouched | `relations__test_first_or_create_bang_with_invalid_array` | port | deferred | b |  | first_or_create! with array |
| 663 | querying | untouched | `relation__with__test_with_when_passing_arrays` | port | deferred | b |  | CTE with array union |
| 670 | querying | t1e | `relation__update_all__test_update_all_with_group_by` | deferred(update-all-joined-expr) | port | b |  | update_all on grouped scope |
| 673 | querying | untouched | `scoping__named_scoping__test_scoped_are_lazy_loaded_if_table_still_does_not_exist` | deferred(schema-reflection) | na(R09) | b |  | lazy scope on missing table at load |
| 679 | transactions | t1e | `transactions__test_connection_removed_from_pool_when_thread_killed_in_begin_after_successfully_beginning_a_transaction` | na(R09) | na(R07) | b |  | thread kill connection pool |
| 681 | transactions | t1e | `transactions__test_double_nested_transaction_applies_parent_state_on_rollback` | compile-fail | deferred | b |  | new_record state restored on rollback |
| 682 | transactions | untouched | `transactions__test_raising_does_not_materialize_transaction` | deferred(lazy-transactions) | port | b | **yes**: recorded is right | raise does not materialize tx |
| 684 | transactions | t1e | `transactions__test_accessing_raw_connection_disables_lazy_transactions` | deferred(raw-connection) | na(R07) | b |  | raw connection lazy tx |
| 685 | transactions | t1e | `transactions__test_dont_restore_new_record_in_subsequent_transaction` | compile-fail | deferred | b |  | record state restore |
| 686 | transactions | t1e | `transactions__test_callback_rollback_in_create` | compile-fail | port | b |  | after_create raise rolls back |
| 689 | transactions | t1e | `transaction_isolation__test_current_transaction_isolation_returns_nil_when_no_transaction` | na(R09) | na(R07) | b |  | current_transaction isolation ambient |
| 691 | transactions | t1e | `transactions__test_rollback_dirty_changes_multiple_saves` | compile-fail | deferred |  |  | dirty tracking on rollback |
| 693 | transactions | untouched | `transactions__test_savepoint_does_not_materialize_transaction` | deferred(lazy-transactions) | port | b | **yes**: recorded is right | savepoint not materialized |
| 694 | transactions | untouched | `transaction_isolation__test_setting_the_isolation_level_raises_an_error` | port | na(R15) | b |  | isolation unsupported adapter |
| 696 | transactions | t1e | `transactions__test_savepoints_name` | na(R09) | na(R17) | b |  | savepoint names |
| 697 | transactions | untouched | `transactions__test_return_from_transaction_commits` | na(R09) | port | b |  | return from transaction commits |
| 698 | transactions | untouched | `transactions__test_transaction_does_not_apply_default_scope` | deferred(default-scope) | na(R07) | b | **yes**: recorded is right | transaction on relation ignores scope |
| 699 | transactions | t1f | `transactions__test_no_automatic_savepoint_for_inner_transaction` | deferred(joinable-transactions) | port | b |  | inner transaction without savepoint |
| 701 | transactions | t1e | `transactions__test_read_attribute_with_custom_primary_key_after_rollback` | compile-fail | deferred | b |  | record state restore after rollback |
| 702 | transactions | t1e | `transactions__test_restore_id_after_rollback` | compile-fail | deferred | b |  | id restored after rollback |
| 703 | transactions | untouched | `transactions__test_break_from_transaction_commits` | na(R09) | port | b |  | early exit from transaction commits |
| 705 | transactions | t1e | `transactions__test_restore_previously_new_record_after_double_save` | compile-fail | deferred |  |  | previously_new_record restore |
| 708 | validations | untouched | `validations__numericality_validation__test_column_with_precision` | na(R04) | deferred | b |  | numericality precision |
| 715 | validations | t1e | `validations__uniqueness_validation__test_validate_uniqueness_when_integer_out_of_range` | port | compile-fail | b |  | integer out of range |
| 716 | validations | untouched | `validations__numericality_validation__test_column_with_precision_higher_than_double_fig` | na(R04) | port | b |  | numericality equal on decimal |
| 723 | validations | untouched | `validations__uniqueness_validation__test_index_of_columns_list_and_extra_columns` | deferred(unique-validation-index) | port | b |  | uniqueness statement count with index |
| 730 | validations | t1e | `validations__uniqueness_validation__test_validates_uniqueness_inside_scoping` | deferred(scoping) | na(R07) | b | **yes**: recorded is right | ambient scoping in uniqueness |
| 735 | validations | untouched | `validations__test_validates_acceptance_of_with_undefined_attribute_methods` | na(R17) | deferred |  |  | acceptance |
