# Handover XL

**Branch** `claude/orm-unit-xl`, tip: see the reply sha (base merged, pushed). Decisions D3100-D3105, D3612. Nothing is half done; the tree builds and every test below passes.

## Done this stretch (all on SQLite and PG, fail under perturb)
- Compat levels (D3104): `Compat` V4_2..Current, `Change::compat()`, `Schema::compat`/`compat_level`, `Compat::find`/`version`; `compatibility_test` 53 rows.
- Migrations set-aside rows (D3105): database_tasks, schema_dumper, command_recorder, change_table, check_constraint, migration_test, active_record_schema, foreign_key bypass, transaction. Built `AdapterTask`/`register_task`, `Schema::datetime_type`, `DumpOptions::{datetime_type,force_cascade}`, Rails advisory lock id + `Migrator::with_advisory_lock` + `Error::ConcurrentMigration`, `ConnectOptions::foreign_keys`, `Schema::transaction`.
- adapters/sqlite3 (D3612): 26 rows; SQLite index reader follows Rails' regexp; virtual tables honour `DumpOptions::ignore`; `Db::supports_extensions`, `DbVirtualTable::parse`.

## Rows I kept na that RULINGS.md now says to reopen
Recheck these against the new rules (no skip, no opaque excuses, ask XK for traces, Rails error types win):
- `adapters/sqlite3/sqlite3_adapter_test`: insert_logged, select_rows_logged, tables_logs_name, table_exists_logs_name, indexes_logs (na R13): compare the logged statement list `[sql, name, binds]`. Needs a caller log name on raw statements (`ast::Statement` has only a model `label`; ~dozens of literals) and, for the introspection rows, Rails' exact introspection SQL text. Port at least select_rows_logged.
- rowid_changes_column_equality, generated_type_changes_column_equality: Rails records opaque Column objects. Ask XK for a recording of a comparable value (e.g. `column == other`), then port.
- statement_closed (R14), sqlite_extensions_are_constantized (R15), statement_pool cache_is_per_pid (R14), sqlite_rake: db_create_establishes_a_connection (R09), db_create_with_error_prints_message and db_retrieves_collation (R17: Rails raises `Exception` / `NoMethodError`; `oracle/mappings.toml` is protected, so ask the coordinator for the two mappings, then port).
- migration_test create_table_with_force_true_does_not_drop_nonexisting_table and migration_instance_has_connection: opaque connection objects; same ask.
- schema_loading_test x4 (`load_schema!` counters), column_definition_test x3 (abstract DummyAdapter column SQL), compatibility `legacy_migrations_raises_exception_when_inherited`, `legacy_bigint_primary_key_should_be_auto_incremented` (MySQL branch only, fine as na).
- MySQL-only rows (column positioning x7, disabled indexes, auto_increment, collation 7.0) stay na.

## Waiting on
- Mapping of `Exception` and `NoMethodError` in `oracle/mappings.toml` (protected, coordinator).
- Base issue seen: adapters `type_lookup` rows fail on PG (manifest rows lack `dialects = ["sqlite"]`); not mine.

## Successor must know
- One cargo job at a time via `scripts/orm/cargo.sh` (flock); an orphaned `deps/ui-*` process keeps building after a killed run: `pkill -f deps/ui-` before a rerun. ui suite takes ~7 min; run it in the background.
- PG server sometimes dies: `pg_ctlcluster 16 main restart`.
- `portrows.py` flips manifest rows to port (in scratchpad, may be gone); edit status lines directly with python otherwise. `na(R17)`/R10 rows need `decision = "D<n>"` exactly.
- The migrator now takes Rails' lock id per database (not per schema); tests that hold the lock use `Migrator::advisory_lock_id()`.
- Oracle lint forbids literal `&true` in `check`; compute the value. A `refute`/`assert_not` row records `false`, pass the bool as is.
