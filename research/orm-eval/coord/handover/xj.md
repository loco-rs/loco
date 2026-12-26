# XJ handover

Branch `claude/orm-unit-xj`, tip: the HANDOVER message carries the sha. Base merged just before; one fix of mine on top of base: `driver/mod.rs` `slot_id` calls `slots::LeaseOps::id(..)` explicitly (the bare `conn.id()` did not compile on the merged tree: private field, trait not in scope; importing the trait shadows sqlx `ping`).

## Done (all pushed, D2900-D2943)
Earlier items: hasone, habtmx2, countersx2, uuidx2, cpkx2, joinsx2, polymorphicx3, callbacksorderx, pg range/infinity/interval/citext/money/network/cidr, XK's leftover adapter rows.
R07 audit (every `na(R07)` row got a decision): Connection::is_active/disconnect/reconnect/reset/session_auth/transactions, Db::database_version via `schema()`, NoDatabase error, DatabaseConfigs configs_for/find_db_config/default_env, Registry (shard_keys, route_all_shards, connect_writing_only, with_config, pool_ids, disconnect_all, connect_named, with_default_roles, setup_shared_connection_pool), `Role::Named`, `ShardKey::int`, `Db::pool_id`, `Db::acquire_role`, `PoolHandle::with_connection_preventing_permanent` / `connection` / `PermanentCheckout`, selector fix (a read request always prevents writes), `tables()` lists `current_schemas(false)`, `check_unordered` absorbs `__masked`, `ArrayItem for Attr<T>`. Decision files D2920-D2943 say what each row became.

## In progress
Nothing half-done. Coordinator ruling pending: `Registry::with_default_shard` (mine, global) is being folded into XN's per-base default shard (do not touch it until XN's merge is in base). My test using it: `tests/misc/named_roles.rs` integer-keys row; re-check it after XN's merge.

## Rows left, with files
Still `na(R07)`, accepted by the coordinator: fork/thread-lease/class-hierarchy/NotImplementedError rows (connection_handler 362, 383, 412, 477, 303, 327, 282; base_test 1719-1750, 1947-1969, 2003, 2009), `multiple_db_test` (7), `connection_handlers_multi_pool_config` (3), adapter_leasing `test_lease_twice`, prepared_statement_status, pooled_connection_remove.
Coordinator asked me to RECHECK (not done yet), each "looks observable in Loco":
- migration_test: `test_migration_instance_has_connection`, `test_with_advisory_lock_raises_the_right_error_when_it_fails_to_release_lock` (lock visible in `pg_locks`; runner is `loco-orm/src/migrate/runner.rs`, `pg_advisory_unlock` ~422), `test_create_table_with_force_true_does_not_drop_nonexisting_table`.
- instrumentation_test: `test_payload_connection_with_query_cache_disabled/enabled` (event can carry the connection or pool id; use `Db::pool_id` / `Connection::id`).
- associations_test `test_multi_database_polymorphic_preload_with_same_table_name` (Registry routes each type to its database; second DB via `Cx::with_second`).
- multiple_db_test (7): "a model that declares its database is Loco's version of a class's connection": model-level database declaration, then port; file `manifest/ar/multiple_db_test.toml`.
- postgresql_adapter `test_reconnection_error`, `test_bad_connection_to_postgres_database`, the two `check_version` rows are `na(R14)` (D2921) but stub the PG driver; reconsider per RULINGS ("stubs of Rails internals" are allowed na).
- `database_configurations` custom handler rows (`test_registering_a_custom_config_object`, `test_configs_for_with_custom_key`) are not mine; check status.
- query_cache set-asides `test_query_cache_across_threads`, `test_threads_use_the_same_connection` belong to XG's handover (Connection::id()).

## Things a successor must know
- Run all four gates (`manifest.py lint`, `layers.py`, `oracle_lint.py`, `banned.sh`) and also `ui_probe_lint.py` BEFORE commit/push; I twice pushed with a failing layers gate (exec must not use raw / database_url; routing keeps its own `RoleConfig`).
- Test names must equal the manifest id (path prefix included: `connection_adapters__connection_handler__...`, punctuation becomes `_`, `won_t`, `doesn_t`).
- Recorded `refute` values are the refuted value (`false` on PostgreSQL, `nil` on SQLite for `active?`); `refute_predicate` records `true`.
- `Cx::new` is the shared full-schema database; `Cx::isolated` is a private empty one; roles/schemas created in tests are dropped in the test.
- Postgres stops after a restart: `pg_ctlcluster 16 main start`. One cargo at a time, `CARGO_BUILD_JOBS=2`, use `scripts/orm/cargo.sh`.
- Helpers in my scratchpad are gone; manifest flips are a few lines of Python over `[[test]]` blocks (replace `status = "na(R07)"` plus `decision`).
