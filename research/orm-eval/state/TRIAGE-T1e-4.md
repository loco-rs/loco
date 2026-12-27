# T1e shard 4 triage

Reviewed 851 triaged rows in 25 manifest files. Changed 194, each tagged `t1e:was:<old>`.

## Changes (old -> new)
- port -> deferred(schema-reflection): 50 (migration tests that assert via columns / column_exists? / index_exists? / check_constraints)
- port -> na(R03): 42 (string-fragment subjects: calculations, in_order_of "authors.name", from("cte"))
- port -> deferred(change-table): 39 (+2 compile-fail -> change-table)
- port -> deferred(eager-load-join): 17
- port -> deferred(instrumentation): 9 (capture_sql / assert_queries_match)
- port -> na(R04): 8 (before_type_cast, NULL lock column); 1 compile-fail -> na(R04) (test_throw_away_typing)
- port -> deferred(group-by-association) 6; virtual-attributes 4; na(R09) 4; average-decimal 2; unique-constraint 2
- na(R04) -> na(R09): 2 (locking transaction objects); compile-fail -> na(R03)/na(R09): 1 each
- port -> na(R12) 1; port -> compile-fail 1 (in_order_of with an unknown enum key); port -> deferred(delegated-type) 1
- deferred(default-scope) -> deferred(create-with): 1

## Patterns corrected
Migration tests that read back through `connection.columns` or `*_exists?` are schema reflection, not port. Any `change_table` use is deferred(change-table). String-fragment subjects are na(R03). includes plus a joined-table order is eager-load-join.

## Unsure
- New slugs average-decimal and group-by-association (not in SPEC-CAPS).
- instrumentation vs port split for query-count tests.
- NULL lock-column tests: na(R04) vs a new slug.
- Dirty-tracking asserts in test_touch_existing_lock and test_explicit_update_lock_column_raise_error (kept port); test_lock_new_when_explicitly_passing_value (kept port).
- change_table/schema-reflection overlap for references_index existing-table tests (chose change-table).
- test_throw_away_typing: na(R04) chosen over compile-fail.

## Final counts (851 rows)
port 254, compile-fail 9, deferred 332, na 256.
