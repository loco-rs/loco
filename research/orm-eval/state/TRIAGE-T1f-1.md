# T1f shard 1 re-judge

Rows reviewed: 352. Rows changed: 275 (tag `t1f:was:<old>`). Lint ok.

Old counts: compile-fail 1, deferred 291, na 52, port 8
New counts: compile-fail 9, deferred 108, na 12, port 223

Judged by what the test asserts, per D66 and SPEC-CAPS: reader-state, DDL-observation (schema reflection), change_table, index and rename rows became port; lock-on-replica and key-change rows compile-fail; query_cache rows deferred(query-cache); pool/default isolation rows deferred rather than na(R07).

## Unsure rows
- primary_keys__test_reconfiguring_primary_key_resets_composite_primary_key (left deferred: runtime pk reconfig)
- validations__numericality_validation__test_on_abstract_class (na(R09) -> port; abstract-class inheritance incidental)
- persistence__test_update_attribute_in_before_validation_respects_callback_chain (-> deferred(dirty-tracking))
- unsafe_raw_sql__test_order_allows_arel_sql_with_binds (left na(R03), string order per SPEC-CAPS)
- persistence__test_primary_key_stays_the_same and ..._update_parts_of_the_query_constraints_config (left deferred(query-constraints))
- relation__predicate_builder__test_build_from_hash_with_schema, arel__table__test_new_should_accept_literal_sql (left na(R12))
- associations__bidirectional_destroy_dependencies__test_bidirectional_dependence_when_destroying_item_with_has_one_association (left port)
