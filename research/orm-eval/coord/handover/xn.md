# XN handover (11 Dec)

**Branch** `claude/orm-unit-xn`. Tip: see the reply sha. Decisions D3300-D3305 are written; **D3306 (multidb-typed) is not**.

## Helper scripts (my scratchpad is gone with the session)
Run from `loco-orm-conformance/`:
- `python3 ../research/orm-eval/coord/handover/xn-flip.py <new-status> <id-suffix>...` flips rows; `FROM='na(R14)'` (or `deferred(multidb-typed)`) names the status they are in now (default `na(R04)`).
- `python3 ../research/orm-eval/coord/handover/xn-tr.py <trace-path-under-oracle/traces/sqlite, no .json> <ruby test names>` prints a test's recorded assertions (line, kind, expected, value). SQLite traces only; the PG ones are under `oracle/traces/postgres`.

## In progress: the `deferred(multidb-typed)` rows (D3306 is written)
Done and pushed: 10 of the 14 (9 ported in `tests/misc/multidb_typed.rs`, 1 compile-fail probe). XJ takes 2 (`calling_connected_to_on_a_non_existent_handler_raises`, `..._non_existent_role_for_shard_raises`).
**Left for you (2). XJ's routing change is now in base (see `tests/misc/named_roles.rs`, `shard_keys.rs` for `Role::Named` and the new `ShardKey`); read those two files and `exec/routing.rs` for the API, but do not edit routing.rs/Role/ShardKey (XJ's):** multi_db `test_loading_relations_with_multi_db_connections` (role `:secondary`; Rails L86 "reading"), sharding_db `test_default_shard_is_chosen_by_first_key_or_default` (default shard is the first key when `default` is absent; L418 `not_default`, L419 `default`). Write them in a new test fn in `multidb_typed.rs`, same pattern (Registry + Scope, `check` / `check_held`), run SQLite, PG, `ORACLE_PERTURB=1`, flip with `FROM='deferred(multidb-typed)'`, append to D3306.

## Kept, with written reasons (do not redo)
D3302 (R04: 12 rows), D3303 (R13: 21 rows), D3304 (optimizer_hints x5: pg_hint_plan not installable; `invalidates_transaction`: MySQL-only; bytea `String#encoding`), D3305 (R14: fixtures/test_fixtures TestCase flags, statement_pool/reconnect driver stubs, hot_compatibility = typed fields over a dropped column, dbconsole MySQL/Trilogy). Rows XJ owns: connection_management, primary_class, shard_selector.

## Must know
- One cargo job at a time. The `associations*` test binaries are big (split into three targets); build only the target you touch. Waiting on a build: one background command, not a stream.
- A probe without its `.stderr` is not done: `ORM_UI_ONLY=<full probe name> TRYBUILD=overwrite scripts/orm/cargo.sh test -p loco-orm-conformance --test ui` (first run after a lib change rebuilds ~7 min; later ones seconds).
- `Mig` tables are NOT NULL by default (`t.string("x").null()` for Rails' nullable).
- Merge base before every push (`git fetch origin claude/zen-cerf-rrf4oa && git merge --no-edit FETCH_HEAD`), run the 5 gates, `cargo fmt --all` last.
