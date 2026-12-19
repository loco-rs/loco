# T1f shard 2 triage

Rows reviewed: 352 (35 manifests). Rows changed: 211. Unchanged: 141.

## Status movement among changed rows (old -> new)

- deferred -> port: 180
- na -> deferred: 10
- na -> port: 9
- port -> compile-fail: 3
- port -> deferred: 3
- deferred -> compile-fail: 2
- deferred -> na: 1
- na -> compile-fail: 1
- compile-fail -> deferred: 1
- na -> na: 1

Old kinds of changed rows: deferred 183, port 6, na 21, compile-fail 1
New kinds: port 189, compile-fail 6, deferred 14, na 2

Each changed row carries tag `t1f:was:<old>`. Manifest lint passes.

## Unsure rows
- change_table mock-delegation family (~30 rows) ported per D66.2; T2b sampled one as na(R09).
- nested_attributes respond_to? rows kept deferred(nested-attributes) (D66.3 would say R09).
- group-by-association rows ported as group-by-fk; eager-load-join rows as join plus aggregate.
- HABTM four-level eager load ported through a join model.
- belongs_to counter_cache_double_destroy as compile-fail (record consumed).
- exists_with_nil_arg and constants_should_handle_false left port (T2b na, borderline).
- create_through_has_many_with_piggyback left deferred(association-scope).
- touch option rows ported (touch is IN); touch: :column rows left deferred(touch-columns).
