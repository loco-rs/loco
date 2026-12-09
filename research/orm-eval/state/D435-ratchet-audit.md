# D435 ratchet audit: `deferred(instrumentation)` baseline entries

Source: `ratchet-baseline.json` `statuses` (54 entries, not 53). Results: `verify/102/oracle-conformance-{sqlite,sqlite-rev,postgres}.jsonl` as sqlite/sqlite-rev/postgres; `pass` = ran, not failed, 0 skips; `pass+Nskip` = ran, not failed, N recorded skips (gap/known_gap checks). `no record` = no test ran because the manifest status is n/a. Test fn = the fn named like the id under `loco-orm-conformance/tests/`. Manifest = current status in `manifest/ar/*.toml`.

| id | porting test fn | verify-102 | manifest status |
|---|---|---|---|
| `associations__eager__test_association_loading_notification` | tests/associations/associations__eager.rs:3139 | pass+2skip/pass+2skip/pass+2skip | port D235 |
| `associations__eager__test_base_messages` | tests/associations/associations__eager.rs:3160 | pass+2skip/pass+2skip/pass+2skip | port D235 |
| `associations__test_preload_can_group_separate_levels` | tests/associations/associations_h3_gaps.rs:544 | pass/pass/pass | port D166 |
| `associations__test_preload_grouped_queries_of_through_records` | tests/associations/associations_ep.rs:176 | pass/pass/pass | port D207 |
| `associations__test_preload_groups_queries_with_same_scope` | tests/associations/associations_pl.rs:44 | pass/pass/pass | port D207 |
| `associations__test_preload_groups_queries_with_same_scope_at_second_level` | tests/associations/associations_h3_gaps.rs:518 | pass/pass/pass | port D166 |
| `associations__test_preload_groups_queries_with_same_sql_at_second_level` | tests/associations/associations_h3_gaps.rs:527 | pass/pass/pass | port D166 |
| `bind_parameter__test_bind_params_to_sql_with_prepared_statements` | tests/querying/bind_parameter.rs:102 | pass/pass/pass | port D131 |
| `bind_parameter__test_bind_params_to_sql_with_unprepared_statements` | (no fn) | no record | na(R17) D131 |
| `bind_parameter__test_binds_are_logged` | tests/querying/bind_parameter.rs:53 | pass/pass/pass | port D131 |
| `bind_parameter__test_binds_with_filtered_attributes` | (no fn) | no record | na(R14) D131 |
| `bind_parameter__test_find_one_uses_binds` | tests/querying/bind_parameter.rs:87 | pass/pass/pass | port D131 |
| `bind_parameter__test_logs_binds_after_type_cast` | (no fn) | no record | na(R14) D131 |
| `bind_parameter__test_logs_unnamed_binds` | (no fn) | no record | na(R14) D131 |
| `bind_parameter__test_nested_unprepared_statements` | (no fn) | no record | na(R17) D131 |
| `explain__test_collecting_queries_for_explain` | tests/querying/explain.rs:18 | pass/pass/pass | port D235 |
| `explain_subscriber__test_collects_cte_queries` | tests/querying/explain_subscriber.rs:117 | pass/pass/pass | port D131 |
| `explain_subscriber__test_collects_nothing_for_ignored_payloads` | tests/querying/explain_subscriber.rs:61 | pass/pass/pass | port D131 |
| `explain_subscriber__test_collects_nothing_if_collect_is_false` | tests/querying/explain_subscriber.rs:76 | pass/pass/pass | port D131 |
| `explain_subscriber__test_collects_nothing_if_the_payload_has_an_exception` | tests/querying/explain_subscriber.rs:48 | pass/pass/pass | port D131 |
| `explain_subscriber__test_collects_nothing_if_the_statement_is_not_explainable` | tests/querying/explain_subscriber.rs:101 | pass/pass/pass | port D131 |
| `explain_subscriber__test_collects_nothing_if_the_statement_is_only_partially_matched` | tests/querying/explain_subscriber.rs:109 | pass/pass/pass | port D131 |
| `explain_subscriber__test_collects_pairs_of_queries_and_binds` | tests/querying/explain_subscriber.rs:88 | pass/pass/pass | port D131 |
| `explain_subscriber__test_collects_queries_starting_with_comment` | tests/querying/explain_subscriber.rs:125 | pass/pass/pass | port D131 |
| `insert_all__test_insert_all_logs_message_including_model_name` | (no fn) | no record | na(R17) D186 |
| `insert_all__test_insert_logs_message_including_model_name` | (no fn) | no record | na(R17) D186 |
| `insert_all__test_insert_logs_message_including_model_name_from_anonymous_class` | (no fn) | no record | na(R17) D186 |
| `insert_all__test_upsert_all_logs_message_including_model_name` | (no fn) | no record | na(R17) D186 |
| `insert_all__test_upsert_and_db_warnings` | tests/persistence/insert_all_i3.rs:196 | pass/pass/pass | port D162 |
| `insert_all__test_upsert_logs_message_including_model_name` | (no fn) | no record | na(R17) D186 |
| `migration__pending_migrations__test_with_stdlib_logger` | tests/migrations/migration__pending_migrations.rs:150 | pass/pass/pass+1skip | port D235 |
| `migration__test_check_pending_with_stdlib_logger` | tests/migrations/migration.rs:2462 | pass/pass/pass | port D235 |
| `relation__load_async__test_execute_or_skip_does_not_contaminate_caller_thread_instrumenter` | tests/querying/relation__load_async.rs:610 | pass/pass/pass | port D235 |
| `relation__load_async__test_load_async_instrumentation_is_thread_safe` | tests/querying/relation__load_async.rs:593 | pass/pass/pass | port D235 |
| `relation__load_async__test_notification_forwarding` | tests/querying/relation__load_async.rs:577 | pass/pass/pass | port D235 |
| `transaction_instrumentation__test_reconnecting_after_materialized_transaction_starts_new_event` | (no fn) | no record | na(R17) D131 |
| `transaction_instrumentation__test_start_transaction_is_not_triggered_for_ordinary_nested_calls` | tests/transactions/transaction_instrumentation.rs:125 | pass/pass/pass | port D131 |
| `transaction_instrumentation__test_start_transaction_is_triggered_for_requires_new` | tests/transactions/transaction_instrumentation.rs:149 | pass/pass/pass | port D131 |
| `transaction_instrumentation__test_start_transaction_is_triggered_when_the_transaction_is_materialized` | tests/transactions/transaction_instrumentation.rs:104 | pass+1skip/pass+1skip/pass+1skip | port D131 |
| `transaction_instrumentation__test_transaction_instrumentation_on_broken_subscription` | (no fn) | no record | na(R17) D131 |
| `transaction_instrumentation__test_transaction_instrumentation_on_commit` | tests/transactions/transaction_instrumentation.rs:174 | pass+2skip/pass+2skip/pass+2skip | port D131 |
| `transaction_instrumentation__test_transaction_instrumentation_on_failed_commit` | tests/transactions/transaction_instrumentation.rs:488 | pass/pass/pass | port D131 |
| `transaction_instrumentation__test_transaction_instrumentation_on_failed_rollback` | (no fn) | no record | na(R17) D131 |
| `transaction_instrumentation__test_transaction_instrumentation_on_failed_rollback_when_unmaterialized` | (no fn) | no record | na(R17) D131 |
| `transaction_instrumentation__test_transaction_instrumentation_on_rollback` | tests/transactions/transaction_instrumentation.rs:195 | pass+2skip/pass+2skip/pass+2skip | port D131 |
| `transaction_instrumentation__test_transaction_instrumentation_only_fires_if_materialized` | tests/transactions/transaction_instrumentation.rs:403 | pass/pass/pass | port D131 |
| `transaction_instrumentation__test_transaction_instrumentation_only_fires_on_rollback_if_materialized` | tests/transactions/transaction_instrumentation.rs:415 | pass/pass/pass | port D131 |
| `transaction_instrumentation__test_transaction_instrumentation_with_materialized_restart_parent_transactions` | tests/transactions/transaction_instrumentation.rs:334 | pass/pass/pass | port D131 |
| `transaction_instrumentation__test_transaction_instrumentation_with_restart_parent_transaction_on_commit` | tests/transactions/transaction_instrumentation.rs:272 | pass/pass/pass | port D131 |
| `transaction_instrumentation__test_transaction_instrumentation_with_restart_parent_transaction_on_rollback` | tests/transactions/transaction_instrumentation.rs:291 | pass/pass/pass | port D131 |
| `transaction_instrumentation__test_transaction_instrumentation_with_restart_savepoint_parent_transactions` | tests/transactions/transaction_instrumentation.rs:356 | pass/pass/pass | port D131 |
| `transaction_instrumentation__test_transaction_instrumentation_with_restart_savepoint_parent_transactions_on_commit` | tests/transactions/transaction_instrumentation.rs:384 | pass/pass/pass | port D131 |
| `transaction_instrumentation__test_transaction_instrumentation_with_savepoints` | tests/transactions/transaction_instrumentation.rs:217 | pass+2skip/pass+2skip/pass+2skip | port D131 |
| `transaction_instrumentation__test_transaction_instrumentation_with_unmaterialized_restart_parent_transactions` | tests/transactions/transaction_instrumentation.rs:316 | pass/pass/pass | port D131 |

## Summary

- 54 entries: 33 port + pass clean on all three dialects; 7 port + pass with 1-2 recorded skips (opaque-value checks, not failures); 14 are n/a in the manifest already (11 `na(R17)`, 3 `na(R14)`) with no test fn, so the baseline entry is stale.
- No entry fails or is missing in verify 102. All 40 `port` entries are stale as `deferred(instrumentation)`.
- The 7 with skips: associations__eager (2, D235), transaction_instrumentation (4, D131), migration__pending_migrations__test_with_stdlib_logger (postgres only, 1).
- The ratchet file was not edited.
