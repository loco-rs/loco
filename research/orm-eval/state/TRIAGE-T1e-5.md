# T1e shard 5 of 8 - re-judge of triaged rows

Reviewed: 851 triaged rows in 25 manifest files (bodies read at each row's `src`).
Changed: 189 rows (each tagged `t1e:was:<old>`; no R17 rows, so no `decision` set).

Status counts (old -> new): port 299 -> 235, deferred 377 -> 400, na 153 -> 155, compile-fail 22 -> 61.

Main transitions:
- port -> deferred(association-scope) 33, port -> na(R03) 8, port -> deferred(readonly-records) 4, port -> deferred(eager-load-join) 4, port -> deferred(inverse-of) 1, port -> compile-fail 7, port -> na(R04) 3, port -> deferred(association-collection-writes) 2.
- na(R07) -> na(R09) 25, na(R12) -> na(R09) 20, na(R09) -> compile-fail 18, deferred(strict-loading) -> compile-fail 12, deferred(transaction-callbacks) -> compile-fail 4.
- deferred(nested-attributes) -> na(R04) 15 / na(R09) 6; na(R16) -> deferred(deprecated-associations) 8.
- na(R07) -> deferred(lazy-transactions) 3, deferred(raw-connection) 2, deferred(multi-db) 1; deferred(column-comments) -> deferred(schema-reflection) 6.

Patterns corrected: scoped/preconfigured associations labelled port; readonly and inverse-instance-identity tests labelled port; single-statement eager_load assertions; string join/select subjects labelled port; stubs/respond_to/composite-id stubs and Ruby-protocol tests mislabelled R07/R12; rollback/strict-loading state tests that rustc rejects; hash-shape and truthy-coercion tests in nested attributes; deprecated associations under R16.

Unsure / spec-ambiguous:
- nested_through port rows tagged `spec-ambiguous:5.1` (depth of through chains) and `spec-ambiguous:4.4` (joins via through, `*_preload_via_joins`).
- eager_test association-scope calls rely on association names (model definitions not read): preconfigured_includes_*, preloading_*_twice, loading_association_with_*_joins.
- invertible test_revert_order kept port; bidirectional test 3 kept na(R09); Rails-alias left_joins tests kept port.
- Lint: my 25 files pass; `manifest.py lint` currently fails on a sibling shard's autosave_association_test.toml (parse error at line 213).
