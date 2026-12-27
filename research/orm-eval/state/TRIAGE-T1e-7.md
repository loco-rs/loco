# T1e shard 7 re-triage

Rows reviewed: 850 (25 manifests). Rows changed: 276 (each tagged `t1e:was:<old>`).

Counts old -> new: port 393 -> 176, deferred 298 -> 483, na 94 -> 129, compile-fail 65 -> 62.
Changed-row flow: port 218, na 14, deferred 34, compile-fail 10 became deferred 219, na 49, compile-fail 7, port 1.

Patterns corrected
- Association proxy, `build_*`, `reload_*`/`reset_*`, `<<`, `loaded?` -> deferred(collection-proxy).
- `x.assoc = obj` / assignment with implicit save -> deferred(association-writers). `create_<assoc>` is IN, so it stays port.
- SQL-log and `assert_queries_count` / `assert_no_queries` -> deferred(instrumentation).
- Deprecated associations -> deferred(deprecated-associations), not na(R16).
- String order/select/where/Arel.sql -> na(R03); string->int coercion -> na(R04); respond_to?/mocks/internals -> na(R09).
- reselect -> unscope; merge -> relation-merge; STI; dirty-tracking; callback-chain; ddl-if-exists.
- Use after destroy/consume, partial select missing attribute -> compile-fail.

Unsure (left unchanged)
- belongs_to idx 12-15 (global `belongs_to_required_by_default` toggles), idx 115 (polymorphic counter cache, SPEC PART 5.5), has_one idx 12 and 23 (SPEC 6.6).
- transaction_callbacks idx 14 and 32 (SPEC 6.9). The `spec-ambiguous` tags were not added.
