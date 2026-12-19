# Handover XH (R10 runtime schema reflection, PG schema/adapter/enum/uuid/serial, schema cache)

Branch `claude/orm-unit-xh`; the tip is in the HANDOVER reply. Push with `git push -q -u origin HEAD:claude/orm-unit-xh`.
Decisions used: D2700-D2725 (next free in my block: D2726).

## Landed this stretch
D2713 14 PG `schema_test` rows; D2714 opclass dump; D2715 index NULLS order (`DbIndex::order`); D2716 PG pk/sequence reflection
(`Reflect::serial_sequence`, `default_sequence_name`); D2717 11 schema_cache lookup rows (`Db::columns_hash_cached`); D2718 6 adapter_test
reflection rows; D2719 10 type_lookup rows (SQLite only, `reflect::sqlite_lookup_type`; skip on PG with `rails_skipped()`); D2720 6 serial dump rows;
D2721 7 uuid rows; D2722 5 enum dump rows (dump writes Rails' custom-types comment); D2723 `migrate::SchemaCache` (dump_to/load, gzip) + 8 rows;
D2724 12 PG index rows; D2725 PG connection settings rows.

## In progress at handover
Nothing uncommitted. D2725 landed (5 PG `connection_test` rows; PG startup `client_min_messages=warning`; `type_lookup` rows skip on PG).
Requested by the coordinator and NOT done: `DbIndex::valid` (pg_index.indisvalid, always true on SQLite) and the `test_invalid_index` port
(`CREATE UNIQUE INDEX CONCURRENTLY` over duplicate rows raises RecordNotUnique and leaves an invalid index; then `index_exists?(.., valid: true/false)`); and,
more generally, build the missing field/method for each R10 row instead of setting it aside. `client_min_messages=warning` is new at connect: if a PG test
expected NOTICE output, that is why.

## Rows left (na(R10)) by file, my share
- `adapters/postgresql/schema_test` 25: indexes/dump rows needing `dump_schemas`, domain/default rows, partitions, included columns, `schema_dump_*` ones.
- `adapters/postgresql/postgresql_adapter_test` 7: `invalid_index` (needs `DbIndex::valid`), `table_alias_length` (`Reflect::table_alias_length` exists, row not ported), type-map reload rows (3), `collision_pg_class_oid`, `raise_error_when_cannot_translate_exception`, `unparsed_defaults_are_at_least_set_when_saving`.
- `adapter_test` 9: `valid_type?`, `current_database`, remove_index ArgumentError (2), MySQL-only rows.
- `connection_adapters/schema_cache_test` 9: Marshal/Deduplicable/coders (accepted Ruby-only), `gzip_dumps_identical` (MD5 of Rails bytes), 5.1/8.0 YAML fixtures, `cached?`, lazy load.
- `base_test` 8, `store_test` 4, `schema_loading_test` 4, PG `datatype_test` 4, PG `type_lookup_test` 3, PG `range_test` 3, PG `enum_test` 4 (`schema_load*`, `dump_scoped_to_schemas`, same-name-in-schemas: need `dump_schemas`/`Schema::define`), PG `uuid_test` 2 (legacy migration 5.0 uuid default), `connection_adapters/type_lookup_test` 2 (bigint limit, decimal without scale: need a cast-type object).
- Not mine: sqlite3_adapter_test / virtual_table / collation / virtual_column (XL), schema_dumper + command_recorder (XL), connection_pool (XD).

## Notes a successor must know
- Rails wins; RULINGS.md says Ruby-only/internals alone is not a reason: build the field or method.
- `Cx::new(&[...])` uses the shared `public` schema with fixtures; `Mig::new()` puts the search path on a scratch schema `mig_p<pid>` (Rails' `public.x_seq` names then differ). `Cx::isolated(&[])` gives a private database for DDL.
- A conformance test must call `check(...)` (oracle) at least once; `assert!`/`assert_eq!`/`assert_ne!` are banned by oracle_lint. In-block Rails assertions (`assert_no_queries { .. }`) are recorded as one `L<line>` with expected count: fold with `queries_sent(n, &verdict)` as in `tests/adapters/schema_cache_lookups.rs`.
- PG tests: `pg_isready || pg_ctlcluster 16 main start`; one cargo job at a time, `CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0`; builds of `loco-orm-conformance` take 8-10 min, run them in the background.
- rustfmt: `RUSTUP_TOOLCHAIN=stable cargo fmt --all` (the 1.98 toolchain has no rustfmt); run it as the last step before each push.


## Sprint stretch (D2726-D2744), second XH session
Landed: DbIndex::valid, DbColumn::default_function/rails_type, table `options` (PARTITION BY/INHERITS), 13 PG type schema-dump rows, valid_type?/native types,
remove_index name+column check (Rails message), SQLite type-lookup limit/decimal cast, Migration[5.0] uuid default, PG type map by OID, enums across schemas
(Rails-guarded create_enum, qualified enum columns in a multi-schema dump), Rails YAML schema-cache dumps (5.1/8.0) + fetch_cast_type, schema cache
cached?/gzip identical/sorted members/lazy load at connect, `stored(..Parent, ..)`, `Base::attribute_names/columns_hash` + `Error::TableNotSpecified`,
range nil bounds + valid literals, compile-fail probe for `execute(nil)`.

Left, each with its reason (Rust-forced, nothing for Loco to observe):
- `postgresql_adapter_test` 604 `reload_type_map_for_newly_defined_types`, 621 `only_reload_type_map_once_for_every_unrecognized_type`: Rails' type-map cache
  and the `from pg_type` statements that refill it. Loco has no type-map cache (`SchemaReader::pg_type` reads the catalog per lookup), so there is no
  reload to count. A port would have to send a pg_type statement only to be counted.
- `schema_loading_test` x4, base `test_incomplete_schema_loading`: Rails loads a model's schema lazily, counts `load_schema!` calls, stubs the pool's
  `schema_cache`. A Loco model carries its columns at compile time (`Model::new` reads nothing); `locking_column=` at runtime is a const here.
- `schema_cache_test`: `test_marshal_dump_and_load`, `#init_with skips deduplication` (object identity), Deduplicable/coders: Ruby-only.
- `postgresql/schema_test` rows: moved to XL.
Open question for the coordinator: keep the five lazy-schema rows as na(R10) with the reasons above, or give them a different R code.
