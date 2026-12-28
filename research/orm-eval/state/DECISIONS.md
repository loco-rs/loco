# ORM decision log

Numbered decisions with rationale. Seeded from PLAN.md §0 and §0A; every API change, n/a-reason change, intentional divergence and guard change is added here.

| # | Decision | Reason |
|---|---|---|
| D3540 | XP | fix phase first pass: occurrence lookup by line position, arel User columns, equivalences, PG renderings | decisions/D3540.md |
| D3539 | XP | sprint: scoping / predicate builder / serialized attribute / quoting / attributes / arel attributes + postgres rows (compile-checked) | decisions/D3539.md |
| D3538 | XP | sprint: arel nodes case_test equality x2 on compiled SQL (window_test left to XC) | decisions/D3538.md |
| D3537 | XP | sprint: 8 factory/crud rows on subject SQL, 3 joins-without-ON compile-fail probes | decisions/D3537.md |
| D3536 | XP | sprint: 7 manager-state rows on subject SQL | decisions/D3536.md |
| D3535 | XP | sprint: the remaining arel rows named with their reasons | decisions/D3535.md |
| D3534 | XP | sprint: infinite-endpoint ranges (empty range is 1=0 / 1=1); 4 attribute_test rows | decisions/D3534.md |
| D3533 | XP | sprint: 5 more attribute_test rows (count, eq, contains, overlaps, caster) | decisions/D3533.md |
| D3532 | XP | sprint: in_values/not_in_values; 6 attribute_test rows | decisions/D3532.md |
| D3531 | XP | sprint: 13 arel rows on subjects/node SQL (compile-checked), Ruby-only rows named | decisions/D3531.md |
| D3530 | XP | sprint: check_subject_sql loader; 3 to_sql rows | decisions/D3530.md |
| D3529 | XP | sprint: 9 select_manager partial-statement rows | decisions/D3529.md |
| D3528 | XP | sprint: 31 attribute_test rows on node SQL; Loco in_range(..) is 1=1, a..=a is equality, new not_in_range | decisions/D3528.md |
| D3527 | XP | sprint: check_node_sql + partial-statement builders; 11 arel rows on node-SQL | decisions/D3527.md |
| D2406 | XE | `Tracked<M>` in-place dirty tracking, attributes by name, `AttributeMethods`, `Error::NoMethod` + NoMethodError mapping | decisions/D2406.md |
| D3526 | XP | sprint: 2 arel table readers; verdict on the remaining node-object rows | decisions/D3526.md |
| D3525 | XP | sprint: Query limit_value/offset_value; 4 select_manager reader rows | decisions/D3525.md |
| D3524 | XP | sprint: 3 more to_sql visitor rows; Ruby-inspect rows stay na | decisions/D3524.md |
| D3523 | XP | sprint: 32 arel attribute_test node-class rows ported (operator carried by the statement) | decisions/D3523.md |
| D3522 | XP | sprint: named SQL functions (`sql::function`), 6 to_sql visitor rows ported | decisions/D3522.md |
| D3521 | XP | 11 WhereClause rows ported from the re-recording (where_chain, where_clause, default_scoping) | decisions/D3521.md |
| D3520 | XP | compile-fail audit (associations, querying, arel): 2 aggregate rows ported (max_distinct, min_distinct), the rest stay with reasons | decisions/D3520.md |
| D3519 | XP | na(R12) re-audit: 7 rows ported (where_values_hash, eager_loading, where.not text), the other 57 with a reason per row | decisions/D3519.md |
| D3518 | XP | json_attribute invalid JSON + 2 arel assertion rows ported; arel `assertions` read by the oracle | decisions/D3518.md |
| D3517 | XP | na(R14) re-audit outside XN/XB files: no buildable observable, all stay na with reasons | decisions/D3517.md |
| D3692 | coord | oracle: ActiveRecord::TableNotSpecified → Error::TableNotSpecified | decisions/D3692.md |
| D3691 | coord | layers.py: `tracked` (XE dirty tracking) ranks 6, the API layer | decisions/D3691.md |
| D3624 | coord | NameError → Configuration, Exception → any Loco error; NoMethodError unmapped | decisions/D3624.md |
| D3516 | XP | Arel::BindError and Arel::EmptyJoinError mapped to Error::Configuration | decisions/D3516.md |
| D3515 | XP | raw insert values, raw SET, string joins, text-named CTEs, arel raises loader: 13 arel rows ported | decisions/D3515.md |
| D3514 | XP | relations_test outside 1894-1981: find_on_hash_conditions and blank having ported (a blank having adds no HAVING) | decisions/D3514.md |
| D3616 | XQ | dup_without_primary_key and PG hstore_with_serialized_attributes ported; serialized blob frozen payload stays na(R09) | decisions/D3616.md |
| D2725 | XH | PG connection_test settings rows (5), client_min_messages=warning at connect; type_lookup rows skip on PG | decisions/D2725.md |
| D2726 | XH | DbIndex::valid (indisvalid); invalid_index + table_alias_length rows | decisions/D2726.md |
| D2727 | XH | valid_type?/native_database_types; remove_index name+column check (Rails message); adapter_test 5 rows | decisions/D2727.md |
| D2728 | XH | table options (PARTITION BY/INHERITS) create+reflect+dump; 9 PG schema_test dump rows | decisions/D2728.md |
| D2729 | XH | 13 PG type schema-dump rows (array/bit/bytea/citext/collation/tsvector/ltree/network/xml/money/interval/virtual/unlogged) | decisions/D2729.md |
| D2730 | XH | DbColumn::rails_type; 4 PG datatype_test column-type rows | decisions/D2730.md |
| D2731 | XH | sqlite_lookup_limit, sqlite_cast_decimal; type_lookup bigint_limit + decimal_without_scale | decisions/D2731.md |
| D2732 | XH | PG integer bigint default, numbers column type, partitions table_exists rows | decisions/D2732.md |
| D2733 | XH | Migration[5.0] uuid_id default uuid_generate_v4, ColumnBuilder::no_default; 2 uuid legacy rows | decisions/D2733.md |
| D2734 | XH | schema_cache cached? and gzip identical rows; oracle check_pair_equal | decisions/D2734.md |
| D2735 | XH | range type_cast_for_schema nil bounds + valid literal rows | decisions/D2735.md |
| D2736 | XH | Reflect::sequence_name_of; Base::attribute_names/columns_hash, Error::TableNotSpecified | decisions/D2736.md |
| D2737 | XH | SchemaCache::load reads Rails YAML dumps; 2 schema_cache rows | decisions/D2737.md |
| D2738 | XH | SchemaReader::pg_type (PG type map by OID, array/range subtypes); 3 type_lookup rows | decisions/D2738.md |
| D2739 | XH | Rails-guarded create_enum; multi-schema dump qualifies enum columns; 4 enum_test rows + base columns_hash row | decisions/D2739.md |
| D2740 | XH | #[column(stored(..Parent, keys))]; store per-subclass row | decisions/D2740.md |
| D2742 | XH | compile-fail probe: execute(nil) | decisions/D2742.md |
| D2743 | XH | schema_cache encode_with sorts members row | decisions/D2743.md |
| D2744 | XH | ConnectOptions schema_cache_path + lazily_load_schema_cache; Db::schema_cache_loaded/version; lazy load row | decisions/D2744.md |
| D2745 | XH | Hstore::from_text; 40 hstore_test rows | decisions/D2745.md |
| D3615 | XQ | `read_as`: an expression read into a partial row as a model attribute (Rails `select("1 AS x")`); core inspect_relation_with_virtual_field and reload_models has_one_with_reload ported | decisions/D3615.md |
| D3614 | XQ | habtm deprecated-association readers `<association>`, `<singular_association>_ids` ported (D131 reporting) | decisions/D3614.md |
| D3613 | XQ | withdrawn: XL landed the same Rails migrator lock id first (224c257b); XQ's duplicate removed on merge | decisions/D3613.md |
| D2312 | XD | Rails-shaped slot connection pool (lazy slots, LIFO/FIFO, group actions, leases, pinning, maintenance) replaces sqlx's pool; `loco_orm::connection_pool`; connection_pool_test 79 rows ported | decisions/D2312.md |
| D2405 | XE | `ActiveModel::RangeError` mapped to `Error::ValueOutOfRange`; unsigned_integer_test (3 rows) ported over `cast::unsigned_integer_serialize` | decisions/D2405.md |
| D2724 | XH | PG postgresql_adapter_test index rows (12) ported over Reflect::indexes | decisions/D2724.md |
| D2723 | XH | SchemaCache (dump_to/load, gzip, ignored tables, clear) built; 8 schema_cache_test rows ported | decisions/D2723.md |
| D3513 | XP | arel R03: 15 SQL-literal argument rows ported (raw_expr / raw::condition / from_raw / sql::select; From<RawCond> for Cond<()>), 2 `SET foo = bar` rows compile-fail | decisions/D3513.md |
| D3512 | XP | arel R03: sql_literal count/equality/any/all ported on raw_expr; 4 insert_manager SQL-literal values compile-fail | decisions/D3512.md |
| D3511 | XP | arel R03: to_sql BoundSqlLiteral 6 rows ported on raw::condition (new RawCond::bind_items for value / bound-literal lists) | decisions/D3511.md |
| D2722 | XH | PG enum_test dump rows (5) ported; dump writes Rails' custom-types comment | decisions/D2722.md |
| D2721 | XH | PG uuid_test column-default and dump rows (7) ported | decisions/D2721.md |
| D2720 | XH | PG serial_test schema-dump rows (6) ported over Db::dump_schema | decisions/D2720.md |
| D3510 | XP | R03 audit: finder having-on-select-alias ported (#[projection] #[select] fields selected AS the field name), unscope_with_unknown_column compile-fail; 4 rows left for a ruling | decisions/D3510.md |
| D3612 | XQ | dup_test `dup_timestamps_are_cleared`, `dup_record_not_persisted_after_rollback_transaction` ported; `dup_validity_is_independent` stays na(R09) | decisions/D3612.md |
| D3110 | XL | `Exception` mapping in oracle/mappings.toml: any loco_orm::Error (sqlite_rake create error row) | decisions/D3110.md |
| D3111 | XL | sprint: sqlite3 logged-statement rows (caller log name on raw statements, Rails introspection text), sqlite_rake create rows | decisions/D3111.md |
| D3112 | XL | sprint 2: insert_all composite-pk target error, where_values_hash IN lists, reverse_order!, six named_scoping rows ported; the rest of insert_all/relation/mutation/named_scoping/base rechecked | decisions/D3112.md |
| D3113 | XL | `#[db_enum(.., on(Model::column, ..))]` generates Rails' enum scopes, `not_` scopes, predicates and bang setters; 11 enum_test rows ported, 5 compile-fail probes | decisions/D3113.md |
| D3114 | XL | postgresql schema_test: `DumpOptions::schemas`, search-path index reads, parenthesised defaults; 17 rows ported on PG | decisions/D3114.md |
| D3115 | XL | relation_scoping_test: `Query::scoping_all_queries`, `Scoped::{reload, delete, apply, scoping_with}`, `Changes::within`; 10 rows ported, ambient rows stay na | decisions/D3115.md |
| D3116 | XL | sprint batch: `Query::values`/`is_empty_scope`/`scope_opt`, enum reserved names, `Unsaved::attributes`, `Reflect::sequence_name`, `Saved::dup`, `Collection::write` with `Deprecation`; many ports and probes (compile-checked only) | decisions/D3116.md |
| D3117 | XL | inverse_associations: `klass_of`, polymorphic `inverse_of`, `after_find_with`/`after_initialize_with`, five ports (compile-checked only) | decisions/D3117.md |
| D3628 | XL | postgresql_adapter/connection second opinion: 1 compile-fail, 3 ports, 2 kept na(R10) | decisions/D3628.md |
| D3633 | XL | group G2: 42 PG geometric/xml/unlogged/rename_table/timestamp rows ported with oracle checks | decisions/D3633.md |
| D3761 | XL | REMAINING XL rows: volatile/opaque values via check_held; invalidates_transaction_on_rollback_error ported | decisions/D3761.md |
| D3762 | XL | adapter_test invalidates_transaction_on_rollback_error is MySQL/Trilogy-only: na(R15), port removed | decisions/D3762.md |
| D3763 | XL | verify.sh uses cargo-nextest for plain test packages when installed (nextest_libtest.py converter, fallback cargo test); harness/corpus scratch cleanup | decisions/D3763.md |
| D3620 | XQ | dup_validity_is_independent ported; readonly dup probe, hstore L329 and cipher inspect given real observables | decisions/D3620.md |
| D3621 | XQ | transactions/base na(R09) rows with an observable ported (uuid lazily computed, return outside inner tx, commit raises); failed COMMIT now followed by a seen ROLLBACK | decisions/D3621.md |
| D3622 | XQ | autosave_association na(R09) rows with an observable: callbacks-once x3, rollback-any-changes x3, cyclic validations ported; circular autosave compile-fail | decisions/D3622.md |
| D3623 | XQ | remaining na(R09)/na(R17) rows of the XQ list rechecked: kept, with the Rust-forced / Ruby-only reason per group | decisions/D3623.md |
| D3690 | XQ | autosave rollback_destructions x3 ported (callback deletes its own row then fails) | decisions/D3690.md |
| D3625 | XQ | relations_test relation_with_private_kernel_method ported (fails on shape; sprint list) | decisions/D3625.md |
| D3626 | XQ | per-Db one-shot BEGIN/COMMIT/ROLLBACK fault hook; 4 transactions_test rows ported | decisions/D3626.md |
| D3627 | XQ | base dup_with_aggregate ported; remaining XQ R09 rows listed as Ruby-only | decisions/D3627.md |
| D3630 | XA | primary_class_test: Registry primary class; test_databases/hot_compat re-triaged (overrules D2134) | decisions/D3630.md |
| D3631 | XA | leftover small files: Ruby-only rows na(R09) with reasons; money/infinity/hstore/collation/quoting ports and 3 probes | decisions/D3631.md |
| D3632 | XA | last feature rows: encryption concurrency ported, msgpack text column compile-fail, statement_closed + test_case leak check na(R09) | decisions/D3632.md |
| D3611 | XQ | `TableBuilder::table_name`; change_table table_name_set + inverse reciprocal-name load ported; 4 loaded-relation rows compile-fail (E0382); 2 -> R02, 2 -> R03; 119 Ruby-protocol rows stay na(R09); migrator lock-id divergence flagged | decisions/D3611.md |
| D1999 | coordinator | oracle mapping: ActiveRecord::TypeConflictError = Error::Configuration (type registry) | decisions/D1999.md |
| D1998 | coordinator | layers/banned: `unprepared` may hold a task_local (Rails unprepared_statement scope), rank 4 | decisions/D1998.md |
| D3610 | XQ | `Unsaved::primary_key_values_present`, `Executor::transaction_isolation`; primary_keys 3, default_scoping 1, isolation 2, bytea via_to_sql 2 ported; 8 adapter/aggregation rows stay na(R09) | decisions/D3610.md |
| D2719 | XH | type_lookup_test *_types rows (10, SQLite) ported; reflect::sqlite_lookup_type built | decisions/D2719.md |
| D2718 | XH | adapter_test reflection rows (6, PG+SQLite) ported over Reflect | decisions/D2718.md |
| D2717 | XH | schema_cache_test lookup rows (11 PG+SQLite) ported; Db::columns_hash_cached built | decisions/D2717.md |
| D2716 | XH | PG primary_key / pk_and_sequence_for / serial_sequence / default_sequence_name: 12 rows ported, Reflect::serial_sequence + default_sequence_name built | decisions/D2716.md |
| D2715 | XH | `DbIndex::order`: index nulls ordering read from pg_index and dumped; two schema_test rows ported | decisions/D2715.md |
| D1997 | coordinator | oracle mapping: ExclusiveConnectionTimeoutError = Error::ExclusiveConnectionTimeout (pool exclusive actions) | decisions/D1997.md |
| D3609 | XQ | json pretty_print ported; base 3 compile-fail (mixed-type sort, runtime table_name); base 21, attribute_methods 25, json_shared 3 stay na(R09) (marshal, respond_to?, singleton overrides, dup, YAML) | decisions/D3609.md |
| D1996 | coordinator | layers: connection_pool (XD pool handle) ranks with driver (4) so exec may return it | decisions/D1996.md |
| D3608 | XQ | `Transaction::uuid` / `Executor::transaction_uuid` built, 2 rows ported; 3 transaction-state rows compile-fail (E0382); transactions 11, clone 2, serialized 2 stay na(R09) | decisions/D3608.md |
| D1995 | coordinator | oracle mapping: ActiveModel::MissingAttributeError = Error::MissingAttribute (persistence instantiate row) | decisions/D1995.md |
| D3509 | XP | R03 audit: associations/* 12 rows ported (+3 on coordinator rulings: nested eager_load back to the root aliased as Rails, Query::group_records) (raw::condition on association queries, typed joined columns, raw_expr selects); verified via the querying binary while associations OOMs | decisions/D3509.md |
| D3508 | XP | R03 audit: update_all ambiguous-column rows (2) ported (raw_expr set / raw::condition over a joined update) | decisions/D3508.md |
| D3507 | XP | R03 audit: scoping/null_relation/base/field_ordered/bind_parameter 7 rows ported (Scoped with raw::condition, where_values_hash, bind_list, in_order_of on a joined column) | decisions/D3507.md |
| D3607 | XQ | adapter and AES cipher inspect-secrets ported (`Cipher: Debug`); finder dynamic-hash 2 to na(R02); dirty 7, named_scoping 8, cache_key 5, mutation 15, quoting 4, finder 3 stay na(R09) | decisions/D3607.md |
| D3506 | XP | R03 audit: where/select/persistence 5 rows ported; a blank raw condition adds nothing (Rails where("")) | decisions/D3506.md |
| D3606 | XQ | batch enumerators 4 ported (`InBatches` lazy, `first_n`, `each_record`); enum frozen mapping compile-fail; 9 enum `respond_to?`/override rows, 6 calculations block/stub rows, 1 batches row stay na(R09) | decisions/D3606.md |
| D3505 | XP | R03 audit: associations/eager_test 3 rows ported (raw::condition beside eager_load / with) | decisions/D3505.md |
| D3504 | XP | R03 audit: calculations_test 5 rows ported (typed group, per-dialect long column model, raw_expr pluck/pick, count_values of a raw select); COUNT of a raw fragment renders bare as Arel does | decisions/D3504.md |
| D3605 | XQ | gps value equality 2 and dup-of-readonly 1 ported; 9 Ruby `freeze`/`frozen?` rows (clone, transactions, quoting, serialized, attribute_methods) stay na(R09): mutability is the binding's or the type's in Rust | decisions/D3605.md |
| D3604 | XQ | record equality/hashing: `Unsaved` is `Eq + Hash` (Rails `==`/`eql?`/`hash`), `ByKey<M>` for stored records, `PartialRow::new_record` (Rails `Model.new` from an unfinished shape); 6 core/base rows ported | decisions/D3604.md |
| D3603 | XQ | `attribute_for_inspect` of coded (decoded value via `Codec::inspect`, `SqlType::INSPECT`), YAML codec `Yaml<T>`, `#[transient]` attributes in inspect, `Unsaved::attribute_inspect`; 8 rows ported | decisions/D3603.md |
| D2714 | XH | three PG index-opclass dump rows ported; nulls order not in the dump (gap) | decisions/D2714.md |
| D3503 | XP | R03 audit: finder_test 10 rows ported (raw where/find_by/having with binds as raw::condition, find_by! as take_required); RawCond keeps extra positional values so too many binds is an error | decisions/D3503.md |
| D1994 | coord | mappings: NoDatabaseError = Error::NoDatabase, DatabaseConnectionError = Error::ConnectionLost (XJ D2922) | decisions/D1994.md |
| D1993 | coord | layers.py: `zone` module ranked 6 and allowed one `task_local!` (Time.use_zone scope, as locale) for XK D3024 | decisions/D1993.md |
| D2713 | XH | eleven PG schema_test rows ported; `current_schema`, `schema_exists`, qualified and quoted names in `table_exists` / `primary_key` | decisions/D2713.md |
| D3502 | XP | R03 audit: relations_test batch 1, 7 rows ported (from_query for select("*").from(rel), raw::condition where incidental, typed distinct/count); Grouped::exists / is_empty built | decisions/D3502.md |
| D1992 | coord | mappings: ActiveRecord::AdapterNotSpecified = Error::Configuration (XB resolver row) | decisions/D1992.md |
| D3501 | XP | R03 audit: sanitize_test 16 rows ported; RawCond::sanitized follows sanitize_sql_array, RawCond::bound the bind helpers (Rails arity/missing messages), bind_sql for relation values | decisions/D3501.md |
| D1991 | coord | mappings: ActiveRecord::PreparedStatementInvalid = Error::Configuration (XP sanitize bind-arity rows) | decisions/D1991.md |
| D3602 | XQ | `Relation#inspect` / `#pretty_print` (`Query::inspect`, `Query::pretty_print`, `inspect::relation`, sti_enum dispatch); 9 relations_test rows ported | decisions/D3602.md |
| D3601 | XQ | Rails inspect completed: `attributes_for_inspect`, `pretty_print`, `Model::inspect_class`, `Partial::inspect`, `#[model(inspect)]` + `Inspect` overrides; 13 core_test rows ported, 2 compile-fail, singleton stays R09 | decisions/D3601.md |
| D2712 | XH | `Session` / `SelectorContext` / `Resolver` for the database selector, `Error::ConnectionNotDefined` with Rails' attributes; seven more selector rows ported | decisions/D2712.md |
| D3500 | XP | the last 20 deferred(fixtures) rows ported; fixtures gain table_rows, has_many :through inline lists, bulk insert by default, insert_fixtures_set, read_fixture_files, YAML fallback, Rails' FK-violation error | decisions/D3500.md |
| D1969 | coord | layers.py: `multiparameter` module ranked 6 (XC, D2214) | decisions/D1969.md |
| D1968 | coord | mappings: ActiveRecord::MultiparameterAssignmentErrors = Error::MultiparameterAssignment (XC multiparameter rows) | decisions/D1968.md |
| D1967 | coord | layers.py: `inspect` module ranked 6 (recorded after XM changed it in a merge commit) | decisions/D1967.md |
| D2711 | XH | five database_selector resolver rows ported through `DatabaseSelector` + `Registry`; D2708's ConnectionNotDefined lines checked | decisions/D2711.md |
| D3301 | XN | `array-cast` equivalence reason (column CAST before @>, <@, && unwrapped; with bind-vs-literal); 3 arel array rows | decisions/D3301.md |
| D2710 | XH | two sharding rows (`connected_to` with neither role nor shard, `connects_to` with database and shards) are compile-fail probes (E0061) | decisions/D2710.md |
| D2709 | XH | the five connection_swapping_nested rows ported through the typed Registry (names read back from the routed role and shard) | decisions/D2709.md |
| D1966 | coord | mappings: ActiveRecord::ConnectionNotDefined = Error::Configuration (XH sharding rows) | decisions/D1966.md |
| D2311 | XD | Codec::NULL_FOR_DEFAULT: NULL for the coder default is the serialize rule only; plain attribute types opt out (rr update_all type casting) | decisions/D2311.md |
| D2708 | XH | `Cx::with_second` (arunit2); five sharding rows ported through the typed Registry | decisions/D2708.md |
| D2707 | XH | R07 narrowed: pool and reaper rows deferred to XO, 38 typed-multidb rows deferred for a port, 39 ambient rows stay na | decisions/D2707.md |
| D2706 | XH | test_fixtures_test.rb (14 rows) stays na(R14): the Minitest TestFixtures mixin's class settings | decisions/D2706.md |
| D2705 | XH | the 12 query_assertions rows ported (`oracle::check_failed`, label `failed`) | decisions/D2705.md |
| D2704 | XH | three PG SQLWarning rows ported (after D1956); the 20 dbconsole rows stay na(R14) with this decision | decisions/D2704.md |
| D2310 | XD | compile-fail goal: all 336 rows have a probe that ran green; stale p4_required_set_twice removed (D1916), ab_numericality_text re-blessed, 3 pg-range rows tagged | decisions/D2310.md |
| D2703 | XH | PG `db_warnings_action` rows ported (6 of postgresql_adapter_test); 3 more wait for a `SQLWarning` mapping in the protected mappings.toml | decisions/D2703.md |
| D2309 | XD | verify 127 red slice: arel equivalence entries follow D2303/D1943, guide examples, migration ports follow D1934/D2201/D2202, whole decimals exact on SQLite (D1883 regression) | decisions/D2309.md |
| D3201 | XM | adapter truncate / truncate_tables / reset_pk_sequence / disable_referential_integrity rows ported against traces (5 rows) | decisions/D3201.md |
| D3202 | XM | inherited_test filter_attributes rows ported (2 rows); gaps_be stubs removed | decisions/D3202.md |
| D1958 | coord | array_text ranks with pg_value in layers.py | decisions/D1958.md |
| D1957 | coord | Minitest::Assertion maps to a failed query_assertions check (label failed) | decisions/D1957.md |
| D1956 | coord | ActiveRecord::SQLWarning maps to Error::Warning | decisions/D1956.md |
| D1955 | coord | map PG driver error classes (unique, not-null, FK, truncation, out of range) | decisions/D1955.md |
| D1954 | coord | StandardError also maps to Error::TransactionIsolation (SQLite read_uncommitted) | decisions/D1954.md |
| D1953 | coord | query_assertions ranks with the API layer in layers.py | decisions/D1953.md |
| D1952 | coord | XC's 5 adapter_test.rb ports set to port; SQLite3::ConstraintException maps to the constraint variants | decisions/D1952.md |
| D1951 | coord | StandardError maps to Error::Database or Error::NotFound; every unit may record the Rails files in its own scope (extends D1948) | decisions/D1951.md |
| D1950 | coord | set XC's 23 sqlite3_adapter_test.rb ports to port (sqlite); id_value becomes generic for the 24th | decisions/D1950.md |
| D1949 | coord | map Rails encryption errors (Decryption, Encryption, EncryptedContentIntegrity, Configuration) in mappings.toml for XB's encryption ports | decisions/D1949.md |
| D2702 | XH | item 205 split with XF; `loco_orm::query_assertions` (assert_queries_count / no_queries / queries_match, `Db::subscribed`), R13 rows stay na until the file is recorded (D960); audit of R05/R06/R01/R08/R18/R19 | decisions/D2702.md |
| D2701 | XH | corpus app `jsonx2` (queue 158): `as_json` keys in `only` / column / `include` order as Rails; 7 steps, 0 diffs SQLite and PG (X01 registered: struct order is a Loco model's column order) | decisions/D2701.md |
| D3203 | XM | PG connection session variables, advisory lock, oid, quote_rational rows ported against traces (10 rows) | decisions/D3203.md |
| D3204 | XM | referential_integrity_test rows ported (5): non-superuser role for the failing DISABLE TRIGGER; the warning is Rails' text via tracing (Rails wins: warns on any FK violation in the block, names the cause) | decisions/D3204.md |
| D3205 | XM | bit_string_test + quote_bit_string ported (6); typed BitString: text that is not bits cannot be sent, the invalid-text rows use the raw escape hatch | decisions/D3205.md |
| D3206 | XM | domain, ltree and full_text (tsvector) rows ported (7) | decisions/D3206.md |
| D3207 | XM | deferred_constraints_test rows ported (4) on the Rails schema's own foreign keys | decisions/D3207.md |
| D3208 | XM | invertible_migration expression index, check constraint and foreign key rows ported (3) | decisions/D3208.md |
| D3209 | XM | schema_test pk-sequence rows ported (2) | decisions/D3209.md |
| D3210 | XM | prepared_statements_disabled row ported (1) | decisions/D3210.md |
| D3211 | XM | multiple_db_test rows ported (5): one test database serves Rails' two; fixtures inserted | decisions/D3211.md |
| D3212 | XM | composite_test rows ported (4); a composite column read warns `unknown OID ..` as Rails; optimizer_hints (5) cannot be traced without pg_hint_plan | decisions/D3212.md |
| D3213 | XM | Rails-shaped `inspect` / `full_inspect` / `attribute_inspect` (`loco_orm::inspect`); 4 core_test rows out of na(R09) | decisions/D3213.md |
| D3300 | XN | fixtures + pool-config audit: machinery already built; 160 rows wait only for Rails traces (5 test files not in oracle/inscope.tsv; XK to record) | decisions/D3300.md |
| D2700 | XH | corpus app `errorsapi` (queue 96): `value:` in details for inclusion/exclusion/format/numericality, `%{value}` for every kind, rule messages interpolated, delete keeps values aligned; 7 steps, 0 diffs SQLite and PG | decisions/D2700.md |
| D2304 | XD | corpus app `inheritance2` (namespaced STI names stored in full, inheritance_column = nil, becomes!, type counts): 6 steps, 0 diffs SQLite and PG | decisions/D2304.md |
| D2303 | XD | w2a_persistence::locking red (queue 126): test premise stale after D1885 (unchanged updated_at stays out of the SET, as Rails); test moves the clock | decisions/D2303.md |
| D2305 | XD | LEFT/RIGHT/FULL OUTER JOIN written as Rails (queue 71); snapshots re-blessed; explain normalisation dropped | decisions/D2305.md |
| D2308 | XD | corpus app `pluckx` (pluck/pick/ids: typecast, SQL fragments, join, distinct, association): 8 steps, 0 diffs SQLite and PG | decisions/D2308.md |
| D2307 | XD | queue 140: cr_features postgres stack overflow fixed by boxing the graph save future (`write/graph.rs`), no RUST_MIN_STACK | decisions/D2307.md |
| D2305 | XD | so_features stack overflow (queue 135): cascade delete boxes delete_in / the recursive child delete; connect-time PoolTimeout carries timeout and waited | decisions/D2305.md |
| D2306 | XD | corpus app `inheritance2` (namespaced STI names stored in full, inheritance_column = nil, becomes!, type counts): 6 steps, 0 diffs SQLite and PG | decisions/D2306.md |
| D2304 | XD | w2a_persistence::locking red (queue 126): test premise stale after D1885 (unchanged updated_at stays out of the SET, as Rails); test moves the clock | decisions/D2304.md |
| D2303 | XD | LEFT/RIGHT/FULL OUTER JOIN written as Rails (queue 71); snapshots re-blessed; explain normalisation dropped | decisions/D2303.md |
| D2302 | XD | guide claims audit (queue 21): 11 comparing sentences checked against Rails; one stale (`take` exists), none contradict Rails | decisions/D2302.md |
| D2301 | XD | corpus app `upsertx` (insert_all skip, upsert_all default/update_only/by other index/returning/expression): 7 steps, 0 diffs SQLite and PG | decisions/D2301.md |
| D2300 | XD | corpus app `timestampsx` (created_on/updated_on, several updated columns, touch: false, update_columns, insert_all/upsert_all stamping): 7 steps, 0 diffs SQLite and PG; finding: Rails bulk writes stamp with the DB clock | decisions/D2300.md |
| D1948 | Second recorder (XJ) for its own PG value-type files; checksum regenerated, never hand-merged | coordinator |
| D1947 | selectx: partial select with loads is a compile error; distinct+order on PG fails as in Rails | coordinator |
| D1946 | Create through a skipping around stays a halt: no M before INSERT (Rust-forced) | coordinator |
| D1945 | Recording Rails traces unparked (owner); XK is the single recorder; pool grows to XA-XN | coordinator |
| D3000 | XK | Adapter traces recorded (18 files, 173 oracle-trace rows have traces; sqlite+pg); status flip waits for an `adapters` area | decisions/D3000.md |
| D3001 | XK | adapters, fixtures, encryption added to IN_SCOPE (+2195 rows; KPI 2 sqlite 97.9% -> 96.1% until ports land) | decisions/D3001.md |
| D3002 | XK | Fixture and connection-pool traces recorded on SQLite (5 files, 379 tests) for XN | decisions/D3002.md |
| D3003 | XK | Encryption traces recorded (29 files, SQLite+PG) for XM | decisions/D3003.md |
| D3004 | XK | tests/adapters binary; sqlite3 quoting 6 rows ported against traces | decisions/D3004.md |
| D3005 | XK | adapters/postgresql/quoting_test: 10 rows ported against the PG trace | decisions/D3005.md |
| D3006 | XK | adapters/postgresql/numbers_test: 4 rows ported against the PG trace | decisions/D3006.md |
| D3007 | XK | database_statements_test: 3 rows ported against both traces | decisions/D3007.md |
| D3008 | XK | Remaining adapter-area traces recorded (40 sqlite + 64 pg files, 795 checksummed) for XG/XM/XE | decisions/D3008.md |
| D3009 | XK | adapters/postgresql/uuid_test: 12 rows ported against the PG trace | decisions/D3009.md |
| D3010 | XK | query_assertions_test and test_fixtures_test traces recorded (sqlite+pg) | decisions/D3010.md |
| D3011 | XK | pg uuid_test: last 5 rows (uuid-keyed models) + oracle::check_passes for volatile asserts | decisions/D3011.md |
| D3012 | XK | rake traces (pg, sqlite), postgresql_adapter_test re-recorded so L177 passes in Rails | decisions/D3012.md |
| D3013 | XK | PG range/network/citext/money/interval/infinity/date and test_case_test traces recorded | decisions/D3013.md |
| D3014 | XK | adapters/postgresql/timestamp_test: 5 infinity/BC rows ported against the PG trace | decisions/D3014.md |
| D3015 | XK | adapters/postgresql/enum_test: 6 rows ported against the PG trace | decisions/D3015.md |
| D3016 | XK | R17 audit pass 1: 7 probe-backed rows -> compile-fail; buildable classes listed | decisions/D3016.md |
| D3017 | XK | transactions_test: 9 R17 rows ported (state after rollback observed on the database) | decisions/D3017.md |
| D3018 | XK | enum_test: 3 R17 rows ported (validate:, id value), 11 kept R17 with a Rust-forced decision | decisions/D3018.md |
| D3019 | XK | oracle/bin/record_isolated.sh: isolated re-record; adapter_test PG L164 now 2 | decisions/D3019.md |
| D3020 | XK | reflection_test: 16 R17 rows kept with a Rust-forced decision (string class names, lookup by string) | decisions/D3020.md |
| D3021 | XK | Bulk-write statement names (Insert/Bulk Insert/Upsert/Bulk Upsert) built; 5 insert_all R17 rows ported | decisions/D3021.md |
| D3022 | XK | strict_loading_test: 4 R17 rows compile-fail with probes, 24 to na(R01) | decisions/D3022.md |
| D3023 | XK | base_test: 4 record-is-a-value R17 rows ported (draft / saved_change_to id) | decisions/D3023.md |
| D3024 | XK | Time zones reopened (SPEC 12.20): loco_orm::zone, Time.zone via with_zone, zone-aware attribute types; 8 attribute_methods rows ported | decisions/D3024.md |
| D3025 | XK | traces/sqlite-rev: Rails recorded with reverse_unordered_selects for the 5 scan-order rows; oracle picks it in the reverse run | decisions/D3025.md |
| D3026 | XK | base_test default_timezone rows (5) ported with Cx::in_zone; see D3024 batch 3 | decisions/D3024.md |
| D3027 | XK | date_time_precision zone rows (3) and date_time assign_in_local_timezone ported; TimeWithZone precision/zone() | decisions/D3024.md |
| D3028 | XK | sqlite-rev: 3 more scan-order rows (typecasting_where_with_array, finding_with_subquery x2) | decisions/D3028.md |
| D3029 | XK | adapters bind_parameter_test: 10 R17 rows + SQLite string row ported | decisions/D3029.md |
| D3030 | XK | fixtures_test uses_writing_connection_for_fixtures re-recorded (fixture_database link): passes in Rails with L1698 | decisions/D3030.md |
| D1944 | A non-yielding around callback is not a halt; Rails behaviour to be built (queue 182) | coordinator |
| D1918 | XH | corpus app uniqueness: scope/case/conditions/on/allow_nil, errors.details value:, race; 0 diffs | decisions/D1918.md |
| D1914 | XH | corpus app finders: RecordNotFound/SoleRecordExceeded messages with conditions, find_many uniq, first_required/last_required/take_required; 0 diffs | decisions/D1914.md |
| D1912 | XH | corpus app txcallbacks: commit/rollback callbacks across nested transactions, savepoints, double saves, destroy, raising after_commit; 0 diffs | decisions/D1912.md |
| D1911 | XH | corpus app bulkwrites: update_all/delete_all with joins/limit/order, counters, touch_all, counts; B01-B07 0 diffs, B08 update_all stamps updated_at (Rails does not), pending ruling | decisions/D1911.md |
| D1908 | XH | corpus app largedata: big text/blobs, NULs, unicode; PG 0 diffs, SQLite 2 (D06, D08: Loco sets case_sensitive_like, Rails LIKE is ASCII-ci on SQLite) | decisions/D1908.md |
| D1903 | XH | corpus app stiassoc: STI associations, polymorphic to an STI base, through an STI model; has_many as= on a subtype reads the base class name | decisions/D1903.md |
| D1898 | XH | corpus app readonlyx: Error::ReadOnly carries the SQL (Rails message), StrictLoading names the target, Readonly<T> reads relations | decisions/D1898.md |
| D1889 | XH | corpus app sqllog: log-line bind rendering as Rails (dates, decimals, booleans, arrays), type_casted_binds, find keeps its label; verbose_query_logs and statement_name not built | decisions/D1889.md |
| D1884 | XH | corpus app collections: collection API statement counts, through delete/destroy, replace/reset, extensions; 0 diffs | decisions/D1884.md |
| D1857 | XH | corpus app json: as_json/to_json/serializable_hash; Json<T> Serialize, Rails time/decimal formats, nil include omitted | decisions/D1857.md |
| D1840 | XH | guide quality: querying.md deduplicated and renumbered (47 reused numbers, 19 empty sections, 3 unclosed fences); tool coord/kit/guide_tidy.py | decisions/D1840.md |
| D1933 | XD | corpus app `readsx` (computed columns, qualified pluck over joins, pick, ids on joins, distinct pluck, inline async, select + count): 7 steps, 0 diffs SQLite and PG | decisions/D1933.md |
| D1922 | XD | corpus app `groupcalc` (multi-column group, having, count distinct, sums over duplicating joins, order by aggregate, through calculations, pluck with group): 8 steps, 0 diffs SQLite and PG | decisions/D1922.md |
| D1887 | XD | corpus app `pool` (stat, with_connection, checkout timeout, tasks over the pool, disconnect!, verify! after pg_terminate_backend): 7 steps, 0 diffs SQLite and PG; PoolTimeout carries Rails' message, flush_idle synchronous, Connection::verify | decisions/D1887.md |
| D1881 | XD | corpus app `pgtypes` (enum evolution, arrays, ranges + exclusion, interval, money, inet/cidr): 9 steps, 0 diffs SQLite and PG; built Array::all, ArrayFuncs | decisions/D1881.md |
| D1877 | XD | corpus app `uuid` (uuid keys, first/last, fks, insert_all, errors): 7 steps, 0 diffs on SQLite and PG | decisions/D1877.md |
| D1835 | XD | Rails-parity audit: change_table refuses if_exists/if_not_exists, update_all is a bare UPDATE, references add no FK by default, SQLite remove_column keeps narrowed indexes; open: SQLite LIKE case, JSON time format | decisions/D1835.md |
| D1426 | ST | mutation pass over render/ddl.rs and render/sql.rs: golden DDL transcript + sink unit tests | decisions/D1426.md |
| D1419 | ST | pg-bit-string quote row + bad-prepare row pinned (st_pg_bit_prepare) | decisions/D1419.md |
| D1418 | ST | truncate(table), truncate_tables, truncate_model on DatabaseTasks | decisions/D1418.md |
| D1417 | ST | SELECT DISTINCT + ORDER BY outside select list: PG adds alias_N columns (columns_for_distinct) | decisions/D1417.md |
| D1416 | ST | Deferred-backlog audit: deferred-audit.md | decisions/D1416.md |
| D1415 | ST | pg-geometric bucket is 1 row (hash assignment); typed form is Point's field literal, test only | decisions/D1415.md |
| D1414 | ST | Structure dump/load: schema_search_path/dump_schemas and per-driver flag maps; the rest was already built (D1003, D890) | decisions/D1414.md |
| D1413 | ST | Typed role/shard registry: Registry, Scope (nested/per-base role, shard, prevent_writes), Routed; reading implies preventing_writes; no second pool layer | decisions/D1413.md |
| D1412 | ST | PG stress tests (N+1 count, EXPLAIN, deadlock retry, counters, unique race, lock_version, write skew, cancelled tx); 11 green, no library bug | decisions/D1412.md |
| D1411 | ST | corpus app `newsdesk` (newsroom name taken): multi-schema, collation, generated cols, deadlock/statement_timeout, error classes; 10 steps 0 diffs sqlite+pg | decisions/D1411.md |
| D1410 | ST | pg-schema-qualified: model/query table names keep pre-quoted parts whole (`render::expr::table_ref` uses `split_table_name`); qualified habtm + non-ASCII table test; rows stay deferred | decisions/D1410.md |
| D1408 | ST | Database tasks: typed `CreateDatabase` + `Db::create_database_with`, `DatabaseTasks::create_reported`/`drop_reported` (`TaskMessage`), `DbConfig::root`/`sqlite_path`, forced PG purge; the 36 deferred(database-tasks) rows have no trace, each mapped to a behaviour test | decisions/D1408.md |
| D1071 | QR | schema_dump_oid_type: dump keeps typed `t.oid(..)` (no Rails DSL, Rails writes ALTER ADD COLUMN); port accepts both spellings | decisions/D1071.md |
| D1070 | QR | conformance fixes: arel extract compares the Postgres text (SQLite runs strftime, D956); finder_st L64 checked once; ui stderr re-blessed (diagnostic drift only) | decisions/D1070.md |
| D1069 | QR | be_fault_telemetry PG tests serialised by a binary-wide lock (shared kt_* tables); render::ddl, crypto_messages, d970 green on the merged tree | decisions/D1069.md |
| D1068 | QR | PG failures: primary keys read once per schema; `extension_enabled` bare-name match and the dump `.collation(..)` restored after merges; shared-DB tests (rename, x1, rq CTE delete, pool age, rr stack) made order-independent | decisions/D1068.md |
| D1065 | QR | workspace `clippy -D warnings` clean: type aliases, `Hop::source_*`, dead code, unknown-lint removal; no blanket allows | decisions/D1065.md |
| D1407 | ST | Migration data steps: `Schema::run(|db| ..)` and `run_with_down(up, down)` run a typed Rust closure on the migration's connection inside its transaction; `run` alone is Irreversible on rollback (refused before any statement) | decisions/D1407.md |
| D1406 | ST | Derived check and foreign key names follow rename_table / rename_column (new resolve-only DdlOp::RenameConstraint; SQLite rebuilds) | decisions/D1406.md |
| D1405 | ST | PostgreSQL change_column drops the old default before the type change (rollback of int<->string with a default failed) | decisions/D1405.md |
| D1404 | ST | KPI 14 schema-migration rounds: random create/drop/rename/add/remove/change/index/FK/check steps with data and rollback after each, SQLite vs PG; 5 seeds x 1500, 0 mismatches after 2 root fixes | decisions/D1404.md |
| D1403 | ST | KPI 14 bulk-write rounds: update/delete/insert/upsert/counters/touch over joins and subqueries; 5 seeds x 1500, 0 mismatches | decisions/D1403.md |
| D1402 | ST | KPI 14 relation-chain rounds: subqueries, includes, distinct+count, pluck/pick; 3 seeds x 1500, 0 mismatches | decisions/D1402.md |
| D1401 | ST | KPI 10 stability: extension cleanup in PG tests, 3x3 runs 0 flaky, 3 deterministic failures fixed | decisions/D1401.md |
| D1400 | ST | KPI 14 random-query rounds: 3 seeds x 1500 trees, 0 mismatches | decisions/D1400.md |
| D1013 | ST | ltree type and column collation in the schema dump | decisions/D1013.md |
| D1012 | ST | i18n generated-message validation rows na(R14) | decisions/D1012.md |
| D1062 | QR | advisory locks (`Connection::advisory_lock`); row-named ports of session-variable and deferred-constraint rows over D889 | decisions/D1062.md |
| D1063 | QR | qr_virtual_column models use `id: i64` to match `t.id()`; qr_pg_interval moved to `Vec<PgInterval>` after the base merge | decisions/D1063.md |
| D1064 | QR | typed advisory lock: `pg::try_advisory_lock` / `advisory_unlock` over `Func::Pg`; Connection methods use `select`; D1062 raw-SQL gap closed | decisions/D1064.md |
| D1061 | QR | pg-interval rows (6), incl. `IntervalText` string read | decisions/D1061.md |
| D1060 | QR | typed composite `create_type` / `drop_type` | decisions/D1060.md |
| D1059 | QR | generated-columns rows (delta over D951) | decisions/D1059.md |
| D1058 | QR | change-table (18 PG rows) | decisions/D1058.md |
| D1057 | QR | pg-composite rows (4) | decisions/D1057.md |
| D1056 | QR | xml type and rename_table objects (small-bucket sweep, pair 3) | decisions/D1056.md |
| D1055 | QR | unlogged tables and multi-database (small-bucket sweep, pair 2) | decisions/D1055.md |
| D1054 | QR | optimizer-hints and disable-referential-integrity buckets built; rows ported, manifest unchanged (no traces) | decisions/D1054.md |
| D1053 | QR | raw fragment with binds as a typed condition (SPEC §4.12, D205) | decisions/D1053.md |
| D1052 | QR | merge-a-hash and condition-input rows (D93 design pick) | decisions/D1052.md |
| D1051 | QR | `Query::where_values_hash` (EA's R03 leftovers) | decisions/D1051.md |
| D1050 | QR | deferred(pool-config) bucket: 57 rows ported | decisions/D1050.md |
| D1011 | ST | has_many dynamic-find order and Kernel-name scope rows ported with typed API | decisions/D1011.md |
| D1010 | ST | Filtered binds in the SQL log; 3 bind_parameter log-line rows ported | decisions/D1010.md |
| D1009 | ST | join_model has_many_array_methods_called_by_method_missing ported (explicit load + Vec methods) | decisions/D1009.md |
| D1008 | ST | Coordinator ruling: Ruby-dispatch-only na(R02) rows (attribute_methods declared/method_missing, migration method_missing, relation_scoping forwarding) stay n/a | decisions/D1008.md |
| D1007 | ST | Typed ports of 10 traced na(R02) dynamic-finder / respond_to rows (finder_st.rs); Ruby-dispatch-only rows proposed n/a | decisions/D1007.md |
| D1006 | ST | Coordinator rulings: JDBC/http URL rows na(R14), Ruby-only hash_config rows na(R09), active_schema SQL-string rows na(R03) | decisions/D1006.md |
| D1005 | ST | Database tasks: create/drop options, `database_exists`, charset/collation behaviour-tested on both dialects | decisions/D1005.md |
| D1004 | ST | SQLite config: parent dirs created on connect, `ConnectOptions::read_only` (SQLite only), `Db::database_exists` | decisions/D1004.md |
| D1003 | ST | `structure::{dump,load,purge}` via pg_dump/psql and sqlite_master, `charset()`/`collation()` | decisions/D1003.md |
| D1002 | ST | `PoolSettings`: typed pool keys with Rails defaults and per-key nil/false/0/-1 meanings, applied to `ConnectOptions`; `keepalive` maps to `test_before_acquire` (no timer in the driver) | decisions/D1002.md |
| D1001 | ST | `DatabaseUrl` / `DatabaseConfigs`: typed connection URL parse, merge and per-environment resolve; the URL is passed as a value, never read from the environment | decisions/D1001.md |
| D1000 | ST | `preventing_writes()` guard: Rails `while_preventing_writes` as a value (`PreventWrites` executor wrapper), writes are `Error::ReadOnly`; no thread-local state | decisions/D1000.md |
| D1 | The ORM is three new workspace crates, not a module of `loco-rs`. | Verify cycles stay cheap: measured cold test build plus lib tests of `loco-rs` is 325 s and cold clippy 105 s (`S/baseline/REPORT.md`). It also prevents the coupling that made Laravel-Rust's database crate inextricable (`E/laravel/REPORT.md` §5). |
| D2 | No Sea-ORM coexistence. `loco-rs` is untouched until wave W6, then switches in one wave. | Backwards compatibility is not required. |
| D3 | Expected values come from the real Rails suite, run under a recording plugin, and Rust tests look them up by key. Agents never write an expected value. | This is the trust core (§5). |
| D4 | Rails oracle is pinned to tag `v8.1.4.1`, matching the gem already run in the evaluation (`E/activerecord/Gemfile`). The denominators 754 and 6,505 were counted on the 8.2.0.alpha clone (`E/activerecord/REPORT.md:3`), so they are recounted and frozen in Phase 0. | A released version is a better oracle than an alpha. Tag fetch is **unverified**; the fallback is the `X/rails` clone. |
| D5 | Running Rails' own tests is a declared exception to "don't execute clone code". | It is official Rails source at a release tag, the same code as the installed gem. Only `ruby -Itest` on test files is run; never `bin/`, Rake tasks or install scripts. |
| D6 | Migrations tests (1,077 on the alpha clone, `E/activerecord/REPORT.md` §10) move into scope. | Loco now owns migrations. |
| D7 | MySQL is supported by the ORM crate. SQL rendering conformance for MySQL is mandatory locally, since it needs no server. Live MySQL runs only at gates: via Docker if the Phase-0 probe works, else a GitHub Actions job, else reported "not measured". | MySQL is not installed, and Loco itself supports only Postgres and SQLite today (`L/src/db/mod.rs:8`). MySQL queue workers and starters are out of scope. |
| D8 | Toolchain is `1.98` for everything, the CI pin (`L/.github/workflows/loco-rs-ci.yml:22`). Nightly is used only for rustdoc JSON at gates. | One toolchain means one set of artifacts. |
| D9 | Create shapes cannot use default field values. | `struct S { a: i32 = 0 }` is rejected with E0658 on local rustc 1.97.0 (tested during planning). The spike picks between a type-state builder and a macro. |
| D10 | Each wave is two cycles: implementation plus pilot ports first, mass porting second, against the compiled API index. | Blind mass porting against an uncompiled contract would replicate one misunderstanding thousands of times. |
| D11 | Maturity is a workstream (M) with its own gate G-M, running from Phase 0 to the end. It replaces wave W7. | Owner requirement: maturity is exposure to the space of workloads, data and failures, and that space can be enumerated and played. |
| D12 | The maturity space is one file, and coverage is recorded by execution, not by annotation. | A test claiming a cell is a claim; a trace line emitted while it ran is a measurement. |
| D13 | No in-memory reference evaluator is built for random queries. The oracles are ActiveRecord, cross-dialect agreement, and metamorphic identities. | A second query engine would be a second source of bugs; the three chosen oracles are independent of Loco's code. |
| D14 | The error enum gains `Deadlock`, `SerializationFailure`, `LockTimeout`, `StatementTimeout`, `ConnectionLost`, `PoolTimeout`, and `Error::is_retryable()`. | Fault scenarios need typed outcomes. ActiveRecord has the same classes (`Deadlocked`, `SerializationFailure`, `LockWaitTimeout`, `StatementTimeout`, `ConnectionNotEstablished`, `ConnectionTimeoutError`). |
| D15 | KPI 16's hidden-bug estimate uses Chapman's estimator, (n_a+1)(n_b+1)/(m+1) − 1, not plain Lincoln–Petersen. | Lincoln–Petersen is undefined when two passes share no bugs (m=0), so a clean round could never count and the stop condition could never be met. Chapman is the standard bias-corrected form and is defined at m=0. |
| D16 | KPI 2's denominator is frozen at the Prism count of Rails 8.1.4.1: 6,806 in-scope rows (6,097 ActiveRecord + 709 Arel), replacing the plan's estimate of about 7,582. | The estimate came from grep over a different Rails clone. Prism parses the pinned tag and catches multi-line and heredoc-defined tests that grep misses. |
| D17 | Out-of-scope Rails files stay in the manifest as rows with `scope="out"`; KPI scripts exclude them. | Keeps the triage auditable: a row can never silently vanish from the denominator. |
| D18 | The schemas kpi.py reads (verify summary.json, round summary.json, mutants.json) are frozen as documented in kpi.py's docstring. Reverse-order perturbation uses ORM_REVERSE_UNORDERED_SELECTS. A protected-file change links to a decision when the file's basename appears in a new DECISIONS.md row. The cancellation bug family counts as cross-family (B). | Producers and the KPI reader must agree before either is built further. |
| D19 | Applicability has six exclusion reasons (adds `independent-layers` and `app-lacks-carrier`). The §5A.11 ">20% shrink" trigger is measured against the taxonomy v1 baseline (7,960 applicable 2-way cells), not the raw product. | 72% of the raw pair product is excluded by construction; the trigger must not fire on that. |
| D20 | A feature a dialect lacks is an applicable cell whose expected outcome is `Error::Unsupported`, not an exclusion. | Otherwise an unnecessary `Unsupported` is never measured. |
| D21 | Amends D14. `ConnectionLost` carries the phase at which the connection dropped (before send, in transaction, autocommit write, during commit), and `is_retryable()` depends on it; a lost commit reports outcome-unknown. The error enum also gains `ExclusionViolation`, `ReadOnly`, `PoolClosed`, `MigrationLocked`, `MigrationDirty`, `ValueOutOfRange`, `ValueTooLong` and `TransactionAborted` (Postgres 25P02). | Retryability is not a function of the variant alone; the fault matrix (faults.toml) has outcomes with no variant otherwise. |
| D22 | Oracle error mapping follows ActiveRecord's actual classes per adapter, recorded in oracle/mappings.toml (e.g. Postgres 57014 is QueryCanceled; SQLite BUSY maps to StatementTimeout in AR, Loco reports LockTimeout and the mapping records the difference). | D14 overstated the match with ActiveRecord. |
| D23 | Fault pass criterion "all or nothing" allows state `partial-reported` for MySQL DDL (non-transactional). MySQL statement timeouts apply to SELECT only; write and migration timeout rows are not injectable. Every query has a client-side deadline (default 5 s in fault runs) so a blackholed connection cannot hang. | Server semantics; "no hang" needs a deadline the plan never set. |
| D24 | Axis F (provisional until G1) includes change_column, null/default changes, check constraints, rename_table, foreign-key ops, callbacks and multiple databases. Every E and C value is hosted by at least one corpus app. Until hold-outs are released, KPI 12 reports coverage "of released cells". | Gaps between §1.4, §1.5 and W5; fault runs need invariants from a host app; 580 hold-out cells would otherwise block KPI 12. |
| D25 | Corpus specs share one §0 conventions block (output encoding, closed error codes, ordering and NULL placement, fixed NOW, per-step seed, barrier-based concurrency, type mapping). UUIDs are char(36) lowercase on MySQL; enums are strings with a CHECK constraint, never native enum types. Columns needing case-sensitive or emoji-exact comparison on MySQL get a binary collation, and the migration DSL must be able to express it. | Byte-identical JSON across two implementations needs one encoding; native enums and default MySQL collations differ by dialect. |
| D26 | invariants.sql convention: a `-- name:` marker per query; dialect replacements as `-- variant <dialect>:` followed by `--| ` lines; queries may take named bind parameters. Invariants with no SQL form are checked in harness code and listed in the SPEC. On SQLite, decimal invariants use a stated float tolerance. | One runner for all apps; SQLite has no exact decimal type. |
| D27 | tzdata is pinned to 2026e on both the Ruby and Rust sides. | DST cases (booking T1–T12) depend on the database version. |
| D28 | Trailing-space trimming of char(n) is an output-encoding rule of the corpus (§0.2), not ORM behaviour. Loco's char(n) read policy is decided in SPEC.md by F1 and checked against ActiveRecord. | Keeps the harness from fixing an ORM decision by accident. |
| D29 | Concurrency steps that SQLite cannot express (SKIP LOCKED, lock waits) are n/a on SQLite with reason `dialect-lacks-feature` only where no Unsupported error is the right outcome; otherwise D20 applies. Placeholder S ids in the specs are mapped to taxonomy.toml in the corpus review. | Aligns the specs with D20 and the taxonomy. |
| D30 | The two corpus batches used different convention blocks (§0 vs Appendix A) and invariants.sql formats (`-- name:`/`-- variant` vs `-- @id`/`-- @dialects`). One format wins: the shared conventions move to `loco-orm-corpus/apps/CONVENTIONS.md` and each SPEC references it; invariants.sql uses `-- @id`, `-- @dialects`, `-- @desc`, `-- @params`, one block per dialect variant. S/C/E ids in all specs are renamed to taxonomy.toml ids. The diff canonicalises whitespace, escapes and key order, and values must match exactly. Dialect-by-design differences on SQLite are compared within each dialect and logged as divergences. MySQL exact-match string keys use `utf8mb4_0900_bin` (NO PAD). | One runner, one diff, one vocabulary across 10 apps. |
| D31 | Owner decision: MySQL is dropped as a target. The ORM supports SQLite and Postgres. KPIs 1, 2 and 14 cover two databases; the maturity space, fault matrix and corpus lose their MySQL values. Existing MySQL traces are kept but unused. The public API never assumes a Postgres-only feature without a typed `Error::Unsupported` path on SQLite, so a MySQL driver can be added later without a redesign. | Loco ships only the SQLite and Postgres drivers today; MySQL caused a disproportionate share of special rules (collations, non-transactional DDL, SELECT-only timeouts, no RETURNING). |
| D32 | Oracle trace contract: Arel tests are recorded in one process (as upstream's rake task does) and split per file; railties is a recorder dependency; consumers skip `volatile_paths` and treat `flaky`/`unstable` tests as non-gating; the encodings `__binary` (base64), `__relation` (its SQL when not loaded) and `__opaque` are fixed parts of the trace format (oracle/README.md). Opaque assertions (186 SQLite, 196 Postgres) count as n/a with reason R-opaque unless a later encoding resolves them. | Makes the recordings a stable contract before thousands of ports depend on them. |
| D33 | F1's proposals P1–P20 are accepted as SPEC policy, provisional until the first build verifies them (SPEC §16 lists what is unverified). A proposal that fails at build is reopened, not patched silently. |
| D34 | (P1, P2) Time functions: `bucket(Unit::{Hour,Day,Month,Year}, ts)`, `days_between`, `seconds_between`, `date + days(n)`. Closes 5 corpus gaps and makes analytics.03 typed. |
| D35 | (P3) char(n): pad on bind, trim on read and in comparisons, on both dialects. Checked against AR traces in T1/PP; reopened if AR differs. |
| D36 | (P4) Error gains `MultipleRows` and `Configuration` (amends D14/D21). |
| D37 | (P5) Multi-statement writes (bulk insert, dependents, counter caches) need an `Atomic` executor, enforced at compile time through `Suits<..>`. |
| D38 | (P6) On SQLite, integer width and varchar length are enforced by generated CHECKs plus a client-side check, which returns ValueOutOfRange or ValueTooLong before the statement is sent. |
| D39 | (P7) SQLite decimals: bind canonical text with NUMERIC affinity; SQL aggregates are floats rounded to scale; no rounding on write on either dialect. |
| D40 | (P8) SQLite schema changes use a table rebuild, driven by replaying the recorded migration ops. |
| D41 | (P9) Long IN lists bind as one parameter (array on PG, json_each on SQLite); an empty list never reaches the database. |
| D42 | (P10) `insert_many().returning()` returns rows in input order. |
| D43 | (P11) Enums are native on Postgres and text + CHECK on SQLite. Amends D25 for Postgres only; the corpus convention stays text + CHECK (the corpus fixes the schema; Loco-generated migrations follow D43). |
| D44 | (P12) Transactions use the closure form; a retry re-runs the whole block; BoxFuture fallback if the Send bound fails (proof PE). |
| D45 | (P13) `Replica` is a distinct read-only executor type; no typed write compiles against it. |
| D46 | (P14) Injectable `Clock`; managed timestamps never use SQL `now()`. |
| D47 | (P15) No HABTM: a join model plus `through`. Polymorphism is a closed enum (`#[morph_to(A, B)]`). HABTM tests are triaged R17 citing D47. |
| D48 | (P16) Typed CTEs via `#[cte]` structs; window functions are typed. |
| D49 | (P17) LIKE helpers are case-sensitive on both dialects. Mechanism on SQLite is unverified: `PRAGMA case_sensitive_like` is deprecated upstream; if sqlx's bundled SQLite rejects it, render `GLOB` with escaped metacharacters instead. The behaviour is the decision, the mechanism is not. |
| D50 | (P18) JSON extractors are type-strict (`as_i64` of the string "42" is NULL). |
| D51 | (P19) `delete_all`/`update_all` with order_by + limit render as `key IN (subquery)`. |
| D52 | (P20) Adding a NOT NULL column without a default or an explicit backfill step is a `Configuration` error at migration build time. |
| D53 | SPEC.md frozen at the commit that records D33. Changes after this need a decision id (KPI 10). |
| D54 | SPEC fix (found by P1): `Primary: Executor` is declared (sealed; Db, Connection, Transaction, Savepoint, not Replica), and every `Suits` impl requires it. A typed write through a Replica is a compile error, as §7.1 intended; before this fix it compiled. |
| D55 | SPEC fix (found by P1): nullable create setters take `impl Assign<col>`, as update setters do, so `.body("b")`, `String`, `Some(..)` and `None` all work. `impl Into<Option<String>>` rejected `&str`. |
| D56 | Amends D49: the SQLite fallback for case-sensitive LIKE helpers is `instr`/`substr` (no escaping needed), not GLOB. SPEC §16.11 is the source. |
| D57 | (O3) A bare `numeric`/`decimal` column with no precision maps to `Decimal` with `#[column(decimal)]`, unconstrained (PG `numeric`, SQLite NUMERIC per D39). SPEC §2.4 gains this row at the next SPEC revision; until then the 5 schema fields stay commented out. |
| D58 | (O3) `oid` is out of scope (R15). `interval` is `deferred(interval)`: wanted, not in SPEC v1. |
| D59 | (O3) A Rails guide section for a feature Loco deliberately does not provide (readonly, HABTM, delegated types) maps to the Loco guide section that explains the alternative, not to an n/a. No new reason code. |
| D60 | Basis for na(R17) rows that are not HABTM: the divergence must be listed in SPEC §12 (a numbered row) or marked "not provided" in the SPEC §11 verb table. Such a row cites `decision = "D60"` plus a tag `spec:12.<n>` or `spec:11:<verb>`. A Rails feature the SPEC is silent on is never R17; it is `deferred(<feature>)`, or `port` if the SPEC can already express it. D53 is not a valid R17 basis; T1 used it as a placeholder on 366 rows, which the T1c pass re-judges. |
| D106 | oracle_lint.py lints the checkout it lives in (was hard-wired to the main checkout); see ## D106 |
| D110 | inverse_of: declared, compile-checked, fills one-row inverse slots; rows about one shared Ruby object, unsaved builds or in-memory reassignment are na(R17); see ## D110 |
| D112 | Unit J1: `join_model_test.toml` ported (57 `port` rows on `src/ar/assoc/j1.rs`; 12 are named gaps); no loco-orm change | The polymorphic through models over F1/H1/S1 fixtures were all expressible; the rest need gaps recorded in GAPS-PP. |
| D113 | handoff: Rails oracle path is $ORM_EXT/rails-8.1.4.1 (default /home/user/orm-ext); bootstrap.sh clones v8.1.4.1; manifest.py and guide_cov.py read it; coord assets live in research/orm-eval/coord/ |
| D114 | Unit A2: typed autosave graphs (`Graph`, `Destroy`, relation `autosave`/`validate`); 43 autosave rows ported, 40 re-triaged | see ## D114 |
| D125 | T2 brought inheritance_test.rb into scope: Rails traces recorded on both dialects at v8.1.4.1 and added to oracle/TRACES.sha256 and inscope.tsv; oracle/mappings.toml maps ActiveRecord::SubclassNotFound to Error::Decode (D116). Accepted by the coordinator: in-scope growth follows D61 | see ## D125 |
| D128 | Unit C2 (collection writes, habtm): `HabtmOf` writer proxy, through `push_with`/`create_with`/`destroy_all`, through-scope equalities written on join rows, multiset `replace`, counter-cache-aware `has_many` `clear`; `assert_difference` / `assert_queries_count` rows are checkable (D111.9 reversed); unsaved-owner rows `na(R17)`. | Rails' collection proxy writes were the biggest deferred group; the oracle records the difference, so those rows can fail under perturbation. |
| D126 | Unit T3: STI ports. 91 `deferred(sti)` rows triaged: 45 passing, 15 known gaps, 31 na, STI condition on association links, `Query::widen`, STI discriminator on `Query::create`/`insert_many`/`upsert` | see ## D126 |
| D131 | Unit Z1: deprecated associations (typed `deprecated` flag on every relation kind; `DeprecationMode` Warn/Raise/Notify per `Db`; typed `AssociationUse` events with Rails' contexts), explicit `Scoped` value for `relation.scoping { }` (no ambient scope), typed `TransactionEvent` (`Db::on_transaction`) and `ExplainRegistry`. Ports: deprecation 16, relations 17, belongs_to 12, has_many 6, has_one 7, has_many_through 5, has_one_through 5, reflection 6, relation_scoping 19 (+5 known_gap), transaction_instrumentation 16, explain_subscriber 8, bind_parameter 3. Rulings in D131. |
| D149 | `Query::widen` is bounded by `StiWithin<N>` (declared `sti(.., within = [Base, ..])`), so widening a subtype to a sibling is a compile error, and `widen` keeps the target's default scope | review fix of D126 |
| D117 | Owner-approved scale-out (2026-12-05): 4 local Sonnet worktree units plus 6 Sonnet cloud sessions on their own machines and branches (coord/remote-common.md), merged by the coordinator; >=70% Sonnet kept. Nested-attributes waits for A2 autosave, Y1 dirty-tracking+create_with takes its slot; D118-D123 reserved for R1 Q2 S2 K1 W2 Y1 | see ## D117 |
| D119 | Query cache: `Cached` is an explicit executor wrapper (block-scoped, keyed by SQL and binds, cleared by any write through it, `uncached`, `skip_query_cache`, counters and a hit hook); 95 rows triaged. | Rails' `cache { }` without the ambient connection (D61: only the ambient connection stays excluded). |
| D109 | Unit D1: typed default scope, unscoped and unscope; na(R04) unscope-error rows and na(R08) savepoint rows | see ## D109 |
| D120 | Unit S2: schema reflection. `db.schema()` returns typed `DbColumn` / `DbIndex` / `DbForeignKey` / `DbCheck` / `DbUnique` for both dialects; 109 `deferred(schema-reflection)` rows moved to `port` (about 55 real ports, the rest `known_gap`). | Rails ports ask `columns`, `indexes`, `foreign_keys`, `*_exists?`; the owner overrode the out-of-scope list (D61). Reflection is never a source of model structure. |
| D122 | Unit W2: singular association writers. `reload` on `HasOneOf`/`BelongsToOf`/`ThroughOneOf`, `BelongsToOf::build`, `Record::reattach` / `reattach_ids` for habtm; 11 rows ported, 50 recorded gaps. | The has_one/belongs_to/through writers of D111 were already in place; what remained were reads, a build and the habtm list assignment. |
| D115 | C1 collection operations: Loaded<R> value, proxy reads (count/exists/contains/ids/first_or_create/delete_all(how)), Query::find_each/find_in_batches; in-memory/unsaved/identity rows na(R17)/na(R09); see ## D115 |
| D124 | Unit N2: typed nested attributes (`nested(..)` relation option, generated `<Model>Params`, `Graph::nested`, `Error::NestedNotFound` / `TooManyRecords`); 68 nested_attributes rows ported, rest re-triaged | see ## D124 |
| D147 | N2 review fixes: nested records are resolved and validated before the first write (a `Kid::__resolve` phase), `Graph::validate` reports owner and new nested records together; serde stays always on for chrono, uuid and rust_decimal | see D147 |
| D118 | Unit R1: `Query::merge`, `merge_joined`, `merge_none`, `rewhere`, `only`, structural `and`/`or`; later equality on a column replaces earlier conditions on it | see ## D118 |
| D121 | Unit K1 (association scopes): a relation scope may `limit`, `offset` and `join` for one owner's rows (`record.related`), `scope_with = \|q, owner\| ..` reads the owner; scope fns may return a wider-scope query; 27 rows ported | see ## D121 |
| D123 | Unit Y1: dirty tracking is the changeset's (`changes`, `will_save_change_to`, `restore`, `update_saved`/`create_saved` -> `Saved`), and `Query::create_with` / `create` / `first_or_create` start rows from the query's equality conditions. | A record is a value, so dirty state cannot live on it; Rails' `new` draft is R17. |
| D127 | Unit A3: typed callback chains (`Hooks::callbacks(&mut Chain<Self>)`) in Rails' order, `before_commit`, `after_touch`, atomic `Graph::save`; autosave callback rows ported, interleaving and callback-writes recorded as gaps. | Several callbacks per point, `around_*` as a before half returning an after half, `on:` lists and `prepend`; a halt is an `Err`. |
| D116 | Single-table inheritance is typed: a `#[db_enum]` of class names, one model per subtype over the base table (`sti(column, kinds)`), a closed `#[sti_enum]` family, `becomes` / `becomes_as`. | Owner override of the §1.1 exclusion (D61); no strings, no `dyn Any`, an unknown discriminator is `Error::Decode`. |
| D129 | Unit X1: the schema dump (`Db::dump_schema`, `SchemaDump::render` writes migration source), `DatabaseTasks` (target version, migrate with scope and verbose, migrate status, truncate, dump paths and `dump_all`, create/drop/purge, remote-host warning) and `Migrator::verbose`; 104 deferred rows flipped (96 `port`, 8 `na`). | Reflection SQL is in `render/reflect.rs`, execution through `Db`; Rails' `ENV[...]` and printed output become typed arguments and returned values (no ambient environment, D61). |
| D130 | Unit L1: `Query::in_batches` yields batch relations (range / `IN` / loaded, `Batch`, `BatchOrder`), `Query::load_async` returns a `Loading` handle (`load_now` is the null executor), strict loading is the type system, `eager_load` stays `join` + `with` (D68.11). | Rails' `in_batches` and `load_async` are relation-shaped; loco-orm has no ambient connection and no lazy loading, so the Ruby promise and strict-loading flag become a typed handle and a compile error. |
| D132 | Harness hang fix: `Cx::drop` hands the process-wide test permit back through a drop guard, so a panic in `oracle::end` (e.g. a `known_gap` test that made no check) can no longer leak it; the test-lock wait and `Cx::tx`'s BEGIN time out after 60 s with a clear panic. | A leaked `SERIAL` permit made the next test wait forever at 0% CPU (verify 34, 3.5 h); a timeout turns any future leak into a failure. Test-harness only. |
| D133 | Owner-approved process change (5 Dec): faster verification. A per-test timeout in the conformance harness; `verify.sh` gains test sharding so a full verify runs as shards on cloud sessions and the coordinator merges shard results; units run a scoped check (V0, V1 and their touched test binaries) and the coordinator owns the full verify. Edits `scripts/orm/verify.sh` and `scripts/orm/kpi.py`, and adds `scripts/orm/verify_merge.sh`. | Verify took 2-4 h on one 4-CPU machine under one build lock, and one hang cost 3.5 h (verify 34). |
| D134 | Units are cut by the code they own (an area of `loco-orm/src`, its tests, its own guide page under `docs/guide/` and its own decision section file under `state/decisions/`), about 6 at a time, re-merging the base at each checkpoint. The decision table stays in this file; long sections move to per-decision files from batch 7. | Shared files (`querying.md`, this file, `SPEC.md`, `lib.rs`) made every merge a hand merge; ten units on a moving base went stale. |
| D135 | Opus roles: an architect writes the types, public signatures and SPEC section before each feature cluster (units implement against them; changing a shared signature needs the architect); a reviewer reads every unit diff fresh before merge (API consistency with the verb table, hidden query/alloc cost, honest known gaps, meaningful tests). Target about 20% of output tokens on Opus; the Sonnet floor stays 70%. Every new `known_gap` needs a one-line reason it cannot be built now, or the unit is unfinished; `known_gap` is called before `Cx::new`. | Sonnet units are strong inside a box but drifted across units (Y1 changed `update_in`), and some labelled rather than built (W2: 50 gaps). |
| D136 | Performance KPI: a benchmark suite (find by key, list 100, insert, update, eager load 100x10, plus compile time of a model-heavy crate) against raw sqlx, Sea-ORM and Diesel, run at each verify and ratcheted. | Nothing measured performance; "excellent ORM" needs it as a gate, not a late surprise. Built as the workspace crate `loco-orm-bench` (the only crate allowed to depend on sea-orm and diesel; `scripts/orm/layers.py` and `banned.sh` scan only loco-orm and loco-orm-macros, so no exemption is needed) plus `loco-orm-bench/compile_time.py`; reported as KPI 17 with no target yet. Edits scripts/orm/kpi.py. |
| D137 | W6 starts early, in parallel: a real Loco starter app and a medium example app built on loco-orm, to find API friction while it is cheap to fix. Periodic Opus API audits (every ~5 verifies) review the public API and guide as one product. | Rails tests prove behaviour, not Rust ergonomics; 30 units risk 30 dialects. |
| D138 | Owner override of D94 in part: `cargo fmt` is applied to the ORM crates now (at the batch-6 boundary, so in-flight units are not conflicted) and kept clean after; clippy runs as a scheduled pass every ~5 verifies instead of only at the end. | Formatting is free and removes whitespace noise from merges; bounded lint debt beats one late lump. |
| D140 | W6-A seam: loco-rs gets a feature `orm` (build.rs cfgs `loco_orm_db`, `loco_any_db`) that, with `with-db` off, puts `loco_orm::Db` in `AppContext`, adds `Hooks::migrations()`, `create_app::<H>`/`run_db::<H>`/`cli::main::<H>`, `loco_rs::db`/`loco_rs::model` over loco-orm, `Error::Orm` with a status table, and the testing helpers. `--all-features` stays the Sea-ORM build. | One build, one ORM (D2); the seam lets the two example apps find API friction before the final switch. Details and divergences in decisions/D140.md. |
| D139 | The Rails recorder (`loco-orm-conformance/oracle/lib/ar_recorder.rb`) rewinds every integer-id Postgres sequence to `MAX(id)+1` of its table in `before_setup`, after Rails has loaded the fixtures, as `Cx::tx` does. The Postgres traces were re-recorded (`oracle/traces/postgres/`, 57 files that changed in substance) and `oracle/TRACES.sha256` regenerated; no `mappings.toml`, `scripts/orm` or SQLite change. `Cx::tx` (`loco-orm-conformance/src/db.rs`) now rewinds every integer-id sequence, not only the declared fixture tables, and the `hotel_after` id workaround in `associations__nested_through_associations.rs` is gone. The two `pg-recorded-serial` `known_gap` returns in `associations__has_one_associations.rs` and the GAPS-PP row are removed. | Recorded ids of freshly created rows depended on how many rows earlier tests in the file had inserted and rolled back (sequences are not transactional), so the Rust harness, which starts every test from fresh fixtures, could not match them. |
| D141 | Keep sea-query in `render/` for now; a direct SQL writer is a late, low-priority clean-up unit, gated by dual rendering and an empty diff over the whole suite. | Measured (5 Dec): render is at most 2% of any benchmark op (1-13 us, 30-130 allocs); sea-query is 2.0 s of a 25.9 s dev build with no exclusive deps; no Arel row fails because of it. About 100 Arel rows pass only through format equivalences (parens, `<>`, `ASC`) a direct writer could match exactly, and keeping it costs the 94-site panic audit and ~40 text escapes. A writer is ~800 lines with expression precedence the main risk. Performance work goes to the SQLite driver (worker-thread hop) instead. |
| D142 | Owner decision (5 Dec), overriding D141: sea-query is removed. `render/` becomes a direct SQL writer from loco-orm's AST for SQLite and Postgres, emitting Arel's text exactly where Rails does. Gate: dual rendering with an empty diff (or every difference an improvement against Arel) over the whole suite before sea-query is dropped. Architect-designed (D135), batch 7. | The owner wants owned, robust infrastructure; D141's measurements show the swap is cheap (~800 lines) and removes the 94-site panic audit, ~40 text escapes and the Arel format equivalences. |
| D142.S7 | sea-query dropped (`render/legacy`, `dual.rs`, `PANIC_AUDIT.md`, features, `W`); differential tests became seeded snapshot tests; ratchet in `scripts/orm/layers.py`, `scripts/orm/banned.sh`, `scripts/orm/verify.sh` (sea-query banned everywhere, no dual-render). Full text: `decisions/D142.md` (D142.S7). | The writer matched sea-query on every verify since S6; nothing left to compare against. |
| D142.S8 | Shape cache for rendered selects built, measured and dropped (no gain beyond noise on b1, both dialects); kept: `SqlText` (`Arc<str>`) as `Statement::sql`, render capacity hints, a counting allocator and `--allocs` in `loco-orm-bench`. Full text: `decisions/D142.md` (D142.S8). | Render is about 1 µs of a 50-70 µs op; the cache saved two allocations per render and no time, and cost a permanent text-correctness obligation. |
| D150 | X1 review fixes: the dump never drops a column (types without a DSL name, and arrays of char/enum, are `ALTER TABLE .. ADD COLUMN` statements); an oversized `VERSION` is `Error::Configuration`; `truncate_all` is one statement on PostgreSQL and FK-off on SQLite; `check_match` serves `assert_match`/`refute_match`/`assert_includes`/`refute_includes` only. | A dump that loses columns is not a dump; the harness stays the coordinator's. |
| D143 | Driver spike: a prototype driver on rusqlite (SQLite, one thread hop per statement, not per row) and tokio-postgres (pipelining, binary codecs, own pool), behind the existing `driver/` interface and a cargo feature, benchmarked against the sqlx driver with loco-orm-bench before deciding whether sqlx leaves the path. | sqlx is used as a plain driver (pool, protocol, codecs, errors); its higher layers (query! macros, migrations, FromRow, Any) are unused, and the SQLite worker-thread hop is the largest measured gap (find by key 90 us vs Diesel 1.6 us). |
| D144 | Revises D143 after reading sqlx 0.9.1's source. SQLite: replace sqlx with a driver on rusqlite whose dedicated per-connection thread runs a whole statement (cached prepare, bind, step, decode) and returns all rows in one message. sqlx's worker sends every row as its own bounded flume message (cap 50) plus a command message and an ack, each an async wake-up. Postgres: keep sqlx. It already uses the extended protocol, binary parameter and result formats and a per-connection prepared-statement cache, so tokio-postgres would add only cross-query pipelining, which the ORM does not use. Revisit only if a Postgres benchmark shows a gap. Our own driver code gains the `synchronous` and other pragmas, which sqlx supports (`SqliteSynchronous`, `.pragma`) but which our driver never exposed. No hand-written Postgres protocol client: sqlx-postgres is about 21k lines, of which protocol messages 2.3k, connection, SASL and TLS 2.8k, and types 9k. | Owner asked to check the assumptions against the sqlx source. |
| D145 | Owner decision (5 Dec), superseding D143-D144: one driver, sqlx, for both dialects. No second SQLite driver. Use sqlx efficiently and use more of it where it adds value: per-acquire `test_before_acquire` made configurable (default off; it costs a ping round trip on every pool query); Rails 8's SQLite defaults for file databases (WAL, `synchronous=NORMAL`, busy timeout) plus exposed pragmas; configurable statement-cache capacity and SQLite row-channel size; no per-row `Arc`; sqlx streaming (`fetch`) for `find_each`/batch iteration; Postgres `COPY` for large `insert_all`; a Postgres advisory lock around migrations; graceful `close()`; Postgres added to loco-orm-bench. | SQLite speed is not a product goal and two drivers would fork the codebase; the measured overheads above are in how we call sqlx, not in sqlx. |
| D152 | Seam review fixes (W6-A): `From<loco_orm::Page<T>> for Pager<Vec<T>>` so apps do not map pages by hand; `cli::main` shares one body (`main_with`, a `DbBackend` trait) between Sea-ORM and loco-orm; `db create` runs before the context exists (the context connects to the database being created), on both paths. | Review of W6-A: B/C would each hand-write the page mapping; two ~80-line copies of `main` would drift; `db create` could not create a missing database. |
| D153 | W6-B: `examples/orm_saas`, the SaaS starter ported onto loco-orm through the `orm` seam (31 tests, base_template snapshots kept except one, clippy clean); 17 friction rows B1–B17 in `coord/w6-friction.md`. | The friction log is the deliverable (D137); full notes in `decisions/D153.md`. |
| D146 | C2b review fixes: `HabtmOf` (via `assoc(rel)`) is the only habtm writer (`Record::attach`/`detach`/`reattach`/`reattach_ids` and the `*_join` helpers removed); pure aliases `destroy`/`destroy_all` dropped; habtm `replace` reads only linked keys, links a repeated target once, and writers need `Suits<Target::Write>` | see decisions/D146.md |
| D154 | W6-C: `examples/orm_blog`, a medium blog on loco-orm via the `orm` seam (28 tests on SQLite and PostgreSQL, 17 friction rows C1-C17); no loco-orm or loco-rs change; B's auth not copied (see decisions/D154.md). | Early W6 finds API friction while it is cheap (D137). |
| D151 | Unit S2 review follow-ups: 11 reflection rows move from `known_gap` to `na` (the typed API removes them); `check_constraint_name_exists` / `foreign_key_name_exists`; targeted reflection queries; `add_check_not_valid` / `validate_check`; `DbUnique.nulls_not_distinct`; binary defaults decode. | Review findings after D120. | see ## D151 |
| D148 | Unit A3 review fixes: one decode path for loaded rows (`Model::__found`: query, eager load, raw) runs `after_find` / `after_initialize`; the sync `validate()` of shapes and changesets runs the chain's validation callbacks, so `valid?` has one meaning; a touched `belongs_to` parent gets `after_touch`; commit deferral shares one row copy and boxes `before_commit` only when the chain has one. | Review of D127. |
| D155 | Unit BS (build speed): `verify.sh` builds every test binary once under the cargo lock (`--no-run`), then runs V3's four test processes (loco-orm and macros tests, conformance sqlite, sqlite-rev, perturb) and V4's (loco-orm and macros tests, Postgres conformance split into 3 processes by test binary) concurrently; `cargo.sh` skips its flock when `ORM_CARGO_NOLOCK=1`. `ORM_VERIFY_JOBS=1` restores the serial order, `ORM_VERIFY_PG_SPLIT=n` sets the split. mold, line-tables-only debug, a shared target dir and merging test binaries were measured or reviewed and not kept. | Test execution was 850 of 1127 s in a cold unit verify; compile and link was about 120 s. Same 2241 conformance tests and 313 loco-orm tests with the same results, same oracle jsonl, KPI 4 `0 of 2221 still pass`. Table in `decisions/D155.md`. |
| D156 | B7-P: association proxies take `db` last; `*_or_create` answer `(row, created)`, `replace`/`set_ids` answer links added; proxy readers go through `related`; `Loaded` -> `Collection`; `ids` kept on the proxy (deprecation rows). | api-audit-1 F1, F2, F4, F7, F20; Rails' `deprecated_*_ids` is a distinct use `related().ids()` cannot report. See decisions/D156.md. |
| D157 | B7-W: bulk `insert_many` / `upsert_many` take the pool (`Executor + Suits<MultiStatement>`; a chunked run opens its own transaction there, joins an open one), a whole record is a `NewRow` (`impl NewRow<M> for M`), `UpsertOn::update_all` is `update_all_columns`, `set_nullable` is gone and `set` takes a value, an expression or NULL |
| D158 | B7-M (model macros and traits): `Hooks` is `Callbacks` (`#[model(callbacks)]`; `hooks` is a compile error naming it); `crate = path` on `#[model]`, `#[db_enum]`, `#[sti_enum]` and `migrations!`; `#[column(generate = path)]` / `#[column(generate)]`; `set_some` on every changeset; `email`/`url`/`uuid` rules, `format = fn(&str)` and `message` on every rule; `find_many` takes raw keys; loaded wrappers are `Serialize`; `uuid/v4` on; orm_saas and orm_blog drop their direct `loco-orm` and `uuid` deps (F5, F12-F15, G1, G2, G5-G7, G13; B1, B3, B4, B8, C1, C5, C6). Text in `decisions/D158.md` |
| D159 | B7-E (reads, transactions, executors, errors): one generic `transaction<F,T,Er: From<Error>>` on `Db`/`Transaction`/`Savepoint` (`transaction_as`, `transaction_boxed`, `BoxFuture` removed); `Writes<M>` bound; `Page { page_size, total_items: u64, total_pages }` + `map`, `paginate` clamps page/size 0 to 1 (no validation error); `Query::sum/minimum/maximum/average`, one-tuple projection, `find_or_create_by`, `create_or_find_by`; typed `ErrorKind::code()`, `ValidationErrors::details/has_kind`, `Error: Clone` + `is_not_found/is_unique_violation/validation`; `Db::create_database/drop_database/reset_key_sequence`, `Debug for Db`; `With`/`Nested` public; seam: `sqlite.pragmas`, `db::create/drop` without SQLSTATE match, 422 `code` from the kind (no message sniffing). | Closes F2 (Query), F8, F10, F16, F21, A1-A4, G3/G4/G8/G10; one verb per job, typed instead of text-sniffed. Full text: decisions/D159.md. |
| D160 | Unit B7-S: one catalog reader. `render/reflect.rs` holds every catalog statement (`reflect_table.rs` is deleted), each whole-schema read takes an optional table filter as its first bind, and `db.schema()` and the schema dump read through it into one type family (`DbTable`, `DbColumn`, `DbIndex`, `DbExclusion`, `DbEnum`); the `Dump*` types are gone. `State` becomes `MigrationState`, `Status` has `Display`, `Migrator::status_table`. Two MySQL-only S2 rows move `deferred` to `na(R15)`. | Two readers of one catalog drifted (different defaults, check text, foreign key names); one reader makes `table(t) == dump table` a test, and a per-table read sends the dump's statements. Full text: `decisions/D160.md`. |
| D162 | Unit Q3: `composed_of` is `impl Composed<M> for Value` with `where_composed` / `_in` / `_blank`; `#[model(implicit_order = [a, b])]` (trailing `none` leaves the key out) is `implicit_order_column` and the ordering half of `query_constraints`; `alias_attribute` is a second const of the column; `unscope(column)` removes an `OR` group that only tests it. 124 deferred rows of finder, relations, update_all and insert_all: 66 ported, 53 known_gap, 5 `na` (D162). `unscope` also removes an `OR` group and an `IN (subquery)` on its column. | The finder rows were 19 `composed_of` and 12 ordering rows that needed only a value-object trait and one ordering option; the rest wait on render/dml.rs (SW2/SW6) and the association proxies (B7-P). Full text: `decisions/D162.md`. |
| D163 | Unit D2: the deferred rows of `dirty_test` (30), `persistence_test` (28) and `transaction_callbacks_test` (23) are ported, built, gapped or `na`. Built: `Changes::will_change` / `clear_change`, `#[column(readonly)]`, `Keyed::primary_key()` / `query_constraints_list()`. Full text: `decisions/D163.md`. | `attribute_will_change!`, `clear_attribute_change` and `attr_readonly` are small typed additions; the rest is explicit queries (`scoping`), rollback hooks that already exist, or a recorded gap. |
| D164 | Unit A5: the deferred rows of `autosave_association_test` (95) and `nested_attributes_test` (31): 69 ported, 42 recorded gaps, 14 `na`. Built: `Graph::habtm` (save and link through a habtm, `Destroy` unlinks), a new owner saves the stored records attached to it, an invalid new `belongs_to` parent or `validate = false` child is left unsaved, `full_messages` humanizes `ship.name`. Full text: `decisions/D164.md`. | Rails' autosave on a habtm and on a new owner are small typed additions to the existing `Graph`; the rest is explicit queries or a recorded gap. |
| D161 | Unit B7-V: the prelude is what an app names (28 names plus unnamed trait carriers; SQL functions in `loco_orm::sql`; the rest at the crate root), SPEC §11 with a Status column checked by `scripts/orm/verb_table.py` (this row is its decision), the guide pages compile as doctests against `guide::bookstore`, seam `db::seed` / `db::status_table`, examples seeded from yaml. | One import line per file instead of 99 names; the table and the code cannot drift; the guide cannot lie. Full text: `research/orm-eval/state/decisions/D161.md`. |
| D166 | Unit H3: `Query::annotate` (+ relation-scope annotations on `related` and preloads) and `Query::create_many`; 6 `associations_test` annotation rows (2 gapped `through-annotation-sql`) and 2 has_many create-array rows ported. | Annotate had no comment slot in the renderer; create-with-array is one `create` per shape. See decisions/D166.md |
| D165 | Unit I2: `Model::counters(keys)` is `update_counters` / `increment_counter` / `reset_counters` (`add`, `reset`, `touch`), `has_many(.., counter_cache = col)`; the deferred rows of `inheritance_test` (55) and `counter_cache_test` (35) are ported, gapped, compile-fail or `na`; `check_instants` for `assert_touching` | see ## D165 |
| D167 | `scripts/orm/ui_probe_lint.py` runs in V0: each trybuild compile-fail probe must fail for its own reason (the error its `.stderr` pins), not an unrelated one; an exception is marked with a trailing `// probe-expects: EXXXX`. Keeps KPI 5 honest. | coordinator |
| D168 | Port backlog by Rails file: `scripts/orm/port_backlog.py` lists `port` rows that do not pass on SQLite (1547 at 1afc84e). Next port units are cut from it: Q4 finder+calculations (D169, §73), E3 eager+belongs_to+has_one (D170, §74), R2 relations+where+update_all (D171, §75); none edits render/select.rs while H3 owns it. | coordinator |
| D175 | Unit R4: `Query::to_sql_inline` (Rails `to_sql`), `update_all` over groups and over joins as Rails writes it, row values (`RowCompare`), `joined`/`coalesce_of`, morph `any_of`/`in_query`, `invert_where`; `update_all` bumps a locked model's version; 66 where/update_all rows | Rails parity for `relation/where_test` and `update_all_test`; see decisions/D175.md. |
| D176 | Unit H4: `HasManyOf::destroy` / `destroy_many` / `destroy_all` (Rails `collection.destroy`); 37 `has_many_associations_test` rows ported (destroy, first_or_create, dependent nullify/restrict/delete, primary_key, find_ids, `delete_all` SQL) over `src/ar/assoc/h4.rs`; guide §80 |
| D173 | Unit R3: `sql::abs`, `Grouped::or`, a merged query's `unscope` applies to the receiver, `merge` keeps `skip_query_cache`, `Locked::merge`/`is_locked`; `check_relation_sql` for unloaded-relation values; 93 rows ported across or/where_chain/merging/default_scoping/named_scoping (guide §77). | Rails parity for relation composition; see decisions/D173.md. |
| D172 | Unit Q5 (partial): whole-`Topic` finder rows via `t3::Topic`, `exists`/`nth`/`find_by`/hash-condition finder rows and `include`-aggregate calculations ported (about 46 rows); `order(nil)` is no order; keys are not summable. | Continues D169; remaining ~150 rows listed in decisions/D172.md. |
| D177 | Unit P3: 10 `persistence_test` rows ported on existing API (class-level destroy/delete, explicit `updated_at`, custom timestamps), 4 ruled `na(R17)`, 4 postgres-only rows get `dialects`, 27 rows stay gaps with real reasons. | The brief listed 45 rows; most were stubs behind over-wide gap slugs. |
| D171 | Unit R2: relation state on `Query` (`size`, `is_empty`, `many`, `has_none`, `exactly_one`, `take`, `load` -> `Loaded`), `update_all` with nothing to set is an error; 36 rows ported across `relations_test`, `relation/update_all_test` (guide §75). | R2 |
| D169 | Unit Q4: `Query::find_many` (Rails `find([ids])`) and `Query::contains` (`include?`/`member?`), `exists` probe is `SELECT 1 AS one`; 47 finder/calculations rows ported. | Rails parity for `find` with arrays and `include?`; see decisions/D169.md. |
| D170 | Unit E3: `belongs_to(.., dependent = delete \| delete_all)` runs after the owner's DELETE; preloads chunk at 10 000 keys; belongs_to counter-cache, has_one dependence and eager rows ported; stale `relation-through` stubs re-slugged. | see `decisions/D170.md` |
| D181 | Unit R5: `Select::size/is_empty/many`, `Query::from_query`, `create_or_find_by` reads back with `rewhere`; 36 `relations_test` rows ported, 14 gaps (guide §84). | see `decisions/D181.md` |
| D178 | Porting Rails `assert_no_queries { record.assoc }` rows: an accessor on loaded data is sync by type in Loco, so a zero-statement capture around it proves nothing and is not a port. Such a row asserts (a) the load's own statement count and SQL where Rails recorded them, and/or (b) the accessor's value through the oracle. With neither available it is known_gap `no-queries-type-guaranteed`. | coordinator |
| D174 | Unit E4: `Query::eager_load(rel)` reads a relation from the parent statement's LEFT JOIN (one statement; parents deduped; `has_many` + limit/offset windows the parent keys); 25 `eager_test` rows ported (13 more are `no-queries-type-guaranteed` gaps, D178) (guide §78). | see `decisions/D174.md` |
| D182 | Unit O1: nested oracle keys `L<line>[#n]/<k>:<kind>` address the assertions recorded inside an `assert_no_queries` / `assert_queries_count` / `assert_queries_match` block (same masking, skip and `ORACLE_PERTURB` handling as outer keys); 16 gapped rows ported, Q6's folded `exists?` booleans unfolded | see `decisions/D182.md` |
| D180r | Coordinator ruling for Q6: a Rails finder assertion on an id outside i64 (RecordNotFound/nil) is a compile-time guarantee, because Loco keys and binds are i64. It is na(R17) under D61 with tag `spec:type-guaranteed:i64-key`, not a wide-integer gap. eager_load on a self-join without an alias is a D174 bug, not a missing feature. | coordinator |
| D180 | Unit Q6: `finder_test` remainder, 50 rows in file order: 38 ported, 2 na (`spec:type-guaranteed:i64-key`), 6 known_gap (`composite-key-finder`, `eager-load-self-join`, `raw-sql-fragment`); no loco-orm change (guide §83) | see `decisions/D180.md` |
| D185 | Unit A6: `Query::preload(rows, db)` loads `with(..)` relations for rows already held (Rails `Preloader#call`); 15 `associations_test` rows ported on it and on existing API, 28 composite-key rows (35 gaps in all) are `persistence-composite-key` gaps (guide §87). | see `decisions/D185.md` |
| D179 | Unit T4: has_many_through remainder (50 rows: 16 ported, 4 `na`, 30 recorded gaps). Through writers store and find the join row by the source `belongs_to`'s `primary_key` column; a relation scope replaces the target's default-scope condition on the same column. | see `decisions/D179.md` |
| D183 | Unit C3: 49 `calculations_test` rows (32 ported, 16 gapped in `calculations_c3.rs`, one kept S2 gap); `Query::count` / `Query::ids` count and list each parent once over an `eager_load` of a `has_many`, a distinct count is `COUNT(DISTINCT key)`; new oracle `check_inner` reads an `assert_equal` inside a block assertion. | see `decisions/D183.md` |
| D184 | Unit B2: `belongs_to_associations_test` remainder (56 rows). A delete that runs dependents inside an open transaction runs in a savepoint (a halting dependent takes the owner's `DELETE` back; guide §86, `loco-orm/tests/b2_features.rs`). Rulings: required-ness of a `belongs_to` is the key's type, so the `belongs_to_required_by_default` rows are compile-fail probes and an `Option` key is Rails' `optional: true` (ported); 24 ported, 3 na(R17) (in-memory association changes before a touch, a no-op option), 3 compile-fail, 26 known_gap. | see `decisions/D184.md` |
| D189 | Unit LT: `locking_test` / `timestamp_test` remainder; `expect_lock_version`, `touch` on `#[morph_to]`, timestamps stamped before `before_create`, `check_instant_set` | see `decisions/D189.md` |
| D194 | Unit NA: `has_one_through_associations_test` (19) and `nested_attributes_test` (17) remainders: 18 ported, 8 na(R17) under D60, 10 known_gap; a through writer reads its link with the link's scope (`set`/`clear` touch only the rows `has_one :current_membership` reaches); a nested child of an `inverse_of` relation passes `validates_presence_of :owner` before the owner has a key; `Id<M>` is `Blank` (guide §96) | see `decisions/D194.md` |
| D199 | Unit RT: `Query::build` / `build_many`, `first_or_initialize` / `find_or_initialize_by` (`OrNew`), `find_or_create_by` is `find_by \|\| create_or_find_by`, `Grouped::records`; `relations_test` remainder (50 rows: 41 ported, 1 na, 8 known_gap) (guide §101). | see `decisions/D199.md` |
| D190 | Unit PK: `primary_keys_test` remainder (27 rows) and `nested_through_associations_test` remainder (24 rows). A `through` chain that visits one table twice reads the earlier visit under an alias (`related`, `with`, `join`, `left_join`, `exists`); the target keeps its name; SQL equivalence reason `join-alias-name` (only the alias identifier of a `JOIN "t" [AS] "alias"` differs) | see `decisions/D190.md` |
| D186 | Unit I3: `record_timestamps` (`#[model(record_timestamps = false)]`, `.record_timestamps(bool)` on bulk writes), `sql::greatest` / `least`, `insert_many` / `upsert_many` on a has_many proxy and on `Query` (`create_with`), `Graph::belongs_to_both` and `belongs_to_morph`; 24 `insert_all_test` and 6 `autosave_association_test` rows ported, 13 `na` (3 MySQL-only R15; 10 R17: through bulk insert with ui probes, instrumentation names, unique-by columns, in-memory state), the rest `known_gap` | see `decisions/D186.md` |
| D187 | Composite primary keys: `#[model(key = (a, b))]` with `Key = CompositeKey<(A, B)>` (tuple newtype, `Bind::Row`, `Keyed::KEY_COLUMNS`); relations over a composite key and `query_constraints` stay unbuilt. | SPEC §2.2 specified it, the macro refused it; many Rails rows address `Cpk::Book` / `Cpk::Order`. See `decisions/D187.md`. |
| D193 | Unit SC: `Clause::Annotate`, `Query::having`, `Grouped::unscope_group` (guide §95); `default_scoping_test` (16 rows: 7 ported, 9 known_gap), `relation_scoping_test` (14: 10 ported, 2 na(R02) D61 `what_are_you` forwarding (no method_missing), 2 known_gap) and `inverse_associations_test` (17: 4 na(R17) under D110, 13 known_gap) remainders. Oracle rule (narrow): when an `assert_equal` records volatile `expected[n].attributes.<attr>` and the value is a relation or array, the same attribute of every row of the value is masked only if `<attr>` ends in `_at`/`_on` and the value's cell is a non-null string; never ids, whole rows, a bare `expected` or other paths | see `decisions/D193.md` |
| D192 | Unit TX: fallible `try_before_commit`/`try_after_commit`/`try_after_rollback` callbacks, `BEGIN IMMEDIATE` on SQLite; 19 transactions/transaction_callbacks rows ported, 1 na(R09), 13 gapped | see `decisions/D192.md` |
| D188 | Unit G2: `batches_test` (27) and `has_one_associations_test` (23) remainders: 33 ported, 5 na(R17) under D60 (`spec:12.7/12.8`), 12 known_gap; a `dependent` cycle compiles (boxed cascade) and the walk's in-flight `(table, key)` set ends it, a missing row is still `NotFound`; `in_batches` over a composite key (order per column, OR-of-AND relation) | see `decisions/D188.md` |
| D195 | Unit IJ: `inner_join_association_test`, `left_outer_join_association_test` and the `cascaded_eager_loading_test` remainder (36 rows). A relation scope joined under an alias names the alias (`join_alias`, `left_join_alias`, and a scoped link of a `through` chain read twice); a relation joined again with the same table and condition is one join (Rails' `joins(:posts).left_outer_joins(:posts)`); `join` / `left_join` read a target an earlier join already reads under `<table>_<n>` (the source table and `eager_load` still refuse); a `has_one` / `belongs_to` preload keeps the first row read for each owner, so nested loads read that row's relations only | see `decisions/D195.md` |
| D200 | Unit AB: `autosave_association_test` (33) and `belongs_to_associations_test` (26) remainders: 9 ported, 0 na, 50 known_gap (10 re-slugged to `composite-key-relations`), plus 2 rows of other files. The morph `counter_cache` is CD's (D197). New in AB: deleting the join rows of a through relation moves the join's counter (`delete`, `replace`, `clear`), `#[validate(numericality)]` with `ErrorKind::NotANumber { value }` on number types only (guide §102) | see `decisions/D200.md` |
| D191 | `#[db_enum(int)]`: integer-backed enums (`DbIntEnum`), usable as an STI discriminator; unknown stored integer is `Error::Decode`. | Rails `enum :x, { a: 0, b: 2 }` (SPEC §2.4); closes the `integer-enum` and `sti-integer-discriminator` gaps. |
| D197 | Unit CD: the `counter_cache_test`, `dirty_test`, `relation_test`, `relation/merging_test` and `null_relation_test` remainders (51 rows). Built: `#[morph_to(A, B, counter_cache = col)]` (a polymorphic child moves its parent's count), `Query::merge` takes the merged query's `from`, an aggregate-only select over an empty set is still sent (one row, `COUNT(*)` is `0`). | see `decisions/D197.md` |
| D202 | Unit HT: `has_many_through_associations_test` remainder (60 rows: 24 ported, 10 na(R17) under D205, 26 known_gap). Built: a through's `counter_cache` + `dependent` keep the owner's count, a plain through unlink takes the join model's counters down, a through over a polymorphic source (`source_type`) is written, a relation scope's `unscope` removes the target's default-scope conditions / earlier links' order, `distinct.sum`/`average` are `SUM/AVG(DISTINCT)` | see `decisions/D202.md` |
| D201 | Unit HM: `has_many_associations_test` remainder (67 rows). A relation scope's `unscope(column)` / `unscope(Clause::..)` acts on the target's default scope (guide §104, `loco-orm/tests/hm_features.rs`); 16 ported, 1 na(R17) under D205 (D61 basis), 50 known_gap | see `decisions/D201.md` |
| D196 | Unit RQ: `Query::excluding`/`excluding_query`, `in_order_of`/`in_order_of_unfiltered`, `Grouped::delete_all`, composite-key bulk delete; 45 rows of delete_all, excluding, field_ordered_values, with | see `decisions/D196.md` |
| D198 | Unit FC: `finder_test`, `persistence_test` and `calculations_test` remainders (78 rows: 66 ported, 12 gaps); `raw::WithValues<M, (A, ..)>` (a model plus extra columns), `NewX::attribute`, `update_in_hook`; composite-key, `count_async` and counter-cache rows ported | see `decisions/D198.md` |
| D205 | Coordinator ruling: basis for new na(R17) rows after D61. D61 has no table row, so the ratchet cannot accept `decision = "D61"`. A new na(R17) row cites `decision = "D205"` with either `spec:12.<n>` (a numbered SPEC §12 row that really covers the asserted behaviour) or `spec:type-guaranteed:<x>` (the Rust types make the Rails failure unrepresentable, as D180r). A missing feature is never R17: it is known_gap. Rows citing D60 before this ruling stay valid. | coordinator, after HM/HT reviews |
| D206 | Unit CR: relations over a composite key. `Hop` carries column lists; `foreign_key = (a, b)` on `belongs_to` / `has_many` / `has_one` (arity and component types checked at compile time), `primary_key = (a, b)` and `primary_key` with `as`, `touch` / `counter_cache` over a composite link, join / with / eager_load / exists / writers over every column (guide §108, `loco-orm/tests/cr_features.rs`). `query_constraints` stays `key = (..)`; through writers over a composite hop are gapped | see `decisions/D206.md` |
| D208 | Owner grant (2026-12-07, "do whatever you need in order to make this a proper ORM"): the coordinator may change the protected oracle schema when the change is produced by the oracle's own tooling from the pinned Rails (no hand-written DDL), the Rails traces are unchanged, and `TRACES.sha256` is regenerated by `bin/checksum.sh` with only schema lines changing. First use: unit SD extends `bin/dump.rb` to append Rails' second test database (`arunit2`: courses, colleges, professors, courses_professors; `dogs` clashes with the main `dogs` and stays out) to `schema/{sqlite,postgres}.sql`, for `test_has_many_build_with_options` (`harness-schema-colleges`). Other protected-file changes (traces, mappings.toml, reasons.toml, api-index) stay coordinator-reviewed one at a time and recorded. | owner, after the colleges question |
| D218 | Unit HB: has_and_belongs_to_many, collection proxies, reflection. Reflection is typed relation metadata (`RelationInfo` fields, `chain_of`, `habtm_join_table`); an association extension is a trait implemented for the proxy over `query()`; 44 ported, 32 na under D205, 34 known_gap | see `decisions/D218.md` |
| D221 | Unit VA: validation remainders. Built: `#[model(validate = f)]` (`Validator<M>`, `on = ctx`), `Record::valid`/`valid_in`, `ValidationErrors::associated`/`size_of`, `unique(conditions = f)`, `generate = f` on a key, `validators_on`; guide §121 | see `decisions/D221.md` |
| D211 | Measurement fix (found by unit KA): `scripts/orm/ormlib.py` `parse_libtest` never matched trybuild lines (ANSI colour codes; probe files named `<area prefix>_<id>.rs`), so no compile-fail row ever counted as passing. It now strips ANSI, reads `test tests/ui/<stem>.rs [should fail to compile]? ... ok` and maps the stem to the row id (with or without the `tests/ui.rs` prefix). Only `ok` (the error matched its reviewed `.stderr`) is a pass. Re-scored verify 55: KPI 1 sqlite 146 to 153/158, pg 153 to 160/162; KPI 2 sqlite 2984/3884 to 3038/3874, pg 3035/3921 to 3089/3911. This is a scoring correction, not new behaviour. Finding: 259 of 320 compile-fail rows have NO probe; their claim is unproven and they correctly stay unpassed. Unit UP (D212) writes one probe per row or re-triages it. Second fix (found by unit FG): `RESULTS_RE` in `scripts/orm/ormlib.py` did not accept a `-` in the suite name, so `tests-loco-orm-{sqlite,postgres}.txt` were never read and no loco-orm test could count toward a KPI 7 feature. `load_results` now takes `suite=`, and `scripts/orm/kpi.py` reads only `conformance` (its rows are conformance ids; a file of another suite never runs them), so the KPI 1/2 numbers are unchanged. Third: KPI 4 (`scripts/orm/kpi.py`) now counts only `port` rows, since compile-fail probes (and probes kept for na rows) never read the oracle, so perturbing it cannot fail them; without this the D211 fix reported them as 63 hollow tests. | coordinator |
| D203 | Unit EG: the `eager_test.rb` remainder (45 rows: 12 ported, 1 na, 32 gaps); a `reorder` inside a relation scope replaces the link's default order (`HopScope.reordering`); stale gap slugs re-judged | see `decisions/D203.md` |
| D204 | Unit AS: `associations_test.rb` remainder (68 rows): 2 ported (`preload_through`, `preload_group_with_klass`), 66 known_gap (composite keys, grouped and available-records preloaders, owner-reading scopes, annotation SQL), no framework change (guide §107). | see `decisions/D204.md` |
| D219 | Unit RR: record-level persistence (`readonly`, `normalizes`, `has_secure_token`, `touch(time:)` / `touch_later`, `touch: :column`). `Query::readonly()` returns `Readonly<M>` rows with no write API; `#[column(normalize = f)]`, `#[column(secure_token)]` + `regenerate`; `touch_at`, `touch_later` queued on the transaction / savepoint; `touch_columns` refuses a readonly column; `belongs_to(.., touch = col)` | see `decisions/D219.md` |
| D214 | Unit JS: `eager_load_as` over a typed alias for relations whose target is the owner's table; relation scopes that join are read by `with`, `related`, `exists`, `join` and `eager_load` with Rails' `ON`/`WHERE` placement; `scope-includes-filter` not built | see `decisions/D214.md` |
| D217 | Unit DS: scopes of 7 and 8 tables (`scope.rs`), `Query::regroup`, `extending` as a typed extension trait on `Query<M>`; 95 deferred rows of default scope, create_with, rewhere, unscope, extending | see `decisions/D217.md` |
| D212 | Unit UP: every `compile-fail` row now has a trybuild probe or was re-triaged. 189 probes (first diagnostic read, `ui_probe_lint` green); 28 rows `na` (R17 under D205 with a `spec:type-guaranteed:` tag, R03/R09/R11 under D212); 10 real ports and 29 `known_gap` stubs; 3 `deferred(dirty-tracking)`. Four silent acceptances found: `first` / `last` on a keyless model with no order, a writer on a has_many through a has_many, `update` + `set` on one upsert, a `foreign_key` naming a missing column. | D211: 259 of 320 `compile-fail` rows claimed compile-time rejection with no proof; see `decisions/D212.md` |
| D220 | Unit SA: loco-orm rejects what Rails rejects. `Ordered` marker: unordered `first`/`last` on a keyless model does not compile (`first_in_order` / `last_in_order` take the order); through writers need a `belongs_to` source (`ThroughSource`, `RelOf` names the source type); an upsert cannot `update` and `set` (`Copying` / `Setting` states); a `has_one` / `has_many` `foreign_key` is the target's typed column constant; more reserved relation names. Probes for each; details and counts in `decisions/D220.md`. |
| D207 | Unit PL: a standalone `Preloader::on(rows).with(rel)` with per-relation `available` pools (a `belongs_to` / `has_one` only, used when the link is one plain hop with no scope), `Preloader::also` (rows of several models share one statement per equal shape, first level), and an optional `#[morph_to]` (`Option<Morph>`: NULL together, `none()` / `some()` / `any_of` with nil, `.with` loads `Option<Record>`, `dependent = nullify` on a polymorphic `has_many`); 16 ported, 0 na, 7 known_gap | see `decisions/D207.md` |
| D236 | Unit BX: `InBatches::orders` (a direction per key column) with Rails' cursor chain `a > ? OR a = ? AND b < ?` for composite `start` / `finish` / next-batch bounds; the ignored-order `tracing` warning; `Query::explain` and `exec_explain`; join and binds inside `from_query`. Custom `cursor:` columns and the global `error_on_ignored_order` are gapped. | Rails' composite walks, ordered per column, and explain text were deferred rows; a row-value comparison cannot give a column its own direction. |
| D210 | Unit KA: KPI 1 closed. Volatile wall-clock Arel rows (`insert_inserts_time`, `visit_datetime`) compare the pinned instant (`check_sql_pinned`); a lock Rails renders as nothing on SQLite is checked as "ran with no lock clause" instead of skipped; compile-fail rows never scoring was the coordinator's D211 | see `decisions/D210.md` |
| D216 | Unit TO: transaction options. `TxOptions` / closed `Isolation` / `Db::begin_with` / `transaction_with` (retry) / `Transaction::isolation`; PostgreSQL `lock_timeout` and `statement_timeout` applied (startup options, `SET LOCAL`); `with_default_isolation` handle defaults; lazy transactions with Rails' restart-parent savepoint elision; transaction_isolation_test, lazy and after_rollback rows ported | see `decisions/D216.md` |
| D209 | Unit AU: `Graph::through` / `through_with` (join rows with both ids in one save, join validation, no double link), `Graph::save_saved`, `Chain::autosave(Rel)` (a has_one/has_many autosave runs at its declared position in the callback chain), `#[has_many(.., before_add/after_add/before_remove/after_remove = f)]` over `Member<Target>`; 11 rows ported, the rest re-slugged to `association-target-memory`, `through-unsaved-owner`, `association-callbacks-build` | see D209 |
| D215 | Unit SO: soft delete (§6.7) built. `#[soft_delete] deleted_at: Option<Timestamp>`; filter `deleted_at IS NULL` lives in `Query::raw()` and `default_hop_scope` (the default-scope hook points); `unscoped()` does NOT lift it (only `with_deleted`/`only_deleted`); `delete`/`delete_all` are one lock-checked UPDATE of the marker and `updated_at`; delete callbacks run as for a plain delete; `dependent` cascades softly (hard when the parent is force-deleted or not soft); `restore` is an update without validation. | SPEC §6.7 described it as built while the macro refused it (found by FG). Marked rows must stay unreachable except by an explicit call, which a default-scope-style `unscoped` would defeat. |
| D213 | Unit FG: KPI 7. `features.toml` written (33 entries; soft delete is NOT built, finding 1); seven new feature tests; guide sections 14-20; all 346 Rails-guide sections mapped. | The feature list and guide mapping were empty; the gaps found are recorded in `decisions/D213.md`. |
| D222 | Protected change (coordinator, at UP's merge, reviewed alone): `loco-orm-conformance/oracle/mappings.toml` maps `ActiveRecord::HasManyThroughNestedAssociationsAreReadonly` and `ActiveRecord::HasOneThroughNestedAssociationsAreReadonly` to `Error::Unsupported`, which is what loco-orm's nested-through writers return (`through_hops`, D212). No trace or schema changes; TRACES.sha256 untouched. The two `nested-through-writer-mapping` gap rows can now be ported (unit SA, D220). | this row |
| D248 | Unit EP: eager loading and preload statement shape. A preload of a `scope_with` (owner-dependent) relation reads one statement per owner and `eager_load` of it is a Configuration error; a limit over a query that joins a collection windows the parents' keys; 9 `no-queries-type-guaranteed` / typed-pool rows are na(R17) under D205 with probes | see `decisions/D248.md` |

| D227 | Unit MU: first measurement of KPI 8 (tests catch bugs). 38 hand-written defect patches, one per bug class (`kpi8/bug-classes.toml`, `kpi8/patches/`), run by `kpi8/run.sh` in a scratch worktree: 34 of 38 caught (89.5%); 4 missed (decimal rounded into SQLite, paginate total of a query that already has a limit, default scope dropped by a relation scope, RFC 3339 offset dropped); `loco-orm/tests/mu_features.rs` now catches all four (38 of 38). | Method and per-class results in `decisions/D227.md`. |
| D261 | `mappings.toml`: `ActiveRecord::SerializationTypeMismatch` = `Error::Decode`. | A serialized column whose stored document has the wrong shape: Rails raises `SerializationTypeMismatch`, loco's typed `Json<T>` column fails to decode with `Error::Decode`, the same failure. Rows `serialized_attribute__test_should_raise_exception_on_serialized_attribute_with_type_mismatch` and `..._test_unexpected_serialized_type` (unit AT, D254). The other classes AT listed sit only in na or compile-fail rows and get no mapping. |
| D264 | NQ: ports of loaded-accessor no-query rows and three habtm relation-SQL rows; D93 refined: a read-only draft view of a Graph and a non-consuming `save_ref` are allowed (an unsaved record state is not). Round 3: `Graph::mark_for_destruction` (marks a create-shape graph), `Graph::validate_presence_of` / `validate_absence_of` (ignore marked targets), `Reflected` (a `Relation` or a `#[morph_to]` marker), `has_inverse<R: Reflected>`, `PolymorphicInverse` on `as =` relations (supersedes D110 ruling 3). | 12 rows ported via `capture` and `check_relation_sql`, then 5 validation rows, 5 inverse-of-polymorphic rows and the round 4 rows; association-scope, association-scope-link, nested STI not built. | `research/orm-eval/state/decisions/D264.md` |
| D259 | `mappings.toml`: `LessonError` = `Error::Aborted`. | Rails' `habtm_destroy_order_test` L13/L56 raise `LessonError` from a `before_destroy` on the test model `Lesson` to stop the destroy; loco's equivalent is a before hook returning an error, which surfaces as `Error::Aborted` (as `RecordNotDestroyed` already maps). The class is a test-local model exception, so no other recorded row can match it by accident. Asked for by unit AW (D252). |
| D258 | Verify throughput (coordinator, owner prompt 8 Dec: "why is the verify so slow"). (1) Trybuild compile-fail probes run once per crate, in that suite's plain sqlite run; `verify.sh` sets `ORM_UI_SKIP=1` for conformance sqlite-rev, perturb and Postgres and for loco-orm's Postgres run, and both `tests/ui.rs` return early under it. `ormlib.load_results` gives the plain-sqlite trybuild results to every other run of the suite, and a run that did compile the probes keeps its own. `parse_libtest` now rejoins lines split by libtest's "running for over 60 seconds" notice, as kpi.py already did. (2) Withdrawn: test builds already have no debuginfo (`scripts/orm/bootstrap.sh` writes `debug = 0` for dev and test into `~/.cargo/config.toml`, which overrides the manifest), so the profile line was a no-op and is removed; the build-memory limit behind `CARGO_BUILD_JOBS=1` is rustc on the conformance crate itself, and the lever is splitting that crate. (3) Units iterate with `--only` and run one full verify per round; they push before that verify and the review runs in parallel with it. (4) Resume and a second integration lane are not built yet: V0–V2 take minutes and re-runs fail in V3/V4, so resume saves little, and a second lane only pays off once two batches are ready at once. | Verify 68 measured: trybuild ran six times (conformance 411 s sqlite, 501 s rev, about 400 s perturb, 92 s Postgres; loco-orm 171 s sqlite, 241 s Postgres), about 20 CPU-minutes of duplicated compilation fighting over trybuild's shared target directory. The probes are compile-time and cannot differ by dialect or run variant. On verify 68's results with the duplicate probe lines removed, the conformance scoring is identical (checked with ormlib old against new). Measured at verify 70 (no rebuild, same as verify 69): wall-clock 16 min against 27; summed test time sqlite-rev 648→540 s, perturb 870→534 s, loco-orm Postgres 357→66 s. |
| D253 | Scope growth (coordinator, owner prompt 8 Dec: "overall progress did not change"): the `attributes` (582 rows: enums, the attribute API, serialized attributes, store, date/time precision, type map), `serialization` (107) and `misc` (436: base_test, quoting, cache keys, core, instrumentation, secure_password, reserved words) areas move from `scope = "out"` (D17) to in scope, following the D125 procedure: Rails traces recorded on both dialects with the pinned oracle, `inscope.tsv` and `oracle/TRACES.sha256` extended in their own commits with their own D rows, then every row triaged under D66/D67 and the closed reason list. Two units: AT (D254, attributes) and BM (D255, misc + serialization). `adapters` (1,780, connection-adapter internals sqlx owns), `encryption` (219, R14) and `fixtures` (196, the Rails fixture loader) stay out. The headline progress number becomes passing rows over all in-scope rows (a fixed total that changes only on an announced scope change), replacing KPI 2's port-row percentage as the burn-down headline, because that denominator grew with every row a unit made testable and hid 336 passes overnight. | The owner asked for a proper ORM; enums, the attribute API, serialized columns, quoting and `base_test` are core ORM behaviour, not framework coupling. |
| D245 | Protected change (coordinator, at M2's merge, reviewed alone): `loco-orm-conformance/oracle/mappings.toml` maps `ActiveRecord::InvalidMigrationTimestampError` to `Error::InvalidMigrationTimestamp`, which the migrator returns for a version past the timestamp bound where Rails raises (D239). Without the mapping the M2 rows expecting it fail on any checkout; with it they must return that error, not just any error. | this row |
| D244 | Protected change (coordinator, at SG's merge, reviewed alone): `loco-orm-conformance/oracle/mappings.toml` maps `ActiveSupport::MessageVerifier::InvalidSignature` to `Error::InvalidSignature`, which `find_signed!` and `find_by_token_for!` return where Rails raises (D241). Without the mapping the SG rows expecting it fail on any checkout; with it they must return that error, not just any error. | this row |
| D239 | Unit M2: migration remainders after MG (guide §130, SPEC §10.12, `loco-orm/tests/m2_features.rs`). Built: `rename_index` and `rename_enum` / `rename_enum_value` with their recorder inverses, `Migrator` timestamp validation (`Error::InvalidMigrationTimestamp`), `enable_extension` / `disable_extension` / `create_schema` / `drop_schema`, `change_table` validate/not-valid checks, `create_virtual_table`, `INCLUDE` indexes, `ReferenceBuilder::key`, `create_table_as`, `create_table_force_cascade`, `t.xml`, `primary_key_prefix`, `Migrator::up_matching`. See `research/orm-eval/state/decisions/D239.md`. | The 50 `deferred` rows of these slugs finish as port, na or known_gap. |
| D238 | Protected change (coordinator, at MG's merge, reviewed alone): `loco-orm-conformance/oracle/mappings.toml` maps `ActiveRecord::ProtectedEnvironmentError`, `EnvironmentMismatchError` and `NoEnvironmentInSchemaError` to `Error::ProtectedEnvironment`, `Error::EnvironmentMismatch` and `Error::NoEnvironmentInSchema`, the errors `DatabaseTasks::check_protected_environments` returns where Rails' `check_protected_environments!` raises (D229 r2). Without the mapping the three ported database_tasks rows pass on any error; with it they must return the matching one. | this row |
| D247 | Unit MS: relation merge, select fragments and derived tables: `Partial<M>` (`select_partial`, `attribute_names`, `has`, typed `get`, `Error::MissingAttribute`), `Query::from_cte` (a common table read under the model's table name), `merge` keeps same-name CTEs of different definition; rows of `partial-select`, `merge-cte-raw`; see decisions/D247.md |
| D247.1 | Unit MS r2: equivalence reason `derived-alias-names` (`loco-orm-conformance/src/sql.rs` `fold_derived_names`, unit test `derived_alias_names_fold_one_shape`): Arel's `SELECT name FROM (SELECT * FROM zomg) foo` (bare literal names) folds to loco-orm's quoted, alias-qualified `SELECT "foo"."name" FROM (SELECT .. FROM "zomg") AS "foo"` only for that one shape (bare outer names that are columns of the schema table the inner select reads, a bare alias, no other clause); `zomg(name)` added to `arel_schema.sql`; row `arel__select_manager__test_backwards_compatibility_as_can_make_a_subselect` ported; see decisions/D247.md |
| D237 | Unit PF: KPI 17 performance. SQLite re-prepared every statement ending in `LIMIT ?` (SQLite plans on the bound value); the driver now writes trailing integer `LIMIT`/`OFFSET` binds into the text, `find` caches its SQL per type and reads one row, eager-load maps use an Fx hasher. SQLite find by key 1.67x -> 1.04x; insert/list not shown improved within noise. See `research/orm-eval/state/decisions/D237.md`. |
| D241 | Unit SG: signed ids and `generates_token_for` (guide §132, SPEC §12.32-33). `loco_orm::exec::{MessageVerifier, MessageVerifiers, Signing, Purpose}` (HMAC-SHA256 over a JSON envelope, constant-time compare, rotation; `hmac` 0.13 and `sha2` 0.11 from the lock), the secret passed to the pool (`ConnectOptions::message_verifiers`, `Db::set_message_verifiers`, never an env var; the Loco seam builds it from `ctx.config`), `record.signed_id`, `find_signed[!]`, per-model verifiers, `purpose!` / `token_for!` typed markers with `generate_token_for`, `find_by_token_for[!]` and the `Query` forms. A keyless model, a builder and an undeclared purpose do not compile (`tests/ui/sg_*.rs`). New `Error::InvalidSignature(reason)`; `mappings.toml` needs one line (uncommitted, sent to the coordinator). Harness: `Cx::travelling` / `cx.travel(..)`, verifiers on every `Cx`. Rows and results: `decisions/D241.md`. |
| D234 | Layer ranks (coordinator, at QL's merge, reviewed alone): `scripts/orm/layers.py` places `query_logs` at rank 5 beside `exec`, which writes the tags into each statement, and `statement_cache` at rank 6 beside `query`, which it renders once (D230). The reviewer checked both modules' imports against the ranks; `layers.py` passes on the merged tree. | this row |
| D233 | Protected change (coordinator, at HC's merge, reviewed alone): `loco-orm-conformance/oracle/mappings.toml` maps `ActiveRecord::UnknownPrimaryKey` to `Error::UnknownPrimaryKey { model, table }`, the error loco-orm returns where Rails raises it (a keyless model asked for its key at run time, D223). | this row |
| D232 | Protected change (coordinator, at BN's merge, reviewed alone): `scripts/orm/kpi.py` `bench_kpi` reads the summary `loco-orm-bench/run.sh DIR` writes (D226: `ratio` per dialect and op, `compile_time_s`) as well as the raw `results/medians` form; a self-test case covers it. KPI 17 is measured at numbered verifies by running `loco-orm-bench/run.sh <verify dir>` before `kpi.py --verify`; it stays "measured" with no target until two measurements exist (KPIS.md). Baseline: bench-2.json (SQLite b1 1.55x, b2 0.85x, b3 1.17x, b4 1.05x, b5 1.07x; Postgres 0.98x–1.07x; clean build 10.7s). | this row |
| D223 | Unit HC: what HB left. `nested(..)` over a habtm (join row written, `_destroy` removes the join row only), `Graph::update(..).set_ids(rel, ids)` in the graph's transaction (`CollectionIds`), `foreign_type`/`foreign_key` on `morph_to` and `as` (compile-checked), `AggregateInfo` and a required `Composed::aggregate()`, `counter_cache(column, active)`, `Error::UnknownPrimaryKey { model, table }` with `RelationInfo::try_*_primary_key`, hook-recorded DB state for two has_many rows, and the Book, Crisis/Mess and eager Post-type models. 18 rows ported, none na, no new gaps. | Each was a gap HB (D218) reported as real framework work; none was by design. Full text: `decisions/D223.md`. |
| D228 | Progress metric (coordinator, at verify 61): progress toward KPI 2 is reported as a burn-down in verify counts, not wall-clock time. Open rows = in-scope rows parked `deferred` plus in-scope ported rows not passing, per database. The finish line is open ≤ 2% of in-scope rows not ruled `na` (95 at verify 61). The rate is rows closed per verify, over the last 6 verifies and over verifies 40 onward; the projection is distance ÷ rate. This replaces the passing-count-only figure, which ignored the 633 parked rows and understated the distance. | this row |
| D231 | Unit DJ: `disable_joins` and association scopes. `disable_joins` is a flag on a `through` relation: one statement per link, the last link is the query's own `WHERE key IN (ids)`, in-memory order/limit as Rails' `DisableJoinsAssociationRelation`, `with(..)` per link; keys read untyped (`Row::get_key`); a flag without `through` is a compile error. The `deferred(association-scope)` / `deferred(dirty-tracking)` rows of the associations area triaged to port / na / known_gap. See `research/orm-eval/state/decisions/D231.md`. |
| D225 | Protected change (coordinator, at TO's merge, reviewed alone): `loco-orm-conformance/oracle/mappings.toml` maps `ActiveRecord::TransactionIsolationError` to `Error::TransactionIsolation`, the error loco-orm's `transaction_with`/`begin_with` return when a nested block asks for an isolation level different from the open transaction's, or for any level on SQLite (D216). No trace or schema changes; TRACES.sha256 untouched. | this row |
| D224 | Layer rank (coordinator, at VA's merge): `scripts/orm/layers.py` places the `messages` module (validation message catalog, D221) at rank 6 beside `validate`, which it serves; validate and messages may call each other, higher layers call them. | this row |
| D263 | `remove_column` drops every index that contains the column, on both dialects (Rails' SQLite adapter keeps the index on the remaining columns under its old name, an artifact of its table copy that its own test calls adapter-specific; PostgreSQL drops it). One migration means one schema. The SQLite half of `migration__columns__test_remove_column_with_multi_column_index` stays a known gap citing this decision; the PostgreSQL half asserts. SPEC §10.15, guide §144 | coordinator ruling, 8 Dec |
| D262 | Unit MI second slice (guide §144, SPEC §4.9.1, §6.6.1, `loco-orm/tests/d262_features.rs`): statements past the driver's variable limit write their `IN` lists as literals; `NumericData` maps unbounded decimals; `belongs_to(touch)` parent `UPDATE`s are queued in a transaction (`touch_later`); STI, counter-touch-merge and the other slugs per `decisions/D262.md` | see `decisions/D262.md` |

| D250 | Unit MI: migration files on disk (`Migrations::from_dir` / `from_dirs`, `copy_migrations` with `CopyOptions`), schema-cache tasks (`cache_dump_filename`, `dump_schema_cache`, `clear_schema_cache`) and the raw result object (`raw::select_all` -> `ResultSet` with `cast_values`). Guide §138, SPEC §10.12, `loco-orm/tests/mi_features.rs` | see `decisions/D250.md` |
| D229 | Unit MG: migration DDL remainders (guide §125, SPEC §10.11, `loco-orm/tests/mg_features.rs`). Built: `if_exists` / `if_not_exists` on tables, columns, checks, references and join tables (the inverse does only what the call did); unique and exclusion constraints (PostgreSQL, Rails default names, `using_index`, deferrable); table, column and index comments with reversible `change_table_comment` / `change_column_comment` and their dump; `validate_foreign_key` / `validate_constraint`; bulk `change_table` (one `ALTER TABLE` on PostgreSQL); table-name affixes, a renamable ledger table and `ar_internal_metadata` with `Migrator::environment`. Misuse that a type rules out is a compile-fail probe. Migration file copy and scan, model-level table-name affixes and the protected-environment errors are known gaps | see `decisions/D229.md` |
| D226 | Unit BN: first measurement of KPI 17 (loco-orm / raw sqlx). `loco-orm-bench/run.sh DIR` writes bench.json; first result `kpi17/bench-1.json`, audited and corrected `kpi17/bench-2.json` (use this one). Raw sqlx is given loco-orm's SQLite settings and no ping-on-acquire so the ratio measures the ORM. Details `decisions/D226.md`. | The KPI must compare like with like; sqlx defaults (synchronous=FULL, ping per acquire) made loco-orm look 2-7x faster than the floor. |
| D235 | Unit DT: delegated types and association remainders. Built: `#[delegated_type(role(A, B), over = field)]` over a `#[morph_to]` field (typed `<Key>Class`/`<Key>Built`, `<role>_types/_class/_name/build_<role>`, per type scope, `is_x`, `x_id`, `x(db)`, `Model::DELEGATED`); typed instrumentation (`StatementEvent::operation/is_async/lock_wait`, `Db::on_instantiation`, `exec::AsyncLoad` wrapper executor, no task-local); `#[morph_to(.., touch = col)]`; `RelationInfo::foreign_key_columns`; `query_constraints` on a relation is Rails' error at compile time. Rows: delegated_type 13, async-load 7, instrumentation 8, eager-load-join 4, query-constraints 2, polymorphic 5, inverse-of 2; gaps `morph-custom-columns`, `polymorphic-alias`, `callback-instance-state`. See `research/orm-eval/state/decisions/D235.md`. | Unit DT brief |
| D230 | Unit QL: query logs (`loco_orm::query_logs`: per-`Db` `QueryLogs`, closed `Tag` enum plus typed custom tags, context carried by a `Db` handle), `annotate` on `update_all` / `delete_all` and Rails-exact comment sanitising, `StatementCache` (render once, typed `Param` slots), index-aware `unique` (schema reflection, `Statement::internal`); annotate, query_logs, statement_cache, bind_parameter and unique-index rows (guide §126) | see `decisions/D230.md` |
| D246 | Unit SC: default scopes and named-scope composition. `#[model(default_load = [rel, ..])]` gives a model a typed default load list (`Model::DefaultLoads`) that `Model::query()`, `filter()` and `none()` start from (Rails `default_scope { includes(..) }`); `unscoped()` and `Query::unscope_loads()` take it off; a default scope may join through `requery`. 21 gap rows ported, the rest gapped with updated reasons. Guide `## 134.`, `decisions/D246.md`. | A default scope is applied once per read (record, create shape, preload); the owner-first order fix is single-hop only; see `decisions/D246.md` Round 2. |
| D279 | Unit SC: `none` is a flag on the query (`SelectAst.none`, Rails `@none`), not a filter term. `invert_where` and `unscope(Where)` cannot lift it; `merge` and `and` carry it, `or` keeps it only when both sides are none; reads and bulk writes (`delete_all`, `update_all`, `touch_all`, `force_delete_all`) check it before the statement is built, so they send nothing and answer `0`. The `(1=0)` term stays for `to_sql`. | `none().invert_where().delete_all()` rendered `NOT (1=0)` and wrote every row; `loco-orm/tests/sc_none_features.rs`, `decisions/D246.md` (none is a flag). |
| D249 | Unit VI: validation and error-message remainders. Built: `#[transient(decimal(precision, scale))]` with `DecimalInput`/`DecimalCast` and `range(.., digits = n)`; `Error::NotFound` with a `lookup` (Rails `RecordNotFound` message) from `find`/`find_many`; an empty `Cond::any_of` renders `1 = 0`; public `Valid` (`check`, `check_in`), `Children::on(ctx)`/`message(..)`, `valid_in_with`, `validate_children_in`; `Messages::fallback(parent)` locale chain. Gapped with sharpened reasons: nested error objects (owner reference needs `dyn Any`), i18n format overrides, restrict-with-error messages, the `generate_message` seam. Guide §137. | Typed values, no ambient locale or global backend (SPEC §1.1); a feature whose Rails assertion needs `dyn Any` or a mocked class method stays a gap with its reason in GAPS-PP.md. |
| D251 | Unit KQ: `#[model(query_constraints = (a, b))]` (a row address for `update` / `reload` / `delete` distinct from the key, nullable columns matched `IS NULL`), nullable composite key components (`KeyPart`), `PartialRow::related` (a relation read from a create shape); 10 rows ported, 6 `na(R17)` under D205, the rest gapped with slugs (`query-constraints`, `composite-key-polymorphic`, `composite-key-key-change-cascade`, `has-one-through-many`, `unloaded-relation-value`, `unsaved-owner-relation`); guide §139 | see `decisions/D251.md` |
| D243 | Composite keys end to end (CK round 2): `through` writers over composite hops (`push`, `create`, `replace`, `delete`, `clear`), a key order independent of the struct's field order, nullable constraint columns read through a model keyed by the table key, `na(R17)` for the arity / scalar-id / subquery rows with trybuild probes. | the remaining composite-key rows of the Rails suite; see `decisions/D243.md`. |
| D271 | Unit BM (coordinator-approved): `oracle::check_today(key, text)` for Rails' `assert_equal Date.today.to_fs(:db), ..` (quoting_test L56, L221). Rails does not mark `Date.today` volatile, so the trace holds the recording day and `check` passed only on that day. The recorded row must be a passed `assert_equal` of equal `YYYY-MM-DD` texts (so a re-recorded trace of another shape fails loudly); the port's text must have that format and equal the date of the harness clock (`cx.db().now()`, so a `travel` still holds); the recorded value is not compared because Rails' `Date.today` depends on the day of the recording; `ORACLE_PERTURB` moves the expected day by one. Not a protected file (`src/oracle.rs`), own commit. | Guide §142. |
| D267 | Unit BM, recorder fix for D265 (committed together with the oracle.rs borrow fix in fda286b; the split the reviewer asked for needed a force-push, which this session could not do): `oracle/lib/oracle_common.rb#call_site` maps an assertion's line in the file where the test method is defined. Identical for ordinary tests, so no existing trace changes. The two D265 adapter traces were re-recorded and `oracle/TRACES.sha256` updated (same 2 files) | see `decisions/D255.md` |
| D265 | Unit BM, protected files only (coordinator authority): Rails traces for `adapters/sqlite3/json_test.rb` (SQLite) and `adapters/postgresql/json_test.rb` (Postgres), added to `oracle/inscope.tsv` (+2) and `oracle/TRACES.sha256` (+2). They serve the 17 `json_shared_test_cases` port rows, which Rails runs inside those classes (the shared file records 0 tests, D257); this does NOT bring the adapters area into scope, the other rows of those files stay out. The harness reads the shared rows from them (`trace_rel`, src/oracle.rs, separate commit) | see `decisions/D255.md` |
| D257 | Unit BM, protected files only (D253 authority): Rails traces for the 27 `misc` and `serialization` test files recorded on SQLite and Postgres at v8.1.4.1. `oracle/inscope.tsv` +27 rows (19 misc, 8 serialization), `oracle/TRACES.sha256` +54 lines (27 sqlite, 27 postgres); `ratchet.py check` passes. `json_shared_test_cases` and `reload_models_test` record 0 tests (shared module, no test bodies). No mappings.toml or reasons.toml change | see `decisions/D255.md` |
| D255 | Unit BM (D253): `misc` and `serialization` brought into scope. 543 rows triaged: 158 port, 9 compile-fail, 133 deferred (cache-key 55, to-param 18, serializable-hash 13, log-subscriber 13, secure-password 10, ...), 243 na (R09 132, R17 21 under D205, R11 21, R07 18, R13 14, R10 13, R04 12, R14 7, other 5) | see `decisions/D255.md` |
| D242 | Unit HY: manifest and test hygiene for KPI 2. 60 `port`/`compile-fail` rows with no test or probe written (28 ported, 21 gaps, 2 `na(R17)`, 4 probes by id, 5 MySQL-only `na(R15)`); 120 rows Rails skips on one dialect get `dialects = [..]`; ten all-skip rows with only opaque or volatile recorded values become the gap `oracle-opaque-value`; touch cascade boxed. Rule: a row Rails skips on a dialect is not applicable there. | see `decisions/D242.md` |
| D260 | Unit HY, third slice (guide §143): `reflection-runtime-options` (`Model::relation_infos`, `RelationInfo::{validates, autosave}`), `belongs-to-required-fk` (opt-in typed `required` / `required = always` on `belongs_to`: existence `SELECT` in the validation phase, only when the key is new or changed; `ErrorKind::Required`, "must exist"). | see `decisions/D260.md` |
| D240 | Unit DY: dirty-tracking remainders and small query features (guide §131, `loco-orm/tests/dy_features.rs`). Built: `Changes::rekey` (key assignment, composite too), cloneable changesets, `Saved::rolled_back` / `and_then`, create-shape `changes` / `attribute_change`, `association_changed` / `association_previously_changed` / `BelongsToOf::set_saved`, `touch_saved`, `Db::raw_connection` / `Transaction::raw_connection`, `optimizer_hints`, `sanitize_like` / `LikePattern::literal`, `timestamps().index()`, `foreign_key_columns`, a compile error for `query_constraints` on has_many / has_one | see `decisions/D240.md` |
| D256 | Protected change (unit AT, authorized by coordinator D253, reviewed alone): `loco-orm-conformance/oracle/inscope.tsv` gains 29 `attributes` test files (139 -> 168 lines) and `loco-orm-conformance/oracle/TRACES.sha256` gains 58 lines (29 SQLite + 29 Postgres traces, additive only, no existing line changed; `sha256sum -c` clean). Traces recorded with the pinned Rails v8.1.4.1 oracle, two seeds per file, 0 failures/errors/skips in all 58 runs. No mappings.toml or reasons.toml change. | D253 moves the `attributes` areas to scope "in" (D61, D125 procedure); the traces are the expected values for those rows. |
| D254 | Unit AT: the `attributes` area (29 Rails files, 582 rows) moves to scope "in" (coordinator D253, D61). Triage under D66/D67 and the closed reason list; ports follow. Traces and protected files: D256. | see `decisions/D254.md` |
| D266 | Unit VI: precision rows and the attributes API. Built: `#[column(precision = n)]` (truncation on assignment, n ≤ 6), `Attr<T: AttributeType>` with `IntegerAttr`/`FloatAttr`/`StringAttr`/`DateTimeAttr`, `#[column(initial = f)]` (also on transients) and `Model::column_defaults()`. `Model::attribute_names()`. Gapped: `attribute-type-objects`, `dump-precision-nil`; `na(R17)`: class-inheritance overrides, time-zone-aware attributes, in-place mutation. See `research/orm-eval/state/decisions/D266.md`. |

## D61 — Absent is a gap, not an exclusion (supersedes D60; reopens D47 and SPEC §11/§12 exclusions)

Owner correction, 2026-12-02. The owner's mandate excludes only: *implicit* lazy loading (Deref or an ambient load on attribute access), dynamic finders, an ambient connection, `dyn Any`, and string column names. Every other "not provided" item in SPEC §11/§12, plus D47 (no HABTM), was a choice made by the coordinator or F1. Several of them copied limits of today's Sea-ORM-based Loco. Those items are **capability gaps**, not exclusions.

- From now on, `na` covers only cases that are meaningless in Rust: R02, R03 (string or hash as the subject), R09, R12, R15, R16 and R19. R17 needs a Ruby-only behaviour that cannot have a typed equivalent.
- Rows under R01, R05, R06, R08, R10, R11, R13, R14 and R18, and the R17 rows based on D47, D53 or the SPEC, are re-triaged as `port` (expressible today, e.g. R01 by an explicit load) or as `deferred(<feature>)`.
- SPEC v1.1 backlog. Each of these is to be designed typed, not refused:
  - HABTM;
  - STI as a closed enum;
  - default scopes as an explicit, typed scope;
  - readonly records;
  - autosave and nested attributes as explicit typed graphs;
  - dirty tracking;
  - store and serialized columns as typed JSON;
  - encryption;
  - instrumentation and explain;
  - strict loading.

## D62 — F2 deviations accepted (SPEC patch)

F2 proposed 12 deviations from SPEC.md. Accepted:
- 1: the load set is a cons list.
- 2: per-column is-set bounds.
- 4: rustc's own "no method" text for p5 and p4 set-twice.
- 6: Option<&str> is not accepted by nullable setters.
- 7: join_on turbofish.
- 8: `&`/`|` widen the scope tuple.
- 9: the derives.
- 11: Replica blocks typed writes only.

Documented in the guide:
- 10: module-level models; the Changes trait in the prelude.
- 12: SQLite `:memory:` single-connection deadlock while a transaction guard is held.

Changes:
- 3: the SPEC §15 p4 example is amended to match the canonical probe.
- 5: NOT NULL setter given `None` must print p6 wording. It is added to the fix round, not accepted.

## D63 — Changes the compiler forced in F2b (accepted)

1. Each column gets inherent `eq/ne/gt/…` methods with a literal p1/p7 message, because `{T}` prints the full path.
2. Loaded accessors go through `SameSet`, so p5 is E0277; `Load` and `LoadSet` need `'static`.
3. A `Present` guard trait sits on the NOT NULL change setters.
4. `#[diagnostic::do_not_recommend]` is on two `Within` impls, which keeps p3 at 30 lines or fewer.
5. Crate-level clippy allows, as F2b listed. Each is reviewed at G1, and none is a runtime-lint exception.
6. The layer map follows the real modules. `query` sits above `model`, `load` and `write`; it builds them. `types` may name the driver `Row` only through the driver module's re-export. `layers.py` RANK is updated to match, and the SPEC §1.3 module list is patched.

## D64 — model, load and query share one layer (amends D63.6)

`Model`'s default methods (`query`, `all`, `find`, `count`) are the entry points onto `Query`. Meanwhile `Query`, `Load` and the fetch helpers need `Model` to decode rows. This mutual dependency is inherent to a trait with facade methods. Splitting it would only move the cycle.

`expr`, `scope` and `write` also name the `Model` and `Column` traits. So the whole typed surface is one API layer of equal rank: query, model, load, write, expr, scope and raw. The layer check still guards the boundaries that matter: API > exec > driver > render > ast > types > error. The rules that matter are unchanged: only `render` sees sea_query and only `driver` sees sqlx.

## D65 — G1 must-fix SPEC changes (F2c)

F2c fixed the 15 G1 must-fix items; verify 4 is green V0–V4. These SPEC changes come from it:

1. `raw::execute` on a `Replica` is a compile error. It was a runtime `ReadOnly`.
2. Transactions compose. `transaction` infers its error type, so no turbofish is needed. `transaction_as` names the error type. The `Transact` trait is implemented only for `Primary` executors. A nested `transaction` call opens a savepoint.
3. `Error::RolledBack` is returned when `commit` runs on a transaction marked rollback-only. A cancelled `commit` marks it rollback-only.
4. A rolled-back savepoint is rolled back with `ROLLBACK TO` and stays unreleased until the outer transaction ends. Its `after_commit` callbacks are dropped.
5. Bulk `update_all` and `delete_all` need a filter or an explicit `.all_rows()`. An empty `filter(None)` reaches run time as `Error::UnfilteredWrite`. It is a runtime error, not a compile error, because `Option<Cond>` is a value. Writes without any filter are still rejected by the type checker as before.
6. `#[model]` generates a nameable `PostChanges<T>` struct with inherent setters, and `Model::Changes<T>` names it.
7. A loaded row can be named as `post::With<(..)>` or `loco_orm::With<M, R>`, as well as with `loaded!`.
8. `find_by_or_not_found` and `.required()` turn `Option` into `Error::NotFound` naming the model.

## D66 — triage judges the asserted behaviour, not the Ruby spelling (after T2b, 23.2%)

T2b found the T1e re-sort over-corrected: 62 of 92 sampled port→deferred moves disagree with a blind reading. Rules, binding on every triage pass:

1. **Status follows what the test asserts.** Fixtures, setup and the instrument used to observe the result do not set the status.
   - A catalog read used to observe a DDL effect or a default read back is harness work (`raw::query`, `check_schema`). The row is port when the DDL or insert is in the SPEC.
   - `assert_queries_count`, `assert_no_queries` and `capture_sql` used to observe statement count or SQL shape are harness work: the conformance harness counts statements at the driver. The row is port. It is deferred(instrumentation) only when the subject is the notification API itself.
   - An STI subclass, a HABTM fixture or a collection write used only to set up data is rewritten as plain models and inserts. Only the asserted behaviour counts.
2. **Ruby syntax for a SPEC feature is port.**
   - `change_table` is a block of individual ops: port.
   - Association scopes and extensions are call-site refinements (`related(r).filter(..)`, §11.3): port when the asserted rows are expressible.
   - `counter_cache`, `touch`, `after_write` rollback, `after_commit`, nested `with()` through `has_one`, `morph_to` with a custom name, `batches` with a key filter or limit, `rel.any(cond)`, `in_order_of` and typed projections are IN.
   - RIGHT join is LEFT with the sides swapped. FULL join is NOT.
   - `find_by!` is `find_by_or_not_found` / `.required()`.
   - `avg` of a decimal returns `Decimal` (§3.1).
   - Uniqueness validates changed columns only (§6.8).
3. **na only when the subject has no Rust counterpart.**
   - Arel node identity, equality, clone and visitor internals are R12; R09 is not used for them.
   - `respond_to?` and method-missing are R09.
   - A string SQL fragment that is the subject is R03. Where the string is incidental and a typed spelling exists, the row is port.
   - Configuration knobs (query cache, isolation defaults, pool isolation), `annotate`, dirty tracking, acceptance and nested attributes are real features: deferred, never na.
4. **compile-fail when the type system rejects the misuse.** Examples:
   - insert into a `#[model(view)]`;
   - `ReadUncommitted` where not offered;
   - a lock on a `Replica`;
   - `last` on a keyless model;
   - a key changed in a changeset;
   - an out-of-range literal.
5. **SPEC.md wins over SPEC-CAPS.** SPEC-CAPS is fixed to match these rules.

D66 addendum: a `change_table` test that mocks the connection (`expect :add_reference ...`) asserts that the block op maps to a specific schema operation. loco-orm records migration ops (§10.6), so the mapping is observable as the recorded op list, and the row is port. A mock of a Ruby method with no recorded or SQL counterpart stays na(R09).

## D67 — triage rule gaps from T2c (18.6%; t1f rows 8.1%)

T2c shows D66 works where it was applied: the rows re-judged under it disagree 8.1%. Rows changed only by t1e disagree 39.8%, and untouched rows 15.9%. Of the 204 borderline rows, most fall into the gaps below. These rules close them, binding on all triage, alongside D66:

1. **Rollback state.** A test asserting Rails' in-memory restore after rollback (`id`, `new_record?` or `changes` back to their earlier values) is deferred(rollback-state). It is compile-fail only if the asserting Loco call itself does not type-check. This supersedes T2's reading.
2. **String and Arel as spelling.** A string fragment or Arel node that only spells a query the typed builder can build is setup, so the row is port. na(R03) and na(R12) apply only when the string or Arel API itself is asserted: parsing, quoting, node identity or visitor output for a node with no typed builder.
3. **A raw string rejected at run time** is na(R03), not compile-fail: the string is the subject, and Loco has no string entry point.
4. **Fixture-only features.** STI, autosave, scoping, dirty tracking, HABTM and nested attributes do not set the status when they only build the fixture. Classify by the assertion.
5. **A SPEC verb beats a SPEC-CAPS NOT row.** Examples are `no_touch`, `change().col(c + n)` and `related(r).delete_all`.
6. **Schema dump** (`schema.rb`, `structure.sql`) is deferred(schema-dump). It is not na: the owner did not exclude it (D61), so SPEC §11.4 says "not provided yet".
7. **Database-task tests that only assert a Ruby method was called** (`assert_called*`) are na(R09). The row is deferred(database-tasks) only when it asserts a database effect.
8. **`Migration[x.y]` compatibility.** If the assertion also holds for current behaviour, the row is port. na(R16) is only for version-specific legacy behaviour.
9. **`requires_new: false` nesting** is port. Loco joins an outer transaction by passing the same `tx` (§7), and a nested `transaction` call opens a savepoint (D65).

**Measurement plan (KPIS.md: KPI 3 is checked at each area gate).** No more corpus-wide re-sorts. Each Phase-2 area is re-judged under D66 and D67 just before its ports are written; writing the ports then tests each label against reality. KPI 3 is then measured on that area's sample at its gate. G1 records the current state: 18.6% corpus-wide, 8.1% on rows judged under D66.

## D68 — SPEC ambiguities resolved (SPEC-CAPS list, `spec-ambiguous:` tags, guide-alignment DX)

Rails behaviour unless it needs runtime typing. Each item is patched into SPEC.md and tagged `D68.n` there.

1. §3.3: `Cond::raw` points to §4.12 (raw SQL), not §4.11.
2. §2.7, §4.6: `Model::record()` returns `Whole<Self>`; `Record` names only the instance-method trait.
3. §6.1, §4.2: `Query<M>::first_or_create(new, db) -> Result<(M, bool)>`, bounded `Executor + Suits<M::Write>`; `first()` by key order, else `create` with its validations and hooks.
4. §6.7: `trait SoftDelete: Record { restore(self, db) -> Result<Self>; force_delete(self, db) -> Result<()> }`; restore runs update hooks without validation; force_delete is a plain `delete`.
5. §10.4: `Migrator::on_event(self, Fn(&Event) + Send + Sync + 'static) -> Self`; `Event` is a non-exhaustive enum of migration and operation start/finish.
6. §10.4: versions need not be contiguous; `up_to(v)`/`down_to(v)` take any `v` (applied ≤ v, reverted > v).
7. §6.3, §11.2: `update_column` runs no hooks, as Rails: new `Changes::skip_hooks()`; counter caches and parent `touch` still follow the static `Write` kind.
8. §4.1: `reverse_order` flips each term and swaps nulls first/last; unordered means key DESC; unordered and keyless is `Error::Unsupported` at the terminal.
9. §4.10: `batches` honours `limit` (caps the rows walked) and `offset` (skipped before the first batch).
10. §4.2: `count` honours `limit`/`offset` through `COUNT(*) FROM (…)`.
11. §4.4: joining a `through` relation emits a join for each link, but only the target enters the scope. Rails `eager_load` is `join` + `with`.
12. §5.1: `through`/`source` may be `through` relations to any depth, loaded in one statement. It is many if any link is many, and `has_one` over such a chain is a compile error. Duplicates are kept unless `distinct` is set.
13. §6.6: `dependent = delete` is one `DELETE` without child hooks (Rails `:delete_all`); per-child hooks stay deferred(dependent-child-hooks).
14. §6.6: the orphan sentence after D54 is merged into its paragraph.
15. §6.6: `counter_cache` on `#[morph_to]` needs the column on every target. A cached count is read as a field, and `with_count`/`count_for` always run `COUNT`.
16. §4.2: `delete_all` with joins, `offset` or `Grouped` (group_by/having) renders `key IN (SELECT key …)`; `distinct` and preloads are ignored; `M: Writable` (no `delete_all` on a CTE or view: compile error).
17. §6.8: `ValidationErrors::on<C: Column>(column)` is typed (§1.3 rule 5). The code has no `on` yet; `add`/`single` keep string field names for non-column errors such as `page`.
18. §6.8, §6.3: every rule takes `message =`. `validate()` exists on `NewPost<Ready>` and `Changes<M, OneRow<M>>`, and runs synchronously every rule except `unique`, which runs only in the write.
19. §6.8: `unique` compares `None` with `IS NULL`, so a second NULL fails (Rails); `unique(allow_null)` skips the check.
20. §6.9: a `before_*` hook's `Err(e)` halts the write before validation and is returned unchanged (Rails `throw :abort`).
21. §2.7, §6.2: empty input sends nothing. `find_many([])` gives `Ok(vec![])`; for `insert_many`/`upsert_many`, `run` gives `Ok(0)` and `returning` gives `Ok(vec![])`.
22. §6.2, §6.8: `upsert_many` validates every row; `insert_into` (values from a query) does not.
23. §3.2 (tags `§1`): an out-of-range key or value does not type-check. An in-range miss is `NotFound`/`None`/`false`, with no range pre-check.
24. §4.2, §11.1: `first_n(n, db)` and `last_n(n, db)` are Rails `first(n)`/`last(n)` with SQL `LIMIT`; `last_n` returns rows in query order.
25. §3.2: the constant-false short-circuit does not apply to an aggregate `Select` without `group_by`, which is sent because it returns one row. `count` on a constant-false filter returns 0 locally.
26. §4.3 (DX): the sort term is `loco_orm::Sort` (was `Order`), and it is not in the prelude, so an app model named `Order` glob-imports cleanly.
27. §2.5, §6.3 (DX): `OneRow` and `ManyRows` are exported at the crate root, so `PostChanges<OneRow<Post>>` / `PostChanges<ManyRows>` can be written. Only `change()` constructs them. The SPEC's `Changes<M, One/Many>` is renamed to match.

## D69 — G1 coherence review: one spelling per operation (12 must-fix items)

Source: `state/review/G1-coherence.md`. Every public API change is listed old -> new. Each item is patched into SPEC.md and tagged `D69.n` there; the guide and the code agree with it.

1. Guide wording (D61). A gap the owner did not exclude reads "Not yet implemented — planned (deferred: <feature>)" and shows today's workaround. "Not provided" is kept for the five owner exclusions only. No API change.
2. Loaded rows (amends D65.7). `loco_orm::Loaded<R, N>` -> `loco_orm::Include<R, N>` (the preload spec, never a row). `Preload::Loaded` -> `Preload::Spec`. The loaded row has one public name, `post::With<(post::author, ..)>`; `loco_orm::With` and the generated `LoadedPost<L>` are `#[doc(hidden)]`. The `loaded!` macro is struck.
3. Changesets (amends D62.10, D68.18, D68.27). `OneRow<M>` -> `OneRow` (unparameterised); `PostChanges<OneRow>` / `PostChanges<ManyRows>` are the names; `write::Changes<M, T>` is `#[doc(hidden)]`. `Record::change` returns `Self::Changes<OneRow>`.
4. `none` has one meaning. `R.none()` (NOT EXISTS on a relation) -> `R.missing()`. `Model::none()` stays the empty query. The planned folds are `Cond::all_of` / `Cond::any_of` (were `Cond::all` / `Cond::any`), so `all`/`any` stay a terminal and a relation predicate.
5. Binary conditions. `both(a, b)`, `either(a, b)`, `on(..)`, `Cond::and`, `Cond::or` removed -> the operators `&`, `|`, `!`, which also join conditions of different scopes.
6. Raw SQL and keyset (amends D66.2). `raw::sql(text)` and `raw::execute(text, db)` removed -> `raw::execute(text).bind(v).bind_null().run(db)` (`db: Primary`, returns rows affected) and `raw::query::<T>(text).bind(v).bind_null().all(db) / .first(db) / .one(db)` (`T` a model or a tuple, any `Executor`). `#[derive(Row)]` and `Cond::raw` stay planned (deferred: raw-typed). Keyset terminal `fetch` -> `page` (and `all`); keyset stays planned (deferred: keyset-pagination).
7. Finders (amends D65.8). `Model` gains `first`, `last`, `one`, `exists`, `paginate`; `Keyed` gains `ids`; `Query` gains `find_by`. `Keyed::find_many<K: IntoIterator>(keys, db)` -> `find_many(keys: impl IntoIterator<Item = Key>, db)` (no turbofish). `find_by_or_not_found` removed -> `.required()` on any `Result<Option<_>>` (model or loaded row), the one bang spelling. New reserved field names in `#[model]`: `first`, `last`, `one`, `exists`, `paginate`, `ids`.
8. Guide fixes from the review (examples match the code; headings unchanged). No API change.
9. Every guide feature that is not in the kernel carries a planned tag naming its deferred feature. No API change.
10. Validation errors (amends D68.17). `ValidationErrors::single(field, msg)` and string-keyed `add(&str, msg)` -> `add(column, msg)` typed by `Column`, `add_base(name, msg)` for errors not about one column (for example `page`), `on(column) -> impl Iterator<Item = &str>`, `new`, `is_empty`, `iter`. `Violation.table`, `Violation.column` and `Error::*.column` are names the database reported: output data, allowlisted by name in `api_scan.py` (`DB_REPORTED`), not an input path for stringly columns.
11. Transactions. `Atomic` -> `InTransaction`. Closure `Transaction::savepoint(f)` / `Savepoint::savepoint(f)` removed -> `tx.transaction(f)` / `tx.transaction_as(f)`; guards are `begin` / `begin_savepoint`. `Transact` is exported at the crate root. `transaction_with(options, f)` is planned only (deferred: tx-options).
12. Surface. `#[doc(hidden)]`: `exec::{Suits, WriteKind, SingleStatement, MultiStatement, BoxFuture}`; `load::{Here, There, Cardinality, One, OptionalOne, Many, Load, LoadList, LoadSet, Preload, With}`; `expr::{Assign, AssignExpr, Operand, Present, Value, Summable, Maybe, Optional, Plain, ByExpr, ByRecord, BySort, IntoCond, IntoExpr, IntoOrder}`; `write::{Changes, Set, Unset}`; `types::{Bind, LogicalType, Nullability, truncate_micros}`, `SqlType::LOGICAL`, `SqlType::to_bind`; `model::{ColumnInfo, FoundRow}`; `query::Projection`; `raw::{FromRow, RawValue}`; `error::ErrorKey`; the `scope` module. The crate root is a superset of the prelude (adds `Compare`, `Text`, `Grouped`, `RelationOps`, `Transact`, `InTransaction`, `Include`, `OneRow`, `ManyRows`). Sealed: the `Executor` family, `Transact`, `Required`; `Compare`, `Text` and `RelationOps` are blanket-implemented; macro-implemented traits keep hidden `__` methods. `api_scan.py` gains the `unguided` rule: every visible public item must be named in `loco-orm/docs/guide` (`UNGUIDED_OK` is empty).

## D70 — How G1 exit item 2 is measured (error length)

PLAN G1 exit item 2 says a probe's error must be at most 30 lines. Here that means the first diagnostic rustc prints, which is what a user reads. Across the 78 ui cases, the first diagnostic runs 10–33 lines including its trailing blank line. rustc repeats one diagnostic for each span in the expression. The worst case is `p4_missing_all`: 6 copies and 116 lines in total. That repetition is outside the macro's control, short of moving the required-column check from the `create` bound into a type the expression names only once. This is logged as a DX follow-up (dx-p4-repeat), not a G1 blocker. `p3_desc_order_unjoined` leads with a raw trait bound (`Sort<User>: IntoOrder<Post, _>`) instead of the scope message; this is also a follow-up (dx-p3-desc).
kpi.py now reads the trybuild results from the sqlite libtest log and no longer counts `layers: ok` as a hit. KPI 5 reads 80/80 and KPI 6 reads 0 hits, as of verify 8.

## D71 — W1 query core: subqueries, locks, set operations, CTEs, same-scope conditions

Source: Phase-2 W1 (PLAN §W1, G2 exit). Each item is tagged `D71.n` in SPEC.md §3, §4 and §13; `docs/guide/querying.md` teaches every new public name (api_scan `unguided`).

New public API: `Cond::all_of`, `Cond::any_of`; `Query::{reverse_order, to_sql, for_update, for_no_key_update, for_share, for_key_share, union, union_all, intersect, except, with_cte, correlate, cte, recursive_cte}`; `Select::{reverse_order, to_sql, union, union_all, intersect, except}`; `Locked` with `skip_locked`, `nowait`, `to_sql`, `all`, `first`, `one`, `find`; `Correlated` with `filter`; trait `InQuery` (`in_query`, `not_in_query`; blanket over `Compare`, in the prelude); free functions `exists`, `not_exists` (prelude). Hidden plumbing: `Lockable`, `Subquery`, `ValuesOf`/`Exact`/`Optional`, `Shaped`, `scope::{ScopeKey, SameKey, Union, Bool, True, False, H, Q0..Q3, End, Never}`.

1. Same-scope conditions (dx-cond-scope). `Cond<A> & Cond<B>` and `|` are `Cond<Union<A, B>>`: `A` when both are the same model, `(A, B)` otherwise. Sameness is a type-level key, `#[model]` emits `ScopeKey::Key` = FNV-1a 64 of the table name as 32 base-4 digit types; non-model scopes (`()`, tuples, `Opt`, `Agg`) have key `Never` and never merge. No specialisation, no `TypeId` (D61). `ok_w1_same_scope` proves `fn f() -> Cond<Post> { a & b | !c }`.
2. Folds. `Cond::all_of`/`any_of` (D69.4 names) start from `always()`/`never()`. Constant folding already in `expr` makes `any_of([])` an empty set: no statement. `exists`/`in_query` of a known-empty subquery fold to a constant; an `ORDER BY` without `LIMIT`/`OFFSET` is dropped inside a subquery.
3. `in_query`/`not_in_query` are on trait `InQuery` (blanket over `Compare`) so they need no change to the G1 `Compare` trait; they take a `Select<S, T>` or `Select<S, Option<T>>` whose `T` is the left side's type (`ValuesOf`, error first line "… is not a one-column select of `T`"). `.scalar()` stays planned (deferred: scalar-subquery).
4. `correlated::<O>()` (SPEC) is spelled `correlate::<O>()` — a verb, like `filter` — and returns `Correlated<O, S + O>`, not a `Query`, so it has no terminals by construction. `exists(correlated)` is `Cond<O>`; misuse is the p3 scope error. `Outer<O>` is not needed.
5. Locks return `Locked<M, S, L>`: only `all`/`first`/`one`/`find`, bounded by hidden `Lockable` (Db, Connection, Transaction, Savepoint). `Replica` is a compile error ("`Replica` cannot take row locks"). Added `for_no_key_update`/`for_key_share` (PG strengths; Rails `lock("FOR NO KEY UPDATE")`). With joins: `FOR … OF <table>`. SQLite and locks on distinct/grouped/derived/compound selects are `Unsupported` (sea-query's SQLite builder drops locks silently — capability check).
6. Set operations accept arms of any scope and loads for the same `M` and return `Query<M, M, L>` wrapped as `SELECT … FROM (a UNION b) AS m`, so filter/order/count/paginate keep working; on `Select<S, T>` the row type must match. Ordered/limited arms are wrapped (`SELECT * FROM (…)`); `INTERSECT` after `UNION`/`EXCEPT` wraps the left part so SQLite and PG agree (PG binds INTERSECT tighter). `update_all`/`delete_all` on a compound are `Unsupported`.
7. CTEs without `#[cte]`: any `#[model]` is a CTE shape (`Shaped::Row`, emitted by the macro unless a field is a morph); `Query::<M>::cte(Select<S, M::Row>)`, `recursive_cte(base, |this| step)`, `q.with_cte(&cte)` (de-duplicated by name). `#[cte]`/`#[derive(Row)]` and write-forbidding stay planned (deferred: raw-typed).
8. `to_sql(dialect)` returns `Result<String>` (SPEC had `(String, usize)`): rendering can fail with `Unsupported`, and the bind count is not useful in a log. `reverse_order` on an unordered keyless `Select` is a deferred `Unsupported` at the terminal (`SelectAst::pending`). `explain(db)` stays planned (deferred: explain).
9. `render/PANIC_AUDIT.md` lists all 94 sea-query 1.0.2 non-test panic-family sites (PLAN says 90 `panic!`/`unimplemented!`; the extra four are `unreachable!`/`todo!`/`assert!`/`assert_ne!`): 93 unreachable, 1 guarded (empty `WITH`). A guard unit test fails if `render` names any API that reaches them. The 34 DDL sites are owned by W4 and must be re-audited at merge.
10. Not in W1: keyset pagination (stays deferred: keyset-pagination), `RIGHT JOIN` as an API (write it as the swapped `left_join_on`, SPEC §4.4), `FULL JOIN`, `.scalar()`, `explain`.

## D72 — W4 migrations (I4): the shipped surface and what SPEC §10 learned

Wave W4 implements SPEC §10, §7.7 and §11.4 in `loco_orm::migrate` (layer rank 6, beside the API layer, in `scripts/orm/layers.py`). DDL is built as an AST (`ast::ddl`), rendered in `render::ddl`, run through the sealed `Executor`. No sea-orm, no sea-orm-migration, no new dependency. Each item is tagged `D72.n` in SPEC.md.

1. Public API (new). `loco_orm::migrations!` (macro: one `pub mod` per `m<YYYYMMDD>_<HHMMSS>_<name>`, `pub fn all() -> Migrations`; a repeated version is a compile error naming both modules). `migrate::{Change, Migrations, Migrator, Schema, TableBuilder, ColumnBuilder, IndexBuilder, ForeignKeyBuilder, ReferenceBuilder, ChangeColumnBuilder, ChangeNullBuilder, DefaultValue, OnDelete, Collation, Columns, Direction, Applied, Status, State, Mark, Event, Drift, DriftKind}` and `migrate::prelude` (`Change, Schema, Migrations, Direction, DefaultValue, OnDelete, Collation, Columns, Dialect`). `Db::check_schema::<M>()`. `Migrations::{new, add, len, is_empty, check_reversible, operations}`; `Schema::{new, operations}` plus every §10.2 operation; `Migrator::{new, lock_timeout, on_event, up, up_to, down, down_to, redo, reset, status, repair, plan}`. `Collation::Named` holds a `String` (SPEC said `&str`). Error variants `Irreversible { version: i64, operation: String }` and `MigrationDirty { version: i64, completed_operations: u32 }` now carry the SPEC field types. `api_scan.py` exempts `loco_orm::migrate::*` from `str-name` (`STR_NAME_OK_PREFIXES`): a migration names tables no model describes.
2. `run(step)` / `run_with_down(up, down)` (async data steps inside the operation list) stay planned (deferred: migration-data-steps); `execute`, `execute_with_down` and `up`/`down` pairs cover data today. Schema dump stays planned (deferred: schema-dump, D67.6).
3. Operation recording (D66 addendum). `Schema` records one operation per call, `change_table` included (each inner call is its own operation), with a description (`add_column posts.title`) that `Schema::operations()`, `Migrations::operations(version, direction)`, `Event::OperationStarted` and `Error::Irreversible.operation` share. A migration with only `up` has an irreversible `down`.
4. Runner. Everything a call will run is recorded, checked and rendered before the first statement. PostgreSQL advisory-lock key includes `current_schema()`. SQLite: per-migration `BEGIN IMMEDIATE` with `busy_timeout = lock_timeout` and a re-check of the version row inside the transaction (a run-wide write lock would block the rebuild's `foreign_keys = OFF`). `reset` drops every table, view and enum type of the current schema, then runs `up`. `plan` covers the whole list from an empty (Up) or full (Down) schema, with `-- <version> <name>` headers and ` (outside a transaction)` where `concurrently()` or `transactional() == false` applies.
5. SQLite rebuild. `PRAGMA foreign_keys = OFF` before `BEGIN` (only for a migration that rebuilds), `PRAGMA foreign_key_check` before `COMMIT` -> `ForeignKeyViolation` and rollback; views naming the table are dropped and recreated. Tables changed by `execute` (ALTER/CREATE/DROP naming them) -> `Unsupported { feature: "rebuilding a SQLite table changed by execute()" }`; the migration is named by the event stream, since `feature` is `&'static str`. `add_enum_value` rebuilds the tables whose `enum_native` column uses the enum. SQLite gets `loco_range_*` / `loco_len_*` CHECKs for 16/32-bit integers and limited strings; the driver maps their violations to `ValueOutOfRange` / `ValueTooLong`.
6. Schema check. `check_schema` reads `information_schema` (PostgreSQL, `current_schema()`) or `pragma_table_info` (SQLite, types compared by affinity family). Columns Loco fills (`CREATED_AT`, `UPDATED_AT`) are never `DefaultMismatch`. The guide's "planned (deferred: schema-check)" and "(deferred: migrations)" markers are removed; `docs/guide/migrations.md` is the new chapter and maps the 53 Rails migrations-guide headings in `guide-coverage.toml`.

## D73 — Statement instrumentation (`Db::on_statement`) and bind-aware SQL conformance

Source: D61 backlog ("instrumentation"); the conformance harness scraped sqlx's `sqlx::query` tracing events and saw no bind values, so `bind-vs-literal` accepted any placeholder for any literal. SPEC §7.8.

1. Public API (new). `Db::on_statement(Fn(&StatementEvent))`, `ConnectOptions::on_statement`; `StatementEvent::{sql, binds, dialect, elapsed, rows_returned, rows_affected, error, is_transaction_control}`; `Value` (`#[non_exhaustive]`, 16 variants, `as_i64`, `as_str`) at the crate root, not in the prelude; `to_sql_with_binds(dialect) -> Result<(String, Vec<Value>)>` on `Query`, `Select`, `Locked`. `Bind::to_value` is `#[doc(hidden)]`. No `dyn Any`; no sqlx type in the surface.
2. Layering. The hook is `exec/instrument.rs` (exec, rank 5): every `Executor` implementation wraps its driver call. Driver-sent `BEGIN`/`COMMIT`/`ROLLBACK` are synthetic control events; a dropped open transaction reports `ROLLBACK` from a drop guard. Migrations run through `Connection`, so DDL is covered without touching `migrate`.
3. Events fire after completion with the outcome (rows returned, rows affected, or the mapped `Error`); hooks are synchronous and permanent. Unencodable binds are refused before sending and not reported.
4. Conformance. `loco-orm-conformance` captures through the hook (the tracing subscriber and the `tracing`/`tracing-core` dependencies are gone). `Sql` carries `binds` per statement. `bind-vs-literal` holds only where the value bound at each placeholder equals the Rails literal (numbers by value, strings by content with date/time spellings folded, `NULL`/`TRUE`/`FALSE`, SQLite `1`/`0` for booleans); a fragment window counts the placeholders before it. Where Rails recorded binds (Active Record traces) and the placeholder counts agree, the values must match too.
5. Findings. One equivalence no longer held: `arel__attributes__attribute__test_gt_should_accept_various_data_types` L99. Rails compares the DATE column with `Time.now` at recording time; the port bound midnight of that day and passed only because values were never compared. L99 is no longer checked and its entry is removed. A planted off-by-one bind (L75, `10` -> `11`) passed before this change and fails after it.
6. Diagnostics. The `Value` variants `Decimal`, `NaiveDateTime` and `Json` share names with the types they hold, so rustc no longer prints those types by their short names in the "other types implement" help lists. Seven p6 ui snapshots are re-blessed; only those help lines changed, the first diagnostic of each case keeps its line count.

## D74 — Bulk-port findings: three new closed equivalence reasons, harness-owned schema gaps, gap-building units

Source: arel bulk ports (cycle 2). 147 arel rows left as gaps in GAPS-PP.md; many are not ORM gaps.

1. PLAN §5.4's closed reason list gains three entries, each with a structural check in `loco-orm-conformance/src/sql.rs`:
   - `star-vs-columns`: Rails projects `"t".*` or `*`; Loco lists every column of the same table(s), in schema order. Checked against the harness schema (`arel_schema.sql` / model `COLUMNS`), never a subset.
   - `not-equal-spelling`: `!=` and `<>` are the same operator in SQL-92 and both dialects; normalised by the tokenizer.
   - `result-type-cast`: Loco wraps an aggregate in `CAST(.. AS <declared Rust type's SQL type>)` (`SUM` -> `BIGINT`, `AVG` -> `DOUBLE PRECISION`) so the decoded type is fixed across dialects (SPEC §6). Allowed only around `SUM`/`AVG`/`MIN`/`MAX`/`COUNT` whose argument matches token for token.
   Arel's `SELECT FROM` (no projection) is visitor output with no typed builder: na(R12).
2. Tables or columns Rails' arel tests use that the harness schema lacks (`comments`, `bar`, `users.age`, `products.tags`) are harness work: add them to the arel schema and models, not gaps.
3. Real ORM gaps are built, not excused (D61), by two units: Q (query: native `ILIKE`/`NOT ILIKE`, `ESCAPE`, `IS [NOT] DISTINCT FROM`, projection alias, `CASE`, `concat`, window functions and aggregate `FILTER`, bitwise operators, a typed integer view of key columns for arithmetic and `sum`, plain/partial/multi-row insert without `RETURNING`, `update_all`/`delete_all` with limit/order via a key subquery, PostgreSQL array columns with `@>`/`&&`) and M (migrations: recorded-op arguments, `change_table` `change`/`change_default`/`change_null`, `references(..).foreign_key(false)`, index `length`/`desc`, `Migrator::current_version`). Then a re-port pass over the affected GAPS-PP rows.
4. Bulk porters use one worktree each with its own target dir (`scripts/orm/cargo.sh` picks it): a shared target let a porter's tests run against another worktree's manifest and traces.

## D75 — Unit Q: the query features of D74 §3, as shipped

Source: D61 (gaps are built), D74 §3, GAPS-PP.md area arel. SPEC §2.4, §3.1, §6.2, §6.3, §13; guide `querying.md` (§25–§30, and the sections on conditions, selecting and calculations); tests `loco-orm/tests/q_features.rs` (SQL snapshots for both dialects, the same constructs run on SQLite and PostgreSQL) and `tests/ui/q_*.rs` (15 compile-fail cases). `render/PANIC_AUDIT.md` carries a D75 re-audit: no sea-query panic site became reachable.

1. `ILIKE` / `ESCAPE`. `Text::ilike`, `not_ilike`: native `ILIKE` on PostgreSQL, `lower(x) LIKE lower(p)` on SQLite. The escape character belongs to the pattern, not the call: `LikePattern::new(p).escape(c)`, accepted by `like`, `not_like`, `ilike`, `not_ilike` (a `&str` is still a pattern). Deviation from a second `like_escape` method: one type, four methods.
2. `is_distinct_from` / `is_not_distinct_from`: native on PostgreSQL, `IS NOT` / `IS` on SQLite. Both sides may be nullable; the result is never NULL.
3. Projection alias. `expr.as_(Shape::column)` names a select-list expression after a column marker of the model the rows decode into (same type required), and `aliased(Shape::column)` refers to it in `order_by`. No string names (D61). Outside a select list an aliased expression is the expression.
4. `case().when(cond, value)…​.otherwise(value)` / `.end()` (nullable without an `ELSE`); branch types must agree. `concat((a, b, …))`: `||` on both dialects, NULL if any part is NULL.
5. Windows. `Window::new().partition_by(..).order_by(..).frame(Frame::rows|range|groups(Bound, Bound))`; `row_number`, `rank`, `dense_rank`, `lag`, `lead` are `WindowFn` and cannot be selected without `.over(window)`; every aggregate takes `.over(window)` and `.filter(cond)` (`FILTER (WHERE …)`, native on both). `count()` is now `Agg<()>` so it composes with both. Deferred: named windows (`WINDOW w AS`), `lag`/`lead` offsets and defaults, `ntile`, `first_value`.
6. Bitwise: methods of `Bits` on integer expressions, `bit_and`, `bit_or`, `bit_xor`, `bit_not`, `shift_left`, `shift_right`. Methods rather than `&`/`|` operators, which are taken by `Cond`. XOR is `#` on PostgreSQL and `(a | b) - (a & b)` on SQLite. No `%` (not asked for by a gap row).
7. `RawKey::raw()`: an `Id<M>` (or other key-typed) expression viewed as its integer type, for arithmetic, `sum` and the bitwise operators. SQL unchanged.
8. Insert without reading back. `Model::insert_many(rows).run(tx) -> u64`, `.returning(tx) -> Vec<Model>`, `.on_conflict_ignore()`; a single create shape has `.insert(db) -> u64`. `insert_many` needs a transaction (`InTransaction`) because it may send several statements: rows are grouped by their column list (never padded with NULL or DEFAULT) and cut at the dialect's bind limit. Timestamps are filled. Deferred: `returning_keys`, upsert (`ON CONFLICT … DO UPDATE`), `INSERT … SELECT`. Validations and callbacks do not run because the ORM has none yet.
9. `update_all` / `delete_all` on a query with `limit`, `offset` or joins: `WHERE key IN (SELECT key …)`, one statement, both dialects. A limit counts as a filter for `UnfilteredWrite`. Needs a single-column primary key; grouped, `DISTINCT`, set-operation, derived and CTE queries are `Unsupported`.
10. PostgreSQL arrays. `Vec<T>` for `bool`, `i16`, `i32`, `i64`, `f64`, `String`, `Uuid`; elements are never NULL. `Array::contains` (`@>`), `overlaps` (`&&`), `any` (`= ANY`). The typed API binds PostgreSQL's text form under `CAST($n AS t[])`, so render never builds a sea-query array value; `Value::Array` exists for raw binds and the statement hook. SQLite choice: the model compiles (one binary may serve both dialects) and every use returns `Error::Unsupported` — at render, bind, decode and `check_schema`.

## D76 — Unit M: migration gaps from the bulk ports (recorded ops, change_table changes, references without FK, index desc/length, current_version)

Source: D74.3 unit M; GAPS-PP migrations rows `command_recorder` (`test_invert_rename_table`, `test_invert_add_index`, `test_invert_change_table`), `change_table` (`test_change_changes_column`, `test_change_default_changes_column`, `test_change_null_changes_column`), `references_foreign_key` (`test_no_foreign_key_is_created_by_default`), `index` (`test_add_index` `length:`/`order:`), `migrator` (`test_migrator_rollback` `current_version`). Checked against Rails 8.1.4.1 `activerecord`. Tests: `loco-orm/tests/m_migrate.rs` (both dialects), `tests/ui/w4_change_default_without_from.rs`. Guide `migrations.md` §3.3, §3.6–3.8, §4.4, §5.1; SPEC §10.2–10.4.

1. Recorded operations expose their arguments. `Schema::recorded() -> Vec<RecordedOp>` and `Migrations::recorded(version, direction) -> Result<Vec<RecordedOp>>`; `RecordedOp` (`#[non_exhaustive]`) has one variant per SPEC §10.2 operation with typed data (`TableSpec`, `ColumnSpec` + `ColumnType`, `IndexSpec`, `ForeignKeySpec`, `CheckSpec`, `ReferenceSpec`), `Irreversible(Box<RecordedOp>)` for an op with no inverse recorded inside `revert`, and `UpOnly`. Each `Op` now stores its `RecordedOp` (and its inverse's); descriptions are derived from `verb()` + target and are unchanged. Deviations: it returns a `Vec`, not `&[..]` (builders are resolved lazily, when asked), and the string column type is `ColumnType::Varchar`, not `String`: a public variant named `String` makes rustc print `std::string::String` in full in every diagnostic of the crate (the D73.6 effect) and would have changed 16 unrelated ui snapshots.
2. `change_table` gains `t.change(col, |c| ..)` (+ `.from`), `t.change_default(col, from, to)` and `t.change_null(col, nullable)` (+ `.backfill(v)`), recorded as the existing `change_column` / `change_default` / `change_null` operations; SQLite uses the rebuild path; in `create_table` they are `Error::Configuration`. Deviations from Rails: `t.change_null` takes the backfill as `.backfill(v)`, not a third argument (one spelling with `s.change_null`); `change_default` always takes `from` and `to` — Rails' irreversible one-value form does not compile (ui case). A backfill now also applies when `change_null(.., true)` is reverted, as Rails' `invert_change_column_null` keeps the default argument.
3. `references(..)` / `add_reference(..)` `.foreign_key(false)`: column + index, no constraint (also recorded: `ReferenceSpec.foreign_key == None`). The default stays `true` per SPEC §10.3; Rails defaults to `false`. Kept because a key column that names another table's rows should be checked by the database; documented in guide §3.3 as a Rails difference.
4. Index `desc(col)` renders `"col" DESC` on both dialects (Rails `order:`). `length(col, n)` is recorded but never rendered: Rails emits it only in the MySQL adapter (`add_index_length`) and silently ignores it on PostgreSQL and SQLite, so rendering it would diverge from Rails, and failing would reject Rails-valid migrations. `desc`/`length` naming a column outside the index is `Error::Configuration`. `where_` (partial index) already existed.
5. `Migrator::current_version() -> Result<Option<i64>>` (Rails `current_version`): the highest applied version; dirty rows do not count, `Missing` (applied, no longer in the code) rows do. Deviation: `i64`, not a `Version` type — every other runner API takes versions as `i64`.

## D77 — Unit R1: migration schema DSL gaps (index names, limits, precision, foreign-key options, morph options, change_table removals)

Source: D61 (gaps are built), D74.3, D76; GAPS-PP migrations rows for `index`, `foreign_key`, `check_constraint`, `columns`, `change_schema`, `change_table`, `references_*`. Checked against Rails 8.1.4.1 `activerecord`. Tests: `loco-orm/tests/r1_schema.rs` (SQL snapshots and behaviour on both dialects; the guide's example verbatim). Guide `migrations.md` §3; SPEC §10.2–10.3. Join tables and the `Schema`-level polymorphic reference were moved to unit R2 by the coordinator. `recorded.rs`, `runner.rs` and `loco-orm-macros` are untouched, so `IndexSpec` / `ForeignKeySpec` / `ColumnSpec` do not carry the new options (precision, `validate`, `deferrable_immediate`, `if_exists`).

1. Index names are Rails' names: `index_<table>_on_<a>_and_<b>`, unique or not (the `uq_` prefix is gone), and over 62 bytes `idx_on_<a>_<b>` cut to 51 bytes + `_` + 10 hex digits of SHA-256. A polymorphic reference's index is `index_<table>_on_<name>`. `loco_orm::migrate::index_name` is public (re-exported from `migrate/mod.rs`). `rename_column` / `rename_table` rename derived index names (`DdlOp::RenameIndex`, appended by `Catalog::resolve`); explicit names are kept. Foreign-key and check names (`fk_`, `ck_`) are unchanged: Rails' are hash-based and no port reads them.
2. Identifier limit: 63 bytes on PostgreSQL, 64 on SQLite (`identifier_limit(dialect)`), checked in `Catalog::resolve` for table, column and explicit index names: `Error::Configuration` before any SQL. A table name is one identifier; `public.posts` is not accepted (gap row `schema-qualified-table-name`).
3. Existence is decided from the catalog (the schema the earlier migrations built), never asked of the database, so a plan is the same on every machine. Removing an index, foreign key or check the table does not have is `Error::Configuration` (Rails `ArgumentError`) unless `if_exists()` / `remove_check_if_exists`; `add_index(..).if_not_exists()` and `add_foreign_key(..).if_not_exists()` skip when it is there, and no `IF [NOT] EXISTS` is written. An operation on a table the migrations never created is `Error::Database` (Rails `StatementInvalid`). Chosen for review: the inverse of a conditional operation that did nothing does nothing. The catalog remembers the skip per object (`Catalog::skipped`) and the inverse definition carries `undo`; Rails would re-add or remove the object regardless. When one migration both skips and really changes the same object, the last forward operation decides.
4. `precision(n)` on `timestamp`, `datetime`, `time` (`Precision { Default, Unset, Digits }`); on another type it is `Error::Configuration`. The default is six. SQLite's declared type is now `datetime(6)` for both, as Rails declares it (was `datetime` / `text`). `datetime(..).precision(None)` on PostgreSQL is `timestamp without time zone`, which is Rails' `:timestamp`; there is no separate method. `t.timestamps()` returns a builder (`null`, `precision`). `decimal_unbounded(name)`: `numeric` / `decimal` with no precision or scale.
5. Foreign keys: `deferrable_immediate()`; `deferrable` now also on SQLite (inline, through the rebuild); `validate(false)` is PostgreSQL `NOT VALID` and ignored on SQLite, as in Rails; `add_foreign_key_to(table, ref_table)` / `remove_foreign_key_to` infer `<singular>_id` → `id`, with `.column(..)` and `.primary_key(..)` (a composite key infers `<singular>_<key column>`); a size mismatch is `Error::Configuration`. Removing by inferred columns falls back to the table's first key to that table (`ForeignKeyDef.any_column`), as Rails `remove_foreign_key :a, :b` does.
6. `t.morph(name)` returns a `MorphBuilder`: `null`, `default` (type column), `key(|c| ..)` / `uuid` (id column type), `index(false)`. `change_table` removes with `t.remove_morph`, `t.remove_check`, `t.remove_foreign_key`, `t.remove_foreign_key_to`, each given the definition so it reverses. A column defined twice in one `create_table` is `Error::Configuration`.
7. Divergence left as a gap (`sqlite-remove-column-keeps-index`): `remove_column` drops every index that has the column on both dialects; Rails' SQLite adapter keeps a multi-column index on the columns left. One migration means one schema on both databases (coordinator ruling D263).
8. No compile-fail cases: every misuse here depends on the catalog or the dialect (a missing index, a name over the limit, precision on a column whose type is only known when built), so it is `Error::Configuration` at plan time, before any statement.
9. Edits outside the unit's files, all small: `migrate/mod.rs` (re-exports), `loco-orm-conformance/src/mig_rec.rs` (default index name through `index_name`), `src/ser.rs` (`Ser` for 6-tuples), `tests/migrations/catx.rs` (`foreign_key_columns`), and index-name expectations in `tests/{w4_runner,w4_rebuild,w4_ops,m_migrate}.rs`.

## D78 — R2: migrator, recorder and macro gaps (down without up, join tables, blocks, statement counts, views and keyless models)

Source: D61 (gaps are built), D76, D77; GAPS-PP migrations rows for `migrator`, `invertible_migration`, `command_recorder`, `create_join_table`, `references_foreign_key` and `view_test`. Checked against Rails 8.1.4.1. Tests: `loco-orm/tests/r2_{migrator,recorder,blocks,events,views}.rs` on both dialects; ui `r2_*`. Guide `migrations.md` §3 and §5, `basics.md` §4.1; SPEC §2.2, §10. R1 (D77) was merged in before this entry.

1. `Migrator::down` records only the `down` of the migration it reverts (Rails runs only `down`). The catalog for that run is the catalog before the migration plus the inverses of its `down` operations in reverse, falling back to recording `up` only for a hand-written `down` with an operation that has no inverse. After the R1 merge the catalog is built on every dialect (R1's `if_exists` and derived index names read it on PostgreSQL) but only when an operation has steps, so a migration of raw `execute` still never records another migration. `up_to` / `down_to` of a version not in the code is `Error::UnknownMigrationVersion`; `Migrator::run(version, direction)` runs one; `check_pending` is `Error::PendingMigrations`.
2. Recorder: `create_join_table` / `drop_join_table` are an inverse pair with Rails' table name (shared prefix written once); `join_table(a, b)` takes `table_name`, `columns` (Rails `column_options:`). `add_timestamps` / `remove_timestamps` and `Schema::add_morph` / `remove_morph` are one recorded operation each, with their inverse. Builder misuse (a reused join-table builder, a morph key type that does not exist) is a compile error. The recorded specs carry R1's options: `IndexSpec::if_exists`, `ForeignKeySpec::{initially_immediate, validate, if_exists}`.
3. Blocks: `Schema::reversible(|dir| ..)`, `up_only(|s| ..)` and `revert_migration(&impl Change)` are recorded at definition time as one operation whose steps are the up block and whose inverse is the down block, so `revert` and nested `revert` swap them by folding, with no direction flag at run time. A block without a `down` does nothing going down, as in Rails; an operation without an inverse inside the down block makes the block irreversible. `revert_migration` of a `change` migration records its inverted operations one by one; of a hand-written `down` it records one block. Chosen for review: `on(dialect, ..)` inside a block is a recording error (put the block inside `on`), because a block's steps run on every dialect.
4. `Event::OperationFinished` carries `statements: u32` and `elapsed: Duration`, counted by the runner for that operation only (`schema_migrations` bookkeeping excluded). A global `Db::on_statement` was rejected: hooks cannot be removed and would count bookkeeping.
5. `#[model(view)]`: implements `Model`, and `Keyed` only when a field is marked `#[key]`; a field named `id` is not assumed to be the key (Rails' views). Never `Writable`: no `new`, `insert_many`, setters, `update`, `update_all`. `#[model(key = none)]`: `Model + Writable`, not `Keyed`; `has_many` / `has_one` on it and a `#[key]` field are macro errors. `Writable` is now a bound in loco-orm: `Query::{change, all_rows, delete_all}`, `InsertMany`, `Changes<M, ManyRows>`, `Changes<M, OneRow>` and `Record::{change, delete}`. A PostgreSQL updatable view is written through a plain `#[model(table = ..)]`. Composite keys stay a TODO.
6. Edits outside the unit's files, all small: `schema.rs` helpers for the recorder ops, `query.rs`, `write.rs`, `model.rs` (the `Writable` bounds), `loco-orm-conformance/src/mig.rs` (`apply_counted`), `replica_delete.stderr` (diagnostic text only).
7. Gap left: `sqlite-bigint-declared-type`: on SQLite a `bigint` key is declared `bigint`, Rails declares `integer` (same affinity); the PostgreSQL half runs. Owner to confirm.

## D79 — Unit Q2: the query features still blocking Arel ports (BETWEEN, constants, simple CASE, bare unions, CTE column lists, table aliases, scalar subqueries, a select with no FROM), and two new equivalence reasons

Source: D61 (gaps are built), D67 (a gap not built is recorded with its reason), D74–D75; GAPS-PP.md area arel. Checked against Rails 8.1.4.1 `activerecord/test/cases/arel`. Tests: `loco-orm/tests/q2_features.rs` (SQL snapshots for both dialects, the same constructs run on SQLite and PostgreSQL, the guide's examples verbatim) and `tests/ui/q2_*.rs` (6 compile-fail cases). SPEC §3.1, §4.9, §4.10; guide `querying.md` (conditions, `case_of`, set operations, common tables, §31 aliases, §32 scalar selects). `render/PANIC_AUDIT.md` carries a D79 re-audit: no sea-query panic site became reachable. 30 Arel ports added; `ORACLE_PERTURB=1` fails each of them.

1. `between(low, high)` renders `x BETWEEN low AND high` (was `x >= low AND x <= high`). Same rows; it is the statement Rails writes for a two-dot range.
2. `Cond::always()` / `never()` render `TRUE` / `FALSE` on both dialects (was `(1 = 1)` / `(1 = 0)`). SQLite accepts the keywords since 3.23. An empty `in_list` / `not_in_list` keeps Rails' own spelling, `1 = 0` / `1 = 1`, and still folds as a constant inside `&` / `|` (`Node::truth`).
3. `case_of(x).when(candidate, value)…otherwise(v)` / `.end()`: `CASE x WHEN ? THEN ? … END`. A separate function, not an overload of `case()`: the candidate is a value of `x`'s type, where `case().when` takes a condition, and the two cannot be mixed in one expression. Without `otherwise` the result is nullable.
4. Projection alias, quoting. Arel writes `AS foo`; loco-orm always quotes (`AS "foo"`). The oracle's tokenizer now reads a bare lower-case alias after `AS` as the quoted identifier, because that is what both databases fold it to. This is normalisation, not an equivalence entry: no reason was added for it. A `CAST(x AS type)` type name is not touched. The alias itself is still a column of a model (`.as_(Answer::foo)`), never a string.
5. A set operation with nothing added renders bare: `a UNION b`, not `SELECT cols FROM (a UNION b) AS "t"`. The derived-table wrapper appears once the result is filtered, ordered, limited or joined (`redundant_wrapper` in render decides from the AST). No API change.
6. A `WITH` entry writes its column list only when it renames something: when every selected expression is already a column or alias of that name, `WITH "t" AS (…)` (was `WITH "t" ("id", …) AS (…)`). `Cte::recursive_cte_distinct(base, step)` is the `UNION` form of `recursive_cte` (`UNION ALL`), for graphs with cycles. In the oracle, `star-vs-columns` now takes the columns of a common table from its own select, so `SELECT * FROM "t"` against the listed columns is checked rather than refused for an unknown table.
7. Table aliases. `alias!(pub Manager = Employee as "managers");` declares a type that is the model under another SQL name; `join_as::<Manager, _, _>(cond)` / `left_join_as` join it and `Manager::col(Employee::name)` reads a column. The alias is a type, so a column of an alias that was not joined, or `Manager::col` of another model's column, does not compile (two ui cases). `alias!` is a declarative macro of `loco-orm` (no proc macro was needed). Not built: joining a relation under an alias (`join(Employee::manager.as_::<Manager>())`); the relation's `ON` would have to be re-qualified, and the explicit condition says the same thing. Owner to confirm that the explicit form is enough.
8. `select.scalar()`: a select of exactly one expression as one value, `(SELECT …)`, typed as the selected type and always nullable (no row is NULL), scope `()`, so it is an operand, a projection entry or a `set` value. Uncorrelated only; the correlated form stays deferred (SPEC §4.9). A two-expression select has no `scalar` (ui case). More than one row is the database's error on PostgreSQL and the first row on SQLite; not checked by the ORM.
9. `select(exprs)`, a free function: a statement with no `FROM` (`SelectAst.tableless`). Its expressions have scope `()`, so a table's column does not compile there (ui case); the uses are `exists(..)`, scalar subqueries and values. A condition selected as a value is `Option<bool>`. For review: the name `select` is now in the prelude next to `Query::select`; it was chosen because it is what the statement is, but a caller's own `select` function would shadow it.
10. XOR and bitwise operators on averages are an intentional divergence, not a gap. Arel writes `a ^ 2` on every dialect; PostgreSQL reads `^` as a power and SQLite does not parse it, so no statement of ours is equivalent to it and none should be: `bit_xor` (D75.6) is XOR on both. `avg(x)` is `f64` and the bitwise operators exist on integers only; PostgreSQL rejects `AVG(x) & 2` itself. The four math rows are ported for the operators that mean the same thing (`*`, `/`, `+`, `-`, and `&`, `|`, `<<`, `>>` on integer aggregates) and say in a comment what was left out, as PORTING.md asks.
11. Two reasons join the closed list of PLAN §5.4 (the PLAN sentence and PORTING.md are updated). Both follow the rule of that list: a reason is a rewrite the oracle re-does structurally on every run, that cannot change the rows on either database, and that must change something (an entry whose reason rewrites nothing is rejected).
    - `unqualified-column`: a bare column name in a select list equals the qualified one. Holds only when the statement's `FROM` is a single table of the harness schema, there is no join, and the word is a column of that table; then the name can mean nothing else. Needed by the six `can_handle_subqueries` rows, where Arel projects `id` from a string. It is the same kind of difference as `explicit-as`: a spelling the database resolves to one meaning.
    - `exists-select-list`: `EXISTS (SELECT <list> FROM …)` is true when the subquery has a row, whatever the list. The oracle drops the list on both sides and requires the remainder to be identical and the lists to differ. Needed by the two `exists` rows (`SELECT *` in Rails, `SELECT 1` here). Only the list directly under `EXISTS` is dropped.
    Not added: a `star-projection` reason for Arel's `SELECT FROM …` rows. A select with no projection is not SQL on either database, so the pair cannot be run on the discriminating dataset §5.4 requires.
12. Rows recorded, not built (D67); GAPS-PP.md has one line each with the reason.
    - `'3'` against the integer `id` (two `zomgusers` rows): the alias is built; the text literal against a typed `Id` is refused by `bind-vs-literal` by design.
    - `gt_should_handle_comparing_with_a_subquery`: `scalar()` is built; Rails compares the integer `karma` with `AVG(karma)`, a double. Closing it means numeric widening in comparisons, which must not reach `set` (the same `Operand` trait serves both). A type-system change larger than this unit; owner to decide whether comparisons should widen.
    - `update_all` with a limit: the capability exists since D75.9. The three Arel rows are other statements (a raw `SET foo = bar`, an order by a bare name, a string key that renders `('id') IN (SELECT 'id' …)`).
    - `should_visit_trueclass` (`'t'`): on SQLite `'t'` is text, not a boolean, so the statements differ there.
    - Array rows: the bind is `CAST($1 AS text[])`; equality with `'{a,b}'` would need a third new reason for PostgreSQL-only rows.
    - `SELECT FROM` / `SELECT LIMIT -1 OFFSET 1` rows: no projection; see 11. `offset` without `limit` itself already works on both dialects.
    - `should_visit_datetime`: the recorded literal is the recording run's clock, against a DATE column.
    - `insert_manager` rows (partial column list, `DEFAULT VALUES`, `INSERT … SELECT`): the write side, outside this unit's files; still a real gap for a later unit.
13. Harness changes outside `tests/arel` and the manifest, all needed by the ports: `loco-orm-conformance/src/sql.rs` (the two reasons, alias normalisation, common-table columns, unit tests), `src/oracle.rs` (the message listing the reasons), `PORTING.md`, `src/arel.rs` (shape models `Answer`, `Rate`, aliases) and `src/arel_schema.sql` (`currency_rates`, for the multiplication row; `product_id` is a harness join key because a query that reads two tables joins them). `loco-orm/src/write.rs` changed only where `JoinAst` gained `alias`.

## D80 — Model routing is strongly towards Sonnet (owner instruction, 2026-12-04)

Measured over phases 0–2 (this session's transcripts): Opus 52% of output tokens, Fable 26%, Sonnet 22%. The owner ruled this wrong: the split must lean strongly to Sonnet. From now on:
- Sonnet is the default for every unit, implementation included; Opus only orchestrates, briefs, does one review per gate and takes the second escalation step; Fable only the gate coherence review and the last escalation step.
- Ladder: Sonnet → Sonnet with failure notes → Opus → Fable.
- `scripts/orm/model_split.py` measures the split each cycle; the floor is 70% Sonnet output tokens.
- Unit Q2 (Fable, stopped at the weekly limit with 8 unmerged commits) is finished by a Sonnet unit from its worktree, not resumed on Fable.
- PLAN §3 now opens with these rules; its table's Model column is read through D80.

## D81 — Unit A3: last Arel rows

Built and ported:
- `gt_should_handle_comparing_with_a_subquery` (L86): `gt/ge/lt/le` take an operand through the new hidden trait `Comparand<X, W>` with witnesses `Plain` (the old `Operand` rule) and `Widened` (an `Expr<_, f64, _>` against an integer column). `eq/ne` and `set` do not widen, so a double still cannot be assigned to an integer column (ui `a3_widen_not_assignable`, `a3_widen_value`). The macro emits a per-column `__<col>_ordered` trait. Tests `loco-orm/tests/a3_features.rs`; SPEC and guide section 33 updated. Equivalence entry: `star-vs-columns+result-type-cast`.
- `values_accepts_sql_literals` (L194): `User::new().insert(db)` with nothing set renders `INSERT INTO "t" DEFAULT VALUES` on PostgreSQL too (sea-query gave `VALUES (DEFAULT)`; fixed in `render::insert`).

Owner review: the Comparand API shape; six ui `.stderr` files (p1 x3, p7 x3) were re-recorded because the help lines grew (message and label unchanged).

Compile-fail: `insert_inserts_null` has a ui case (`id(None)` on a NOT NULL key); manifest status left for the coordinator.

Proposed divergences (coordinator decides, nothing reclassified): insert_inserts_false and insert_inserts_time (partial column list with literal text), insert_select, update_copies_limits and update_copies_order, update handles_limit_properly, the four contains/overlaps rows, sqlite defaults_limit_to_1, the two union/unionall rows, trueclass, datetime, the two table-alias '3' rows, and the three locking rows (`dialects = ["postgres"]` for the two PostgreSQL rows, divergence for the SQLite one).

## D82 — Unit W2a: upsert, optimistic locking, touch, timestamp names

Built in loco-orm (SPEC §2.3, §6.2, §6.5, guide basics §5.3). Owner review wanted on every choice below.

1. **Upsert target is a typed column set.** `Book::upsert(row).on_conflict(Book::isbn)` or a tuple of up to five columns; `.target_where(cond)` names a partial index. No index name and no `ON CONSTRAINT`, so Rails' `unique_by: :index_name` becomes that index's columns. `ColumnSet<M>` ties the target to the model at compile time.
2. **An upsert with no action does not compile.** Typestate `Pending -> Updating | Ignoring`; only those have `run` / `returning`. Action verbs: `update(cols)` (Rails `update_only`), `update_all()`, `set(col, expr)` with `excluded(col)`, `ignore()`, `filter(cond)` for `DO UPDATE ... WHERE`. Raw `on_duplicate` SQL is refused.
3. **`Single` and `Bulk`.** `upsert` runs on any `Suits<M::Write>` executor and `returning` gives `Option<M>` (`None` when the conflict skipped the row); `upsert_many` needs `InTransaction`, like `insert_many`.
4. **Rows with equal target values collapse, the last wins.** PostgreSQL refuses to touch a row twice in one statement; SQLite and Rails' MySQL take the last. Rails skips that test on PostgreSQL; we do the same thing everywhere.
5. **`updated_at` moves only when a written value changes** (`CASE WHEN ... IS NOT DISTINCT FROM ... THEN updated_at ELSE now`), as Rails; an explicit `updated_at` in the row or a `set` wins. `update_all` leaves out the target, the key and `created_at`. An upsert with nothing to update is `DO NOTHING`.
6. **Optimistic locking is `#[lock_version]`** on one non-null `i32`/`i64` field. `update`, `delete`, `touch` add `AND lock_version = loaded` and `update`/`touch` bump it; zero rows is `Error::Stale { model, key }` (same error whether the row changed or vanished). No changeset setter; the create shape may set it. A changeset with no changes sends nothing. `update_all` ignores the lock unless `.bump_lock_version()` (Rails `update_counters`). Upserts neither check nor bump it.
7. **Not built, by choice:** a nullable or renamed lock column, `StaleObjectError#record` (the error names model and key), lock-version nil handling.
8. **`touch` / `touch_columns(cols)`** write one `UPDATE` with the clock, no validations or hooks, and return the row as stored. A model with no update timestamp sends nothing and returns the record. `touch_columns` takes a column or a tuple of up to five and refuses non-timestamp columns at compile time.
9. **Timestamp roles are explicit:** `#[timestamp(created)]` / `#[timestamp(updated)]` on a `Timestamp` or `NaiveDateTime` field (an `Option` too). `created_on` / `updated_on` are not guessed, unlike Rails. Two claimants for a role, a lock with a timestamp role, or a non-timestamp type are compile errors. A managed `NaiveDateTime` is written as the clock's UTC wall time. A managed timestamp has no setter whatever it is called.
10. **Conformance.** New hand-written `ar::Person` (`#[lock_version]`, explicit timestamp roles) over `people`. Ported: locking_test 8 rows (`lock_existing`, `lock_destroy`, `lock_repeating`, `lock_new`, `lock_exception_record`, `lock_new_when_explicitly_passing_value`, `touch_existing_lock`, `touch_stale_object`); insert_all_test 6 `upsert_all` rows; timestamp_test 1 row (`touching_a_record_without_timestamps_is_unexceptional`). Left out inside ported rows, with comments: dirty-tracking asserts (`changed?`, `saved_changes`), `error.record`, an unsaved record's lock. `timestamp_test` rows on a volatile clock reading stay `known_gap("timestamp-volatile")` since a port would pass under `ORACLE_PERTURB`; loco-orm's own tests cover them.
11. **GAPS-PP.md** rows `optimistic-lock-version`, `touch`, `timestamp-alias-column`, `upsert` are replaced by `lock-version-residual`, `touch-relation`, `timestamp-volatile`, `upsert-index-name`. Still open: `belongs_to touch:`, `touch_later`, `no_touching`, counter rows, `unique_by` by index name or expression, `on_duplicate`, nil-key upserts.

## D83 — Rulings on the last Arel rows (coordinator review of D81's proposals)

Evidence: every remaining Arel trace is `to_sql` only (Rails never ran the statement); per-row table in the coordinator's notes (Rails SQL, what loco-orm renders, smallest change to match).
1. **Port as is (8):** `insert_inserts_time` and `visit_datetime` (volatile: the SQL comparison is skipped, the port still runs the typed statement); attribute `contains` / `overlaps`, the postgres visitor `overlaps` row; the three locking rows (fragment mode; D81's SQLite divergence is withdrawn).
2. **Harness:** `bind-vs-literal` is extended to array binds: a bound array equals Rails' `'{a,b}'` literal when the elements are equal. It is the same rule already applied to scalars, not a new reason.
3. **Build:** jsonb containment `@>` on `Json<T>` columns (postgres visitor `contains` row, plus a `products.metadata` jsonb column in the arel schema); `insert_select(query)` (INSERT … SELECT, Laravel's `insertUsing`), built on its own merits and tested in loco-orm. Its Arel row stays a divergence because the row itself projects an unknown identifier.
4. **compile-fail:** `insert_inserts_null` (the typed key rejects `None`; ui case from D81).
5. **R17, intentional divergence (4):** `insert_inserts_false`, `visit_trueclass`, the two table-alias `'3'` rows. Rails writes a boolean or an integer as an untyped text literal (`'f'`, `'t'`, `'3'`), which is that value only through PostgreSQL's input conversion; on SQLite `'t'` is text and matches no boolean. loco-orm binds typed values and `bind-vs-literal` refuses a type change by design.
6. **R12, Arel node internals (7):** `insert_select` row, `update_copies_limits`, `update_copies_order`, `update_handles_limit_properly`, `sqlite defaults_limit_to_1`, the two `union/unionall encloses` rows. Each is a hand-built node whose SQL is not runnable (raw `SET foo = bar` on a missing column, `SELECT` with no projection, a string key that makes `'id' IN (SELECT 'id' …)` limit nothing). The capabilities they touch (limited update/delete, offset without limit, unions) are built and ported through other rows. (`sqlite defaults_limit_to_1` is a port now: D4055.)

## D84 — Unit A4

API choices (D83 items 3):
- `Model::insert_select(columns, query) -> InsertSelect<Model>`, on `Writable`. `columns` is one column or a tuple of up to eight of the model (`InsertColumns<M>`, `Row` = the columns' types, `Option` where nullable); `query` is a `Select<S, T>` with `T == Row`, exactly, so a mismatch does not compile (`tests/ui/a4_insert_select_type_mismatch.rs`). It replaces SPEC's draft `insert_into(cols).from(select)`.
- `InsertSelect::run(db) -> Result<u64>` takes `Executor + Suits<M::Write>` (one statement, not `InTransaction`); `to_sql(dialect)` returns the SQL. Managed timestamps not among the columns are appended to the select as binds. A column named twice is `Error::Configuration`. No `on_conflict_ignore` (SQLite parses `ON CONFLICT` after `SELECT` as a join).
- jsonb containment: trait `JsonDoc` (blanket on `IntoExpr` whose `Type: JsonType`) with `contains(Json<T>) -> Cond`; renders `@> $1`, `Unsupported("jsonb containment")` on SQLite. New `BinOp::JsonContains`.
- Harness: `bind-vs-literal` takes `CAST(? AS t[])` against a string literal of equal elements (unit-tested to refuse any other difference). The manifest `dialects` field now makes `rails_skipped()` true off those dialects, and a volatile Arel compile skips its SQL comparison unless `ORACLE_PERTURB=1`.

## D85 — Unit W2b: callbacks, named savepoints, residual locking and touch

Built: `persistence-callbacks`, `persistence-named-savepoint`, `sqlite-for-update` (one commit each). Not built: the residual of `lock-version-residual` and `touch-relation` (see 6). API choices for owner review:

1. **Hooks (`#[model(hooks)]`, SPEC §6.9).** A hooked model implements `Hooks`; its writes are `MultiStatement`, so they need a transaction (compile-fail probe `w2b_hooked_write_on_db`). `before_*` receives a typed `Draft` (`get` returns an owned `Option`, `record` is added); `before_update` runs before the diff, and the `after_*` hooks run on a no-change update. A halting hook is `Error::Aborted { model, operation }` (label "aborted"), the mapping of Rails' `RecordNotSaved` / `RecordNotDestroyed`; a failing hook rolls the write back. `insert_only` reads the row back on hooked models. `touch` runs no hooks.
2. **`after_commit` / `after_rollback`.** The queue lives on the outermost transaction. A savepoint rollback runs the rollback callbacks of its writes and drops their commit callbacks. A guard dropped without a verdict does not run `after_rollback`.
3. **Plumbing.** `Op` moved to `error.rs` (layer rule: `error` cannot depend on `model`). `SqlType::from_bind` is a new required method.
4. **Named savepoints (§7.2).** `tx.savepoint("first")` takes a `&'static str` that must be a plain identifier (it is written unquoted); anything else is `Error::Configuration` before any SQL. `rollback_to(&self)` keeps the savepoint open; `release(self)` is `commit`. Rails' second row (release twice raises `StatementInvalid`) is compile-fail (`w2b_savepoint_released_twice`) and stays unported.
5. **SQLite row lock (§4.9).** The lock clause renders as nothing on SQLite (was `Error::Unsupported`, D20), so `with_lock` and `for_update().skip_locked()` run on both dialects. Owner: this reverses D20 for locks; the distinct/grouped refusal stays on Postgres only.
6. **Deferred.** (a) `transaction_callbacks_test` (21 rows) and `after_all_transactions_commit` need a committed write, so a per-test database on Postgres (`Cx::isolated`); (b) nullable or renamed lock column, `StaleObjectError#record`, and the counter rows (they `ALTER TABLE` a shared database); (c) `#[belongs_to(touch)]`, `touch_later`, `no_touching`. GAPS-PP.md keeps these lines; `sqlite-for-update` and `persistence-named-savepoint` are removed.
7. **Conformance.** Hooked classes `HaltedDeveloper` / `CanceledDeveloper` model a per-instance flag as `first_name == "cancel"`. Ported: callbacks_test 4 rows, transactions_test `using_named_savepoints`, locking_test the two `with_lock` rows that were SQLite gaps.

## D86 — Unit Q3: querying pilot (calculations, finder)

Ported 40 of the calculations `port` rows (about 125 remain; `finder_test` not started, GAPS-PP `querying-not-ported`). API choices for review:
- `sum_distinct(col)` and `avg_distinct(col)` are free functions beside `sum` / `avg` (`SUM(DISTINCT ..)`); `avg_distinct` is `f64` like `avg`.
- A select of aggregates only (no `group_by`, no set operation) is one row, so `Select::first` / `one` send no `LIMIT` (`SelectAst::cap_rows`); a grouped select is still capped.
- `Select::count_values(&db) -> i64`: counts the non-NULL values of the select's first column over the window (`order_by`, `limit`, `offset` applied first). It is Rails `limit(n).count(:col)`; `count` still counts rows.
- `avg` stays `f64`, not Decimal (GAPS-PP `average-decimal`).
- Harness: `grouped::map` renders a Ruby hash (inspect keys); `check_unordered` compares a collection as a set, for results the database orders freely (`assert_includes c.keys`); `result-type-cast` equivalences added for the SUM/AVG CAST on both dialects.
- A Rails `assert_match` on SQL text is ported as the statement count (derived-table spelling differs): GAPS-PP `sql-text-match`.

## D87 — hooked writes on the pool open their own transaction (coordinator ruling)

A write on a model with hooks (or `#[belongs_to(touch)]`) issued on `&Db` opens a transaction, runs the hooks inside it and commits; `after_commit` then runs. On a `&Transaction` it joins the caller's. This replaces W2b's compile-fail on `&Db` (D85 item 1): Rails wraps every save in a transaction and a hooked write should not need ceremony the call site does not show. A dedicated `Connection` is still refused at compile time. Built by W2c (D88).

## D88 — Unit W2c: pool-wrapped hooked writes, isolated tests, residual locking and touch

- D87 ruling built: `Suits<MultiStatement> for Db` via `Executor::__pool` and `WriteKind::MULTI`. A hooked (or touching) write on the pool opens its own transaction; on a `Connection` (no begin) it is still a compile error. SPEC §6.6/§6.9 and table row 10 reworded; ui probe `w2c_hooked_write_on_connection`.
- `Cx::isolated` (conformance): a private database per test (Postgres clones the template and drops it on Drop; SQLite a fresh in-memory db). Used by the transaction-callback ports and `after_all_transactions_commit`.
- Ported: callbacks 16 rows (transaction_callbacks), transactions `test_after_all_transactions_commit` (L41..L69), locking 4 rows. All fail under `ORACLE_PERTURB`.
- Nullable `#[lock_version]` (`Option<int>`): NULL counts as 0. The WHERE uses `IS NULL`, the bump is `COALESCE(col,0)+1`, a create inserts 0, a loaded NULL reads `None`.
- `#[belongs_to(.., touch)]` is a bare flag (`touch = 3` is an error). `Model::TOUCHES` makes the write multi-statement; `touch_parent` sets the parent's `updated_at` (and bumps its lock) in the child's transaction on create, a changing update, and delete. A moved key touches the old parent too. A no-op update touches nothing. `update_all`, `delete_all` and bulk writes do not touch.
- Gaps (left): `no_touching` (ambient state, no counterpart by design), `touch_later`, `test_explicit_update_lock_column_raise_error` (no setter for the lock field), `invalidate!` rows (L75/L77), increment/decrement/update_counters locking rows, non-integer lock rows, find_with_lock, destroy_dependents, not_preventing_writes rows; step 4 bulk porting of persistence/timestamp rows not done. GAPS-PP had no lines for these slugs, so none edited.
- Owner review: (1) whether `no_touching` should exist as an explicit argument; (2) touch bumping the parent's lock; (3) `Db` wrapping hidden transactions for hooked writes.

## D89 — Coordinator rulings applied to unit Q4

(a) A new equivalence reason `count-derived-table` (`SELECT COUNT(*) FROM (SELECT ... ) subquery_for_count` against loco-orm's derived-table spelling, including the SQLite `LIMIT -1` / `LIMIT ?` fold) is in `manifest/sql-equivalences.toml`. (b) `avg_decimal(col)` gives the exact mean as `Option<Decimal>`; `avg` stays `f64`. (c) Hand-written association models for the join / `includes` rows: not started in this unit; those rows stay `port` in the manifest and are listed in the GAPS-PP `querying-not-ported` replacement below.

## D90 — Unit Q4: calculations and finder ports

`querying` binary: 90 tests, 90 pass on SQLite and on Postgres. Under `ORACLE_PERTURB=1` 84 fail; the other 6 are the `known_gap` finder tests (they return early). Items for owner review:
1. `avg_decimal` (`DecimalAverage`): a free function beside `avg`, `Option<Decimal>` on both dialects.
2. An unwindowed `count_values` renders `COUNT(col)`; a windowed one keeps the derived table. The `ORDER BY` inside the count subquery is dropped.
3. New `first_n`, `last_n`, `nth(index)`, `nth_last(index)` on `Query` (SPEC row, guide section 38). `nth` counts from the query's offset and treats an existing `limit` as the window (`limit(1).nth(1)` is `None`). `take` has no verb: it stays `.limit(1).all`. `last` is `last_n(1)`.
4. `pick(col)` is `select(col).first`; `pluck` is `select(..).all`; `sole` / `find_sole_by` are `.one`.
5. Gap `serialized-attribute` (GAPS-PP, area `querying`): six finder tests compare a whole `Topic` / `Reply`, whose `content` is a YAML-serialized column and whose `type` is STI. The skeleton reads raw text.
6. The fixture `developers_projects` generates an empty table name; finder ports list only the fixtures they read.
7. research/orm-eval/state/GAPS-PP.md was empty at HEAD (before the coordinator restored it elsewhere). It was restored here from cb143a80 with the `sql-text-match`, `average-decimal` and `querying-not-ported` lines removed; the coordinator reconciles at merge.
8. Not ported (for a later unit): calculations and finder rows that need associations, composite keys, raw SQL strings, eager loading or dynamic finders (dynamic finders are `na`).

## D91 — Unit W2d: persistence bulk ports

- Ported (both dialects, sqlite and postgres green): persistence (increment/decrement incl. touch, destroy_many, uuid pk, save/create/update edge rows, update_attribute family, update_columns rows), insert_all (insert, autonumber, implicit pk, enum values, on-duplicate skip), timestamp (mutating before_save/before_update), transactions `force_savepoint_on_instance`, locking (stale destroy, `for_update` finds, no-op update keeps the version). Every new port fails under ORACLE_PERTURB=1.
- Conformance models only: `ValidDeveloper`, `HookedTopic` (validation and abort via `Hooks`, since `#[validate]` is not built), `TouchTopic`, `MutatingDeveloper`; local i64 `DefaultRow`; `plain()` unwraps Rails YAML-serialized content; `status_name` maps the Book enum ints.
- Gap slugs added to GAPS-PP: `persistence-prefetched-pk`, `persistence-hook-nested-write`, `upsert-timestamps`. Existing slugs reused: upsert-index-name, persistence-composite-key, lock-version-residual, timestamp-volatile, persistence-key-update.
- Not checked on purpose: L402 (Rails Client record carries `metadata` and a string `status` enum loco lacks); modified_date comparisons (clock values, volatile).
- Owner review: (1) hook-based validation workaround vs building `#[validate]`; (2) `upsert` stamping timestamps; (3) key-assigning create (`persistence-prefetched-pk`).
- Proposed `na`: build/build_many/build_through_factory x4 (R17, no unsaved-record state); destroyed_returns_boolean, persisted_returns_boolean, find_via_reload, returns_object_even_if_validations_failed, save_invalid_record, update_column(s)_should_not_leave_the_object_dirty (R09); insert_all empty_arrays / returns_primary_key / returns_nothing_if_returning_false (R14); insert_all_when_table_name_contains_database (R10); insert_with_type_casting_and_serialize (R11).

## D92 — Unit Q5: association-backed querying ports

`querying` binary: 114 tests, all pass on SQLite and Postgres; the new ports fail under `ORACLE_PERTURB=1`. Hand-written Rails models with associations live in `ar::assoc` (Company, Account, Contract, Post, Comment, Author, Developer, Project, DevelopersProject). Items for owner review:
1. Join `ON` is target column first (`ON "shops"."id" = "items"."shop_id"`), as Rails writes it. Changes `relation_join` and the w1_query snapshots; SPEC 4.4 notes it.
2. New equivalence reason `outer-join-spelling` (`LEFT OUTER JOIN` against `LEFT JOIN`), in `sql.rs`, PORTING.md and `sql-equivalences.toml`.
3. Bug fix: `exists` over a `distinct()` query with an `offset` returned false (it dropped the columns and the offset); it now counts whole distinct rows. Tests in `loco-orm/tests/q5_features.rs` on both dialects, SPEC row and guide section 39.
4. The macro rejects `through`, `source`, `as`, `dependent`, `inverse_of` and `counter_cache` although SPEC documents them. Recorded as GAPS-PP `relation-through`. Also recorded: `group-by-association`, `select-exists`, `nested-join`, `raw-sql-fragment`, `sti`.
5. Value-only checks (comment in each test): grouped aggregate order and aliases, raw fragments, SQLite offset-only.
6. Convention: the fixture lookup (`authors(:david)`) is a recorded statement, so a query-count row checks `statements.len().saturating_sub(1)` (relations L996, L1004).
7. `Id<M>` sums go through `.raw()`; `scope::Opt<T>` is not in the prelude.
8. Not ported: rows needing `through`, nested joins, group by association, raw fragments, STI and most of relations_test (the 111 rows: 5 ported).

## D93 — Coordinator rulings on D84–D92 (owner asked the coordinator to decide)

The owner asked why these were parked; they are inside the mandate (D61: build every gap except the owner-excluded list), so they are ruled here against the goals: Rails behaviour, typed API, no owner-excluded feature. Only a change to the owner-excluded list or to a KPI goes back to the owner.

Accepted as built:
- D84 `insert_select`, `JsonDoc::contains`, `bind-vs-literal`. D86 `sum_distinct`/`avg_distinct`, no LIMIT on scalar aggregates, `count_values`. D90 `avg_decimal`, `first_n`/`last_n`/`nth`/`nth_last`, `pick`/`pluck`/`sole` spellings. D85.4 named savepoints as `&'static str` identifiers.
- D85.5 (reverses D20 for locks): the lock clause renders as nothing on SQLite. Rails' SQLite adapter does the same; SQLite locks the database for a write transaction.
- D87/D88.3 hidden transaction for hooked writes on `&Db`: Rails wraps every save in one.
- D88.2 `touch` bumps the parent's `lock_version`: Rails' `touch` does.
- D89/D92.2 equivalence reasons `count-derived-table` and `outer-join-spelling`: same semantics, spelling only. D92.1 join `ON` target-first: Rails' spelling. D92.3 `exists` fix. D92.6 `statements.len() - 1` convention.

Build (queued for the next units, not gaps by choice):
- D88.1 `no_touching`: an explicit `.no_touch()` on the write and on the changeset, not ambient block state (which stays excluded).
- D91.1 `#[validate]` on models; the hook-based validation in conformance models is interim and is replaced when it lands.
- D91.2 `upsert` stamps managed timestamps on the insert half, and `updated_at` on the update half when values change (Rails `record_timestamps`). GAPS-PP `upsert-timestamps`.
- D91.3 a create may carry a caller- or hook-supplied key. GAPS-PP `persistence-prefetched-pk`.
- D92.4 the documented `#[has_many]`/`#[belongs_to]` options: `through`, `source`, `as`, `dependent`, `inverse_of`, `counter_cache`. GAPS-PP `relation-through`. Also `nested-join`, `group-by-association`, `select-exists`.
- `returning_keys` on bulk inserts (insert_all `returns_primary_key` / `returns_nothing_if_returning_false`).

D91 proposed `na`, ruled:
- `na(R17)`, decision D93: `test_build`, `test_build_many` (a typed draft is not an unsaved record; there is no unsaved-record state to build).
- `na(R09)`: `destroyed_returns_boolean`, `persisted_returns_boolean`, `find_via_reload`, `update_column(s)_should_not_leave_the_object_dirty` (in-memory record state, D66).
- Rejected, stay `port`: insert_all `empty_arrays` (an empty `insert_many` is a no-op to port), `returns_primary_key` and `returns_nothing_if_returning_false` (R14 is the wrong reason; they need `returning_keys`), `when_table_name_contains_database` (schema-qualified table names are a feature to build), `returns_object_even_if_validations_failed` and `save_invalid_record` (port as an error result once `#[validate]` lands). `insert_with_type_casting_and_serialize` is `na(R11)` (serialized coders) where its manifest row exists.

## D94 — Cheaper coordination; lints deferred to hardening (owner direction)

Owner: do not spend effort on clippy or formatting until a late stage; cut coordination waste.
- `verify.sh` skips clippy (V2) and reports rustfmt without failing V0 unless `--strict`. V1's `cargo check` still catches compile errors. `--strict` comes back in W7 (hardening).
- `verify.sh unit` runs the same tiers on a unit's worktree, unrecorded (output in `target/unit-verify`, KPIs without history). Units must hand back with a green unit verify and KPI 4 at zero (`state/UNIT-CHECKS.md`), so merge failures surface on the unit, not on the coordinator.
- `record.sh N "label"` runs verify N, writes KPIs, sets `last_green` on a pass, commits and pushes in one command, so a verify never leaves the tree dirty between coordinator turns.
- The coordinator merges finished units in batches and runs one verify per batch.
- The orm scripts resolve the checkout from their own location (worktrees work).

## D95 — Unit A1: association options

- Built (SPEC §5.1, §4.4, §6.6; guide associations.md 2.4/2.5/7.5/8.x, querying.md §40; tests `a1_features.rs`, SQLite and Postgres, snapshots on both): `through` (+ `source`, `source_type`, any depth, has_one through), polymorphic `as`, `dependent`, `counter_cache`, relation-driven aliased joins (`join_alias`, `left_join_alias`, `join_alias_from`, `left_join_alias_from`), `Select::exists`. Each works for `join`, `with` (nested), `related`, `any`/`exists`/`missing`.
- Design: a relation is a list of links (`Hop`: `to.col = from.col`, plus an optional type-column filter for polymorphic ones). `through` concatenates the links of `through` and `source`; every consumer (join, preload, scope, `related`) walks the list. Preload stays one statement per relation: it selects the first link's key as an extra column and groups by it. A `through` that visits one table twice is `Unsupported` until aliased.
- Ruling 1: `dependent = delete` destroys each child through its own delete (hooks and their dependents run; closes deferred(dependent-child-hooks)). `delete_all` is the single-statement Rails `:delete_all`, `nullify` one `UPDATE .. SET NULL`, `restrict` returns `ForeignKeyViolation`. All run in the delete's transaction before the parent row goes. A model with `dependent` or `counter_cache` is `MultiStatement` (D87).
- Ruling 2: `dependent` is refused on `through` relations and `dependent = nullify` on `as` (type column not nullable); put `dependent` on the relation `through` names.
- Ruling 3: `inverse_of` is dropped. It saves the lazy `child.parent` query and shares one in-memory parent; this ORM has no lazy reads and no shared parent, so it has no typed meaning. The macro rejects `inverse`/`inverse_of` with that explanation.
- Ruling 4: `polymorphic` is the `#[morph_to]` field; the option is a compile error pointing there. A polymorphic `as` filters `<field>_type = <stored name>` in every consumer (a bound parameter).
- Ruling 5: `counter_cache` is `belongs_to`-only; create adds 1, delete subtracts 1, an update that moves the key moves the count (one `UPDATE c = c ± 1` per parent, in the write's transaction). A counter on a `#[morph_to]` field is a gap.
- Ruling 6: default `source` for `has_many … through` is the singular of the relation's name (`tags` reads `tag`), for `has_one` the relation's own name; `source = ..` overrides. Rails tries both; a macro cannot see which exists.
- Ruling 7: `insert_only` (bulk-shaped insert) routes touching and counting models through `insert`; this also fixes a latent touch bypass.
- Ruling 8: aliased relation joins take single-link relations (`join_alias::<Manager, _, _>(Employee::manager)`); a `through` relation under one alias is `Unsupported` (D79's "relation under alias not built" is superseded).
- `group_by` over a joined scope column, left joins and `HAVING` already worked; tests added. Scopes go to six tables; a five-table chain is tested.
- GAPS-PP lines closed: `relation-through` (through, source, as, dependent, counter_cache; inverse_of is a ruling, not a gap), `nested-join`, `group-by-association`, `select-exists`. The coordinator removes them. New gaps recorded in GAPS-PP.

## D96 — Unit W2e: validations and persistence builds
Built: `#[validate(..)]` field rules (presence, absence, length, range, inclusion, exclusion,
format, custom) with typed `ErrorKind` failures; `skip_validation()` and `validate()` on the
create shape and the one-row changeset; bulk paths validate every row first.
Rulings:
1. Rules apply to changed columns only on update, to every column on create.
2. `None` passes every rule except `presence` (Rails `allow_nil`).
3. Validation runs after before-hooks, before any SQL; a failed write sends nothing.
4. `skip_validation` rides the create shape as a sentinel value, stripped before the insert.
5. `validate()` is a pure synchronous check; query rules are not run by it.
6. Bulk (`insert_many`, `upsert`) run the synchronous rules per row.
7. Rails mutates validations per test; the conformance models carry one static model per variation.
8. Validation contexts are deferred (`validation-contexts`).
Ported: validations_test 6 rows, absence 1, association 1, numericality 1, presence 1,
persistence `save_invalid_record`. Gaps recorded: `validate-unique` (27 uniqueness rows),
`validation-contexts`, `persistence-unsaved-return`, `timestamp-second-pair`, and the unbuilt
items `upsert-timestamps` (conformance model only), `persistence-prefetched-pk`, `no-touch`,
`returning-keys`, `schema-qualified-table`. No gap slug was closed.

## D97 — Unit E1: associations ports

Unit E1 ported `belongs_to_associations_test.rb` and `has_one_associations_test.rb`. `has_many`, `eager` and `cascaded_eager_loading` are not started: the unit stopped after two complete files.

Rulings (D93: decided, not asked):
- `AsRails<&M>` (in the E1 block of `ar::assoc`) is the way a whole `Company`/`Firm`/`Client`/`Account` is compared with a Rails record: `status` enum shown by name, virtual `metadata` null, and `Account`'s over-long column (64 characters on SQLite, 63 on Postgres) as a null attribute. No model gains a field it does not read.
- Query counts: `capture` drops SAVEPOINT/RELEASE/BEGIN/COMMIT, `assert_queries_count` keeps them. A port adds `WRAP` (2) per Rails transaction block and compares the sum.
- `row.related(Rel).first(..)` orders by key (a bounded read); Rails' `has_one`/`belongs_to` reader does not. A row asserting "no ORDER BY" ports as `.limit(1).all(..)`, the unordered form. Not a gap: the typed API has both, and `first` is the documented one.
- STI (R05): `Client`/`Firm` are the `companies` table; a port that needs `type` filters on `type_` explicitly. The `type IN (..)` predicate Rails adds is not compared.
- `known_gap` slugs are GAPS-PP rows: `relation-through` (counter_cache, polymorphic, `primary_key`, `dependent`, inverse), `touch-relation` (`touch` called on the child does not touch the parent; `touch` of a missing parent still sends the `UPDATE`), `nested-join`, `sti`, plus two new rows, `association-state` and `partial-select`.
- loco-orm and loco-orm-macros are unchanged.

Proposed `na`, for triage (statuses not changed here): the optional/required validation rows (`test_optional_relation*`, `test_required_belongs_to_config`, `test_not_optional_relation`) and the unsaved/nil-target state rows (`test_new_record_with_foreign_key_but_no_object`, `test_*_after_nil_target_loaded`, `test_dont_find_target_*`, `test_has_one_loading_for_new_record`, `test_save_still_works_after_accessing_nil_has_one`).

Ported: belongs_to 17 of 72 port rows (the rest `known_gap`, two of them touch rows that were first ported), has_one 4 of 23 (the rest `known_gap`).

## D98 — Unit E2: associations ports (has_many, eager)

Ports `associations/has_many_associations_test`, `eager_test` and `cascaded_eager_loading_test` on D97's conventions (D61, D66, D87, D93, D94). A1 (bf39d613) was merged mid-unit.

- `ar::assoc::Company` gains `has_many clients: Client (firm_id)` and `clients_of_firm: Client (client_of)`. The test helper `clients(&firm)` adds `type_ = 'Client'`, because the `Firm` row itself has `firm_id = 1` and STI is not provided (R05).
- `many?` / `none?` / `one?` / `empty?` port as `count` / `exists` statements (a relation is a query; each is its own statement). `size` on an unloaded association is `count`; `length` has no counterpart (nothing is loaded into a proxy).
- Association scopes (`-> { where(..).order(..) }`, string conditions) are typed `.filter(..)` / `.order_by(..)` (D66). `includes(a: :b)` is `.with(A::a.with(B::b))`; `where("authors.name = ?")` plus `references` is `.join(..)` plus `.filter(..)`. `eager_load` as one JOINed statement is not provided (new row `eager-load-join`).
- Loaded-state rows (`loaded?`, `association(:x).loaded?`) cannot be asserted: a loaded accessor is a compile-time guarantee. `test_deep_preload` ports as reading the nested accessors. Proposed `na` for triage (R01): the has_many `loaded?` / `reset` / `load_target` / `create_resets` rows, recorded as `collection-proxy`.
- New GAPS-PP rows: `collection-proxy`, `eager-load-join`, `assoc-fixture-models`. The last is not a loco-orm gap: A1 built `through`, polymorphic, `dependent` and `counter_cache`, so the old `relation-through` stubs were re-slugged, but porting those rows needs models absent from `ar::assoc` (Person, Reader, Category, Categorization, Tag, Tagging, Member, Club, Vertex). 44 has_many rows, about 75 eager rows and 12 cascaded rows wait on that model set; it is the follow-up batch.
- loco-orm and loco-orm-macros are unchanged.

Ported (real, each fails under `ORACLE_PERTURB=1`, green on both dialects): has_many 37 of 122 port rows, eager 19 of 132, cascaded 3 of 20. The rest are `known_gap` stubs.

## D99 — Unit T1: through-association ports
Unit T1 ported `has_one_through_associations_test.rb` (13 port rows: 6 ported, 7 `known_gap`) and `has_many_through_associations_test.rb` (48 port rows: 13 ported, 35 `known_gap`). `nested_through_associations_test.rb` is not started.
Rulings (D93: decided, not asked):
- Ruling 1: `has_one … through` takes `source_type` (before, only `has_many` did). The macro emits the same polymorphic filter on the source link as for `has_many`; `Club::sponsored_member.exists()`, `.join`, `.with` and `related` all follow it. SQL snapshots on both dialects and behaviour tests are in `loco-orm/tests/t1_features.rs`; SPEC.md §5 line and guide section 41 added.
- Ruling 2: a Rails relation compared with `assert_equal` is recorded as `{"__relation": Class, "records": [..]}`; the conformance helper `relation(class, &result)` builds the same value from a typed read. Nothing in loco-orm changes for it.
- Ruling 3: models for the has_many port live in `ar::assoc::hmt`; non-`id` keys use `#[key]` (`Owner`, `Pet`, `Toy`, `Subscriber`). Columns that are `bigint` on Postgres and `integer` on SQLite are declared `i64` (Person's `primary_contact_id`, `number1_fan_id`, `best_friend_id`, `best_friend_of_id`), so one model decodes on both.
- Ruling 4: Rails' `setup` creates a dummy `Person`, which shifts recorded new ids. A port that depends on a new record's id creates the dummy first.
- Ruling 5: preload statement counts are not compared (Rails counts a through preload as 3 statements, loco-orm as 2).
- Ruling 6: rows whose relation carries a scope lambda (`order`, `where`, `includes`, `distinct`, `joins`, `rewhere`) are `known_gap("association-scope")`; a chain that reaches one table twice (`agents_of_agents`, `sum_on_columns`) is `through-alias`.
New GAPS-PP rows: `association-scope`, `relation-primary-key`, `anonymous-model` (proposed `na`), `relation-habtm`, `through-dependent`, `nested-through`. Existing rows reused: `sti`, `persistence-composite-key`, `timestamp-volatile`, `through-alias`.

## D100 — Unit F1: association fixture models and un-stubbed ports

Status: partial batch (budget). Fixture models and cascaded_eager_loading complete; has_many and eager stubs remain.

- Built `loco-orm-conformance/src/ar/assoc/f1.rs`: Author, AuthorFavorite, Post, Comment, Category, Categorization, Tag, Tagging, PostTagging, Person, Reader, Vertex, Edge, with has_many/through/morph_to/counter_cache.
- cascaded_eager_loading_test: 7 stubs ported (two_levels_and_one_level, join_for_count, two_has_many_associations, preload_through_missing_records, missing_first_record, four_levels_has_many_through, interdependent_one_level_and_two_levels); 5 re-slugged (association-scope x3, relation-habtm, sti). No row uses `assoc-fixture-models` there any more.
- has_many_associations_test (88 refs) and eager_test (180 refs) still carry `assoc-fixture-models`, so the GAPS-PP row stays. Models for them (Ship/Treasure, Car/Bulb/Engine, DependentFirm, Topic/Reply, ...) are not yet written.
- Rulings: scope lambdas are not declared on fixtures (association-scope gap); habtm not declared (Vertex::sources omitted, relation-habtm); Rails' polymorphic Tagging is split into plain `Tagging` and `PostTagging` (morph_to(Post)) because fixtures hold taggable types with no model; Edge is a keyless model (`key = none`); one struct per companies-STI class when its `dependent:` options matter.
- No new loco-orm feature, so no guide section.

## D101 — Unit S1: association scopes, habtm, nested through
Unit S1 closes the GAPS-PP rows `association-scope`, `relation-habtm`, `through-dependent` and `nested-through`. Per D93 the API questions are mine. SQL snapshots on both dialects and behaviour tests are in `loco-orm/tests/s1_features.rs`; SPEC.md §5.1 lines and guide section 43 added.
- Ruling 1: a scope is `scope = <expr>` on any relation, typed `fn(Query<Target>) -> Query<Target>`: a closure (`|q| q.order_by(Post::id.desc())`) or a named function (`Post::only_live`). It is not a string and not a lambda over a hash. `filter`, `order_by` and `distinct` are kept; `limit`, `offset`, joins, group and lock in a scope are `Unsupported`.
- Ruling 2: where a scope applies. `join`/`left_join` put its filter in the join's `ON` (so a left join keeps the owner) and ignore its order, as Rails does. `with` (preload), `related`, `exists`/`any`/`missing` and `dependent = delete_all | nullify` add the filter to the `WHERE`; `with` and `related` also add the order (the scope's order first) and `distinct`. On a `through` chain each named relation's own scope applies to its own link; the relation's own scope applies to the target.
- Ruling 3: an aliased join (`alias_join`) along a scoped relation is `Unsupported`; the alias machinery has no place for the `ON` filter.
- Ruling 4: `has_and_belongs_to_many` takes `join_table = "<table>"`, the one place a string names a table, because the join table has no model (documented minimal form). The columns default to `<this model>_id` and `<target model, snake>_id`, overridable with `foreign_key = ".."` and `association_foreign_key = ".."`. It reads, joins, preloads, scopes and nests like a two-link `through`. `record.attach(Rel, &target, db)` inserts a join row and `record.detach(Rel, &target, db)` deletes it, answering the count. Deleting the owner deletes its join rows (Rails); the other side is never touched.
- Ruling 5: `dependent` on a `has_many … through` is accepted (this reverses D95 ruling 2 for `through`). It acts on the join rows that reach a target through `source`, tested by an `EXISTS` over the remaining links, so a join row with no target is kept (Rails): `delete_all` is one `DELETE`, `delete` is each join row's own `delete`, `nullify` clears the source key on the join row, `restrict` refuses while any is reached. The relation named by `through` must be one plain link; `dependent` over a nested `through` is `Unsupported`.
- Ruling 6: nested `through` needed no new syntax. `through` and `source` may be `through` relations to any depth and the hops are concatenated, so a polymorphic `as` or `source_type` link inside the chain filters its type column in every consumer.
- Gaps left: `relation-primary-key` is not mine. A scope with `limit`/`offset` and an aliased join along a scoped relation stay `Unsupported` and are recorded as `association-scope-limit` and `association-scope-alias`.

## D102 — Unit V1: uniqueness and validation contexts
Unit V1 built `#[validate(unique)]` and validation contexts in `loco-orm` / `loco-orm-macros`, and ported `uniqueness_validation_test.rb` (30 rows: the 27 `port` rows plus the 3 `unique-case-insensitive` rows now `port`; one of them, composite key, is a `known_gap`), the 6 `validations_test.rb` context rows and `presence_validation_test` `on:` (L97). Every new port fails under `ORACLE_PERTURB=1` and passes on SQLite and Postgres. Six context rows stay `deferred(validation-contexts)` (association_validation 2, autosave 3, has_many 1): they need `validates_associated` and autosave.
Rulings (D93: decided, not asked):
- Ruling 1: a context is a per-model enum `{Model}Context { Create, Update, <named..> }` generated from the `on = ..` of the rules; `.context(ctx)` on a create shape or `PostChanges<OneRow>` adds it (calls add up, as `valid?([:a, :b])`). A rule with no `on` always runs. A write's own context (`Create` for an insert, `Update` for an update) is always active unless an explicit one replaced it, as Rails' `save(context:)`.
- Ruling 2: `unique` is an async query rule. `validate()` stays synchronous and skips it (D68.18); `validate_with(&db)` on a create shape and on `PostChanges<OneRow>` runs it, and `create` / `update` run it on the write's own executor, inside its transaction (a pool write opens one when the model has a query rule).
- Ruling 3: `scope = col` or `scope = (a, b)` names columns (no strings); `case_insensitive` is `LOWER(col) = LOWER(?)`; `allow_null` skips `None`; `message = ".."`. `None` is `IS NULL` (D68.19). An update leaves the record out by its key (`<>`).
- Ruling 4: an update checks `unique` when it sets the column or a scope column, and also when the value is `NULL` (Rails `validation_needed?` re-checks an unchanged `nil`); other rules still check only changed columns (D96 ruling 1). An unset nullable column on a create counts as `NULL`.
- Ruling 5: Rails' STI `type` condition is the `type_` field named in `scope` of the rule, and the caller sets it; an association (`validates_uniqueness_of :topic`) is its foreign-key column; a polymorphic `scope: :writer` is `(writer_id, writer_type)`. The SQL is not compared for these rows (the conditions are the same, in another order); values and statement counts are.
- Ruling 6: models of the unit live in `ar::assoc::v1`, one static model per Rails validation variation (D96 ruling 7). Rails' `after_create` that saves again (`TopicWithAfterCreate`) is a `before_create` that sets `author_name`: the stored row is the same, and a hook cannot write through the generic `Executor`.
- Ruling 7: Rails' unique-index query elision is not modelled (no schema introspection); the rows that count queries pass because a changed column and an unchanged `NULL` are the cases that query.
New GAPS-PP row: `validations-composite-key` (the composite key model of `uniqueness_validation_test`). `validate-unique` closed; `validation-contexts` reworded to `validation-contexts-associated`.

## D103 — Unit P1: persistence gaps

Closed GAPS-PP lines: `upsert-timestamps`, `timestamp-second-pair`, `no-touch`,
`returning-keys`, `persistence-prefetched-pk`, `schema-qualified-table`,
`schema-qualified-table-name`. Left open: `persistence-unsaved-return` (no typed form: an
unsaved record has no type of its own, a create shape is not a model), `touch-relation` (the
`no_touching` block is ambient state) and `timestamp-volatile` (Rails records those values as
volatile, so a port cannot fail under `ORACLE_PERTURB`; `save_touch_false` stays there).

Rulings (API questions decided under D93):

1. `Model::CREATED_AT` / `UPDATED_AT` are slices: any number of `#[timestamp(created|updated)]`
   columns, each `Timestamp`, `NaiveDateTime` or `Date`; the stamp is written in the column's
   own type (`stamp_bind`). Rails stamps `updated_at` and `updated_on` together.
2. Upsert: `created` columns are never in `DO UPDATE`; each `updated` column keeps its stored
   value when every written value is unchanged, else takes the clock (D82 generalised), and a
   given value is kept as given.
3. `.no_touch()` is a method on the changeset (`update`, `update_all`), not a block and not a
   thread-local: it skips the `updated` columns and the `belongs_to(touch)` parents of that
   one write. A write with nothing to change still sends nothing.
4. `insert_many(..).returning_keys(tx)` answers `Vec<M::Key>`, `RETURNING <key>` only;
   `run` is Rails' `returning: false`.
5. A key computed in a hook is `new.set(Self::id, ..)` in `before_create`; no setter for the
   key on a create shape (a caller-supplied key stays out, D61).
6. `#[model(table = "schema.t")]`: one dot splits schema and table; every statement quotes
   each part, and a qualified column is `"schema"."t"."col"`. Migrations take the same name
   and hold each part to the identifier limit (63 on PostgreSQL). SQLite has no schemas, so
   only the quoting is shared there.
7. `test_insert_all_when_table_name_contains_database` is MySQL-only in Rails: not a row for
   either dialect here.
8. `check_in_delta` joins `check`: a volatile `assert_in_delta` is compared in the port and
   perturbed by a day under `ORACLE_PERTURB`.

## D104 — Unit F2: has_many_associations_test un-stubbed ports

- Built `src/ar/assoc/f2.rs`: DependentFirm/DepAccount/DepCompany, RestrictedWithExceptionFirm, Car/FunkyBulb/Engine, Topic/Reply, CountedPost/CountedComment, Ship/Treasure, AuthorWithErrorDestroyingAssociation/PostWithErrorDestroying. Ported 6 rows (do_not_call_callbacks_for_delete_all, delete_all_on_association_clears_scope, has_many_without_counter_cache_option, counter_cache_on_unloaded_association, calling_update_on_id_changes_the_counter_cache, calling_update_changing_ids_changes_the_counter_cache); each fails under ORACLE_PERTURB=1.
- Re-slugged 22 rows: relation-primary-key (6), collection-proxy (4), association-scope (3), sti (2), persistence-composite-key (2), serialized-attribute (1), and new `singleton-method`, `morph-optional`, `morph-custom-columns`, `integer-enum` (1 each). 16 rows keep `assoc-fixture-models`; models for them already exist in f2.rs.
- Rulings: a relation's owner and its fk share one id type, so every class whose `dependent:` is exercised has its own struct over the shared table (STI is the base table). `dependent: :destroy` is `dependent = delete`; Rails' `nil` is no option. A raising or aborting callback is a `before_delete` hook. Counter values are compared as absolute counts where Rails asserts an absolute value; reflection checks (`has_cached_counter?`) have no counterpart. `Firm` dependents are not ported: the table has no type filter and Firm 1 has `firm_id = 1`, so a dependent delete would hit the firm itself (sti).
- No loco-orm change, so no new guide feature beyond the section.

## D105 — Unit F3: eager_test.toml un-stubbed ports

Unit F3 un-stubbed the 90 `assoc-fixture-models` rows of `associations__eager.rs` (Rails `eager_test.rb`). 10 ported (with_ordering, nested has_one x3, belongs_to foreign keys, inferred fk, string include, exclusive scope x2, through-empty-belongs_to); 80 re-slugged to a GAPS-PP slug (association-scope 30, persistence-composite-key 9, raw-sql-fragment 8, relation-primary-key 8, sti 5, eager-load-join 8, relation-habtm 2, collection-proxy 2, morph-to-optional 3, morph-nested-preload 2, morph-custom-type 1, preload-too-many-ids 1, assoc-account-wide-column 1). `assoc-fixture-models` no longer appears in the file. Models: `src/ar/assoc/f3.rs` (Citation, AuthorFavorite, Person, AuthorAddress, AddressedAuthor, AddressedPost, Client, Book).

Rulings (decided per D93, not asked):
- A Rails class that carries one more relation than the shared model gets its own struct over the same table, named for its role (`f3::Person`, `f3::Client`, `AddressedAuthor`); whole-record checks compare attributes only, so the struct name does not matter.
- `includes: "comments"` (a string) is `.with(Post::comments)`; the string form has no counterpart (D61).
- `assert_no_queries { x.assoc }` is `capture(..)` and `statements.len() == 0`; a loaded record is checked through the `LoadedX` deref (`&**p`).
- Rows whose Rails test depends on STI type filtering (a `Client` whose `firm` must not find itself) are `sti`, not ported with a different meaning.
- Rows that need a loco-orm change (chunked preload, optional morph, nested morph include, `foreign_type`) are gaps, not built in this unit.

## D106 — Coordinator: oracle_lint.py lints its own checkout

`scripts/orm/oracle_lint.py` defaulted to /home/user/loco/loco-orm-conformance/tests, so a unit's `verify.sh unit` in a worktree linted the main checkout, not its own tests: F1's `assert!` in associations__cascaded_eager_loading.rs passed its unit verify and failed S1's. The default is now relative to the script. The flagged `assert!` (a value Rails does not record) is removed; the L176 oracle check stays.

## D107 — Unit N1: nested-through and join-model ports

N1 ported `nested_through_associations_test.toml` (44 port rows) on `src/ar/assoc/n1.rs`; `join_model_test.toml` was not reached (coordinator stop).

Rulings (D93):
1. A loaded or `related(..)` association collection is compared as a Rails relation (`relation(class, ..)`); `assert_no_queries` on a preloaded accessor is `capture(accessor)` with 0 statements; preload statement counts are not compared (D99 R5).
2. `assert_includes_and_joins_equal` ports its `joins` half only (`.join(rel)`, one statement, rows de-duplicated); the `includes` half is `eager-load-join`. `assert_empty` on an unloaded relation is asserted without an oracle key.
3. Rows whose chain reaches one table twice (`members`, `member_details`, `sponsors`, `posts`, `people`, `chefs`) are `through-alias` gaps: loco-orm answers `Unsupported` and the join form is ambiguous. Rows through `memberships.type` are `sti`; string-key throughs are `relation-primary-key`; a condition on an intermediate table of a chain (`misc_post_first_blue_tags_2`, `first_blue_tags_2`) is `association-scope`.
4. `Subscriber.id` is declared `#[column(name = "id")] legacy_id` so `nick` stays the key.
No loco-orm change was made.

## D108 — Unit H1: habtm and join-model ports

`has_and_belongs_to_many_associations_test.toml`: 32 rows are `port` over S1's `#[has_and_belongs_to_many]` (D101); the 62 other `deferred(habtm)` rows are re-slugged to the feature each needs (`association-collection-writes` 18, `association-scope` 21, `collection-proxy` 8, `association-writers` 7, `autosave` 2, `readonly-records` 2, and one each of `association-callbacks`, `association-extensions`, `sti`, `unscope`). `marshal_dump` stays `na(R09)`, `adding_type_mismatch` stays `compile-fail`. `join_model_test.toml` was not started (the 57 rows are polymorphic through models over other units' tables).

API rulings (D93):
1. A Rails `projects << project` is `attach`, `projects.delete/destroy(project)` is `detach` (join rows only, the project stays), `projects.size/count/reload.size` is `related(..).count`, `project_ids` is `related(..).ids`, `projects.clear` is `detach` over the related rows. A read is always from the database, so loaded and unloaded sizes are one statement.
2. A `build`/`create`/`=`/`ids=` write on a collection, and a collection saved with a new owner, is not an operation: those rows are `association-collection-writes`, `association-writers` and `autosave`.
3. Where Rails writes a SQL string in a scope (`where("name = 'David'")`, `where "salary > 0"`) the typed filter is declared on the relation.
4. The Rails `Developer` record carries a `last_name` attribute no stored column backs; the H1 `Developer` serializes it as `nil`.
5. `test_habtm_distinct_order_preserved` is a gap (`oracle-mixed-timestamp-mask`, GAPS-PP): Rails masked the fixture timestamps of two of three recorded records and not the third.
No loco-orm change was made.

## D109 — Unit D1: default scope and unscope

D1 built the typed default scope (`loco-orm`, `loco-orm-macros`) and ported `default_scoping_test.toml` on `src/ar/assoc/d1.rs`. The `relations_test.toml` and `relation_scoping_test.toml` unscope rows were not reached (budget): they stay deferred.

Rulings (D61, D66, D87, D93, D94):
1. A default scope is `fn(Query<M>) -> Query<M>` named in `#[model(default_scope = f)]` (repeatable, applied in the order written). `default_scope_all_queries = f` is Rails `all_queries: true`: it also scopes a record's own update, delete and `reload`. No string, block or lambda form exists; every Rails spelling (lambda, block, callable, class method, a named scope) is one function.
2. The scope applies to `Query::new()` / `M::query()`, `count`, `update_all`, `delete_all`, and association load and preload (`default_hop_scope`). `Query::raw()` and `Model::unscoped()` do not apply it; `Record::reload_unscoped` is the unscoped reload.
3. Equality conditions of the scope become the default values of a new row (`scope_defaults`, Rails `scope_attributes`); any other condition (`like`, `gt`) gives none. An explicit value wins.
4. `unscope` takes typed arguments only: a `Clause` (Where, Order, Limit, Offset, Distinct, Lock, Having), a column (all conditions on it), or a tuple of up to four. `unscope_joins()` and `unscope_loads()` drop joins and preloads. The Rails runtime errors for a bad argument (`unscope(:invalid)`, a non-where hash key) cannot be written: `na(R04)`.
5. The rows that assert a SAVEPOINT around a write (`doesnt_run_on_destroy`, `doesnt_run_on_update`, the nilable all_queries create, update and destroy) are `na(R08)`: loco-orm opens no implicit transaction around a write (D75), so the oracle statements are only the savepoint.
6. `create`, `update` and `select` text is compared in Rails form (`rails_form`): loco-orm's `RETURNING` of the whole row and its `ORDER BY "id"` on `find_by` are removed, the select list is `"t".*`; the conditions, which the rows are about, are untouched (D75 precedent).
7. A relation is recorded with its Rails class name (`Rel`); the rows that name six Rails classes of one scope are the one typed function.
8. Gaps (GAPS-PP): `scope-unscoped-create`, `scope-group-unscope`, `scope-to-sql`, `scope-select`, `scope-join-models`, `scope-block`, `scope-merge`, `scope-includes-filter`, `scope-abstract-class`, `scope-thread`.

## D110 — Unit I1: inverse_of

I1 built `inverse_of` (D61 had deferred it as `deferred(inverse-of)`: 82 rows in `inverse_associations_test.toml` and 19 elsewhere) and ported those rows.

Rulings:
1. Rails detects an inverse from the two association names. Here it is declared: `inverse_of = relation` on a `belongs_to`, `has_one` or `has_many`, naming the relation of the target that points back. A macro cannot see another model's declarations, so there is no automatic detection; the pair is checked when the model compiles (`check_inverse`), so a missing or mismatched relation is a compile error (the 7 compile-fail rows).
2. Rows loaded through a relation (`Query::with(rel)`) carry a copy of the row they were loaded through in the inverse's slot, with no statement. The slot is filled only when the inverse reaches one row (`belongs_to`, `has_one`). A `has_many` inverse is declarative: it is introspectable (`has_inverse`, `inverse_of`) and not filled, as in Rails with `has_many_inversing` off (its default). The `has_many_inversing` rows are `na(R17)`.
3. `inverse_of` does not combine with `through` or `as`; polymorphic inverses are `known_gap(inverse-of-polymorphic)`. **Superseded by D264 round 3:** `inverse_of` is allowed on `as =` (declarative, `has_inverse` true, nothing seeded) and a `#[morph_to]` declares none; `inverse-of-polymorphic` is closed. A composite key is `inverse-of-composite-key`; a model in a Ruby module cannot be named in a reflection (`inverse-of-reflection-namespace`).
4. A loaded row owns its data. A row whose subject is one Ruby object shared between parent and child (`assert_same`, a change through one name read through the other), an unsaved `build`/`new` child, an association callback, assigning or clearing an association, or an in-memory replacement is `na(R17)`: there is no counterpart to port. A row that begins with a comparison the typed form can make (`parent_instance_should_be_shared_with_child_on_find` reads the shared name) ports that assertion and comments the aliasing ones. The slot and a `.with(..)` of the same relation on one query are ambiguous (E0282); ask for one.
5. Counts: `inverse_associations_test.toml` 35 `port` (18 real, 17 `known_gap`), 7 compile-fail, 40 `na(R17)`, 4 `na(R01)`, 4 `na(R18)`, 2 `na(R05)`, 1 `na(R10)`. Elsewhere: `belongs_to_associations` L390 `known_gap`, 18 rows `na(R17)`.

## D111 — Unit W1: association writers

W1 added typed association writers (`loco-orm/src/write/assoc.rs`, macro wiring, `Record::assoc`) and ported the writer rows of `has_one_associations_test` (9), `has_many_associations_test` (10 flipped, 4 more already ported) and `has_many_through_associations_test` (10). Models: `ar/assoc/w1.rs`. Tests: `loco-orm/tests/w1_features.rs` (both dialects), guide §48, SPEC §5.2.1.

Rulings (D61, D66, D87, D93, D94):
1. Entry point is `record.assoc(Post::comments)`, a GAT proxy picked by relation kind (`HasManyOf`, `HasOneOf`, `BelongsToOf`, `ThroughManyOf`, `ThroughOneOf`); this avoids the const/method name clash of `post.comments()`.
2. A new child is a `PartialRow`: the owner's key is injected at run time; any other required column left unset is the database's `NotNullViolation`, not a type error.
3. `clear` is Rails `delete_all`: a `delete` / `delete_all` relation deletes, any other nullifies. `delete` follows `dependent`; `destroy` always runs the typed destroy with hooks.
4. has_one `create` inserts first, then removes the old row per `dependent`; `set` removes the old row first (SELECT, DELETE or UPDATE old, UPDATE new).
5. has_one-through `set` updates the join row (keyed: UPDATE; keyless: delete plus insert, via the `Joined` trait); has_many-through `delete` removes the join rows per the relation's `dependent` (default delete_all).
6. Keyed and keyless join models both work through `Joined` (emitted by `#[model]`).
7. habtm writers belong to H1; `join_model_test` rows are left to H1.
8. Rows needing in-memory state are not ported: `loaded?`, `build` without save on an unsaved owner, autosave, STI `type`, composite keys, `destroyed_ids` callbacks and exact query counts.
9. Rows whose only recorded keys are `assert_difference` / `assert_queries_count` stay deferred: with no checkable key they cannot fail under ORACLE_PERTURB.

## D112 — Unit J1: join_model ports

J1 finished the parked `join_model_test.toml` port (`tests/associations/associations__join_model.rs`, models in `src/ar/assoc/j1.rs`): 57 `port` rows, 7 `compile-fail`, the rest `deferred(..)` or `na(..)` as triaged. All 57 pass on SQLite and PostgreSQL; 45 fail under `ORACLE_PERTURB=1`, the other 12 are `known_gap` early returns. No loco-orm change.

Rulings (D93):
1. Same mapping as D107/D108: `size`/`reload.size` is `related(..).count`, `refute_predicate loaded?` is "building the relation sends no statement", `assert_no_queries` on an eager-loaded accessor is `capture(accessor)` with 0 statements, polymorphic joins are created through the plain join-model type.
2. An `assert_includes` on an unloaded relation records the relation's SQL, not rows; where another assertion in the test carries a key, membership is asserted by `exists` without one. A test whose only key is that probe (`test_has_many`) is a gap, `exists-probe-alias` (Rails `SELECT 1 AS "one" ..` against loco-orm's `SELECT 1 ..`; no closed equivalence).
3. `attributes["tag_id"]` of a Tag (a column the model does not have) is read from the model's serialised attributes, so the nil is computed, not written.
4. New gaps (GAPS-PP): `keyless-insert-returning` (a keyless create sends `RETURNING`, Rails does not), `exists-probe-alias`, `oracle-sequence-id` (PostgreSQL recording of a new author id taken after earlier inserts; gated on PostgreSQL only). `integer-enum` (Comment `label`), `morph-to-optional`, `relation-primary-key`, `counter-cache-morph`, `collection-proxy`, `partial-select` and `raw-sql-fragment` are existing slugs.
5. Manifest statuses are unchanged: a ported row with a `known_gap` stays `port` (the KPIs count it as not passing).

## D114 — Unit A2: autosave

Built typed autosave (`loco-orm/src/write/graph.rs`, SPEC 5.2.2, guide section 51, `tests/a2_features.rs` on both dialects with statement snapshots). Models: `ar/assoc/a2.rs`. Ported 43 rows of `autosave_association_test` (the has_one, belongs_to and has_many autosave, destroy-on-save, validation and `validate: false` groups); all fail under `ORACLE_PERTURB`.

Rulings (D61, D93):
1. The caller builds the graph: `Graph::create(shape)` / `Graph::update(changes)` / `Graph::of(&record)` plus `.has_many/.has_one/.belongs_to(Rel, x)` and `.save(db)`; `x` is a create shape, a nested `Graph` or `Destroy(record)` (Rails `mark_for_destruction`). Only attached records are saved; nothing is loaded. Kind is checked by type (`Owns` + `Card`, new `Parent` marker for `belongs_to`).
2. Order as Rails: `belongs_to` targets first (key into the record's write), the record, then children with its key; one transaction (a pool opens it, D87). A failing child rolls the parent back.
3. `autosave` / `autosave = false` / `validate` / `validate = false` are relation options (`Relation::AUTOSAVE`, `VALIDATE`). Without `autosave` only new records are saved; a stored record's changes and `Destroy` need `autosave`; `autosave = false` saves nothing. A `has_one` without `autosave` leaves an invalid new child unsaved and saves the parent, as Rails.
4. Errors: with `autosave` the child's failures are filed on the parent as `rel.col` (`birds[i].col` with `.index_errors()`; identical entries are merged as Rails does); without it, `rel` is `is invalid`. Typed lookups `on_assoc`, `on_assoc_at`, `kinds_on_assoc`, `on_relation`. A `Destroy` is not validated. `.skip_validation()` is `save(validate: false)` at every depth.
5. `ShipChanges<OneRow>` converts into `Changes<Ship, OneRow>` (macro) so a changeset can be a nested graph root.
6. Re-triage of unported rows: `na(R09)` 17 (marked-for-destruction flag state, stubbed `save`/`destroy` that raise, generated validation-method names, cyclic in-memory graphs, reassignment of loaded objects), `deferred(nested-attributes)` 9, `deferred(composite-keys)` 5, `deferred(habtm)` 5, `deferred(sti)` 1, `deferred(callback-chain)` 3. 57 rows stay `deferred(autosave)`: portable with more models (belongs_to/has_one disabled per relationship, build/replace on new owners, polymorphic, through, uniqueness rollbacks) or query-count rows; not done in this batch.
7. Limits: a has_one `Graph` does not remove the previous child (use the W1 `assoc(..).create`); `has_and_belongs_to_many` and `through` attachments are not graph kinds.

## D115 — Unit C1: collection operations

C1 added the reads and the missing writes of Rails' CollectionProxy as typed, explicit methods on the W1 proxies (`loco-orm/src/write/assoc.rs`), `Query::find_each` / `find_in_batches` (`query.rs`) and the `Loaded<R>` value. Tests: `loco-orm/tests/c1_features.rs` (both dialects, SQL shape of the batches), guide §52, SPEC §5.2.2. Models: `ar/assoc/c1.rs`. Ports: `tests/associations/associations.rs` (new module, `mod associations;`) and `associations__has_many_associations.rs`.

Rulings (D61, D66, D93, D111):
1. A loaded collection is an explicit value, `Loaded<R>` (`proxy.load(&db)`, `proxy.unloaded()`): `len`, `size(db)`, `reload`, `reset`, `append`, `remove`. It is a snapshot; no proxy holds one and no read fills one, so there is no implicit lazy loading and nothing to invalidate. Rails' `loaded?` is `Loaded::is_loaded`; on a collection the test never loaded it is `proxy.unloaded()`.
2. The reads are one macro over `HasManyOf` and `ThroughManyOf` (`query`, `count`, `exists`, `is_empty`, `many`, `one`, `contains`, `ids`, `first`/`last`, `first_n`/`last_n`, `find_each`, `find_in_batches`). `count` always counts; `Loaded::size` is Rails' `size` (memory when loaded, `COUNT` otherwise). `any?`/`exists?` are `exists`, `empty?` is `is_empty`.
3. `find_in_batches` / `find_each` are on every keyed `Query`, not only proxies: keyset batches (`key > last ORDER BY key LIMIT n`), the query's order is ignored as in Rails, a query limit bounds the total; the callback is an async closure. An exact multiple costs one empty read, as in Rails (4 statements for 3 rows at size 1).
4. `first_or_create(db, new)` and `find_or_create_by(db, condition, new)` take the typed filter and the create shape apart; both are scoped to the owner (the key is injected). The through proxy has `first_or_create`.
5. `delete_all(db, Dependent::..)` takes the strategy as an argument (Rails `delete_all(:destroy)`); `Dependent` is exported in the prelude (it was doc-hidden). `Restrict` is treated like the default (nullify) there. `clear` stays the relation's own default.
6. `<<` of an unsaved `Client.new(..)` is a create then `push`: a typed draft is not an unsaved record (D93). Rows that need Rails' unsaved-record state, a dirty or built target, an unsaved owner, object identity (`assert_same`), memoised readers or association caches are `na`: 65 `na(R17)` and 17 `na(R09)`, all named D115.
7. A has_many scope that carries STI (`type = 'Client'`) and an order is written as the relation's `scope = |q| ..`; the C1 models do so.

Counts: 148 `deferred(collection-proxy)` rows at the start. 95 left the deferred status: 13 `port` (the others of the 26 ported tests were already `port` rows with a `collection-proxy` placeholder), 65 `na(R17)`, 17 `na(R09)`. 53 stay deferred: habtm proxies (8, H1), composite-key owners and ids (5), the `Bulb` replace/destroy rows (`replace`, `replace_returns_target`, `replace_failure`, `RecordNotDestroyed`; they compare `Bulb` records whose key column is `ID`), `create` with an array (2), has_one_through/belongs_to counter-cache and `reload` rows (7), and the remaining `associations_test` preload and loaded-target rows (13). Where a `known_gap("collection-proxy")` placeholder remains it keeps the existing GAPS-PP row.

## D116 — Unit T2: single-table inheritance

Rulings (D93, the unit decides; nothing here needed the owner):

1. **Shape.** The discriminator values are a `#[db_enum]` whose variants carry the Rails class name (`#[stored("Firm")]`, new). The base model keeps the column as `Option<Kind>` and declares `#[model(.., sti(column = f))]`. Each subtype is its own struct over the same table with `sti(column = f, kinds = [Own, Descendants..])`; its column field is a plain `Kind`. A closed family is `#[sti_enum(base = B, kind = Kind, column = f)]`: one variant per subtype named like the `Kind` variant (`Firm(Firm)` is `Kind::Firm`), `#[base]` for NULL.
2. **Type condition.** A subtype's `kinds` become `WHERE f = ?` (one kind) or `f IN (..)` (several), as Rails. It lives in `Query::raw()` through `Model::__sti_scope`, so `unscoped()`, association loads, `update_all`, `delete_all` and `reload` all carry it, like Rails (`Cat.unscoped` keeps the type condition). It is not a default scope: `unscope(..)` of a default scope does not remove it.
3. **Create.** A subtype's create writes its first kind (`Model::__sti_default`); the field is optional in the builder. The base writes NULL. Setting the field explicitly wins.
4. **`becomes::<T>()` / `becomes_as::<T>()`.** Rails `becomes` / `becomes!`: the row read as another model over the table by column name (a runtime match on `Model::COLUMNS`, never a string in user code), every attribute kept; `becomes_as` writes the target's own kind, and into the base clears it. A column the target needs and the source lacks is `Error::Decode`. A target must declare `sti(..)` (it is a hierarchy member) and have no `#[morph_to]` field.
5. **Closed set.** `Family::from_base(row)`, `::all(query, db)`, `::find(key, db)`. A kind with no variant, or NULL without a `#[base]` variant, is `Error::Decode` (Rails `SubclassNotFound`, mapped in `oracle/mappings.toml`). Never a panic.
6. **Descendants are listed, not discovered.** Rails builds `IN (..)` from the classes loaded; here each subtype lists its kinds, so `Firm::query()` returns `Firm` structs for descendants' rows (the family enum returns the precise variant). Rails' SQL `IN` lists are therefore not compared.
7. **Associations** to a subtype need nothing new: `Client belongs_to Firm` and `Firm has_many Client` read through the subtype's condition.

`inheritance_test.rb` was out of scope (no trace, area `misc`). It is now `persistence`/`in` (inscope.tsv, both dialect traces recorded with the pinned Rails, TRACES.sha256 extended). 74 rows: 19 ported (`tests/persistence/inheritance.rs`), 27 `sti-dynamic-new`, 17 `sti-class-reflection`, 11 `sti-unported`. counts.toml was not regenerated (coordinator). `ActiveRecord::SubclassNotFound` maps to `Error::Decode`.

Not done: the other `deferred(sti)` rows (138 across 22 files, e.g. `persistence_test` `becomes*`, `has_many_associations_test`) keep their status; they need Topic/Reply, Person/Membership and other families as models. The feature they need now exists.


Verify note: V4 fails only on `associations__has_one_associations__test_create` and `__test_natural_assignment` (Postgres ids 15 and 27 recorded by Rails against 7 and 16 here). They fail the same on the unmodified 1a9c1f5 sources, so they are not T2 (checked by reverting the library and rerunning).

## D117 — Scale-out to cloud sessions
The 4-CPU coordinator machine saturates at 4 units. The owner approved 6 extra Sonnet cloud sessions, each on its own machine, one unit each, pushing its own branch; the coordinator fetches and merges them as worktree units. Nested attributes builds on autosave (A2, running), so it is queued until A2 merges; dirty tracking + create_with (Y1) takes the slot. Numbers: D118 R1 relation merge, D119 Q2 query cache, D120 S2 schema reflection, D121 K1 association scopes, D122 W2 singular writers, D123 Y1 dirty tracking/create_with. Guide sections 54-59. Next free after this batch: D124.

## D118 — Unit R1: relation merge
Rows: the 76 `deferred(relation-merge)` rows (merging_test 32, relation_test 15, where_chain 10, or 4, the rest across has_many, has_many_through, left_outer_join, mutation, select, named_scoping, null_relation, relations_test).
1. `Query::merge(other: Query<M,..>)` follows Rails' `Merger`: the where and having terms of `self` whose subject the other query also tests are dropped (the subject of a term is its one column, or the left side of `expr = value`; a term mixing columns, such as an `OR` of two columns, has none and stays), then the other query's terms follow, each once. Order adds up, unless the other query was `reorder`ed (new `SelectAst::reordering`); `limit`/`offset` of the other win; joins, groups, CTEs, `distinct` and the lock add up; loaded relations concatenate (`LoadJoin`). The select list is not merged: a `Query` always reads its model's columns.
2. `merge_joined(other: Query<N,..>)` with `N: Within<S, I>` merges a query of a model the left query joins. The scope type stays `S`: tables that `other` joins are in the statement, not in the type. `merge_none(&other)` carries only the emptiness of another model's `none` (Rails `none! if other.null_relation?`), so a `none` of any model empties the scope without a join.
3. `rewhere(cond)` is the same replacement on one query. `only([Clause..])` drops every other clause. `except` stays the set operation; Rails' `except(:order)` is `unscope` (D109). `reselect` is `select`, which already replaces. `regroup` and `extending` stay not provided.
4. `and` / `or` take queries over the model; they check structure as Rails `structurally_incompatible_values_for` (joins, order, group, limit, offset, distinct, lock; a clause set on the left and empty on the right is fine). A violation is recorded in `SelectAst::invalid` and surfaces when the query runs, as `Error::Configuration` with Rails' message (maps to `ArgumentError`). `or` keeps the shared terms outside the `OR`, as `WhereClause#or`.
5. Rails' hash and proc spellings (`merge where: ..`, `merge(-> { .. })`) are `na(R03)`; `merge(nil | false | true)` is `compile-fail`.
6. Gaps (GAPS-PP): `merge-function-expr`, `merge-assoc-scope-eager`, `merge-locked-wrapper`, `merge-skip-query-cache`, `merge-from-clause`, `merge-raw-order`, `merge-annotate`, `merge-cte-raw`, `merge-through-proc-scope`, `merge-first-or-create`, `merge-readonly`, `merge-special-comment`, `merge-join-alias`, `merge-through-proxy`, `merge-select`, `merge-foreign-preload`; the existing `scope-to-sql` and `serialized-attribute` cover the rest.

## D119 — Unit Q2: query cache

Q2 built an explicit query cache (`loco-orm/src/exec/cache.rs`, SPEC §7.9, guide §55) and triaged the 95 `deferred(query-cache)` rows.

Rulings (D61, D66, D87, D93, D94):
1. The cache is a value, not ambient state: `Cached<'a, E>` wraps one executor and is itself an `Executor` (`Primary`, `InTransaction` and `Transact` when `E` is). `db.cached(async |c| ..)` is the block form, `Cached::new(&db)` the long-lived one, and `finish()` ends the scope (Rails' clear on `cache` exit). Nothing is thread- or task-local.
2. Key: rendered SQL plus the debug text of the binds. Only `SELECT`, `VALUES` and read-only `WITH` are cached; every other statement through the handle (`INSERT .. RETURNING`, `UPDATE`, DDL, raw `execute`) empties the cache before it is sent. `FOR UPDATE`/`FOR SHARE` reads are never cached and never clear. Failed reads and reads that began before a clear are not stored. LRU capacity 100, as Rails.
3. `uncached` clears on writes (Rails `dirties: true`), `uncached_clean` does not, `cached` inside it re-enables and clears at its end. A transaction block on a cached executor shares the cache and empties it when the block returns `Err` (rollback).
4. Observability is typed: `stats()` (hits, misses, clears, size) and `on_hit` with `CacheHit { sql, binds, in_transaction }`. `Executor::__in_transaction` is the hidden flag behind the last field.
5. `Query::skip_query_cache()` sets `SelectAst::skip_cache`, copied to `Statement::skip_cache`; preloads of such a query run through `exec::Skipping`. `skips_query_cache()` is the reader.
6. `Row` is now `Arc`-backed so cached rows can be handed out again (`Row: Clone`).
7. A write sent on the inner executor, or on another connection, is not seen; `clear()` is the remedy. A multi-statement write on `Cached<Db>` is refused at compile time: use `cache.transaction`.
8. Association `reload` is `cache.clear()` then the read (Rails' `reload` clears the query cache itself); the reload rows are ported that way.
9. Triage: 74 `port` (53 pass on both dialects without a gap; 21 carry a `known_gap` or an early return: `query-cache-event-payload`, `query-cache-exec-query`, `query-cache-models`, `query-cache-async`, `query-cache-merge`, `batches-api`, `serialized-attribute`, `sqlite-row-lock` on SQLite only), 19 `na(R07)` (middleware, threads, fork, pools, `database.yml` config, not-connected connections) and 2 `na(R09)` (SQL-string and bind mutation). 66 of them are in `query_cache_test.rb`; the rest are `skip_query_cache!` rows of `calculations`, `finder`, `relations`, `relation/mutation`, `relation/merging`, the reload rows of `persistence`, `has_many`, `has_one`, `belongs_to`, `named_scoping`, and six `batches` rows.
10. Guide section 55; next free decision after this unit: D124 (D120-D123 belong to S2, K1, W2, Y1).

## D120 — Unit S2: schema reflection
Built `loco_orm::reflect` (`migrate/reflect.rs`; catalog SQL in `render/reflect.rs`, no driver change: rows come back through `Executor::__fetch`): `db.schema()` via the `Reflect` trait on every executor. Rulings:
1. Inputs have a typed form (coordinator ruling): `columns_of::<M>()`, `indexes_of`, `foreign_keys_of`, `check_constraints_of`, `primary_key_of`, `table_exists_of`, and `column_of(M::col)`, `column_exists_of`, `index_exists_of`, `foreign_key_exists_of` take a model and typed column. The `&str` forms exist only for tables that only a migration knows (a scratch or joined table with no model), so they are not the string-column-name smell of D61. Results are plain data.
2. A default is `DbDefault::Literal` (Rails' `column.default`: no quotes, no cast) or `Expression`; `default_text()` / `default_expression()` / `default_bool()`.
3. `DbColumn::ty` is a closed enum (`DbColumnType`); `sql_type` keeps the database's spelling; Rails' `column.type` symbols are the conformance helper `rails_type`.
4. Blank column comments read as none (Rails stores none).
5. SQLite: foreign-key names and check constraints come from the table's `CREATE` text; unique constraints do not exist (indexes). PostgreSQL reads `pg_catalog`.
6. `index_exists(table, &[cols])` is exact columns in order; Rails' `name:` / `unique:` options are the conformance helper `s2::index_exists`.
7. Ports: `view`, `comment`, `defaults`, `primary_keys`, `reflection`, `column_exists`, `index_exists`, `foreign_key_exists`, `check_constraint_exists`, `timestamp_attributes_*_in_model` (via `Model::CREATED_AT/UPDATED_AT`). A reflected default stands for `Model.new` defaults (loco-orm rows carry none). Gap slugs: change-table-exists-queries, check-constraint-validate, check-exists-option-validation, check-constraint-fixture-products, reflect-schema-qualified, unique-constraint-ddl, null-column-object, binary-default-reflection, serialized-attribute, schema-cache-queries, runtime-primary-key-reconfig, serial-integer-pk, normalize-migration-number, reflection-objects, pluck-all-columns, result-object, insert-all-unique-by-index, instantiate-unknown-attribute, runtime-column-information, lazy-schema-load, schema-cache.
8. `layers.py` is not edited (brief): the module sits under `migrate/`, rank 6.
9. `DbColumnType` variants avoid type names (`Varchar`, `Numeric`, `Day`, `Guid`, ..): an enum variant named `String` makes rustc print `std::string::String` in every compile-fail snapshot (31 `p1_*` / arel ui files), so no snapshot was refreshed.
10. `primary_keys__test_schema_typed_primary_key_column` stays `deferred(schema-reflection)` (so 108 rows ported, not 109): Rails runs it on MySQL only, so a port has nothing to assert on SQLite or PostgreSQL and would pass under perturbation.
11. The two `pg-recorded-serial` `known_gap` calls in `associations__has_one_associations` moved ahead of `Cx::new`: after it, the Postgres run panicked with "made no oracle call" and left a transaction open, hanging the rest of the suite (V4). Introduced on the base by 9f6da77, not by S2.

## D121 — Unit K1: association scopes
D101 gave a relation `scope = |q| ..` over `filter`, `order_by` and `distinct`. K1 extends it and ports the rows that were stubbed `association-scope`.

1. **One-owner shape.** A scope may `limit`, `offset` and `join` / `left_join`. These describe the rows one owner reaches, so `record.related(..)` applies them and `join`, `with`, `exists` and the write paths that take only a key refuse them with `Unsupported` (one marker, `OWNER_ONLY`, on the link's scope). A per-owner limit on a preload would need a window function; not built (GAPS-PP `association-scope-limit` stays for `with`). *(Superseded for `join` / `left_join` by D214 round 3: a scope that only joins is read by every consumer, and the write paths refuse it with `WRITE_SCOPE_JOINS`; `limit`, `offset` and an owner argument stay owner-only.)*
2. **`scope_with = |q, owner| ..`** is Rails' `->(owner) { .. }`: `fn(Query<Target>, &Source) -> Query<Target, _>`, applied by `record.related(..)`; every other consumer refuses it, as Rails does for `eager_load`. Preloading an instance-dependent scope (Rails runs one query per owner) is not provided.
3. **Scope functions return any scope type.** A scope that joins widens its query's scope type (`Query<Item, (Item, Shop)>`), so the function is `fn(Query<M>) -> Query<M, S>` for any `S`; `scope_last` and `requery` hand the rows back as `M`.
4. **`group` / `having` / `select` in a scope are not typed.** `group_by` returns `Grouped`, not `Query`; Rails' `-> { group("title").select("title") }` is written at the call site (GAPS-PP `association-scope-group`).
5. **`includes` / `preload` in a scope lambda is not declared** (loading is explicit, `with`). A condition Rails writes on a joined table (`where("comments.id" => nil).includes(:comments)`) is the typed `left_join(..).filter(.. is_null())` in the scope. A condition on a *through* table (`where "memberships.favorite = ?"` on the target) is the scope of the link it belongs to (`favorite_membership`).
6. **Ported (27 rows):** has_many 7 (the 3 `dependent_*_conditions` rows were `deferred`, now `port`; 3 limit rows moved to the declared limit); has_many_through 6; eager 12; habtm 2 (both `deferred`, now `port`). Re-slugged: the 31 stubs still gapped in those files now carry `association-scope-joins` (a scope with a join read by `with` / `join` / an aliased join), `association-scope-includes` (a default preload), `association-scope-through-column` (an order on the through table's column), `integer-enum`, `relation-to-sql-value`, `association-scope-reorder` or `preloader-spy`.
7. Checks that only count statements (`assert_no_queries` blocks) are `check(key, &sql.statements.len())` over a read of the loaded accessor; the loaded sizes are not oracle-visible.

## D122 — Unit W2: singular association writers

W2 completed the singular writers on top of D111 (`create`, `set`, `clear` already existed for `has_one`, `belongs_to` and `has_one … through`) and ported the writer rows of the four singular files. Added: `reload(db)` on `HasOneOf`, `BelongsToOf` and `ThroughOneOf`; `BelongsToOf::build`; `Record::reattach(Rel, &[targets], db)` and `reattach_ids` for `has_and_belongs_to_many`. Models: `ar/assoc/w2.rs`. Tests: `loco-orm/tests/w2_features.rs` (both dialects), guide §58, SPEC §5.2.1.

Rulings (D61, D87, D93, D94):
1. habtm assignment is a `Record` method, not `assoc(..)`: a habtm has no join model, so it is not a `Joined` proxy, and C1 owns the has_many collection proxies. `reattach` is Rails' `projects = [..]`; `reattach_ids` is `project_ids = [..]` (an unknown key is `NotFound`, nothing changes). One `DELETE … IN (..)` for the targets that left, one `INSERT` per new target, none when the list is unchanged; one transaction.
2. `Project.new` in the list is stored first by the caller; a typed list holds saved records. A blank id in `project_ids` has no typed form, so the "ignoring blanks" row runs the two real ids.
3. `reload` is the relation's `first` (Rails orders by key): `Option<Target>`, not an error for an absent one.
4. `BelongsToOf::build` does not point the owner at the built target; `set` does, after `.create(db)`.
5. Rows that need an unsaved record held in memory, a statement count, or an STI join row stay gaps with a slug each in GAPS-PP (`association-writers-memory`, `polymorphic-optional-morph`, `polymorphic-writer`, `polymorphic-foreign-type`, `composite-key-writer`, `attribute-writer-override`, `sti-join-row`, `association-deprecation`, `sequence-order`; `relation-primary-key` was already recorded). The 61 rows moved from `deferred(association-writers)` to `port`: 11 ported (has_one_through 2, habtm 4, has_one 5), 50 gaps.
6. The `color=` writer override of `Bulb` and the `Account.destroyed_account_ids` class-level hook are model hooks (`before_create` over the stored value, `before_delete`), so the three `build/create/create_bang_with_block` rows and `association_change_calls_delete` / `_destroy` are ported (`attribute-writer-override` in GAPS-PP is resolved by this). `build_with_block` stores the built row and reads it back, as a `Built` shape cannot be read.
7. What is still a gap, and what builds it: an optional `#[morph_to]` (`polymorphic-optional-morph`, `polymorphic-writer`, `polymorphic-foreign-type`: macro work on `Option<Morph>`), composite keys (`composite-key-writer`), assigning an association on an unsaved owner and saving it with the owner (autosave, A2), the STI join row (`sti-join-row`, T2 and K1), failed-save messages over an unsaved target and statement counts (`association-writers-memory`: no key to assert), `deprecated:` associations. Not built in this unit.

## D123 — Unit Y1: dirty tracking and create_with

Built in `loco-orm/src/dirty.rs`, `write.rs` (changeset methods, `update_saved`, `insert_saved`), `query.rs` (`create_with`, `scope_for_create`, `create`, `first_or_create`) and the macro (`Deref` of the changeset to the core `Changes`, `restore`, `update_saved`, `create_saved`). Tests: `loco-orm/tests/y1_features.rs` (both dialects), guide §59, SPEC §6.3 lines. Models: `ar/assoc/y1.rs`.

Rulings (D61, D87, D93):
1. Dirty state belongs to the changeset (`record.change().col(v)`); saved changes belong to the `Saved<M>` a write returns. No in-place mutation, `will_change!`, `clear_*_change`, `previous_changes` on a record, or unsaved-record dirty state (R17).
2. No generated enum: a column is the typed constant; `ColumnRef<M>` is an opaque handle (`is(col)`, `name()` for reports) and `AttributeChange<M>` reads values at their type (`was(col)`, `now(col)`). Simpler than a macro enum and keeps names out of inputs.
3. `changes()` counts a column whose set value differs from the stored one, or an expression; `saved_changes` of an update is the diff of the stored row before and after (so lock version and `updated_at` are in it), of a create the given columns, key and managed timestamps from NULL (a defaulted column that was not set is not a change).
4. `create_with(shape)` takes any create shape (`PartialRow`); later calls replace per column; `without_create_with()` is `create_with(nil)`; `create_with({})` is a no-op. Precedence: explicit values > `create_with` > the query's equality conditions (the later `where` of a column wins; `IS NULL` pins NULL; `IN`, ranges, `OR` pin nothing). The default scope is part of the query, so it is the lowest.
5. `Query::create(new, db)` and `first_or_create(new, db) -> (M, bool)`; `scope_for_create()` answers typed `get(col)`. Rails' `relation.new` draft is read through `scope_for_create` or the created row. A relation's key condition is an equality, so `record.related(rel).filter(..).create(..)` creates a child.
6. Not ported (left `deferred`): relation_scoping rows (`scoping {}` block, ambient; `assert_includes` of a relation); `create_with_value` rows naming a non-column; `new`/`build` array rows (unsaved drafts); nested attributes; key-changing writes (`id=` then save/delete: locking, primary_keys); `clear_*_change`, `will_change!`, partial-write toggles, `reload` of a dirty record, `previous_changes` (volatile timestamps), belongs_to rows that assign an unsaved parent or read `nil` for `parent_changed?`, composite and polymorphic tracking, callbacks that read dirty state (`persistence`, `transactions`, `timestamp`).
7. Counts: 43 rows flipped to `port` (default_scoping 7, named_scoping 6, relations 7, relation 2, dirty_test 10, persistence 2, belongs_to 3, has_many 3, has_one 3). No `known_gap` rows were added, so GAPS-PP.md is unchanged.

## D124 — Unit N2: nested attributes

Built typed nested attributes on A2's `Graph` (`loco-orm/src/write/nested.rs`, SPEC 5.2.4, guide section 60, `tests/n2_features.rs` on both dialects with statement snapshots). Models: `ar/assoc/n2.rs`. Ported 68 rows of `nested_attributes_test` (has_one, belongs_to, `update_only`, `allow_destroy` and the truthy spellings, `reject_if`, `reject_all_blank`, the collection module on `birds`); all but three fail under `ORACLE_PERTURB`, the three being `known_gap(unloaded-relation-value)`.

Rulings (D61, D93):
1. A relation declares `nested(allow_destroy, limit = n, reject_if = path | reject_all_blank | reject_empty, update_only, index_errors)` (bare `nested` is the defaults). It turns `autosave` on (Rails does the same). The target says `#[model(.., params)]`, which generates `<Model>Params` (serde `Deserialize`, `deny_unknown_fields`): `id`, `_destroy`, one optional field per non-key, non-managed column (`Option<Option<T>>` for a nullable one, so JSON `null` is "set NULL" and absence "leave"), plus Rust setters (`BirdParams::new().id(..).name(..).destroy()`). `id` accepts a number, a numeric string or `""` (none); `_destroy` follows Rails' truthiness (`1`, `"1"`, `true`, `"true"`; `""`, `0`, `"0"`, `false`, `"false"`, `null` are false). Opt-in because it needs `Deserialize` and `SqlType` on every column type; `chrono`, `uuid` and `rust_decimal` now build with `serde`.
2. `Graph::nested(Rel, params)` takes one `Params`, a list, `[P; N]`, `Option`, or `NestedMany<P>` (deserializes a list, Rails' `{"0": {..}}` hash in the order written, or one record's attributes: Rails keeps the hash order despite the test's name). The entries are resolved at `save`, inside the graph's transaction, by Rails' rules (`assign_nested_attributes_for_*`): new when no `id`, update by id after reading only the named ids within the owner, `_destroy` only with `allow_destroy`, `reject_if` skipping an update but not a destroy, `update_only` for one-to-one, a new `has_one` replaces the old (set free, or deleted by `dependent`), a record named twice is destroyed if any entry destroys it. Destroys are written first, then the other entries in order.
3. New errors: `Error::NestedNotFound { relation, model, id, owner, owner_id }` (label `not_found`, Rails' message) and `Error::TooManyRecords { relation, limit, given }`, raised by `Graph::save` before any statement (`Kid::__precheck`). Failures are filed on the owner as `rel.col`, `rel[i].col` with `index_errors`, `i` being the entry's position in the params.
4. `reject_if` is a `fn(&Params) -> bool`: it cannot read the owner (Rails' `reject_if: :new_record?` or a proc over the owner is `na(R17)`), and a `limit` is a constant (a method or a proc is not provided).
5. `Graph::validate()` stays synchronous and does not see nested entries (they need the read); the same failures come out of `save`, which rolls back. Gaps in GAPS-PP: `nested-deep` (`parts_attributes: [{trinkets_attributes: ..}]`), `nested-index-errors` / `nested-validate`, `nested-habtm`, `unloaded-relation-value` (harness).
6. Re-triage of `nested_attributes_test.rb`: 23 `na(R09)` (`respond_to?`, class option hashes, `stub(:id)`, object identity, in-memory target state, Ruby subclassing and indifferent access), 6 `na(R17)` (non-hash and unknown-attribute errors are serde errors, an unknown relation is a compile error, the polymorphic build error is a type error, `reject_if` over the owner), `deferred(habtm)` 5, `deferred(composite-keys)`, `deferred(create-with)`, `deferred(delegated-type)`, `deferred(nested-validate)`, `deferred(nested-index-errors)`, `deferred(non-standard-key)`; other files' nested rows re-labelled `deferred(touch-later)` / `create-with` / `nested-validate`.

## D125 — inheritance_test traces and SubclassNotFound mapping
Unit T2 (D116) recorded Rails traces for `inheritance_test.rb` on SQLite and Postgres with the pinned oracle, added them to `oracle/TRACES.sha256` and `inscope.tsv`, and mapped `ActiveRecord::SubclassNotFound` to `Error::Decode` in `oracle/mappings.toml`. The checksums verify. Scope grows by 74 rows (KPI 2 denominator), which D61 wants: STI is built, so its tests count.

## D126 — Unit T3: STI ports

Rows: the 91 `deferred(sti)` rows across 22 Rails files. 45 ported and passing on both dialects (two of them partial: `finder_test:1354`, `persistence_test:520`), 15 ported with a `known_gap` slug, 31 `na` (26 R17, 3 R11, 1 R18, 1 R03). Models in `loco-orm-conformance/src/ar/assoc/t3.rs`: the `Topic`/`Reply`, `Post`/`SpecialPost`/`StiPost`/`SubStiPost`/`ConditionalStiPost`, `Comment`/`SpecialComment`/`VerySpecialComment`, `Category`/`SpecialCategory`, `Project`/`SpecialProject` families, with `Author`, `Developer`, `Tag`, `Tagging`.

Rulings (D93, the unit decides):
1. **A link to a subtype carries its condition.** `default_hop_scope` (the scope every preload, join, through hop and `related` reads) now includes an STI subtype's `type IN (..)`, so `.with(Post::special_comments)` and `join(Post::special_comments)` no longer read the sibling kinds. T2 only had it on `related`.
2. **`Query::widen::<N>()`** reads a query of a subtype as a query of a model over the same table (conditions, order and limits kept; another table is `Error::Configuration` at run). It is Rails `Post.where(..).or(SpecialPost.all)`.
3. **A subtype writes its discriminator everywhere.** `Query::create`, `insert_many` and `upsert` add the subtype's `__sti_default` unless the row set one (T2 did it for `create` only). Rails' mixed `insert_all [{..}, {type: nil}]` is two typed calls, the `nil` row on the base model.
4. **A fixture that stores the base class name** (`posts.type = 'Post'`, `comments.type = 'Comment'`, `categories.type = 'Category'`) gives the kind enum a variant for it; the base model reads `Some(Kind::Post)`. No `#[sti_enum]` family is declared for these: the family has no variant for a stored base name. A record compared with Rails' `assert_equal` is named by its stored class (`__record: "SpecialComment"`) in the conformance `Ser`; `topics.content` (`serialize :content`) is read as the YAML scalar, and `comments.label` as its enum name.
5. **Polymorphic owner that is a subtype**: `#[morph_to(Post, SpecialPost = "Post")]` stores the base class, as Rails' `polymorphic_name`.
6. **`na`**: `build(type: "..")` and `new(type: ..)` rows (15) are `na(R17)`: a runtime discriminator string is `sti-dynamic-new` (T2), and `build` is a draft (R17, D123); `Company.new(..).becomes(Client)` draft rows (R17), `becomes` with virtual attributes, `store_accessor` and `mark_for_destruction` are R11/R17/R18; `store_full_sti_class`, namespaced and abstract classes (`eager_load_includes_full_sti_class` 8 rows, namespaced `joins`, abstract `has_many`) are `na(R17)` (a model is a struct, there is no class registry, `sti-class-reflection`); `Post.instantiate(hash)` is `na(R03)`; `Topic#parent` on a nil key is `na(R17)` (`Option<Id>` never reaches `find`).
7. **Gaps** (GAPS-PP): `relation-unloaded-sql` (7 rows whose recorded value is a relation's SQL text), `sti-integer-discriminator` (2), `preloader-available-records` (1), `sti-unscoped-block` (1), `polymorphic-where-to-sql` (2), `sti-unique-defining-class` (2).

New loco-orm tests: `loco-orm/tests/t3_features.rs` (SQL snapshots on both dialects, behaviour on SQLite and, with `ORM_PG_URL`, Postgres). SPEC §6.1 line, guide §61.

## D127 — Unit A3: autosave rest and callbacks

- **Chain, not more hooks.** `Hooks::callbacks(chain: &mut Chain<Self>)` registers any number of callbacks per point: `after_initialize`, `after_find`, `before_validation` / `after_validation` (`_on(op)`), `validate`, `before|around|after_save`, `before|around|after_create`, `before|around|after_update`, `before|around|after_destroy`, `after_touch`, `before_commit`, `after_commit`, `after_rollback` (`_on(&[Op])`, `after_commit_prepend`). Rails' order: befores and the before halves of arounds in registration order (save outside create/update), the statement, then the around after halves innermost first, `after_create|update`, the `around_save` after half, `after_save`; `after_commit` / `after_rollback` run in reverse registration order unless `commit_in_definition_order()` (Rails `run_after_transaction_callbacks_in_order_defined`); `before_commit` runs just before `COMMIT`. The five `Hooks` functions stay and run first (a normaliser before validation); the chain follows.
- **Halting is an `Err`** (`Error::aborted::<M>(op)` is `throw :abort`); no later callback and no statement run, and an `Err` in an `after_*` fails the write like `after_write`. An `around_*` callback is the `yield` split in two: it returns the closure that is the after half.
- **Validation phase.** `before_validation`, the rules (and `validate` callbacks), `after_validation` run on `valid?` (`validate_with`) and on every write; the `on` is the write's own context (create or update).
- **`touch`** runs the commit callbacks as an update and `after_touch`; a `belongs_to(.., touch)` parent that is hooked hears its commit callbacks too.
- **`Graph::save` is atomic on an open transaction**: a savepoint (`Transact`), so a child that halts takes the parent back out; before, only a pool opened a transaction.
- **Per-instance state is a log.** Rails' `history` / flags like `cancel_save_from_callback` are instance variables; a chain callback is a function of the row, so the ports keep a process-wide log, and a cancel flag is the value `"cancel"` in a column (`ar::assoc::a3`). Rows about Ruby class internals (`save_collection_association` counted, callbacks "added twice", `dup` with `after_initialize`, a lazy load in `validate`) are na with `decision = "D127"`.
- **Gaps** (GAPS-PP): `callback-chain-mutation`, `callback-writes`, `autosave-callback-interleave`, `polymorphic-inverse-callbacks`, `belongs-to-touch-counter`, `belongs-to-dependent`, `after-initialize-association-attrs`, `destroyed-by-association`.

## D128 — Unit C2: collection writes and habtm

C2 built the missing collection writes and ported 46 rows (has_many_through 25, has_many 11, habtm 10). Tests: `loco-orm/tests/c2_features.rs` (both dialects, statement snapshots), guide §63, SPEC §5.2.4. Models: `ar/assoc/c2.rs`. Ports: `tests/associations/associations__{has_many_through,has_many,has_and_belongs_to_many}_associations.rs`.

Rulings (D61, D93, D111, D115):
1. **habtm proxy.** `record.assoc(Rel)` on a `has_and_belongs_to_many` is `HabtmOf` (`push`, `push_all`, `create`, `delete`, `delete_all_of`, `clear`, `replace`, `set_ids`, `first_or_create`, and the C1 reads). It writes the join table by column (`foreign_key` / `association_foreign_key` name them). `clear` removes join rows only, as Rails. Amended by D146: `attach` / `detach` / `reattach` / `reattach_ids` are gone; `HabtmOf` is the only habtm writer.
2. **Scope on create.** A habtm `create` fills the columns the shape leaves out from the relation's equality conditions (`-> { where(title: "x") }`), as `build` does (`scope_for_create`).
3. **Through links.** `push_with(db, &target, join_shape)` and `create_with(db, new, join_shape)` write attributes of the join row (Rails `people.where(readers: { skimmer: true }).create`: the typed condition is an explicit join shape). Equalities of the through link's own scope (`has_many :favorite_memberships, -> { where(favorite: true) }`) are written on every join row the proxy creates; an explicit join attribute wins. `ThroughManyOf::destroy_all` is added.
4. **`replace` is multiset on a through link** (amended by D146: a habtm links a repeated target once). A target listed twice is linked twice; only missing links are added, links of absent targets go as `dependent` says (Rails `post.people = [a, a]` adds a second link).
5. **Counter caches.** `HasManyOf::clear` and `delete_all` go one row at a time when the child `COUNTS` (a `belongs_to .. counter_cache`), so the owner's counter moves; a `delete_all` child deletion also calls `__count_parents`. Fixed a real gap the `clearing_updates_counter_cache` rows found.
6. **`assert_difference` / `assert_queries_count` rows are checkable.** The oracle compares our value with `args[1]` (difference) or `args[0]` (count) and perturbation corrupts it, so D111.9 is reversed: they are ported as `check(key, &difference)`. A row asserting only a count that includes savepoints Rails sends (`assert_queries_count(3) { post.people << person }`) is not checked on that line.
7. **R17 (unsaved drafts).** Rows that build on an unsaved owner or a draft target (`devel.projects.build` before `save`, `Person.new.posts << post`, `sicp.students << ben; sicp.save!`, `collection size from build`) are `na(R17)`; rows about in-memory attribute state of a proxy or timestamps (`updated_at` of an unchanged owner, protected attributes, custom attribute writers, `after_initialize`) too. `test_collection_singular_ids_setter_with_required_type_cast` is `na(R04)` (an id is typed), `test_association_proxy_transaction_method_...` and the `test_<association>` templates `na(R09)`, `habtm_with_belongs_to` (unsaved graph) `na(R18)`.
8. **Re-slugged deferrals** (all `decision = "D128"`): `composite-keys` (8), `counter-cache-morph` (polymorphic counter caches: 13), `relation-primary-key` (6), `through-polymorphic-source` (2), `string-key-models` (4: a `Book`/`Subscriber` model pair with a `nick` key), `callback-chain` (4), `association-scope-through-column` (2), `create-many` (`create([..])`), `upper-case-key-column` (`Bulb`, 3), `replace-failure` (2), `in-memory-counter` (2), `company-self-association`, `morph-has-many-build`, `association-scope-joins`.
9. **Not ported though expressible with more models:** the three `hm_through_association_with_where_clause` rows need the string-keyed `Subscriber`; the fixture-difference rows over `Tagging` need a polymorphic counter cache.

## D129 — Unit X1: schema dump and database tasks
Rulings (D61, D87, D93):
1. The dump is **Loco migration source**, not a Rails-shaped `schema.rb`: one `pub fn schema(s: &mut Schema)` with `s.create_table(..)` per table in name order, columns in table order, indexes and checks inside the table in name order, and `s.add_foreign_key(..)` last. Rails' spellings map systematically: `create_table "x"` is `s.create_table("x", |t| {`; `null: false` is the absence of `.null()` (columns are NOT NULL by default); `id: false` is a table without `t.id()`; `primary_key: "movieid"` is `.primary_key()` on that column; `t.index [..], name:, order:` is `t.index([..]).name(..).desc(col)`; Rails `t.bigint`/`t.integer limit: 2`/`t.float` are `big_integer`/`small_integer`/`double`; `datetime` is without a time zone, `timestamp` with one (SPEC §10.3), so Rails' `timestamptz` rows are `t.timestamp`. A unique or exclusion constraint, which the DSL has no builder for, is dumped as an `s.execute("ALTER TABLE .. ADD CONSTRAINT ..")` after its table.
2. Reflection is typed: `Db::dump_schema(&DumpOptions) -> SchemaDump` (`tables`, `extensions`, `enums`; every column, index, foreign key, check, unique and exclusion constraint a typed value), and `render()` is a pure function of it. Catalog SQL lives in `render/reflect.rs`; PostgreSQL reads `pg_catalog`, SQLite `pragma_*` plus the `CREATE` text for constraint names, checks, deferral and index predicates. The checks loco-orm writes on SQLite for a column's type (`length(c) <= n`, integer `BETWEEN`) are the type and are not dumped as constraints; `ck_<table>_` is stripped from a check's name because the DSL adds it.
3. `DumpOptions`: `ignore(name)`, `ignore_where(f)`, `only(&[..])`, `without_foreign_keys()`, `table_name(prefix, suffix)`, `fk_ignore_where(f)`. As in Rails the prefix and suffix are stripped from dumped names and `ignore` compares the stripped name; a foreign key to an ignored table stays (Rails does the same). A foreign key name is dumped unless it is loco-orm's derived `fk_<table>_<columns>` or `fk_rails_*`. SQLite reads a name from the `CREATE TABLE` text where Rails sees none.
4. The oracle gets `check_match(key, text, pattern)`: Rails asserts on its own text, loco-orm's text is in another dialect, so the port states the Rails regexp as the regexp the dump must satisfy and the oracle supplies the polarity (`assert_match`/`assert_equal`/`assert_includes`/`assert` against `refute_match`/`refute_includes`) and skips an assertion that failed in Rails; perturbed, the polarity flips. Exact-value rows (`dump_schema_versions`, counts, lists) use `check`.
5. `DatabaseTasks` takes what Rails reads from `ENV` as arguments: `target_version(Some("2000_01_01_000042"))`, `check_target_version`, `MigrateOptions { version, scope, verbose }`, `schema_dump_path(config, format, schema_override)`. `migrate` goes up or down to the target and returns the output Rails would print (`MigrateOutcome::output`). A scope selects exactly the migrations of that scope (`Migrations::add_scoped`); an unscoped run skips scoped ones, as the recorded Rails run does. `Migrator::verbose(true)` collects the banner lines (`messages`, `take_messages`; three per migration with Rails' blank line). `SchemaFormat::Sql` names `structure.sql` but a dump to it is `Unsupported` (no `pg_dump`/`sqlite3` client is driven). Create and drop of a SQLite file or a PostgreSQL database; a config on a remote host is skipped with Rails' warning text.
6. `na`: `force: :cascade` (a dump loads into an empty database), column line-up (`types_no_line_up`, `arguments_no_line_up`: loco-orm writes no alignment), `with_postgresql_datetime_type` and `datetime_type =` rows (a process-wide adapter setting, R07), MySQL-only rows (`index_visibility`, `expression_indices_escaping`, R15) and the stubbed `check_target_version` row (R09, there is no method to replace). `interval` and `oid` columns have no DSL type: rows left `deferred(schema-dump-pg-types)` (GAPS-PP).
7. Counts: schema_dumper 52 `port` + 5 `na`, foreign_key 13, database_tasks 29 `port` + 1 `na`, migrator 4. `Cx` rows that stand for Rails' second database (`courses`, `colleges`) use scratch tables.

## D130 — Unit L1: async load, batches, strict loading
Unit L1 built three features and ported their rows (batches_test, relation/load_async_test, strict_loading_test; the eager-load-join rows of relations_test are triaged).

1. **`Query::in_batches(of)`** (`loco-orm/src/query/batches.rs`). Rulings made (D93): (a) the builder is `InBatches` with `start`, `finish`, `order(BatchOrder)`, `load`, `use_ranges`, `error_on_ignore`; terminals are `each`, `collect`, `first`, `take`, `each_record`, `update_all(db, |c| ..)`, `delete_all`, `destroy_all`, `touch_all(time, db)`; Rails' lazy `Enumerator` becomes these terminals, because Rust has no lazy async iterator. (b) A batch is a `Batch` (a `Query` plus, when `load(true)`, the rows); an unconstrained query batches by range (`LIMIT 1 OFFSET of-1` finds the end, then `key > previous AND key <= last`), a constrained one by `key IN (..)`, a one-key batch reads `key = ?`; the statements are Rails' own (traces compared). (c) The enumerator forms ignore `load:` as Rails' `BatchEnumerator#each` does. (d) A relation that is already loaded is a `Vec`: `loaded_batches` slices it in memory (no statement). (e) The cursor is the model's key: multi-column cursors and composite keys are out (`batches-composite-key`); `:start must contain one value per cursor column` is na(R04), the type system. (f) `Changes::touch_all(time, db)` is new (one `UPDATE` of the managed `updated_at` columns). (g) `destroy_all` runs each row's `delete`, hooks included; a row a `before_delete` hook aborts stays and is not counted. (h) `find_each` / `find_in_batches` now skip the query cache for their own statements, which unblocked the six `batches-api` rows.
2. **`Query::load_async(db)`** (`loco-orm/src/query/load_async.rs`). `Loading` is read with `get` / `wait`; `is_scheduled`, `is_loaded`, `is_async`, `reset`, `size`, `is_empty`; `count_async` and `exists_async` are `async_count` / `async_exists?`. A pool that `supports_concurrent_connections()` (more than one connection, not in-memory SQLite) spawns the query at the call; any other executor (transaction, savepoint, connection, pool of one) runs it on first read; `load_now` loads at the call (Rails `async_query_executor = nil`). `loaded?` is true from the call until `reset`, as in Rails. The 11 `asynchronous_queries_test` rows are na: six configure Rails' thread pool (R13), five call the adapter's `select_all` on an ambient connection (R07); `test_async_query_executor_and_configuration` is na(R13).
3. **Strict loading is the type system.** loco-orm has no lazy association read: an association is read through the accessor of a record loaded with `with(..)`, which exists only for the relations asked for, so Rails' `StrictLoadingViolationError` is a compile error (the 12 existing `compile-fail` rows). The 36 rows about the per-record flag, the mode, the global default and the violation logger are na(R01). The 9 eager-load-is-fine rows are ported (two on the PostgreSQL sequence id and two on habtm preload order are gaps).
4. **`eager_load`.** Rails' `eager_load` is `join(rel)` to filter plus `with(rel)` to load (D68.11, SPEC §4): a single `LEFT OUTER JOIN` statement with `t0_r0` aliases is not produced. The 11 `eager-load-join` rows of relations_test about string/hash references (`references`, `order("comments.label")`, `references_values`) are na(R03); `test_to_sql_on_eager_join` (the aliased statement) is na(R17).
5. Counts: batches 48 rows flipped to `port` (+1 na), load_async 35 `port` (+1 na), strict_loading 3 `port` (+36 na(R01)), asynchronous_queries 11 na, relations_test 11 na(R03) + 1 na(R17). Models in `src/ar/assoc/l1.rs`; guide §65; SPEC §4.10.

## D131 — Unit Z1: deprecated associations, scoping, instrumentation

Brief: Z1 (batch 6, cloud). Deferred rows: `deprecated-associations` (87), `scoping` (46) and `instrumentation` (54). Built in `loco-orm`, ported in `loco-orm-conformance` (models `src/ar/assoc/z1.rs`), tests `loco-orm/tests/z1_features.rs`, guide `## 66.`.

1. **Deprecated associations.** `deprecated` is a bare flag on `has_many`, `has_one`, `belongs_to` and `has_and_belongs_to_many` (`Relation::DEPRECATED`, `RelationInfo::deprecated`). A use is an `AssociationUse { model, association, context }`; `UseContext` is Rails' context: `Method(name)`, `Dependent`, `Touch`, `Through { association, model }`, `Preload`, `Join`. A `through` association reports the deprecated hops of its chain with the outermost `through` as the context (`Relation::nested_uses`). Reported from: `related` (Method), `join` / `left_join` (Join, carried by `SelectAst::reports` and `Statement::reports`, so it is reported when the statement is *sent*, and a query-cache hit reports nothing), `with` loads (Preload), `HasManyOf::{ids, set_ids, replace}` / `HasOneOf::{create, set}` / `BelongsToOf::{set, create}` and the through counterparts (Method, name built as Rails does: `create_x`, `x=`, `x_ids`, `x_ids=`), and the generated `touch` and `dependent` code (Touch, Dependent).
2. **Mode is per `Db`, not global.** `Db::set_deprecated_associations(DeprecatedAssociations { mode, backtrace })` replaces `ActiveRecord.deprecated_associations_options =`. `Warn` hands the message to `Db::on_deprecated_association` hooks, or prints it to stderr when there are none (loco-orm has no logger); `Notify` hands the typed use to the hooks only; `Raise` fails the statement or load with `Error::DeprecatedAssociation` (mapped to `ActiveRecord::DeprecatedAssociationError`). `backtrace` is kept for the API; the call-site location Rails appends has no counterpart in an async chain (rows that match it are skipped/volatile in the trace). `not_a_hash`, `invalid_keys`, `invalid_mode`, `invalid_values` and the `true/false` singleton are `na(R04)`: the enum and the bool cannot hold those values.
3. **`reload_x`, `reset_x`, `x_changed?`, `x_previously_changed?`** are `na(R17)`: there is no association cache to reload or reset and no association-level dirty API; a read is always a query. `build_x` is a `known_gap` (`deprecated-build`), `belongs_to dependent` another (`belongs-to-dependent`), the owner-less relation a third (`deprecated-new-record-relation`).
4. **Scoping is a value.** `Query::scoping()` returns `Scoped`: `all()` is `Model.all` inside the block, `unscoped()` is `Model.unscoped`, `scoping(inner)` nests (inner merged over outer with `merge`, so a later `limit` or `create_with` wins). There is no task-local, so the rows that read `Model.current_scope`, call a class method inside the block, or use `scoping(all_queries: true)` (the scope applying to unrelated `update`/`delete`/`reload` calls) are `na(R17)`; `merge_options`, `scoped_find_joins`, `scoped_find_include` assert string conditions/joins (`na(R03)`). `Comment.where(..).scoping { post.comments.count }` is `post.related(..).count`: the association never read the ambient scope in the first place.
5. **Transaction events.** `Db::on_transaction(Fn(&TransactionEvent))`: `Started { id, kind }` when a transaction materializes (its first statement, or the first inside a block nested in it; an empty block reports nothing), `Finished { id, kind, outcome }` with `Commit | Rollback | Restart | Incomplete`, delivered before `after_commit` / `after_rollback` callbacks. SQL is unchanged (`BEGIN` is still sent at once); only the event view is lazy, as Rails'. A nested block opened while its parent has written nothing shares the parent's event (Rails' `RestartParentTransaction`); its rollback reports the parent's `Restart` and a new `Started`. Rows that need an adapter method stubbed to raise (`failed_commit`, `failed_rollback`, `failed_rollback_when_unmaterialized`) or a subscriber that raises (`broken_subscription`) are `na(R17)`; `reconnecting_after_materialized..` is `na(R07)`.
6. **Statement events (D73) and binds.** `StatementEvent::binds()` is the typed `payload[:binds]`; `bind_parameter` rows about the text of Rails' log line and `filter_attributes` are `na(R14)`; `unprepared_statement` is `na(R17)` (loco-orm always binds).
7. **Explain.** `ExplainRegistry` (a value, `Db::collect_explainable(&registry)`) with Rails' rules: collecting, `failed` payloads, `SCHEMA`/`EXPLAIN` names, and the explainable pattern `\A\s*(/\*.*\*/)?\s*(with|select|update|delete|insert)\b`. `Query::explain` stays as before (guide §23, not implemented).
8. Rows: `port` with `decision = "D131"` for every row listed in the table row above; `na(R17)`/`na(R03)`/`na(R14)`/`na(R04)`/`na(R07)`/`na(R18)` as in the rows 2-6; `known_gap` rows: relation_scoping `partial-select` (2), `annotate-comment` (3), `circular-join-alias` (2), deprecated `deprecated-build` (2), `belongs-to-dependent` (2), `deprecated-new-record-relation` (1). `nested_attributes` deprecated rows are `na(R18)`.
9. `oracle/mappings.toml`: `ActiveRecord::DeprecatedAssociationError` = `Error::DeprecatedAssociation`; `sql-equivalences.toml`: two `star-vs-columns` entries (`bind_parameter__test_find_one_uses_binds` L151, `..prepared_statements` L231).

## D132 — Test-harness hang after a failed test
Verify 34 hung for 3.5 hours: `associations` printed `test_create ... FAILED` and then `test_create_association ...` and sat at 0% CPU with no Postgres connection open.

Cause: `Cx::drop` (loco-orm-conformance/src/db.rs) ran `oracle::end()` and only then `SERIAL.add_permits(1)`. `oracle::end()` panics when a test made no oracle call and is not already panicking, which is what a `known_gap` early return produces (`test_create` on Postgres). That panic skipped `add_permits`, so the one permit of the process-wide `SERIAL` semaphore was never returned and the next test waited on `SERIAL.acquire()` forever. No pool, connection, runtime or loco-orm driver was involved (hence no sockets).

Fix: `Cx::drop` creates the `Release` guard first, so the permit goes back on every path, including a panic in `oracle::end` or `drop_private`. As a safety net the `SERIAL` wait in `Cx::open_with` and the BEGIN in `Cx::tx` are wrapped in a 60 s `tokio::time::timeout` that panics with a message naming the cause; tokio's `time` feature is enabled for the crate.

Evidence: before, `--test associations -- --test-threads=1 has_one_associations__test_create` on Postgres hung after `test_create ... FAILED`; after, the 7 following tests pass. With a temporary assertion failure after `cx.tx().await` in `test_create`, the following 7 tests pass on SQLite and on Postgres (temporary panic removed).

D130 review fixes: (1) the pool's `concurrent` flag shares the driver's `is_in_memory` (`:memory:` and `mode=memory`); (2) `InBatches::take`/`collect` are `first_n`/`all`, and SPEC lists `load_async`, `count_async`, `exists_async`, `load_now`, `touch_all`, `loaded_batches`; (3) a zero limit walks nothing; (4) a file-backed SQLite test runs the spawned path; (5) the async_queries rows are na(R09) where they assert Ruby `FutureResult` classes and na(R17) for `AsynchronousQueryInsideTransactionError` (a transaction loads lazily here); R13 no longer names async load; the eager_load and has_many load_async rows are ported through `with(..)` (the event-name check stays out); (6) `load_async` shares one spawn-or-lazy macro, falls back to lazy with no runtime, and resumes a task panic. Item 7 (unused `IN` relation on `each_record`/`destroy_all`) is left as is.

## D139

Cause: Postgres sequences are not rolled back with Rails' transactional tests. `has_one_associations_test.rb::test_create` recorded the new `Account` as id 15 because earlier tests in the file had consumed ids; `Cx::tx` sets every declared fixture table's sequence to `COALESCE(MAX(id),0)+1` after loading, so loco produced 7.

Fix: `Oracle::SequenceReset#before_setup` (prepended to `ActiveSupport::TestCase`, `lib/ar_recorder.rb`) runs after `super`, i.e. after fixtures are loaded, and for every table in the current schema with an int2/int4/int8 `id` column runs `setval(pg_get_serial_sequence(t, 'id'), COALESCE(MAX(id),0)+1, false)`, quietly (not logged as a statement, via `with_connection`, so no connection is pinned). Postgres only. It covers all tables, where `Cx` covers the declared fixture tables; tables without fixtures are empty and reset to 1, which is what a fresh Rust database has.

Re-recording: the recorder only re-records by file or in full, so `record_all.sh postgresql` ran over all 139 files. Re-recording also rewrites run-specific noise (timestamps, object addresses, random tokens, advisory lock keys, trigger-statement table order). Files whose only differences were that noise were restored from git, leaving 57 changed trace files (`insert_all_test.json` was restored too: its recorded dates are relative to the recording day, which the Rust clock does not follow).

Harness side: the first full run showed `Cx::tx` reset only the declared fixture tables, so a table without fixtures (`cake_designers`) kept the sequence state of earlier tests in the shared Postgres database and produced 3 where the new recording has 1. `Cx::tx` now runs one `DO` block that resets every int2/int4/int8 `id` sequence of the current schema, with or without fixtures, the same set the recorder resets. The `hotel_after(.., 2)` helper that created and deleted rows to imitate the old drift is removed. No test outcome changed in any re-recorded trace.

## D145 — sqlx as the single driver, used efficiently

Done in `loco-orm/src/driver/*` (plus `ConnectOptions` in `exec.rs`, new `driver/copy.rs`), tests in `loco-orm/tests/d145_driver.rs`, options in SPEC §7.1, guide section "Connection and driver settings" in `docs/guide/querying.md`. Raw bench JSON: `research/orm-eval/rerun/d145-bench/` (`baseN` before, `sN` after step N). Bench: `loco-orm-bench --only loco-orm,sqlx` (release), SQLite file per contender, Postgres `ORM_PG_URL=postgres://orm:orm@localhost/orm_test`. Microseconds per op, loco-orm only, mean of the 2 runs' medians. The machine is shared and noisy (run to run +-10%, sqlx's own column moves as much), so only large gains are attributable.

| step | sqlite b1 | b2 | b3 | b4 | b5 | pg b1 | b2 | b3 | b4 | b5 |
|---|---|---|---|---|---|---|---|---|---|---|
| D1425 | ST | cursor statements (DECLARE/MOVE/FETCH/CLOSE) pass the write guard on PG; test added, no code change | decisions/D1425.md |
| D1424 | ST | time-zone-aware attributes: one zone (UTC), offset times convert at the call site; propose n/a R17 | decisions/D1424.md |
| D1422 | ST | hstore[] is already a column type (`HstoreArray`); mutate_value_in_array is covered by a copy-edit-set test. Corrects D1420's gap claim | decisions/D1422.md |
| D1421 | ST | PG test isolation: pg_isolate.sh / pg_parallel.sh give each test binary its own database (435 s serial to 140 s); D1417 DISTINCT append skips `*` and alias refs, snapshots re-blessed | decisions/D1421.md |
| D1420 | ST | In-place array mutation (`<<`, `[0]=`) has no form; copy-edit-set through the changeset is detected dirty and persisted (test added); `hstore[]` columns unbuilt | decisions/D1420.md |
| baseline | 83 | 443 | 367 | 358 | 5011 | 120 | 262 | 468 | 440 | 5224 |
| 1 `test_before_acquire` off | 61 | 429 | 355 | 352 | 5833 | 82 | 224 | 435 | 413 | 5071 |
| 2 SQLite WAL + NORMAL + Rails pragmas | 62 | 450 | 134 | 79 | 5944 | 80 | 248 | 465 | 416 | 5427 |
| 3 statement cache, row buffer | no change (defaults kept) | | | | | | | | | |
| 4 no per-row `Arc` | 61 | 514 | 132 | 75 | 5309 | 93 | 242 | 424 | 414 | 5179 |
| final | 64 | 481 | 123 | 61 | 4872 | 96 | 226 | 463 | 416 | 5921 |

Per change:

1. `test_before_acquire` (new `ConnectOptions::test_before_acquire`, default **false**; sqlx's is true). Find by key: SQLite 83 to 61 us (-27%), Postgres 120 to 82 us (-32%); the ping is a whole round trip (a worker-thread hop on SQLite). Other ops are within noise. Trade-off documented: a connection broken while idle fails on first use with `ConnectionLost`; `idle_timeout` 10 min and `max_lifetime` 30 min kept.
2. SQLite file databases get Rails 8.1's `DEFAULT_PRAGMAS` (`sqlite3_adapter.rb`): `journal_mode=WAL`, `synchronous=NORMAL`, `mmap_size=134217728`, `journal_size_limit=67108864`, `cache_size=2000` (`foreign_keys` was already on). Busy timeout stays `lock_timeout` (5 s; Rails has none by default, its generated database.yml uses 5000). New `journal_mode`, `synchronous` and `pragma(name, value)` options (names and values validated as plain words); in-memory databases keep SQLite's defaults unless an option is given. Insert one 355 to 134 us (-62%), update one 352 to 79 us (-78%), reads unchanged. Postgres columns are unaffected by this step (noise).
3. `statement_cache_capacity` (both dialects, default 100) and `row_buffer_size` (SQLite, default 50, sqlx's). Every statement is `sqlx::query(..)`, whose `persistent` default is true, so all are cached prepared statements; nothing to change. Row buffer 512 vs 50, 3 interleaved runs each: b2 450-550 vs 450-500 us, no gain, so the default stays 50 and the option exists for tuning only.
4. Per-row `Arc<RowInner>` removed: `Row` owns its `RowInner`; only the query cache needs clones, so `exec/cache.rs` converts the rows it stores to shared ones (`Row::into_shared` / `clone_shared`, crate-private). Nothing else above the driver cloned a `Row` (neither `SqliteRow` nor `PgRow` is `Clone`, so the cache is why the `Arc` existed). Gain is below noise (100 allocations in a 440 us query); kept because the uncached path is simpler.
5. Streaming: not done, seam needed. `find_each` / `in_batches` already read through bounded keyset queries (`LIMIT of`, Rails' own statements, which the oracle compares), one `Vec<Row>` per batch, so a stream inside a batch gains little. A real stream needs an `Executor::__stream(statement) -> impl Stream<Item = Result<Row>>` that keeps a pool connection or the transaction's connection borrowed across the consumer's awaits (`Db` checks one out for the stream's life; `Transaction` already holds one behind a `Mutex`), and `batches.rs` / `Query::each` consuming it. That touches the sealed `Executor` trait, `exec/cache.rs` and hook instrumentation (one event per stream), outside this unit's files.
6. Postgres `COPY` (`driver/copy.rs`). A plain multi-row `INSERT` (the rendered text is rebuilt and compared byte for byte, so a renderer change makes it decline) of at least `copy_threshold` rows (default 1000, `None` off), no `RETURNING` or `ON CONFLICT`, goes through `COPY .. FROM STDIN` in the text format; the server parses each field with the column's own input function. Values with no exact text form (years outside 1..9999, NUL) fall back to the `INSERT`. 20,000 rows 145 to 83 ms; 100,000 rows 587 to 400 ms (includes building the rows). Tests compare 1,500 stored rows (tab, newline, backslash, `\N`, emoji text, NULLs) with the `INSERT` path, plus the unique-violation and check-violation errors and the row counts. Known differences: tables with row-level security refuse `COPY`, and `INSERT` rules (`DO INSTEAD`) do not run under it; documented, `copy_threshold(None)` is the switch. The statement event still reports the `INSERT` text.
7. Migration advisory lock: already present (`migrate/runner.rs`: `pg_try_advisory_lock(hashtext(db.schema.schema_migrations))`, polled until `lock_timeout`, released at the end, as Rails does). `PgAdvisoryLock` was not adopted: it would only replace those two statements and lose the polling timeout. Added test `concurrent_migrators_serialise` (two `Db`s migrating at once: exactly one applies).
8. `Db::close()` already existed (closes the pool and the replica's pool, waits for borrowed connections). Added a test (a later call fails with `PoolClosed`, size 0) and the guide note.

Tests before and after (`scripts/orm/cargo.sh`): `loco-orm` all targets 289 pass / 4 ignored, then 297 pass (the 8 new) / 4 ignored; conformance `persistence`, `associations` and `querying` (which holds `relation`), `--test-threads=1`: 1388 pass on SQLite and 1388 on Postgres, before and after, none failing. No conformance row observed the WAL/NORMAL defaults: the harness uses in-memory SQLite and Postgres. The visible effects of the defaults are the `-wal` / `-shm` files beside a file database and WAL semantics for other readers. No conformance row inserts 1,000 or more rows in one `insert_all`, so none runs through `COPY`; only `d145_driver.rs` does. `loco-orm-bench` already supported Postgres; the report text now names the SQLite settings per contender and `ORM_BENCH_ROW_BUFFER` overrides the row buffer.

## D147 — N2 review fixes: validate before writing; serde always on

Coordinator review of N2 (D124). Rulings:

1. **Nothing is written before every failure is known.** `Graph::save` used to validate a nested entry in `Kid::__after`, after the owner's row was written; inside a caller's own transaction (where `save` opens none) the owner's change survived the failure. `save` now runs one phase, inside the graph's transaction on a pool: the owner's rules and the attached records' own (`__validate`), then `Kid::__resolve` for every kid (the reads nested entries need: the owner's rows by id, the `has_one` / `belongs_to` current record; unknown ids and a `has_*` owner without its link key fail here), and only then `__before`, the root write and `__after`. The failures are merged into one `Error::Validation`. No savepoint is added. A write by query (`Target::Query`, no record yet) cannot resolve early and still resolves in `__after`. Test: `n2_features`, the owner row is unchanged after a failed `save(&tx)`.
2. **`Graph::validate()` sees new nested records.** An entry with no `id`, not rejected, on a relation that is not `update_only` is validated with `validate_new` in `__validate`, so `validate()` reports the owner and the new records together (`rel[i].col` with `index_errors`). Updates by id, `update_only` and unknown ids need the read and stay in `save` (the gap `nested-validate` is now only those).
3. `nested` on a `has_one` that is replaced uses the same `dependent` mapping as the relation itself (`dependent_tokens`); `restrict` cannot apply to a replaced record and means `nullify` there.
4. `reject_all_blank` and `reject_empty` are bare flags only; `reject_if = reject_all_blank` is a user function of that name, no longer replaced silently.
5. Hidden costs: the loaded record is no longer cloned per entry in `resolve_one`, and `rejected` runs once per entry.
6. A `has_*` owner whose link key is `None` at `save` is an `Error::Configuration`, not entries dropped silently.
7. **Serde is always on for `chrono`, `uuid` and `rust_decimal`** in `loco-orm`: nested attributes deserialize these column types, so a feature flag would only move the failure to the user's build. 

## D148 — Unit A3 review fixes

- **One decode path.** `Model::__found(row, start)` is `__from_row` plus the chain's `after_find` and `after_initialize`; `fetch_models`, eager loads and raw rows use it. Rows an `INSERT`/`UPDATE ... RETURNING` decodes are not "found".
- **One `valid?`.** (A graph checks its records up front with the callback-free `validate_new_rules`, so the callbacks run once per record, at the write.) The sync `validate()` of a create shape and of a changeset now runs `before_validation`, the rules and the chain's `validate` callbacks, and `after_validation`, as the async `validate_with` does. An abort in a validation callback is reported as a failed `valid?` with no messages.
- **`after_touch` on a touched parent**, and its commit callbacks, as for `touch`.
- **Cost.** `defer_settled` shares one `Arc` copy of the row between the commit and rollback closures and boxes `before_commit` only when the chain registered one.
- `callbacks::Loaded` / `Pending` are `Fetched` / `Staged`. `dirty_test` L922 is ported (the after half of an around callback receives the stored row), so `around-callback-dirty` is not a gap. The callback tests moved to `loco-orm/tests/callbacks_chain.rs`; `a3_features.rs` is D81's again.

## D149 — `Query::widen` only widens up the hierarchy

Review of D126 found `Hound::query().widen::<Mutt>()` returned hound rows as `Mutt`. `widen::<N>` now needs `Self: StiWithin<N>`: `N` is the model itself or an ancestor the subtype names in `sti(column, kinds, within = [Base, Parent])` (the macro writes `impl StiWithin<Base> for Subtype`; the reflexive impl is blanket). A sibling or an unlisted model does not compile. The target's default scope is ANDed in (it was dropped). The table check stays as a run-time `Error::Configuration` for a hand-written `StiWithin` across tables, tested in `t3_features.rs`. The STI discriminator default is one function (`write::sti_default`) used by `create`, `Query::create`, `insert_many` and `upsert`.

Four rows D126 had as `na(R17)` are ported: `has_many` abstract-class polymorphic (`SubStiPost` stored as `Post`), `join_model` custom base class (`SubAbstractStiPost` stored under its own name, a morph target without a stored override), `has_one` creation failure with `dependent` (`DestructivePirate`), and namespaced joins (`#[stored("Namespaced::Firm")]` with a table alias for the self-join). Two `na` rows are partial ports: `finder_test:1354` (nil key is the `NotFound` of `find`; the `Reply#topic` read runs) and `persistence_test:520` (the `persisted?` and `previously_new_record?` half; the draft `new_record?` half is R17).

## D150 — X1 review fixes
1. `interval`, `oid` and arrays of `char`/enum columns are dumped as `s.execute("ALTER TABLE .. ADD COLUMN ..")` after their table (NOT NULL and default kept), so the dump loses no column; the two `schema_dumper` interval/oid rows are ported and `schema-dump-pg-types` is resolved.
2. `DatabaseTasks::check_target_version` refuses a `VERSION` that overflows `i64` (`Error::Configuration`); `target_version` returns `None` for it. `truncate_all` lists tables with the catalog query, runs one `TRUNCATE .. RESTART IDENTITY CASCADE` on PostgreSQL, and on SQLite one connection with `foreign_keys` off, then clears `sqlite_sequence`.
3. SQLite index columns come in the one index query, and the PostgreSQL primary-key query is in `render/reflect.rs`.
4. `check_match` is reverted to text containment kinds (`assert_match`, `refute_match`, `assert_includes`, `refute_includes`); `assert_equal` and `assert` rows are exact `check`s: index and check-constraint rows compare Rails' spelling written from the typed dump, the schema file name is compared with Rails' `.rb` extension, the timestamp rows compare a `bool`. The `known_gap` change is reverted; `known_gap` goes before `Cx::new`.

## D151 — Unit S2 review follow-ups
Opus review of S2 (D120): merge after fixes. These are the fixes.
1. Gaps built. `check-constraint-fixture-products`: the fixture's `products_price_check` is read with `check_constraints("products")`. `serialized-attribute` (`defaults.rs`): `multiline_default` is a plain text default, read with `default_text()`. `unique-constraint-ddl`: the PostgreSQL fixture `test_unique_constraints` already has the four constraints; `DbUnique` gains `nulls_not_distinct` (`indnullsnotdistinct`, PostgreSQL 15+). `serial-integer-pk`: the table is raw DDL (`id serial`). `check-constraint-validate`: `add_check_not_valid` (PostgreSQL `NOT VALID`; SQLite has none and adds it validated, as Rails) and `validate_check` (`VALIDATE CONSTRAINT`, PostgreSQL only; a check the table lacks is `Error::Configuration`, no inverse), through `CheckDef.validate`, `DdlOp::ValidateCheck` and `RecordedOp::ValidateCheck`. `binary-default-reflection`: raw DDL; `parse_default` decodes `x'..'` (SQLite) and `'\x..'::bytea` (PostgreSQL) on a binary column, the bytes read as UTF-8 text (a Ruby binary default is a string too).
2. Moved from `known_gap` to `na` (the typed API removes the row; every one has decision D151): `check-exists-option-validation` R17 (the name is a required argument, there is no options hash to leave empty); `null-column-object` R17 (2 rows: `column(..)` is an `Option`, there is no `NullColumn`); `runtime-primary-key-reconfig` R17 (a model's key is its struct); `instantiate-unknown-attribute` R11 (2 rows); `runtime-column-information` R10; `reflection-objects` R10 (3 rows); `normalize-migration-number` R04 (versions are `i64`). 11 rows; their test functions are removed. GAPS-PP now lists only what could still be built, and its `migrations`-labelled querying and persistence rows carry their own area.
3. Names: `foreign_key_named` and `check_constraint_named` return a `bool`, so they are `foreign_key_name_exists` and `check_constraint_name_exists`; `index_named` returns `Option<DbIndex>` and keeps its name. The reflection methods are in the closed verb list (SPEC §11.4).
4. `render::reflect` is not re-exported (`reflect_sql` is gone); its snapshot test is a unit test in the module.
5. `table_exists`, `view_exists`, `column`, `index_exists` and `index_name_exists` run one targeted query each instead of listing everything; PostgreSQL's primary-key flag is a column of the `Columns` query, not a second statement.
6. Small: the dead `if postgres` arms in `indexes` are one read; an SQLite expression key adds nothing (it had pushed an empty string); `CHECK(` without a space is read; the module docs cite SPEC §10.7.
7. Counts: 97 `port` rows remain from the 108 of D120 (11 left as `na`); 8 rows went from `known_gap` to a real check (`test_check_constraints`, `test_multiline_default_text`, the two varbinary rows, `serial/integer`, `test_unique_constraints` and the two validate rows).
8. `defaults__test_default_binary_string` stays `deferred(schema-reflection)` like the typed-primary-key row (D120.10): Rails runs it on MySQL only, so a port had nothing to assert and passed under perturbation. 96 `port` rows remain.

## D151 amendment (H2, 6 Dec)
D151.8 and D120.10 kept `primary_keys__test_schema_typed_primary_key_column` and `defaults__test_default_binary_string` as `deferred(schema-reflection)`. Rails runs both on MySQL only, so they are `na(R15)` (MySQL-only), citing D151. The example apps' test databases are per-boot on Postgres (unique name, dropped on drop) and the SQLite file is per binary.

## D153 — W6-B: `examples/orm_saas` on loco-orm

The rendered `loco new` SaaS starter ported onto loco-orm through the `orm` seam: 31 tests, one base_template snapshot changed (validation errors are typed now), clippy clean, `sea_orm` absent. 17 friction rows (B1–B17) in `coord/w6-friction.md`. Details: `decisions/D153.md`.

## D154 — W6-C: examples/orm_blog

See `decisions/D154.md`.

## D157 — B7-W: bulk writes on the pool, records as rows, upsert names

Full text: `research/orm-eval/state/decisions/D157.md`.

## D161
Full text: `research/orm-eval/state/decisions/D161.md`.

## D162 — Unit Q3: composed_of, implicit_order, deferred rows of four shards
See `decisions/D162.md`. Rulings: `composed_of` is a hand-written trait (no macro); a trailing `none` in `implicit_order` is Rails' trailing `nil`; `query_constraints` orders through `implicit_order`; `alias_attribute` is a second const; `unscope` removes an `OR` group whose branches all test the column. Rows: finder 29, relations 38, update_all 25, insert_all 32.

## D163 — Unit D2: dirty, persistence and transaction-callback rows

Full text: `research/orm-eval/state/decisions/D163.md`.

## D164 — Unit A5: autosave and nested attributes rows
See `decisions/D164.md`. Rulings: `Graph::habtm` is its own method; a new owner saves attached stored records; invalid new `belongs_to` parent / `validate = false` child is left unsaved; three nested levels are one graph per level.

## D165 — Unit I2: counter updates, inheritance rows

Full text: `research/orm-eval/state/decisions/D165.md`.

## D171 — Unit R2: relation state, first_or_create, finders

Full text: `research/orm-eval/state/decisions/D171.md`.

## D172 — Unit Q5: finder + calculations remainder (partial batch)

No loco-orm feature was built; this unit only ported rows. Models: `loco-orm-conformance/src/ar/assoc/q5b.rs` (`TopicByTitle`, `CompanyN`/`ContractN`). Ports: `tests/querying/finder_q5.rs`, `tests/querying/calculations_q5.rs`, and six rows in `finder.rs` (and `titled()` there) that had returned early on the `serialized-attribute` gap now compare whole `ar::assoc::t3::Topic` records (D169's note).

Rulings (D93):
1. **Whole-`Topic` rows use `t3::Topic`** (YAML `content` read as text); `models::Topic` stays for rows that read other columns. `t3::topic!`, `yaml_scalar` and `as_class` became `pub(crate)` so `q5b` can build a differently ordered `Topic`.
2. **`order(nil)`** is no order at all: the same call as the line before it.
3. **`assert_queries_match` over a loaded relation** captures the load and the probe in one window (`check_sql`), as Rails' window includes both; `star-vs-columns` equivalences were generated for them.
4. **`sum` of a foreign key** needs a numeric column: `Id<_>` is not `Summable` (summing keys is meaningless), so `CompanyN`/`ContractN` declare `developer_id` as `i64`.
5. `exists?` on a large number (`finder__test_exists_with_large_number`) was not ported: a typed `Id<_>` is an `i64`, so Rails' `9223372036854775808` has no typed form.

Ported: finder 6 (serialized converts) + 33 (`finder_q5`), calculations 7. Not done (still in `port_backlog.py`, about 150 rows): composite-key finders and calculations, `count_by_sql`/`select_value(s)`/`select_rows`, `find_by_sql` rows, eager-load/`includes` count and `ids` rows, polymorphic and enum/custom-type calculations, `pluck` type-cast rows, query-cache rows, `Hash`-condition rows over aggregates. None is recorded as a gap: they were not built for lack of budget, not because of a framework limit. Writer needs for `render/`: none found.

## D175 — Unit R4: `to_sql`, grouped and joined `update_all`, row values

Full text: `research/orm-eval/state/decisions/D175.md`.

## D176 — Unit H4: has_many remainder

Scope: the first rows of `has_many_associations_test` not passing at the baseline (114). Models `loco-orm-conformance/src/ar/assoc/h4.rs`, tests `tests/associations/associations__has_many_h4.rs`, feature test `loco-orm/tests/d176_features.rs`, guide §80. Full text: `decisions/D176.md`.

## D177

See `research/orm-eval/state/decisions/D177.md`.

## D182

See `research/orm-eval/state/decisions/D182.md`.

## D183

See `research/orm-eval/state/decisions/D183.md`.

## D184

See `research/orm-eval/state/decisions/D184.md`.

## D185 — Unit A6: associations_test remainder

See `research/orm-eval/state/decisions/D185.md`.

## D186

See `research/orm-eval/state/decisions/D186.md`.

## D187

See `research/orm-eval/state/decisions/D187.md`.

## D189

See `research/orm-eval/state/decisions/D189.md`.

## D190

See `research/orm-eval/state/decisions/D190.md`.

## D191

See `research/orm-eval/state/decisions/D191.md`.

## D192

See `research/orm-eval/state/decisions/D192.md`.

## D193

See `research/orm-eval/state/decisions/D193.md`.

## D194

See `research/orm-eval/state/decisions/D194.md`.

## D195

See `research/orm-eval/state/decisions/D195.md`.

## D197

See `research/orm-eval/state/decisions/D197.md`.

## D198

See `research/orm-eval/state/decisions/D198.md`.

## D200

See `research/orm-eval/state/decisions/D200.md`.

## D201

See `research/orm-eval/state/decisions/D201.md`.

## D203

See `research/orm-eval/state/decisions/D203.md`.

## D206

See `research/orm-eval/state/decisions/D206.md`.

## D207

See `research/orm-eval/state/decisions/D207.md`.

## D213

See `research/orm-eval/state/decisions/D213.md`.
## D231
## D236

See `research/orm-eval/state/decisions/D236.md`.

See `research/orm-eval/state/decisions/D231.md`.

## D239

See `research/orm-eval/state/decisions/D239.md`.
## D215

See `research/orm-eval/state/decisions/D215.md`.

## D217

See `research/orm-eval/state/decisions/D217.md`.

## D218

See `research/orm-eval/state/decisions/D218.md`.

## D219

See `research/orm-eval/state/decisions/D219.md`.

## D235

See `research/orm-eval/state/decisions/D235.md`.
## D243

See `research/orm-eval/state/decisions/D243.md`.


## D237

See `research/orm-eval/state/decisions/D237.md`.
| D252 | Unit AW (guide §140): the association gaps left after AU, by slug. Group `loaded-read-silent` ported (4 rows): the statements of the window (`load` + the sync reads of a `Loaded`) are compared with the recorded ones, so the zero-query claim is measured. Round 3 adds: `counter-cache-size` (3), `callback-writes` (1; `test_only_call_after_commit..` restated), `has-many-counter-live` (4; `push` unwired), `after-commit-dedupe` (4: commit callbacks dedupe by (model type, key), as Rails keys class + id). A has_many counter is skipped when the child's belongs_to / morph_to counter moves the same column (`__counted_parents`). See decisions/D252.md. |
| D268 | The conformance library is a chain of crates: `loco-orm-conformance-core` (harness, schema, fixtures, `ar.rs` root) then `-ar1`..`-ar4` (unit model modules, each layer `pub use`s the previous one), and `loco-orm-conformance` is a facade (`pub use loco_orm_conformance_ar4::*`) that owns the tests. Source files stay in `loco-orm-conformance/src/**`, compiled via `#[path]`; modules are registered in `crates/arN/src/{ar_mods,assoc_mods}.rs`, never in `src/ar.rs`. `verify.sh` checks, lints and tests the new crates (`CRATES`, clippy, core lib tests, shard unit `loco-orm-conformance-core/lib`). | The single lib hit >13.6 GB in one rustc (1,480 `#[model]`s; -Z time-passes: macro expansion 3.2 GB, coherence +4.1 GB, typeck 9.5 GB, borrowck 13 GB) and was SIGKILLed on the 15 GB container, blocking v73. Each crate now peaks under 4.5 GB (core ~3.3 GB). Public paths are unchanged; 4 conformance ui `.stderr` files change only in span paths (`crates/arN/src/../../../src/...`). Cross-crate rules (orphan impls in `src/ser_foreign.rs`, `#[morph_to(.., no_from)]` for upstream targets, `oracle::root()` instead of `CARGO_MANIFEST_DIR`) are in `coord/unit-common.md` §"Conformance crate layout (D268)". |
| D269 | Layering (coordinator, for BM D255): `integration` (cache_key/to_param) and `password` (has_secure_password) are API-layer modules, rank 6 in scripts/orm/layers.py beside `model`, so `model` may import `integration`. | They are model-level features, the same layer as model/validate; nothing below exec imports them. |
| D270 | Scope (coordinator, carries out D253): `attributes`, `serialization` and `misc` join IN_SCOPE in scripts/orm/ormlib.py, so kpi.py, manifest.py and the lints count them. `manifest.py generate` (counts.toml, shard scope) runs after this, in its own commit. | D253 moved the areas in scope and their traces/manifests landed; IN_SCOPE was the last place still listing seven areas. Simulated on verify 74: KPI 1/4/5 and the KPI 2 pass counts unchanged, rows 6753 -> 7296, triaged 92.2% -> 85.3% (the newly counted rows are untriaged), no lint newly fails. |
| D275 | Manifest areas (coordinator): `inheritance_test` matches the `persistence` rule in scripts/orm/manifest.py RULES. | D125 put inheritance_test.rb in `persistence`, but RULES had no prefix for it, so `manifest.py generate` (run for D270) rewrote its 75 rows to `misc`. The area is a source field and must come from RULES. |
| D272 | Layering (coordinator, for AT): `present` (presence/blank predicates), `filter` (filter_attributes) and `serialized` (serialize coders) are API-layer modules, rank 6 in scripts/orm/layers.py beside `model`. | Model-level features like D269's; nothing below exec imports them. |
| D406 | n/a ruling batch for the IN and BE candidates: 17 rows per dialect become n/a (R17 x10, R13 x3, R10 x2, R03 x1, R18 x1), their 9 gap stubs are deleted, 9 candidates stay gapped, and the 3 log_subscriber rows are confirmed already n/a (D397). R17 divergences stated: `record-is-a-value`, `static-table-name`, `i64-key`, `every-value-is-a-bind` (owner ruling D93). See `research/orm-eval/state/decisions/D406.md`. | Rails bodies read row by row; each n/a row asserts something no typed loco-orm surface can answer (run-time table-name setters, mutated caller records, per-database executor config, schema-cache query counts). |
| D401 | n/a ruling batch for the QR (D394), AG (D392) and SR (D396) candidates: 14 rows per dialect become n/a (R17 x8, R03 x4, R13 x1, R18 x1), their gap stubs are deleted, 15 rows stay gapped, and has_many `test_find_should_append_to_association_order` is reslugged `sti` -> `order_values`. See `research/orm-eval/state/decisions/D401.md`. | Rails bodies read row by row; each n/a row asserts something no typed loco-orm surface can answer. |
| D402 | (QR) Oracle recorder records typed values (`oracle/lib/typed_values.rb`, spliced into 18 traces) for 55 D397 opaque/volatile assertion rows; advisory-lock L1121 stays volatile and is dropped. | Opaque Ruby objects and volatile strings cannot be matched by the Rust side; a typed table keyed by test id and line gives plain values. Whole-file re-records are not byte-stable, so `bin/splice_traces.rb` copies only the typed entries; everything else is byte-identical to HEAD (proof in D402.md). |
| D396 | (SR) `serializable_hash` is a typed view, `Serializable`/`Spec`; `Serialized<T>` writes the empty document as NULL; gap rows ported: change_table exists queries, PG sequence ids, json schema dump. | A model has no `to_json` (SPEC §2), so `only`/`except`/`include` is a wrapper over the serde output. Rails dumps `{}`/`[]` of a class-constrained `serialize` as nil. User-implementable text codecs (serialized-attribute, custom-coder, custom-attribute-type) are ported through `Codec`/`Coded<C>` (SPEC 4.9.3); `SqlType` itself stays sealed. |
| D395 | Unit BE: `Model::new_from(&record)`, `Clone` for the create shape, `Model::__initial()` in new-record dirty tracking, and `#[model(table_prefix, table_suffix, singular)]`. | Closes `draft-from-record` and `table-name-config` rows of base_test; Rails sets the table settings on a class at run time, loco-orm fixes them per model at the macro. |
| D404 | Unit BE batch 2 (REVIEW first): per family port / build / n/a-candidate for the base, persistence, STI and callback gaps, with API sketches. | No code yet; n/a candidates go to the coordinator, nothing is marked. | `decisions/D404.md` |

## D264

See `research/orm-eval/state/decisions/D264.md`.

## D274

See `research/orm-eval/state/decisions/D274.md`.

## D276

See `research/orm-eval/state/decisions/D276.md`.

## D277

See `research/orm-eval/state/decisions/D277.md`.
## D273

See `research/orm-eval/state/decisions/D273.md`: `empty-projection` accepted narrowly; `tokens()` folds a bare lower-case non-reserved alias/qualifier; `subselect-column-alias` rejected in favour of `Expr::as_`; arel `join-subquery-alias` (L663) closed.

## D321

See `research/orm-eval/state/decisions/D321.md`: `attribute_was_key` / `key_before_last_save` return `Option<V>`, `None` when the store column is unchanged (Rails `color_was` nil, `store.rb:162,184`).

## D322

See `research/orm-eval/state/decisions/D322.md`: `#[db_enum(float)]` with `#[stored(0.5)]` per variant (opt-in form), and the four small enum rows ported (null label, float values, attribute default via the existing `initial`, fixture date by D320).
## D278

See `research/orm-eval/state/decisions/D278.md`.

## D290

See `research/orm-eval/state/decisions/D290.md`.
## D350

See `research/orm-eval/state/decisions/D350.md`: KQ (D251 round 6c): the conformance `Member#membership` has_one is read in key order, because Rails passes `hairy_club` only through SQLite rowid order and the reversed-select run exposes it; loco-orm's first-row-per-owner preload is unchanged.
## D320

See `research/orm-eval/state/decisions/D320.md`: oracle `mask_date_sibling` narrowly masks a `<name>_on` date equal to the day of its volatile `<name>_at` sibling.
## D390

See `research/orm-eval/state/decisions/D390.md` (coordinator): `scripts/orm/precheck.sh`, a fast pre-check every unit runs before its full verify; catches base-merge compile breaks, reversed-select order dependence, stale equivalences and a stale PostgreSQL in minutes (Postgres steps run on a freshly recreated orm_precheck database, never orm_test) instead of a 35-min verify cycle.

## D391

Coordinator: `scripts/orm/precheck.sh` step `postgres_fresh_db` fails when it cannot recreate `orm_precheck` and would fall back to the shared `orm_test` (previously a warning under PASS; seen at 18:09 after a container restart stopped PostgreSQL). `ORM_PRECHECK_ALLOW_SHARED_DB=1` accepts the fallback deliberately. Reason: precheck exists to rule out stale-database false failures (D390), so silently testing against the shared database defeats it.

## D399

See `research/orm-eval/state/decisions/D399.md` (SR): layers RANK for coded/serializable (D396 modules sit with the API layer).

## D396

See `research/orm-eval/state/decisions/D396.md` (SR): `Serializable`/`Spec` (serializable_hash), `Serialized<T>` NULL write, change_table exists queries, PG sequence-id rows and the json schema-dump row ported from gaps.
## D393

See `research/orm-eval/state/decisions/D393.md` (AH, wave 2): closed 4 gap rows (two autosave CPK `assign_ids`, `morph-custom-type`, `morph-custom-columns`), then the morph-optional rows and `association-scope-link` x3 (new `scope_on`, guide §148); the remaining morph / association-scope / preload / inverse-of / eager-load rows stay gapped with their own reasons; `table-name-prefix` x4 listed as n/a candidates for TG.

Outcome: the four `table-name-prefix` rows stay gapped (D395); the habtm strict_loading rows are gapped as `oracle-fixture-physical-order` (rowid/ctid ordering tried and reverted); a multi-level preload plan exists for `Preloader`, but a tuple-wide plan for `Query::with` regressed through/instance-scoped rows and was reverted, so the two second-level grouping rows stay gapped (`preload-grouped-levels`).

## D404

See `research/orm-eval/state/decisions/D404.md` (unit BE): review of ~22 gap rows across 19 slugs; build list, n/a candidates and order.
- `relation-unloaded-sql` nested_through STI x2 (`test_has_many_through_with_sti_on_through_reflection` / `..._on_nested_through_reflection`): CLOSED. Ported with a Post/SpecialComment(STI, default scope)/Rating/Tagging model set (`ah.rs`); each `check_relation_sql` key (L479-L481, L489, L490) sends the link-by-link join (a typed filter on `comments.type` is not expressible on a through join) and compares it with the recorded unloaded SQL; the recorded relation values L475/L486 go through `check`. Per-dialect equivalences in `sql-equivalences.d/ah.toml`; `on-term-order` now also holds when `redundant-parentheses` is claimed (the scope's `AND (..)` group is flattened first).
- Still gapped: `eager-load-self-join` x1 (limit over a windowed has_many plus a condition on the self-joined `number1_fans_people`; no cheap path), `preload-loaded-rows` x2 (a `Preloader` over rows that already carry a loaded relation is a type-level API change; coordinator ruling r7).
- `morph-optional` / `morph-to-optional` / `polymorphic-optional-morph` (5 rows): CLOSED as real ports (join_model `set_polymorphic_has_many` / `_has_one`, has_one nullify + replace on a polymorphic, eager L398). Caveat: join_model L142 (`tags_count`) is unchecked, Rails records its in-memory 2 where the stored counter is 1; eager L398 has no typed nested level through a multi-type morph.
- `association-scope-link` x3: stay gapped; a scope on a named link of a `through` needs a `scope_on(link, ..)` macro surface and a `HopScope` change, beyond the 300-line / 2-hour budget.

## D395

See `research/orm-eval/state/decisions/D395.md` (unit BE): `Model::new_from` and a `Clone` create shape (Rails `dup` / `clone`), initial-aware new-record dirty tracking, and `#[model(table_prefix, table_suffix, singular)]`.

## D392

See `research/orm-eval/state/decisions/D392.md` (AG): `dependent = restrict_with_error` on `has_many` / `has_one`, answering `Err(Error::Validation)` with Rails' base message; the two `test_restrict_with_error` oracle rows are ported.
## D394

See `research/orm-eval/state/decisions/D394.md`: unit QR, `Query::update_each` (guide §149) closes the three relation-update-callbacks rows; composite-key where_chain and update_all join rows ported; remaining merge/select rows re-checked and kept gapped.
## D397

Unit TG (wave 2, no code): per-row triage of the opaque/instrumentation/log-subscriber slugs. 6 rows proposed n/a (R07, R09, R13) via `decisions/D397/manifest-na.patch`; 26 rows assigned to QR/AH/AG/SR, 16 to a recorder change. See `research/orm-eval/state/decisions/D397.md`.

## D405

Unit IN (wave 2, batch 2): first-pass triage of ~20 connection/statement/query-cache/rendering gap rows (build / port / n/a-candidate, nothing marked n/a). See `research/orm-eval/state/decisions/D405.md`.

## D400

See `research/orm-eval/state/decisions/D400.md` (SR addendum to D393): ids-writer, readonly and table-name rows ported; preload-through-hops closed; preload-grouped rows kept gapped with reasons.

## D403

See `research/orm-eval/state/decisions/D403.md` (SR r2): unsaved-record equality, I18n restrict/autosave names, and `#[belongs_to(.., default = path)]` ported; rows closed in GAPS-PP.
## D398

Unit IN (wave 2): 21 statement-name / cached-statement-event / log-subscriber rows ported; `StatementEvent::{name, kind, cached, log_line}`, `Db::log_statements()` (tracing target `loco_orm::sql`). See `research/orm-eval/state/decisions/D398.md`.

## D408

See `research/orm-eval/state/decisions/D408.md` (SR batch 3): protected-environment rows and the three migration-copy rows ported (BigNumeric/json_time dropped for BE's D404); remaining slugs listed there as unmarked candidates.
## D412

Coordinator (owner request): a unit's GREEN after ACCEPT is a targeted verify (`verify.sh unit --through V4 --only <bins>`: V0/V1 in full, V3/V4 on the touched binaries); the full suite runs once per batch at base, which still gates every push. Incremental builds stay off (D227, verify 85 disk). See `research/orm-eval/state/decisions/D412.md`.

## D416

AG batch 6 (coordinator GO): a `before_save` / `before_create` hook can build children through a `Pending` handle. Additive: `Chain::before_save_with_children` and `before_create_with_children` (hooks are registered through `Callbacks::callbacks`, there is no attribute syntax); the existing hooks are unchanged. `pending.build(Model::relation, child)` takes a has_many (`build_one` a has_one) of the hook's own model, so a mismatched relation does not compile (ui probe `bk_pending_build_not_has_many`). The built children travel on `Staged` and are inserted by the existing autosave path (`Has::__after_at` at the `autosave(relation)` marker, else after the after-callbacks) inside the write's transaction, so a failing child rolls the parent back (`tests/bk_built_children.rs`). A hidden `Executor::__tx_ref` gives erased code the concrete `Transaction` / `Savepoint`; outside a transaction the save returns `Unsupported`. Ports `callback-writes` (autosave L911) and `callback-built-children` (associations L592). `persistence__reload_association_cache` is not served (record identity, D407). No in-memory target API (D93 stands).
## D415

See `research/orm-eval/state/decisions/D415.md` (AH): `#[morph_to(.., id_text)]` for a varchar id column closes `morph-string-key` (`test_polymorphic_assignment_foreign_key_type_string`); `primary_key = col` per target (`Author = "Author", primary_key = name`) closes the two Essay rows and `test_polymorphic_assignment_with_nil` (`morph-primary-key`).
## D418

verify.sh `--only` (D412 unit runs): the guide doctest run calls `run_pkg loco-orm .. --doc --features guide`, and filtered mode dropped `--doc` and ran the planned test binaries again under `guide`, so a unit naming `loco-orm/ui` saw 11-14 spurious trybuild mismatches (guide_bookstore types in rustc's "other types implement" hint). Fix: a doc-only run keeps no `--test`/`--lib` selectors under `--only`. Full (unfiltered) runs are unchanged; the base verifies 96-98 never ran ui with `guide`. Protected-script change in its own commit.

## D420

SR: model-table-name-affixes closed (L848/L850/L858 via Model::TABLE on plain and affixed Reminder fixtures); sti-namespaced-record was already ported (D404). See decisions/D420.md.
## D407

n/a batch, see `research/orm-eval/state/decisions/D407.md`: 10 slugs (about 20 rows) to n/a with their existing D rows (D206, D263, D242, D230, D61, D66, D219, D278 extended, D254); the rest stay gap under D205.

## D426

Coordinator ruling on D424: `serialized_attribute__test_serialized_attribute_on_alias_attribute` (:53) to na(R19); its YamlSafeLoad run (`_2`, :659) carries the checked values. See `research/orm-eval/state/decisions/D426.md`.
## D427

Oracle re-record findings (has_one L905 fixture arithmetic, three migration__index rows, record_file.sh and checksum.sh commands); no oracle changes, see `research/orm-eval/state/decisions/D427.md`.

## D428

Patch for `scripts/orm/verify.sh` so a perturbation test binary that aborts fails V3 instead of counting as rejected; for the coordinator to apply, see `research/orm-eval/state/decisions/D428.md`.

## D442

`async-multi-db` is stale: its two rows are already `na(R13)` under D406; docs-only verdict, GAPS-PP row closed, see `research/orm-eval/state/decisions/D442.md`.

## D444

`validation-contexts-associated` and `validations-composite-key` are stale: their rows are already ported and passing; docs-only verdict, GAPS-PP rows closed, see `research/orm-eval/state/decisions/D444.md`.

### D444b

The three `associated-*` validation rows are stale (built by D249, rows already ported); docs-only verdict, GAPS-PP rows closed, see `research/orm-eval/state/decisions/D444b.md`.

## D446

OPEN-RANKED.md: the 106 open gap-carrier slugs (152 rows) ranked by rows flipped per size, with lane and where to build; docs-only, see `research/orm-eval/state/OPEN-RANKED.md`.

## D451

The default load list reaches `related` and `merge`: `association-scope-includes` (2) and `preload-default-scope-merge` (1) ported with a same-table second model + `default_load`; `default-scope-includes` stays gapped. OPEN-RANKED.md §3.1 lists the 38 R17 rows by manifest id. See `research/orm-eval/state/decisions/D451.md`.
## D433

Coordinator ruling: `touch-statement-count` (has_one_associations_test.rb:813, a query count around a touching create) to na(R17); loco-orm touches inline per D262 §7, Rails defers with touch_later. See `research/orm-eval/state/decisions/D433.md`.
## D429

Migrations SQLite engine gaps: (1) sqlite-real-decimal-readback is a write-path overlay (`__with_binds`), no DDL change; (2) sqlite-rebuild-statement-count is a candidate with a written reason (matching 14 means emulating Rails' PRAGMA/temp-copy sequence); bigint stays gapped. See `research/orm-eval/state/decisions/D429.md`.
## D436

See `research/orm-eval/state/decisions/D436.md` (AH): a stored record adopted by a new owner is already `Graph::of(&record)` under `has_one`/`has_many`; join_model L145 `test_set_polymorphic_has_one_on_new_record` ported as a persisted outcome, no API change. The other two N2 rows stay gapped as `association-target-memory`.

## D443

See `research/orm-eval/state/decisions/D443.md` (coordinator): `cache-key-raw-select` row is na(R17); a raw select string in the cache-key digest is an owner exclusion (raw SQL fragments); stub removed.
## D437

GAPS-PP L34 `no-touch` (with `returning-keys`, `schema-qualified-table`) was stale: `.no_touch()` is a macro-generated changeset method honoured by `update` / `update_all` (ported in `tests/persistence/p3b.rs`), `NoTouch` is the class-level guard (D219), and D103 had already closed all three. The row is deleted; no code. See `research/orm-eval/state/decisions/D437.md`.

## D438

GAPS-PP L21 `persistence-composite-key` was stale (composite keys built; the named rows ported or na). Widened by the coordinator to every D413-audit STALE-CLOSE row still in GAPS-PP: 197 defining rows deleted (history rows stay), 11 slugs kept as doubtful. One line per deleted row and the kept list: `research/orm-eval/state/decisions/D438.md`.
- D440: composite-FK belongs_to writers probed; already ported (H3), GAPS-PP `association-writers` row deleted, no code change. D438b: 4 more stale GAPS-PP rows deleted (`polymorphic-writer`, `create-many`, `replace-failure`, `autosave`). See decisions/D440.md, D438.md.
- D447: `morph-target-primary-key` ported (no new attribute; L1473 SQL not compared, morph pair column order). Rest of the morph group awaits an API decision. See decisions/D447.md.
- D447b: `HasManyOf::delete_many` built (one DELETE for delete_all), `test_sharded_deleting_models` ported, GAPS-PP `has-many-delete-many` deleted. `draft-no-readers` is a SPEC 1.1 exclusion, not a build. See decisions/D447b.md.
- D447 item 1: two `morph_to` over one column pair (alias fields), `test_polymorphic_with_custom_foreign_type` ported, GAPS-PP `polymorphic-alias` deleted. See decisions/D447.md.
- D447 item 2: a morph id column shared with an ordinary model field (`morph-shared-constraint`), `test_polymorphic_belongs_to_uses_parent_query_constraints` ported, GAPS-PP row narrowed. See decisions/D447.md.
- D510: `polymorphic-record-attachment` ported (stored morph parent now linked by `belongs_to_morph`), GAPS-PP row deleted. See decisions/D510.md.
- D511: `morph-second-relation` ported: `#[morph_to(.., scope = fn)]` applies a typed `fn(Query<T>) -> Query<T>` to the load of each target; an alias over the same columns gives the second relation. GAPS-PP row deleted. See decisions/D511.md.
- D545: `nested-error-objects` closed: `errors.nested(rel, &base)` takes any base value (`NestedError<'a, R, B = R::Source>`), so the unsaved owner of `test_no_index_when_singular_association` is the draft. GAPS-PP row deleted. See decisions/D545.md.
| D441 | SR | sqlite-bigint-declared-type: global change measured (+1/-3, rejected); built as ColType::JoinKey for create_join_table keys only (+1/-0) | decisions/D441.md |
| D461 | SR | ids-writer-string-keys closed: nested composite key strings (list-element coercion, composite key filter in nested resolve, CrBook::chapters nested) | decisions/D461.md |
## D431

See `research/orm-eval/state/decisions/D431.md` (AH): `Preloader::spec(..).over(Vec<Row>)` preloads a mixed batch of loaded and plain rows (compile-time, no new runtime probe); associations_test L1333 ported; L930 (loaded middle level) stays gapped.

## D448

See `research/orm-eval/state/decisions/D448.md` (AH): a preload of an owner-dependent scope (`scope_with`) reads one statement per distinct owner scope, also when the scoped relation is the first link of a `through` (3 statements, Rails' count); no new grammar. associations_test L945, L974, L995 ported; `eager_load`/`join`/`exists` of such a relation refuse with Rails' ArgumentError text.
| D452 | coord | Push cadence (owner, 2026-12-09): push the base after a merge batch whose items each have a unit's green targeted verify plus a clean coordinator cargo check and manifest lint; the full base verify (V0-V4) runs every ~3 h and is the KPI/status record. A full-verify failure is fixed forward on the branch. | — |
## D452

Owner ruling, 2026-12-09: "Push after narrow." The base no longer waits for a full V0-V4 run before a push. Gate for a push: every merged item has its unit's GREEN (targeted verify, V0-V4 over the touched binaries, plus `cargo test -p loco-orm --doc` when guide or public API changed), and the coordinator's post-merge checks are clean (no conflict markers, no duplicate D rows, `manifest.py lint` ok, `cargo check --all-targets --all-features` over loco-orm, loco-orm-macros and loco-orm-conformance). The full base verify still runs about every 3 hours; its green records STATE.json `last_green`, KPI.md and the status page. A failure in it is fixed forward with a new commit, never by rewriting history. Reason: a full run takes 40-65 min on this 2-core environment, and one small failure (verify 103, a guide doctest) held back a whole batch for an hour.
- D546: `morph-nested-preload` closed: a morph marker takes per-variant nested includes (`Morph.on_<variant>(rel)`), generated by `morph_marker` as `<Key>Nested<N0..>`/`<Key>Loaded<N0..>` with `Preload`/`EagerStep`/`Load` impls, so `eager_test` L1636/L1647 and `test_include_query` are ported (statement counts match Rails) and the typo row is a compile-fail probe. No load.rs change. GAPS-PP rows deleted. See decisions/D546.md.
- D547: `merge-through-scope` closed (QR's D394 add. 3 design, built small): `Record::related_through(rel)` answers `Query<Target, (Target, Middle)>` for a `through` relation (macro-emitted `ThroughScope`, none for `disable_joins`), so `merge_joined(Post::query().join(Post::comments))` names the middle table. `related` is unchanged. Ports `test_through_association_with_joins` / `_left_joins`. See decisions/D547.md.
- D548: `merge-through-proc-scope` closed: a `through` relation whose middle link takes the owner (`scope_with`) applies that link's condition on the middle table when read from an owner (`through_owner_scope`, macro-emitted `owner_scope` + `OWNER_SCOPED` derived from the link). Ports merging_test L354. See decisions/D548.md.

## D480

| D453 | coord | 25 typed-only divergence rows (OPEN-RANKED 3.1) marked na(R17): a record is a value, an association is a query; stub tests removed | decisions/D453.md |
## D453

Owner/coordinator ruling: the OPEN-RANKED.md section 3.1 rows assert an in-memory association target, collection proxy, mutable callback chain or attribute writer, which loco-orm does not have by design (SPEC 1.1). 25 rows are marked `na(R17)` and their stub tests removed; `destroy-returns-false` is left for BE to check against D407, and 9 rows whose tests are real ported checks stay as they are. See `research/orm-eval/state/decisions/D453.md`.

| D454 | coord | Owner exclusions (OPEN-RANKED 4): 7 STI rows na(R05), 6 raw SQL / string join rows na(R03), 1 destroy_async row na(R13), 1 timing row na(R17); stub tests removed | decisions/D454.md |
| D457 | coord | Fast loop: units verify only touched bins, report GREEN per slug without re-merging the base, start the next slug without waiting; coordinator merges and runs post-merge checks. Three new units MG (D458), CW (D459), CB (D460) split off AG/QR/BE queues | - |
| D466 | coord | order_values (merging_test L281/L286) ruled na under D118/D247: both rows assert raw order-fragment text; Loco has no raw order term by design. Also: per-unit D ranges (SR D470-474, AH D475-479, IN D480-484, QR D464/D485-489, MG D490-494, CW D495-499, CB D500-504, BE D505-509, AG D510-514) | decision |
## D454

Owner ruling: the section 4 exclusions of OPEN-RANKED.md are marked n/a with their specific reason, not R17: STI (R05), raw SQL and string-join text (R03), async queueing (R13) and the wall-clock timing row (R17, no oracle value). 15 rows across 10 slugs, their stub tests removed, GAPS-PP rows closed; `cache-key-raw-select` (D443) and `async-load` (D406) were already done. See `research/orm-eval/state/decisions/D454.md`.

## D457
Owner asked for half the remaining time. Two changes. (1) Unit loop: per slug, failing test, implement, `verify.sh unit --through V4 --only <bins>`, push, GREEN, next slug at once; no base re-merge and re-verify on the unit (the coordinator merges and runs the post-merge checks, D452); doc tests only when docs change. (2) Three more Sonnet units on disjoint lanes: MG takes the query.rs merge/select/eager slugs from QR, CW the create_with/Built/touch slugs from AG, CB the association-callback and attribute-type slugs from BE. Guide sections 158-160.
| D462 | SR | composite-key-large-to-sql closed: the 1500-key `to_sql` text is checked through `check_relation_sql`; no ORM change | decisions/D462.md |
| D463 | SR | harness-schema-computers_developers closed (join row inserted, full Computer model, star-vs-columns entries); order_values candidate; fixture-date-postgres skipped (protected fixtures); D462 gains a redundant-parentheses entry | decisions/D463.md |
IN wave 2 queue (D457 fast loop). Slug 1 `association-extensions`: `extension_test.rb:36 test_extension_with_scopes` ported. An extension that must reach a scoped relation (`offset(1)`, a named scope) is a trait implemented for the relation's `Query` (`CommentsQueryExtension` for `Query<F1Comment, F1Comment, ()>`), as `NamedExtension` already is; the proxy trait covers the unscoped call. The `association-extensions` gap row is removed.

## D466

Coordinator ruling: `order_values` (merging_test L281, L286) asserts `order_values == ["title LIKE '%suffix'"]`, the text of a raw SQL order fragment. D118/D247 exclude raw string order terms by design, so these rows are na, not a missing feature (D205 does not apply: the feature is excluded, not absent). D-number collisions between parallel units (D462 used by SR and IN; IN renumbered to D480) are prevented by per-unit ranges listed in the row.
## D481

IN queue slug 2 `association-extension-methods`: `readonly_test.rb:148 test_association_collection_method_missing_scoping_not_readonly` ported. A class method or scope reached through an association (`developer.projects.all_as_method`) is a trait implemented for the model's `Query` (`ProjectAllAs`, `CommentAllAs`), so it follows the relation. The not-readonly refutation is a type fact: a row read through a relation is a `Model`, a read-only row is `Readonly<T>`. The gap row is removed.
| D470 | SR | deprecated-new-record-relation closed: a create shape without the link's key reads `fk IS NULL AND 1=0` (Rails' owner-less relation); no new public API | decisions/D470.md |

## D482

IN queue slug 3 prerequisite: oracle `[exceptions]` maps `OopsError` (comment.rb `class ::OopsError < RuntimeError`, raised by a relation extension override) to `Error::Configuration`, as `RuntimeError` already is. Its own commit.

## D483

IN queue slug 3 `extension-override`: `extension_test.rb:84 test_association_with_default_scope` and `named_scoping_test.rb:600 test_model_class_should_respond_to_extending` ported. An extension that replaces an inherent method (`destroy_all`) cannot be a trait, so `extending(OopsExtension)` returns a wrapper relation (`OopsRelation`) whose own `destroy_all` is the override and which answers `Error::Configuration` for the raised `OopsError` (mapping D482). The gap row is removed.
| D471 | SR | collection-for-new-record-owner-cpk closed: a composite owner-less relation binds the set key columns and IS NULLs the rest (`author_id = 1 AND book_id IS NULL AND (1=0)`); no new public API | decisions/D471.md |

## D484

IN queue slug 4 `relation-extending`: `nested_attributes_test.rb:1219 test_extend_affects_nested_attributes` ported (D205: built, not kept as a closed gap). The association extension is a typed trait (`PostTreasuresExtension::build`) on the nested params type of a `SuperPirate` model (`has_many treasures, as: looter, nested`); it merges its defaults under the given attributes before they become the nested params, so the saved child carries `from extension`. The gap row is removed.
| D472 | SR | association-scope-limit closed: gate was stale (scopes carry limit since K1); `Project.limited_developers` declared and `test_find_with_merged_options` ported; no new public API | decisions/D472.md |
| D473 | SR | habtm-join-alias-name kept as a candidate with a written reason: needs a typed handle for the habtm link alias in a filter plus a raw group, both only to spell a generated alias by string (D214: no string table names) | decisions/D473.md |
| D540 | `assoc(..).build_on(new, &db)` on has_one / belongs_to reports `MethodKind::Build` then builds; `deprecated-build` closed, 2 rows ported (HP) | `build` is a pure value with no handle to report to. See decisions/D540.md |
| D541 | `inverse-of` closed: the existing planner already groups two `belongs_to` preloads over one table into one statement; stale gap call removed, no code change (HP) | `Plan` merges by `SelectAst` shape and unions keys; accessors read loaded rows | `decisions/D541.md` |
| D550 | coord | habtm-join-alias-name (habtm test_join_table_alias, test_join_with_group) ruled na(R03) under D118/D247/D214: both only spell a generated join alias by string in a filter and a raw group | decision |
| D551 | coord | touch-relation destroyed-parent row (belongs_to test_belongs_to_with_touch_option_on_destroy_with_destroyed_parent) ruled na(R17): Rails skips the touch because it holds the parent in memory as destroyed; loco-orm destroy consumes the record by value, so no destroyed parent is held (D433 precedent) | decision |
| D459 | CW | `Built::read`: an unsaved built row reads set values, then the zero of a NOT NULL defaulted column (slug built-record-value) | decisions/D459.md |
| D495 | CW | `Query::create_with_nested`: nested attributes through a scoped create (slugs create-with-nested, create-with-nested-attributes) | decisions/D495.md |
| D560 | CW | sqlite-rebuild-statement-count-divergence ruled an intentional divergence (R17): loco's SQLite rebuild is CREATE __new/INSERT/DROP/RENAME and keeps indexes and views; Rails' 14 is its own table copy. The count half (L425, L442) is dropped from `test_remove_columns_single_statement` / `test_add_timestamps_single_statement` with no gap call; the column checks L430/L447 stay; rows stay `port` | decision |
| D575 | coord | n/a re-triage of feature-reason rows (R01 lazy load 50, R02 dynamic finder 48, R05 STI 7, R08 implicit tx 5, R10 schema reflection 34, R11 attribute API/serialized/store 71, R13 instrumentation/explain/cache/async 34, R18 autosave/nested 10): many were ruled before the feature landed. Under D205 a row whose feature now exists is not n/a. SR re-checks each against the current API; where a typed form exists the row flips to port with a passing test, citing the original D id; otherwise it stays. Units propose, coordinator rules. Root cause of the flattening curve: the port pool was nearly drained (~70 real rows left), while 2621 in-scope n/a rows were never revisited | decision |
| D561 | CW | date-extract built: `sql::extract(DatePart, expr)` (additive; `Func::Extract`, `DatePart`) renders Rails' `EXTRACT(PART FROM x)` on every dialect (parent ruling: no SQLite strftime rewrite, SQLite rejects it at run time as Rails does); typed `i64` nullable, no cast in the render (PG numeric is read through `cast::<i64,_>`); the two extract rows are plain `port`; guide §166 | decision |
| D562 | CW | lateral built: `Query::join_lateral` / `left_join_lateral` (additive; `JoinAst.lateral`) render `JOIN LATERAL (select) AS alias ON ..` on every dialect (SQLite rejects at run time, as Rails); `..encloses_lateral_queries_in_parens` is `port` via sql-equivalences.d/cw.toml; `..produces_lateral_queries_with_alias` stays `deferred(lateral)` (bare Rails alias vs `AS "bar"`, no closed reason); guide §167 | decision |
| D563 | CW | bare alias after `)` folds to `AS "alias"` in the SQL tokenizer (same rule as the AS case, no new reason); `produces_lateral_queries_with_alias` is `port`, settling D562's deferral | decision |

## D515

IN queue slug 5 `async-load`: `has_many_associations_test.rb:3295 test_async_load_has_many` ported with the existing `Query::load_async` (D130/D235), as the has_one and belongs_to ports do: `firm.related(clients).order_by(id).load_async(db)`, read twice (second read: no statement), and the statement subscriber sees one SELECT whose `is_async()` is true. `async_load_target` is the relation's `load_async`; no new API. The gap row is removed.

## D550

Coordinator ruling: the habtm rows `test_join_table_alias` and `test_join_with_group` assert the generated alias `developers_projects_projects_join` / `developers_projects_2` by writing it as a string, in a string condition and a raw `group`. D214 rules out string table names and D118/D247 rule out raw string terms, so the subject of both tests is excluded by design: na(R03), not a missing feature (D205 does not apply). SR's D473 written reason is superseded. The two gap tests and the GAPS-PP row are removed.

## D551

Coordinator ruling: belongs_to_associations_test.rb:887 `test_belongs_to_with_touch_option_on_destroy_with_destroyed_parent` to na(R17). Rails sends no parent `UPDATE` only because the in-memory parent object is already `destroyed?`. In loco-orm a destroy takes the record by value, so no record can be held as destroyed, and the touch has no in-memory state to consult; matching the statement count would need an extra parent read that Rails does not send. This is an intentional divergence from the record-identity model (as D433 for touch-statement-count), not a missing feature. Raised by unit BE.
| D535 | SX | `Query::filter_link` filters a joined link of a through relation (through-table-condition closed) | decisions/D535.md |
| D536 | SX | `inverse_of` accepted on through relations via `InfoInverseOf` (inverse-of-through closed) | decisions/D536.md |
| D474 | SR | relation-primary-key closed for the two eager polymorphic-writer tests (L1455, L1472) with no new API: compared SQL goes through the plain `schema::e::Essay` relation, the `with(writer)` read runs separately (Rails inverse-of sends no preload) | decisions/D474.md |
| D520 | SR | relation-primary-key-through closed for nested_through `test_has_many_through_polymorphic_with_scope`: habtm categories, `Category#essays` (primary_key name, writer_type scope), `writer` belongs_to over authors.name, through scope name=Bob; no new API | decisions/D520.md |
| D521 | SR | inverse-of-reflection-namespace closed with no new API: `AdminAccount`/`AdminUser` structs with explicit inverse_of, the conformance `reflection()` helper spells the `Admin` module prefix as `Admin::` for the recorded `active_record` (naming convention in src/, RelationInfo.model unchanged); L50/L51 compared. |
| D522 | SR | set-ops (Arel intersect/except, 2 rows) ported with no new API: the builders already existed; equivalences star-vs-columns+redundant-parentheses+bind-vs-literal in sr.toml. |
IN queue slug 5 `async-load`: `has_many_associations_test.rb:3295 test_async_load_has_many` ported with the existing `Query::load_async` (D130/D235), as the has_one and belongs_to ports do: `EgClient::query().filter(firm_id = 1).order_by(id).load_async(db)` (`MsClient` is too thin for Rails' Client record), read twice (second read: no statement), and the statement subscriber sees one SELECT whose `is_async()` is true. `async_load_target` is the relation's `load_async`; no new API. The gap row is removed.

## D516

IN queue slug 6 `single-connection-memory`: `locking_test.rb test_no_locks_no_wait` now runs on SQLite. Two changes: (1) the harness gets `Cx::isolated_file` (opt-in SQLite file database with two connections; every other test keeps one in-memory connection), re-applied from the D405 attempt; (2) `TxOptions::deferred()` sends a plain `BEGIN` on SQLite where loco-orm otherwise sends `BEGIN IMMEDIATE` (the D405 finding: Rails' transactions are deferred, so the overlapping read-only transactions wait on each other only here). The port uses `transaction_with(TxOptions::new().deferred(), ..)`. The default stays `BEGIN IMMEDIATE`. The gap row is removed.

## D458

See `research/orm-eval/state/decisions/D458.md`.
| D581 | CW | R12 rows outside arel/relation/querying/calculations re-checked: `left_outer_joins_with_arel_join` and the inner_join `aliased_joins`, `deduplicate_joins`, `eager_load_with_arel_joins` rows are `port` (typed `join_as` / `join_on` / `left_join_as`; orig. D61/D337); the 14 reflection-internal, `references_values`, Arel-node-equality and column/schema-definition rows stay `na(R12)` with a reason each | decision |
| D542 | HP | through-annotation-sql closed: keyed-star stage select (`Node::TableStar`, keys by name), `= ?` for one owner, annotation and polymorphic type term per stage, include-order planning | decisions/D542.md |
| D523 | SR | cte-materialized (2 Arel rows): `Query::cte_materialized`/`cte_not_materialized`, `CteAst.materialized: Option<bool>`, rendered `AS [NOT] MATERIALIZED (`; equivalence star-vs-columns. |
| D524 | SR | full-join (1 Arel row): `Query::full_join_as`, `JoinAst.full: bool` (no kind enum existed), rendered `FULL JOIN`; equivalences empty-projection+outer-join-spelling(+explicit-as on pg). |
| D530 | PY | polymorphic: `morph_changed` / `morph_previously_changed` over a `#[morph_to]` field (key or kind column changed); `test_tracking_polymorphic_changes` ported | decisions/D530.md |
| D531 | PY | custom-attribute-type: `AttributeType::try_serialize` + typed pending slot `Bind::Held` (a refused value is held, reassigned and read back; only the write fails); `types_test` row ported; time-zone-aware custom attributes re-slugged timestamp-volatile (parked with D427 re-record) | decisions/D531.md |
| D525 | EA | eager-load-alias-column ported: `Query::reads_alias::<A>()` names the auto-aliased second visit of a table in a filter/order (checked against the joins, no string alias); the limited-ids `DISTINCT` statement takes Rails' per-dialect shape (SQLite key only, Postgres `expr AS alias_N` before the key) | decisions/D525.md |
| D526 | EA | group-by-association ported: `Query::group_by_relation(relation, db)` groups a belongs_to by its (composite) foreign key and answers `(Target, count)`; through relations are Unsupported | decisions/D526.md |
| D537 | SX | `default-scope-includes`: nested_through default-scope test ported for includes/preload via `default_load`; joins/eager_load passes stay unexpressible | decisions/D537.md |
| D567 | AR | select-with-loads: `Query::all_with(projection, db)` answers `(record, value)` for an `eager_load` query | decisions/D567.md |
| D565 | AR | is-distinct-from (9 rows) and bitwise-ops (5 of 6) ported; bitwise xor stays deferred (SQLite `^` has no closed reason, needs a protected-file change) | decisions/D565.md |
| D566 | AR | grouping-sets: `Node::Grouping`, `sql::{cube, rollup, grouping_sets, together}` for `group_by` (PostgreSQL; SQLite Unsupported) | decisions/D566.md |
## D517

IN queue slug 7 `association-target-memory`, equivalences: `manifest/sql-equivalences.d/in.toml` gains two entries (`test_build_then_save_with_has_many_inverse` L381 and `..has_one_inverse` L390), reason `star-vs-columns+bind-vs-literal` from the closed list: Rails' recorded value is the unloaded relation `SELECT "people".* .. WHERE "readers"."post_id" = 2`; the port reads `post.related(people)` and sends the column list with a bind.

## D518

IN queue slug 7 `association-target-memory`, ported rows: `test_build_then_save_with_has_many_inverse` and `test_build_then_save_with_has_one_inverse` (has_many_through_associations_test.rb L375, L384). A built through target is saved with its owner (`Graph::of(&post).through(..)`, which writes the join row Rails writes through the inverse), the post is reloaded, and the relation's SQL is compared (`check_relation_sql`) with the saved person required in it. `f1::Post` gains `single_people` (has_many through readers). The two names leave the gap row; the other rows of the slug stay.

## D519

IN queue slug 7 `association-target-memory`, design and first group (coordinator: build the 13 rows, D205): the pending-target slot is the existing `Graph` (`has_many`/`through` push a typed draft, `targets`/`attached` read it, `Attached::marked_for_destruction` is the flag); no hidden cache is added to a record. `first_or_initialize` is the lookup (`first`, nothing found) followed by `Graph::of(&owner).has_many(rel, draft)`; `test_first_or_initialize_adds_the_record_to_the_association` is ported that way (L2744 the count taken between lookup and draft, L2746 the draft's name). L2747 (the draft's whole attribute list: the owner key, the column defaults) is not checked: a draft has no typed read of the columns it does not set. Next groups: belongs_to `failing_create`, `marked_for_destruction`/nested, polymorphic has_one.
| D527 | EA | eager-load-self-join closed: `eager_load` plus one `eager_load_as` per self-joined link under a limit over a has_many (no new API); L1020 limited-ids SQL compare waits on `oracle-join-alias-qualifier` | decisions/D527.md |
| D538 | SX | `named-window`: `Query::window`, `Window::named`/`named_unquoted`, single-bound `Frame::*_from`, `Query::bare_select` render Arel's WINDOW / OVER name / bare SELECT text | decisions/D538.md |
| D555 | CB | `regexp-match`: `Text::regexp`/`regexp_ci`/`not_regexp`/`not_regexp_ci` and `Node::Regexp`, Postgres only (SQLite is `Error::Unsupported`); 6 Arel postgres rows to port, bind-vs-literal equivalences in `sql-equivalences.d/cb.toml` | decision |
| D556 | CB | `cache-key` table alias: `Query::from_alias::<A>()` (additive, coordinator-approved) rewrites the select under the alias via `SelectAst::under_alias`; Postgres writes `FROM "t" "a"` without `AS` as Arel does, so the cache digest matches | decision |
| D557 | CB | `partial-select`: `Partial::set(col, value)` stores a column in memory, selected or not (Rails `topic[:title] = ..` never raises); 1 attribute_methods row to port | decision |
| D558 | CB | D575 re-triage of R18 (10) and R05 (7): no flips; STI, object-identity and deprecated-association rows have no typed form; 4 R18 rows listed as candidates for a unit with new fixture models | decision |
| D700 | CB | D575 re-triage of R11/R10 (non-HP files): `#[model(alias_attribute(new = "col"))]` + `Model::has_attribute` (2 base_test rows ported); read_attribute-after-rollback ported as row presence (2), write_attribute-after-rollback compile-fail (2, nil id is a type error); remaining dynamic-attribute, coder-class, define_attribute_methods and schema-cache rows proposed to stay n/a | decision |
| D576 | IN | marked_for_destruction on the pending target: `Graph::..has_many(rel, Destroy(rec))` + `targets(..)[0].marked_for_destruction()`; associations_test `..keep_child_records_marked_for_destruction` ported (L77) | decisions/D576.md |
| D532 | PY | D575 R11 triage: 57 rows (not 71); none flipped (no oracle traces, protected); 9 have a typed form and wait for traces, 48 stay na(R11) with one line each | decisions/D532.md |
| D533 | PY | D575 R11 ports: 8 of D532's 9 candidates flipped to `port` against the existing Rails traces (serialized 4, store 2, read_attribute_for_database, enum attributes_for_database); `attributes_for_database` (attribute_methods) stays na(R11); D532's no-traces claim withdrawn | decisions/D533.md |
| D673 | PY | D575 R10 schema reflection: 26 rows read; 1 ported (json_shared test_column via catalog), 25 proposed n/a | decisions/D673.md |
| D680 | EA | R09 rows in manifests q-r: 12 ported (ResultSet row-hash surface: includes_column, to_a/first/last(n), iter, column_indexes/types, affected_rows; select/count with a block), 40 stay proposed na(R09) | decisions/D680.md |
| D580 | CW | D575 R07 triage: 44 rows re-read against bodies and traces; none flip — the ambient connection/pool/handler is each row's subject (D205); explicit-handle forms were already ported earlier | decisions/D577.md |
| D582 | CW | D575 R12 triage querying/calculations: 5 flipped, rest stay na | decisions/D582.md |
| D568 | AR | closed-list reason `unbounded-limit`: Rails per-dialect "no limit" (`LIMIT -1`/`LIMIT 18446744073709551615`/none) vs loco bound `LIMIT ? = i64::MAX`; ports the 4 select_manager skip/offset rows |
| D569 | AR | R12 batch 4: six arel/table_test rows (skip, having, left_join_as x2, group, where) ported with typed forms; empty-projection/outer-join-spelling/explicit-as/unbounded-limit equivalences in ar.toml; having port judges SQL only (SQLite rejects bare HAVING at run time) |
| D476 | AH | join_model R03 rows ported (8): include/preload polymorphic has_many[_through], has_many_find_conditions, has_many_through_has_many finders; string incidental, typed order_by/eq | decisions/D476.md |
| D477 | AH | eager_test R03 triage: explicit-join row ported (1); string-scan rows stay n/a; 3 select rows undecided | decisions/D477.md |
| D478 | AH | habtm find_grouped + associations_test include_with_order / eager_loading count ported (3); string-subject rows stay n/a (D118) | decisions/D478.md |
| D577 | IN | `HasOneOf::set_counted`: `set` that also answers the owner with its counter-cache columns moved in memory; join_model `test_set_polymorphic_has_one` L142 checked | decisions/D577.md |
| D578 | IN | D575 R09 belongs_to: `test_natural_assignment_to_nil` na(R09)→port (typed `clear` + re-read); proxy/private/stale_target? rows stay na | decisions/D578.md |
| D760 | IN | hop-by-hop through preload after D542: key slot via `owner_slot`/name lookup for the `t.*` link row, `nests_planned` includes hop_mode again (D449f); 4 base failures fixed | decisions/D760.md |
| D761 | IN | D575 R15/R16 re-triage: 5 insert_all `*_without_unpersisted_records_has_no_deprecation` + `count_with_no_parameters_isnt_deprecated` -> port; 2 raw index-hint rows -> deferred(raw-from) | decisions/D761.md |
| D762 | IN | KPI 14 round: new seeded query generator (`loco-orm/tests/qgen_kpi14.rs`), 600+ trees/dialect x several seeds, SQLite vs PG + logical invariants all agree; only mismatch = default NULL ordering (dialect, `nulls_first/last` exists); AR leg skipped (no traces) | decisions/D762.md |
| D763 | IN | KPI 14 AR leg run live: qgen dumps seeded trees as JSON, Ruby/Arel (Rails 8.1.4.1) rebuilds them on sqlite+pg, diff vs loco: 4200 (tree,dialect) pairs, 0 diffs | decisions/D763.md |
| D764 | IN | KPI 14 AR leg extended: grouped count/sum/min/max + explicit nulls_first/last ordering vs live ActiveRecord, seeds default+777, 4200 pairs, 0 diffs | decisions/D764.md |
| D765 | IN | KPI 17 perf vs raw sqlx (loco-orm/benches/kpi17.rs): 6 ops x sqlite/pg, ratios 1.00-1.25; only sqlite insert_many of 1000 over 1.5x (1.52, pg 1.43), per-row Bind/coercion cost, flagged | decisions/D765.md |
| D766 | IN | insert_many(1000): render moves binds (insert_owned), sqlite 1.52 -> 1.18; pg stays 1.3-1.47 because D145 COPY runs at 1000 rows (nocopy 1.00-1.23); threshold left to parent | decisions/D766.md |
| D543 | HP | D575 R01 triage: 50 rows, 5 flipped to port (strict_loading preload reads x4, `related(..).find` leaves the association unloaded), 45 stay na(R01) with the access as the subject | decisions/D543.md |
| D583 | PY | D575 R09 in s–z: 61 rows read; 2 ported (transactions break/return commit), 1 has a typed form but needs a new model, 58 proposed n/a with reasons | decisions/D583.md |
| D584 | PY | D575 R04 in n–z: 14 rows read; 0 ported, 14 proposed n/a (string/untyped inputs, runtime type registry, no-rounding decimal) | decisions/D584.md |
| D600 | AR | R12 batch 7: seven arel/visitors/to_sql_test rows (and, or, in/notin array+subselect, notequal nil) ported with typed forms; bind-vs-literal equivalences in ar.toml |
| D721 | CW | D575 R01/R02 re-triage, batch 1: 11 traced rows flip na -> compile-fail (missing/invalid finder names, find_by_id large literal, lazy-read raises on habtm/unloaded relation, scope not on another model) | decisions/D721.md |
| D800 | BE | `filter-attributes-inherit`: inherited_test `test_super_before/after_filter_attributes` deferred (coordinator ruling) — a model's `filter_attributes` is not inherited by STI kinds; gap in GAPS-PP |
| D801 | BE | `with-lock-joinable`: locking_test `test_with_lock_configures_transaction` deferred (coordinator ruling) — `TxOptions` has no `joinable`/`requires_new`; gap in GAPS-PP |
| D802 | BE | typed fixtures loader `loco_orm::fixtures` built (YAML per table, label ids/refs, DEFAULTS, `$LABEL`, accessor by label, rollback with the transaction); no fixtures oracle trace, so the `deferred(fixtures)` rows keep their status | decisions/D802.md |
| D601 | AR | R12 batch 8: `right_join_as` (JoinAst.right) and multi-predicate ON via `&`; three select_manager rows (on_takes_two/three_params, right_outer_join_class) ported |
| D479 | AH | D575 R03 eager rows with a typed equivalent: string joined preloads, select on joined table (all_with), cpk explicit select (3 rows) | decisions/D479.md |
| D620 | HP | R09 s–z triage slice 1: transaction state after rollback (restore id / custom key / persisted after rolled-back destroy) ported on the table as the observable; assign-nil rows and object-protocol rows stay open | decisions/D620.md |
| D585 | coord | R09 rulings for BE/EA proposals: n/a — relation/mutation bang-mutators x16 (in-place Relation mutation is a Ruby mechanic; loco-orm relations are immutable builders and the non-bang forms are ported), inner_join implicit_joins ivar probe, has_one x4 / has_one_through x2 private-method proxy, habtm x4, hmt x2 (marshal, proxy `transaction`), has_many new-record proxy-protocol rows (Ruby Array compat, lazy class eval, `to_a` dup, proxy `transaction`), EA's 46 t–z rows (type_map, yaml_serialization, yaml_column, 4 singles; reasons in D681). Deferred (D205, feature missing) — inverse automatic_scope_inversing x3. Port — has_many new-record ids set/get, null relations, first/last on new record without queries |
| D674 | PY | R09 in associations*: 68 rows read; 5 ported (has_many block forms), 23 moved to deferred(unsaved-owner/reflection-inverse/stale-target) per D205, 39 stay n/a(R09), 1 with IN | decisions/D674.md |
| D675 | PY | R03 n-z batch 1: multivalue_where, finding_with_conditions and six find_by/find_by! rows plus find_ids, count, multiple_selects moved na(R03) to port (L337); the four first/loaded rows are SX's | decisions/D675.md |
| D676 | PY | messaging corpus app: divergences found while reaching 43/43 | decisions/D676.md |
| D677 | PY | config buckets pool-config, database-url, sqlite-config | decisions/D677.md |
| D672 | PY | corpus sweep on ec8a09fa9: social.32 and commerce.21/23 scheduling masks in corpus_diff.py; jobs J37 harness chaining reported | decisions/D672.md |
| D621 | HP | `Savepoint::savepoint_name()` reports the Rails name `active_record_<depth>`; SQL identifier unchanged; ports test_savepoints_name | decisions/D621.md |
| D681 | EA | R09 rows in manifests t-z (EA share): 46 rows reviewed, none has a typed form; all stay proposed na(R09) | decisions/D681.md |
| D740 | MG | A create shape's `changes()` reads the column's schema default as the value before (Rails `Topic.new.changes` on a `default: true` column): the model declares it with `#[column(initial = f)]`, which `new_record_changes` already honours. Fixture `Topic` declares `approved` (true) and `replies_count` (0). No loco-orm change: `changes()` on drafts existed; the dup rows failed on a missing fixture default, not a missing feature. Unlocks dup `test_dup_with_changes`, `test_dup_topics_are_independent` (D575) | decisions/D740.md |
| D586 | coord | Untriaged rows without an oracle trace (2188 of 2195) are triage-only while new trace recording stays parked with D427: a row that is a plain port pending only its trace becomes `deferred(oracle-trace)`; missing features `deferred(<feature>)` per D205; Ruby-only mechanics proposed na. EA PG-type 88 rows and BE fixtures slice under this rule |
| D682 | EA | PG type tests triage: 181 of 269 rows classified (range/hstore/geometric deferred, schema-dump rows na(R10)); 88 typed rows untriaged until traces are recorded | decisions/D682.md |
| D683 | EA | 88 PG type rows -> deferred(oracle-trace); ar/encryption triage: 211 deferred(encryption), 8 na | decisions/D683.md |
| D684 | EA | connection/adapter slice 1 triage: adapter, prevent_writes, pool, selector, database_configurations (286 rows) | decisions/D684.md |
| D685 | EA | connection/adapter slice 2 triage: connection_adapters/*, sqlite3 adapter/rake/prevent_writes (296 rows) | decisions/D685.md |
| D686 | EA | connection/adapter slice 3 triage: PG adapter/rake/schema/connection + MySQL family na(R15) (443 rows) | decisions/D686.md |
| D687 | EA | top-level connection/fixture triage (290 rows) + json_test ports (5 port, 2 deferred) | decisions/D687.md |
| D688 | EA | adapter-feature file triage, final slice (385 rows); no untriaged row left | decisions/D688.md |
| D860 | AG | R09 n–p re-triage: 2 persistence rows ported (destroyed?/persisted? as row presence); rest proposed to stay n/a(R09) | decisions/D860.md |
| D722 | CW | Query::create scope values win over new() initial defaults (fixes named_scoping L456 after D740) | decisions/D722.md |
| D602 | AR | R12 batch 9: postgres bindparam_increments ported; distinct/distinct_on stay na(R12) (bare SelectCore, no typed form); repaired JoinAst literals after base merge (lateral/right) |
| D603 | AR | R12 batch 10: select_manager where_sql x2 and from_chains ported (bind-vs-literal equivalences); rest stay na(R12) with reasons |
| D840 | AH | D575 R03 string-join rows with a typed alias/left join: user_supplied_joins_order, eager_load_with_string_joins, left_outer_joins_with_string_join (3 rows); 3 proposed n/a under D118 | decisions/D840.md |
| D767 | IN | copy_threshold default 1000→5000 (kpi17 PG insert_many(1000) 1.33–1.47→1.04); COPY column types cached per table, cleared by clear_schema_cache/migrate | decisions/D767.md |
| D622 | HP | `TransactionState` {Open, Committed, RolledBack} + `Transaction::state()` / `handle()` (`TransactionHandle` outlives commit/rollback); ports transaction_open, blank, state_from_rollback/commit; record.transaction_state() and mark_state rows deferred D205 | decisions/D622.md |
| D841 | AH | D575 R03 join_model eager_load_has_many_through_has_many (1 row) + records the n/a rulings for has_many_through/has_one/cascaded rows; 6 join_model rows proposed n/a | decisions/D841.md |
| D842 | AH | D575 R03 associations sweep complete: no new ports; eager L1092/L1365/L1501 and has_many L828/L873/L887 proposed n/a under D118 | decisions/D842.md |
| D843 | AH | Coordinator rulings on D842: eager L1092/L1365/L1501 and has_many L828/L873/L887 stay na(R03) | decisions/D843.md |
| D844 | AH | na(R12) re-triage: schema_definitions 5 rows ported via Schema::recorded | decisions/D844.md |
| D623 | HP | relation/structural_compatibility_test: 4 rows ported by asking `Query::or` (D118) the compatibility question; no new API | decisions/D623.md |
| D624 | HP | transactions_test test_transaction_per_thread ported: three tokio tasks, one transaction each, isolated db; no new API | decisions/D624.md |
| D1960 | SR | KPI 3 audit, seed 20261209: 244 sampled, 5 disagree (2.0%), 12 code-only mismatches; no rows flipped | decisions/D1960.md |
| D1961 | SR | KPI 3 follow-up: 3 rows ported, persistence _3 stays na(R15) (MySQL-only; corrected 4/244 = 1.6%), polymorphic exists open, 11 reason codes fixed | decisions/D1961.md |
| D845 | AH | na(R12) re-triage: default_scoping L688 ported; L486/named L443/where_chain L218 proposed na | decisions/D845.md |
D861: nested_attributes R09 re-triage; ported L142 foreign-key row, rest proposed n/a
| D625 | HP | D575 re-triage of na(R13)/na(R07) approved by the coordinator: 7 groups stay na with their codes (schema_dumper datetime-type rows move to na(R15)), s* R09 leftovers stay na(R09); per_thread and structural_compatibility ported (D623/D624) | decisions/D625.md |
| D626 | HP | KPI 15: seven PG fault scenarios (deadlock, serialization failure, statement timeout, dropped connection, exhausted pool, cancelled future, concurrent writers) in loco-orm/tests/kpi15_faults.rs; proxy-only scenarios stay open | decisions/D626.md |
| D627 | HP | A connection lost under a statement of an open transaction reports `ConnectionLost{InTransaction}` (was BeforeSend/AutocommitWrite); found by D626 | decisions/D627.md |
| D689 | EA | na(R17) re-triage of traced files (570 rows audited); first ports batch: 21 rows flipped to port | decisions/D689.md |
| D604 | AR | D575 R04 in a–m: 61 rows read (73 R04 rows have traces, 13 adapters rows none); 0 ported, all proposed n/a (string/untyped input, before_type_cast, type registry, no-rounding decimal); 6 sqlite3 quoting rows have a typed form but need a trace | decisions/D604.md |
| D628 | HP | KPI 15: in-process fault proxy (loco-orm/tests/faultproxy) and seven proxy scenarios (cut during COMMIT both ways, mid statement, mid autocommit write, mid read, restart, delay) in kpi15_proxy.rs; blackhole deferred(client_deadline) | decisions/D628.md |
| D690 | EA | na(R17) re-triage of traced files (570 rows audited); ports batches: 24 rows flipped to port | decisions/D690.md |
D862: KPI 13 audit: 10/10 specs + invariants exist; 0/10 apps implemented (no ruby/, src/, gen.rs, corpus crate, corpus_diff.py)
D863: KPI 13 ledger pilot slice 1: loco-orm-corpus crate + corpus_diff.py + G01 agrees with ActiveRecord
| D846 | AH | calculations_test na(R03) re-triage: 13 rows ported (grouped functions, from option, multi-table pluck, having through association) | decisions/D846.md |
| D640 | SX | KPI 13 jobs: timestamp text spelling normalised in corpus_diff; AR insert_all clock set explicitly (intentional, harness-side) | decisions/D640.md |
| D702 | CB | KPI 13 analytics slice 1 (7/49 steps agree, A02 deferred(date-functions)) + KPI 8 fast mode in run.sh | decisions/D702.md |
| D741 | MG | `Model::new_from(&record)` leaves out the lock version, as it leaves out the key and the managed timestamps, and starts from `column_defaults()`: a copy begins at the lock's default and its `changes()` has no lock entry. Fixture `ar::LockedCar` (cars with `#[lock_version]`, `initial = 0`). Unlocks dup test_dup_locking_column_is_cleared, test_dup_locking_column_is_not_dirty | decisions/D741.md |
| D742 | MG | The readonly marker is not a missing feature: `Query::readonly()` / `Readonly<M>` exist (D219). A draft has no readonly state, so dup `test_not_readonly` is ported as "the copy's `create` does not fail". `test_is_readonly` stays na(R09): Rails keeps the flag on `dup`, D219 makes the copy of a `Readonly<M>` writable on purpose, so the oracle's `true` is a decided divergence | decisions/D742.md |
D864: KPI 13 ledger slice 2: G02-G15 reads agree with ActiveRecord (15/43 ledger steps); full seed with periods/journals/entries/holds/snapshots/rates
| D847 | AH | typed `%` / Rem operator in the expression DSL; calculations L402 ported | decisions/D847.md |
| D848 | AH | KPI 6 no-Ruby-idioms scan: 0 leaks/dyn-any/ambient/unwrap; rulings needed for MorphLoaded Deref, 10 str-name, 12 expect | decisions/D848.md |
| D629 | HP | `ConnectOptions::client_timeout(Duration)` (PG, default off, SQLite Unsupported): bounds each statement, commit and rollback; expiry returns `ConnectionLost{phase}` (deviation from `Timeout{Client}`, to match faults.toml) and discards the connection; per-query override not built | decisions/D629.md |
| D588 | coord | KPI 6 (D848) scan rulings applied to scripts/orm/api_scan.py: str-name skips 8 more output-only fields (Error.association/relation/table, ErrorKind.relation, AssociationUse.association, UseContext.association, KeyLookup.columns, RuleInfo.column), the raw:: module (result column names by definition) and Messages::nested_attribute_name (i18n key); deref skips MorphLoaded (no query, transparent access to a loaded record). Production .expect() on stated invariants accepted. Unguided items go to guide coverage |
| D587 | coord | KPI 13 corpus: the loco side of every step uses the typed loco-orm API; raw::query only where no typed form exists, recorded as a gap and counted deferred(<feature>), never agree (same SQL text on both sides tests nothing). corpus_diff.py lives at loco-orm-corpus/scripts/ |
| D641 | SX | KPI 13 jobs: SQLite RESTRICT FK failure (code 1811) mapped to `foreign_key_violation` in `driver::by_code` (Loco defect, fixed with test); J37 Ruby rescue-outside-savepoint fix; J26 json-path-filter deferred | decisions/D641.md |
D865: KPI 13 ledger typed-aggregate redo: 13/15 agree on typed API; G07,G13 DIFF = Loco defect (SQLite Decimal bound as TEXT vs numeric SUM)
| D630 | HP | KPI 15: the remaining conn.blackhole scenarios (streamed read, preload, savepoint, COMMIT, migration) in kpi15_proxy; streamed read between batches ends as PoolTimeout (reconnect blocked until acquire_timeout), accepted alongside ConnectionLost | decisions/D630.md |
| D743 | MG | `Model::new_from` runs the chain's `after_initialize` (with `None`, as `new()` does), as Rails `dup` runs `init_with`. Fixture `ar::DupTopic` (topics, callbacks) sets a flag. Unlocks dup test_dup_after_initialize_callbacks | decisions/D743.md |
| D744 | MG | Newcomer trial (KPI 9, before): 20 fresh tasks from the four guide chapters, 17/20 compile first try (85%), 19/20 pass after one repair (95%). Causes: hidden `sql::*` / `MigrationState` imports (2), `NotFound` documented without `lookup` (1), SQLite RESTRICT surfaced as `Database` (1). Scratch tasks stay uncommitted | decision |
| D745 | MG | `migrate::prelude` re-exports `Migrator` and `MigrationState`; guide shows the `sql::*` import where `count()` first appears (querying §3.6, §7) and the migrate import path (migrations §5.1); basics §12 documents `NotFound { model, lookup }`, `is_not_found()`, and how to fail a transaction on purpose | decision |
| D746 | MG | SQLite reports a `RESTRICT` parent delete as extended code 1811 (trigger constraint) with the foreign key message; `driver::translate_for` maps that to `Error::ForeignKeyViolation`, as the guide promised. After the fixes the 20 newcomer tasks all pass (t17 included) | decision |
| D850 | AH | guide coverage batch 1: validation errors/messages/contexts written into basics §6, validate plumbing #[doc(hidden)] (unguided 322 → 278) | decisions/D850.md |
| D851 | AH | guide coverage batch 2: write::* proxies/counters/nested errors/callback-chain spellings written into guide, macro plumbing #[doc(hidden)] (unguided 278 → 216) | decisions/D851.md |
| D768 | IN | `Query::from_raw`: verbatim source after `FROM` (Rails `from("edges /*! USE INDEX .. */")`); DELETE/UPDATE ignore it. Ports calculations from_option_with_specified_index and delete_all_with_index_hint | decisions/D768.md |
| D769 | IN | sql-equivalences for from_option_with_specified_index L892 (raw string where) | decisions/D769.md |
| D770 | IN | `TxOptions::joinable` + `is_joinable()` + nested `Transaction::with_lock`; ports locking with_lock_configures_transaction (with-lock-joinable) | decisions/D770.md |
| D642 | SX | KPI 13 jobs J38-J44 concurrency on SQLite: BEGIN IMMEDIATE serialization, Ruby busy timeout 60 s (starvation, not semantics), fixed worker names, J43 rollback instead of network cut, J44 n/a | decisions/D642.md |
D866: SQLite Decimal binds as REAL when it round-trips (else TEXT); fixes HAVING SUM <> 0; regression test ag_decimal_aggregate; ledger G07 agrees
D867: aggregate Select already has limit/offset; ledger G10 uses typed limit(10)
D868: ledger write steps G16-G19 typed posting rule; fixed clock both sides; corpus_diff normalises zero-fraction timestamps; 18/19 agree (G13 deferred)
| D605 | AR | ui probes stable under default and --all-features: guide_bookstore gated off under `cfg(trybuild)`; 25 stale stderr (D566 Within impls, fmt reflow) re-recorded after reading each diff; first-error-line audit lists the generic E0308 probes | decisions/D605.md |
| D631 | HP | client_timeout also bounds the reconnect after a failed release ping (per-pool lost flag, PG acquire raced against one more deadline); the streamed-read blackhole now ends exactly as ConnectionLost{BeforeSend}; PgOpts is Clone | decisions/D631.md |
| D900 | CM | cms corpus app harness conventions: six-digit time patch in run.rb, blob rendering in corpus_diff.py canon, one step per diff run, raw-SQL steps | decisions/D900.md |
| D901 | CM | SQLite ON DELETE RESTRICT refusal (code 1811) maps to ForeignKeyViolation; found by cms.28; test on both dialects | decisions/D901.md |
| D902 | CM | cms subtree rewrites bump lock_version on both sides (update_all hash semantics) | decisions/D902.md |
| D643 | SX | typed JSON path reads `number_at`/`text_at` (SQLite json_extract, PG jsonb_extract_path) with type guard; J09/J26 now typed | decisions/D643.md |
| D644 | SX | jobs J15 typed; gen.rs at SPEC scale-1 volume (20,000 jobs); remaining 5.2/5.3 shape gaps listed | decisions/D644.md |
| D645 | SX | jobs gen.rs at SPEC 5.2 scale-1 distributions (Zipf queues/classes, full status mix, batches, workers, recurring); 5.3 shape sets still open | decisions/D645.md |
| D647 | SX | generic corpus_diff PG tier (`--pg`); jobs first adopter; naive-timestamp columns and Stale-skip claims | decisions/D647.md |
| D903 | CM | cms concurrency on SQLite: whole-unit retry (200x, short sleep) on deadlock/serialization_failure/busy and lock_timeout (SQLite busy codes map to lock_timeout; no BEGIN IMMEDIATE in TxOptions); scheduling-dependent ids of cms.37 taggings compared as multisets | decisions/D903.md |
| D904 | CM | `update_all` bumps `#[lock_version]` by default (Rails hash form, matches the code); new `Changes::keep_version()` is the typed form of Rails' string `update_all("hits = hits + 1")` that leaves the version alone; SPEC 6.5 and basics.md corrected; test cm_update_all_expr on SQLite+PG | decisions/D904.md |
| D905 | CM | `JsonPath::bool_at` (JSON boolean at a path; NULL unless `true`/`false`; SQLite json_type guard, PG jsonb_typeof boolean); cms.09 featured flag; test cm_json_bool on SQLite+PG | decisions/D905.md |
| D852 | AH | guide coverage batch 3: migrate::* constraints/reflection/DatabaseTasks written into migrations §8a (unguided 216 → 143) | decisions/D852.md |
| D853 | AH | guide coverage batch 4: exec/query_logs/raw/types/coded written into basics §21, 4 plumbing items #[doc(hidden)] (unguided 143 → 97) | decisions/D853.md |
| D854 | AH | guide coverage batch 5: expr/filter/insert_select written into querying §172, 2 bound traits #[doc(hidden)] (unguided 97 → 79) | decisions/D854.md |
| D855 | AH | guide coverage batch 6: upsert/integration/load/model/password/rails_time written into basics §22, 5 sealed-bound items #[doc(hidden)] (unguided 79 → 36, all query::) | decisions/D855.md |
| D856 | AH | guide coverage batch 7: query::* written into querying §173, 3 argument-bound traits #[doc(hidden)] (unguided 36 → 0; scan clean) | decisions/D856.md |
| D723 | CW | D575 R01/R02 batch 2: inverse_associations 611/619 na(R01) -> deferred(inverse-on-related-find); rest proposed n/a to coordinator (see D721.md) | decisions/D721.md |
| D724 | CW | D575 R01/R02 remaining 50 rows: coordinator ruling applied (21 na(R09), 29 na(R17), 9 stay na(R01)) | decisions/D724.md |
| D920 | CO | KPI 13 commerce corpus app: 43 steps agree on output; steps 21/23 table dump differs only by race-winner identity; 31/33 n/a on SQLite | decisions/D920.md |

## D703
KPI 13 saas: corpus_diff.py normalises the schedule-dependent `Concurrent <k>` titles of saas.28 (and the saas.46 hash does the same). Which task takes which issue number is decided by the lock, so only the numbers are comparable. saas.42 uses raw SQL (see GAPS-PP `update-without-touch`).
| D703 | EA | KPI 13 saas: schedule-dependent titles normalised in corpus_diff; saas.42 raw SQL gap | decisions/D703.md |
D869: ledger G20-G24 typed posting steps agree (23/24, G13 deferred); SPEC G20 USD leg 54.1250 -> 54.1200 (precision rule, spec ambiguity)
D870: ledger G25-G29 typed close_period/holds agree (28/29, G13 deferred)
| D691 | EA | na(R03) n–z re-triage: 7 relations_test rows ported with typed columns; raw-SQL-subject rows stay | decisions/D691.md |
| D1962 | SR | KPI 13 legacy corpus: 43/43 steps agree; rtrim added; gaps G-TREE, G2, G-CHAR; L43 deadlock n/a on SQLite | decisions/D1962.md |
| D1963 | SR | sql::days_between (typed date difference, SQLite+PG): closes G2; legacy L26 on the typed API | decisions/D1963.md |
| D1964 | SR | Query::descendants_of/ancestors_of (typed recursive CTE tree walk, SQLite+PG): closes G-TREE; legacy L13-L15 on the typed API | decisions/D1964.md |
| D1965 | SR | #[column(char = N)] blank-padded text columns (pad on write/compare, trim on read; find normalizes keys): closes G-CHAR | decisions/D1965.md |
| D789 | SR | L43 stock_transfer_race: real PostgreSQL deadlock with TxOptions::retry (tests/sr_deadlock.rs), SQLite dialect skip | decisions/D789.md |
| D632 | HP | KPI 12: maturity/tools/report.py joins a test log with maturity/tags.toml and the applicable cells into traces, report and work queue (first report 1-way 31/303, 2-way 77/7650); kpi15_proxy tests get one table each | decisions/D632.md |

## D941

SA: typed `date()` helper (`Func::Date`: `date(x)` on SQLite, `CAST(x AS DATE)` on PostgreSQL), used by saas.20 in place of `raw::query`. Tests: `render::expr::tests::date_function_is_pinned_per_dialect`, `tests/date_fn.rs` (SQLite + PG). Guide §172. Correction to D940: the "no typed update without `updated_at`" gap does not exist; `change().no_touch().update_all` already skips the stamp, so saas.42 is typed too (`tests/no_touch_expr.rs` covers an expression setter on SQLite + PG; guide §173). Remaining raw use: saas.39 NULL into a NOT NULL column (gap: `null-into-not-null`, deferred).

| D941 | SA | typed date() helper; update-without-touch already existed | decisions/D941.md |

## D942

SA: commerce.02. `left_join_derived` (typed LEFT JOIN of a subquery with an ON condition) already existed (D247); the real gap was that `coalesce` over a left-joined column still projects `Option<T>`. Added `sql::coalesce_joined(expr, fallback)` (scope `Agg<_>`, NotNull). `tests/join_derived_agg.rs` runs the commerce.02 shape (join inside the subquery, `SUM(a - b)`, `GROUP BY`, 0 when none) on SQLite and PG. Guide: "Left join a subquery, read its column without `Option`".

| D942 | SA | left_join_derived existed; added coalesce_joined | decisions/D942.md |

## D943

SA: commerce.03. `cast::<Decimal, _>(expr)` now renders: `CAST(x AS NUMERIC)` on PostgreSQL, `CAST(x AS REAL)` on SQLite (the same REAL/text handling `get_decimal` already decodes). `tests/cast_decimal.rs` runs integer cents against `price * 100` on SQLite and PG; a render pin test covers both dialects. SQLite's precision limit (double, 15-17 digits; `19.99 * 100` is not exactly 1999) is documented in the guide section "Cast to a decimal".

| D943 | SA | typed cast to Decimal (NUMERIC / REAL) | decisions/D943.md |
| D961 | RF | PostgreSQL interval as PgInterval | decisions/D961.md |
| D792 | SR | text forms (FromStr) for geometric and network value types; ParseError, parse_blank_as_none | decisions/D792.md |
| D793 | SR | arrays of geometric/network/interval types; schema dump keeps PostgreSQL value types | decisions/D793.md |
| D794 | SR | bit strings: FromStr forms and the dump, as a delta over D1030 | decisions/D794.md |
| D962 | RF | schema-qualified enum DDL | decisions/D962.md |
| D963 | RF | range functions and set operators | decisions/D963.md |
| D965 | RF | BC dates for Infinitable columns | decisions/D965.md |
| D966 | RF | SUM over money columns | decisions/D966.md |
| D967 | RF | serial reflection flag, non-key identity column | decisions/D967.md |
| D968 | RF | Citext column type | decisions/D968.md |
| D692 | EA | pg-schema-ddl / pg-schema-qualified: schema DDL options, rename_schema, schema_names, schema.table reflection | decisions/D692.md |
| D790 | SR | generated columns on the model: #[column(generated)] read-only; generated_virtual migration (SQLite, PG Unsupported) | decisions/D790.md |
| D791 | SR | expression collation sql::collate(expr, Collation) (Node::Collate) | decisions/D791.md |
| D880 | BK | corpus app booking: 43/43 steps agree with ActiveRecord (reads, writes, concurrency B40-B43); no loco-orm bug found | decisions/D880.md |
| D885 | BK | deferred(database-tasks) 36 and deferred(structure-dump) 24: none of the 60 rows has a recorded Ruby trace (sqlite_rake, postgresql_rake, active_schema, postgresql_adapter absent from oracle/traces), so none can be ported; ST's D1003-D1005 API and tests (st_structure, st_database_tasks) already cover the behaviour. Merged orm-unit-st; its guide sections renumbered 179-181 | decisions/D885.md |
| D589 | coord | coverage.py honours applicability [pairs] modes (matches count.py): axis pairs are cells per their mode (cross / facet / declared / uses / carrier) with pending apps and dialect-disjoint pairs handled as in maturity/tools/count.py; 2-way 7,650 applicable of 27,755, 3-way F×D×S 4,140 applicable |
D864: KPI 13 ledger slice 2: G02-G15 reads agree with ActiveRecord (15/43 ledger steps); full seed with periods/journals/entries/holds/snapshots/rates
D865: KPI 13 ledger typed-aggregate redo: 13/15 agree on typed API; G07,G13 DIFF = Loco defect (SQLite Decimal bound as TEXT vs numeric SUM)
D866: SQLite Decimal binds as REAL when it round-trips (else TEXT); fixes HAVING SUM <> 0; regression test ag_decimal_aggregate; ledger G07 agrees
D867: aggregate Select already has limit/offset; ledger G10 uses typed limit(10)
D868: ledger write steps G16-G19 typed posting rule; fixed clock both sides; corpus_diff normalises zero-fraction timestamps; 18/19 agree (G13 deferred)
D869: ledger G20-G24 typed posting steps agree (23/24, G13 deferred); SPEC G20 USD leg 54.1250 -> 54.1200 (precision rule, spec ambiguity)
D870: ledger G25-G29 typed close_period/holds agree (28/29, G13 deferred)
D871: change_column using/using_back (PG USING), tests + guide; change-table rows traceless, status unchanged (D960)
D1350: unsaved-owner reads + Graph::ids (typed contract_ids); 15 rows ported (D960)
| D960 | RF | PG value types (range, hstore, geometric, money, network, infinity) as typed `loco_orm::pg` API with typed operators and `t.<type>` migration columns; Unsupported on SQLite; collation/generated/serial get both-dialect behaviour tests; manifest rows untouched | decisions/D960.md |
| D964 | coord | layers.py: `pg_value` rank 1 (Row-only driver import), `pg_func`/fixtures/structure/pool_settings/database_url/integrity rank 6 | decisions/D964.md |
| D1100 | coord | layers.py: `constraints` rank 6 (BK D889 module) | decisions/D1100.md |
| D1103 | coord | layers.py: `crypto`, `encryption`, `encryption_case` rank 6 | decisions/D1103.md |
| D633 | HP | triage of the 10 base-merge failures: five stale test expectations fixed (preload key column, = ? for one owner, PG alias without AS, SQLite join-table integer); au stack overflow and ui trybuild wording are environment noise | decisions/D633.md |
| D857 | AH | R01 re-triage batch 1: `valid?` sends no queries, nested_attributes 1091/1148 ported | decisions/D857.md |
| D906 | CM | PG parity across the corpus: untyped bind for blank-padded char(n) lookups on PG, adapter-conditional Ruby and dialect placeholders in the six apps, harness SCHED_IDS/PG_SKIP; 0 differences on booking, legacy, messaging, saas, ledger, analytics | decisions/D906.md |
| D1030 | BE | pg-hstore/pg-citext/pg-bit-string: `HstoreArray`, `Citext`, `BitString` typed values and migration columns | decisions/D1030.md |
| D1031 | BE | pool-config: flush/prepopulate tests on D1050's API; rows stay deferred (no traces) | decisions/D1031.md |
| D1033 | BE | pool-config: `PoolStatus::waiting`, keepalive timer (`ConnectOptions::keepalive_interval`); D1032 dropped (sqlite shared cache is RF's D970) | decisions/D1033.md |
| D969 | RF | hstore key tests and edits: has_all_keys, has_any_key, merge, without_key | decisions/D969.md |
| D970 | RF | SQLite shared cache and read_uncommitted transactions | decisions/D970.md |
| D944 | SA | typed `date_trunc(TruncUnit, ts)` (hour/day/month/year buckets; PG `date_trunc`, SQLite `strftime`) for analytics.04 | decisions/D944.md |
| D945 | SA | typed `json_text(doc, key)` (PG `->>`, SQLite `json_extract` with a quoted path) for analytics.23 | decisions/D945.md |
| D947 | SA | typed correlated scalar subquery `Correlated::scalar(expr)` and `seconds_between(later, earlier)` (PG `EXTRACT(EPOCH ..)`, SQLite `julianday`) for analytics.36 | decisions/D947.md |
| D971 | RF | DbColumn::pg_kind reflection, geometric operator and NULL tests | decisions/D971.md |
| D948 | SA | typed `add_days(date, n)` (SQLite `date(x,'+N day')`, PG `x + INTERVAL`) so a recursive CTE can generate a day series; analytics.03 typed | decisions/D948.md |
| D648 | SX | jobs SPEC 5.3 shapes via CORPUS_SHAPES/CORPUS_SCALE env on setup; 2 shape sets x SQLite+PG 0 diffs; pg_load jsonb number fix | decisions/D648.md |
| D1021 | HP | `RelationOps::related_count` / `related_count_where`: a correlated `COUNT(*)` expression of the source row; social.19 switched | decisions/D1021.md |
| D1022 | HP | `Query::limit_per(partition, order, n)`: ROW_NUMBER per partition in a derived table keeping the model's columns; social.10 switched | decisions/D1022.md |
| D858 | AH | `Saved::parent`: a saved graph keeps the parent it built; autosave 537 ported; strict_loading rows stay na(R01) | decisions/D858.md |
| D859 | AH | nested_attributes 1091/1148 ported, supersedes D724 for those two rows | decisions/D859.md |
D864: KPI 13 ledger slice 2: G02-G15 reads agree with ActiveRecord (15/43 ledger steps); full seed with periods/journals/entries/holds/snapshots/rates
D865: KPI 13 ledger typed-aggregate redo: 13/15 agree on typed API; G07,G13 DIFF = Loco defect (SQLite Decimal bound as TEXT vs numeric SUM)
D866: SQLite Decimal binds as REAL when it round-trips (else TEXT); fixes HAVING SUM <> 0; regression test ag_decimal_aggregate; ledger G07 agrees
D867: aggregate Select already has limit/offset; ledger G10 uses typed limit(10)
D868: ledger write steps G16-G19 typed posting rule; fixed clock both sides; corpus_diff normalises zero-fraction timestamps; 18/19 agree (G13 deferred)
| D634 | HP | au_features runs on a 64 MiB thread (default 2 MiB stack passes); features_* tags; report.py ignores the implicit E.none pair of fault-less F (1-way 55/303, 2-way 174/7650) | decisions/D634.md |
| D946 | SA | `json_text` becomes a one-line wrapper over `JsonPath::text_at`; `Func::JsonText` removed | decisions/D946.md |
| D949 | SA | `raw::execute/query(..).portable()`: `?` placeholders rewritten per dialect (`raw::portable_sql`); saas.39 uses one text, still deferred(null-into-not-null) | decisions/D949.md |
| D907 | CM | ledger G13: Decimal bind is already numeric (decimal_as_real); the residual diff is SQLite float SUM, so SA's round(sum, 4) stays, no library change | decisions/D907.md |
| D908 | CM | Encrypted attributes: `Encrypted<S>` (AES-256-GCM, deterministic and random schemes, keys from config, rotation); manifest rows untouched | decisions/D908.md |
| D909 | CM | ENCRYPTION-MAP.md: 206 deferred(encryption) rows mapped to AR (key providers, contexts, MessagePack, uniqueness, fixtures: 46) and CM (primitives 63, attributes 97) | decisions/D909.md |
| D910 | CM | Encryption primitives (`loco_orm::crypto`): Cipher, Key/KeyGenerator, Message/Properties, JSON serializer, zlib compression, Null/EncryptingOnly/ReadOnly encryptors; ErrorKind on EncryptionError | decisions/D910.md |
| D911 | CM | Encrypted attribute options: downcase, previous schemes, ciphertext_for/is_encrypted/decrypt_text, extended deterministic queries via candidates() | decisions/D911.md |
| D972 | RF | ignore_case encrypted attributes: IgnoreCase<Folded, Original> pair over the original_* column | decisions/D972.md |
| D973 | RF | encryption row tests: message, properties, serializer, support_unencrypted_data | decisions/D973.md |
| D872 | AH | R01 re-triage batch 2: autosave 575/1603/2163 and has_many 3166 ported (3166 as the stored-state core); inverse 611/619 already deferred (D110), 1062 na(R09); nested 1108/1114 proposed to stay na(R01) | decisions/D872.md |
| D1250 | AH | tsvector and domain columns built in loco-orm (3 tests, SQLite+PG); no oracle trace so manifest statuses unchanged (D885) | decisions/D1250.md |
| D1251 | AH | join_model 679/691 ported (3-type morph fixture); 2163 habtm variants via oracle::use_class; habtm L2168 count excludes Graph join-row probes; inverse 611/619 stay deferred | decisions/D1251.md |
| D649 | SX | deferred(fixtures) 95 rows: all scope=out with no trace, so none ported; added composite_identify and PG serial reset to the fixtures loader | decisions/D649.md |
| D650 | SX | fixtures loader: FK-violation check after load, record_timestamps=false honoured, !omap files; SQLite+PG tests; rows stay deferred(fixtures) | decisions/D650.md |
| D606 | AR | First-line diagnostics naming column and type for 5 model-spanned probes and E0277 routing for set-op/cte probes | decisions/D606.md |
| D611 | AR | Re-bless 3 loco-orm and 6 conformance ui .stderr files for toolchain wording drift (already failing on base 24871b9d3) | decisions/D611.md |
| D886 | BK | cms.36-45 typed rewrite (no raw SQL, no loco-orm change); Ruby runner now runs steps in numeric order like Rust; cms 45/45 0 diffs | decisions/D886.md |
| D887 | BK | cms.32-35 typed rewrite, no raw calls left | decisions/D887.md |
| D771 | IN | au_features runs its checks on a 256 MiB thread (debug stack overflow); i1_features and blackhole tests not reproducible on base | decisions/D771.md |
| D612 | AR | Merge base f8c66a3fc; re-bless 33 loco-orm + 8 conformance ui .stderr (path/help-list wording; no error lost) | decisions/D612.md |
| D772 | IN | attribute_methods time_zone-aware custom attributes ported: epoch `AttributeType` over a bigint column, volatile epochs related with `check_instants` | decisions/D772.md |
| D773 | IN | `LenientJson<T>`: JSON column read leniently (invalid text is nil, text kept); sqlite `test_invalid_json_can_be_updated` ported | decisions/D773.md |
| D888 | BK | pg-foreign-table/pg-extensions library support: foreign_tables, foreign_table_exists, extension_enabled, schema-qualified enable_extension | decisions/D888.md |
| D889 | BK | pg session variables (`ConnectOptions::session_variable`) and `constraints::set_constraints`; rows stay deferred (no traces) | decisions/D889.md |
| D890 | BK | structure dump/load typed env and psql flags (`StructureLoad`, `load_with`) + option/failure tests | decisions/D890.md |
| D1034 | BE | Model-level encryption API: ColumnInfo.encryption, Model::encrypted_attributes, EncryptedRecord encrypt/decrypt/ciphertext_for | decisions/D1034.md |
| D693 | EA | schema_search_path (ConnectOptions + Schema::set_schema_search_path) and qualified column keys (typed, already worked); schema_test rows stay deferred for want of a PG trace | decisions/D693.md |
| D891 | BK | prevent-writes: existing guard (ST D1000) verified; verb/transaction behaviour tests | decisions/D891.md |
| D892 | BK | SPEC 5.3 shapes harness (CORPUS_SHAPES/CORPUS_SCALE, seed_with + apply_shapes) in booking and cms; 0 diffs on SQLite (both apps) and PG (cms), two shape sets each | decisions/D892.md |
| D893 | BK | cms S.rows.empty: both engines return `{"error":"not_found"}` for missing anchors (runner mapping + step read-order fixes); 45/45 | decisions/D893.md |
| D894 | BK | S.tree/large/time shapes for cms and booking (tree/ties/composite2 already base) | decisions/D894.md |
| D895 | BK | booking PG tier: schema command + Ruby dialect switch; 43/43 on PG | decisions/D895.md |
| D951 | SA | Generated columns: `virtual_as(..)` beside `generated(..)` in the DSL (SQLite, PG18 virtual); reflection and dump carry stored/virtual and the SQLite expression; `#[column(generated)]` model attribute (no setter, not required, skipped by new_from); tests/generated_columns.rs; statuses stay per D960 | decisions/D951.md |
| D651 | SX | fixtures groups 1-3: identify_uuid + uuid keys, file-format tests, fixtures_features flake fix; PG sequence reset limited to integer keys | decisions/D651.md |
| D652 | SX | fixtures group 4: composite-key refs, habtm given owner id + join-table timestamps, STI | decisions/D652.md |
| D653 | SX | fixtures (a): typed accessors — get_all/all and fixture_accessors! macro | decisions/D653.md |
| D654 | SX | fixtures (b): create_fixtures cache — FixtureCache, fingerprint, clear | decisions/D654.md |
| D655 | SX | fixtures (c): insert chunking — chunk_rows/chunk_bytes multi-row INSERT | decisions/D655.md |
| D656 | SX | fixtures (d): load_atomic/load_in + after_commit hooks fired once after commit | decisions/D656.md |
| D657 | SX | fixtures (e): FixtureSets/load_each — fixtures into named Db handles | decisions/D657.md |
| D658 | SX | fixtures: map of the 95 deferred(fixtures) rows to groups (a)-(e); 0 traced; beyond-(a)-(e) list | decisions/D658.md |
| D747 | MG | Correction to D746: base already maps SQLite 1811 plus the foreign key message to `ForeignKeyViolation` in `by_code` (SX), so MG removed its duplicate `translate_for` arm. D744 and D745 stand | decision |
| D748 | MG | KPI 9 measured AFTER: a fresh guide-only agent wrote 20 new tasks (different, harder set than D744): 14/20 compile first try (70%), 20/20 pass after one repair (100%). Open causes, not fixed here: validations return shapes (basics 18.1: `ValidationErrors::on` is an iterator, `validate_with` returns `Error`), `#[morph_to]` placement (associations 4.1), `raw::query().bind(&str)` and no `order_by` after `group_by` | decision |
| D749 | MG | Newcomer causes from D748 fixed. API: `raw` `bind` accepts `&str` (trait `IntoBind`, text bind), `ValidationErrors::on` returns `Messages` (a list that iterates: `is_empty`, `len`, `first`, `contains`, `to_vec`), a grouped query takes `order_by` and `limit` before `select`. Guide: `validate_with` answers `Result<()>` with `Error::Validation`, `#[morph_to]` goes on the reference field, `is_irreversible()` is true only in the Down direction. Doc tests (`--features guide`) pass; `--doc` without the feature compiles no guide example, so earlier "doc tests pass" statements in this unit covered only the crate docs | decision |
| D750 | MG | KPI 9 like-for-like re-measure after D749: a fresh guide-only agent, same 20 task descriptions: 18/20 compile first try (90%), 20/20 pass after one repair. The two failures were guide gaps, now fixed: `Migrations::recorded` returns `Result<Vec<RecordedOp>>`, `Drift.column` is an `Option<String>` | decision |
| D950 | SA | Unsaved-owner bucket (11 rows): `Graph::includes` added (`include?` on a new owner); push/size/destroy/replace/draft reads were already typed; tests/unsaved_owner.rs on SQLite and PG; manifest statuses untouched (D960) | decisions/D950.md |
| D952 | SA | Database error classes: all nine PG transaction rows driven (serialization failure, deadlock, lock timeout, statement timeout, user cancel, each plain and in a savepoint, savepoint recovery); no new variants; tests/db_error_classes.rs; statuses stay per D960 | decisions/D952.md |
| D659 | SX | collation: DbColumn.collation reflected on SQLite (CREATE text) and PG (attcollation); add/change_column keep it | decisions/D659.md |
| D660 | SX | optimizer-hints: count over a limited/grouped query puts the hint on the outer COUNT select (Rails build_subquery); 5-row test | decisions/D660.md |
| D661 | SX | disable-referential-integrity: already built (D1054), 5 PG rows re-verified live; SQLite test added | decisions/D661.md |
| D662 | SX | multi-database: the 5 rows as explicit handles (courses/entrants/colleges), cross-handle associations and nested transactions; SQLite and PG test | decisions/D662.md |
| D663 | SX | the 12 fixture rows beyond (a)-(e): `Fixtures::with_template` (ERB hook), `!binary` values, YAML merge keys; defaults/datetime/ignore verified; 6 tests | decisions/D663.md |
| D664 | SX | proof_pg: do_not_recommend on tuple Within impls, ui recordings re-recorded | decisions/D664.md |
| D1104 | SX | inverse-on-related-find (2 rows): `Query::with_owner(inverse, &owner)` seeds the inverse slot of a `related` read; `Loaded<M>: Borrow<M>` | decisions/D1104.md |
| D1105 | SX | filter-attributes-inherit (2 rows): per-model `filter_attributes` lists, each model masks only its own; test only | decisions/D1105.md |
| D1106 | SX | polymorphic-preload-multi-type (2 rows): multi-model morph preload and NULL taggable; test only | decisions/D1106.md |
| D1107 | SX | custom-pk-hm-source (1 row): through over a has_many source with a custom primary key; test only | decisions/D1107.md |
| D1035 | BE | Encryption: `EncryptedBytes`/`EncryptedJson` binary columns, plaintext dirty comparison for encrypted columns, app-side default via `generate`; tests on SQLite and PG; statuses unchanged (D960) | decisions/D1035.md |
| D1300 | AR | Key providers (static, derived, deterministic, envelope; SHA-256 key ids; per-attribute `Scheme::key_provider`) | decisions/D1300.md |
| D1301 | AR | Encryption contexts: task-local `EncryptionContext`, `without_encryption`, `protecting_encrypted_data` | decisions/D1301.md |
| D1302 | AR | MessagePack serializer + `EncryptedBinary<S>` binary columns | decisions/D1302.md |
| D1303 | AR | Uniqueness on encrypted columns (`DOWNCASE`, `SUPPORT_UNENCRYPTED`) and `Fixtures::encrypted`; blocked rows listed | decisions/D1303.md |
| D937 | CO | KPI16 round: new corpus app `lms` (courses, modules, enrollments, progress upserts, JSON quiz attempts, rank/dense_rank leaderboard, certificates in a transaction, prerequisite recursive CTE), 14 steps L01-L14, written from the guide alone; every loco step uses the typed API, no `raw::`; corpus_diff 14/14 on SQLite and PG |
| D938 | CO | lms: `#[model]` infers the table from the struct name, so `Progress` and `Attempt` need `table = "module_progress"` / `"quiz_attempts"` (first run failed with "No unique index found" because the upsert checked a non-existent table); the AR side stores JSON by passing the Hash (a pre-encoded String is double-encoded on SQLite) and writes literals in sorted-key order to match serde_json |
| D939 | CO | jobs corpus full shared-db run: J37 now seeds its own three claimed jobs and a batch (`j37:*` keys) on both sides instead of completing `anchor:claimed-*`, which J25/J26 already finish; same chaining class fixed for J38/J39 (`drain` queue is now `drain-<tasks>`, a second call hit ux_queues_name on PG) and J42 (loco side created the job with the unwrapping `enqueue` helper, so a lost race panicked instead of returning unique_violation; now `create(tx)?`); corpus_diff jobs 44/44, 0 diffs, full run on SQLite and PG |
| D694 | EA | pg-schema-qualified: pre-quoted table parts, qualified rename_table/join tables/index+FK ops built and tested; manifest statuses stay deferred(pg-schema-qualified) per D960 | decisions/D694.md |
| D695 | EA | PG conformance fixes: long-name rename_table skips colliding pkey/sequence renames; interval dump test matches t.interval | decisions/D695.md |
| D696 | EA | KPI16 rentals round: property-rental corpus app written from the guide alone, 15 steps agree with ActiveRecord on SQLite and PG; 0 Loco defects, 6 guide gaps recorded | decisions/D696.md |
| D697 | EA | Guide gaps closed: model-level join/left_join/group_by/sum/minimum/maximum/average, stale basics banner, Date and Decimal rounding notes | decisions/D697.md |
| D1304 | AR | layers.py: rank encryption_context/key_provider/msgpack at 6; task_local! allowed in encryption_context | decisions/D1304.md |
| D1349 | AR | crypto: `{}` (nil payload, no headers) round-trips through JsonSerializer; ErrorKind::ForbiddenClass removed (cannot happen with typed columns) | decisions/D1349.md |
| D1305 | AR | KPI 16 round: billing corpus app (31 steps, SQLite and PG clean vs ActiveRecord; 0 loco-orm bugs; 3 spec gaps, 1 guide defect fixed) | decisions/D1305.md |
| D1306 | AR | composite-key find already exists; stale guide note removed | decisions/D1306.md |
| D1307 | AR | typed Keyset helper (after-cursor over an ordered tuple, asc/desc, NULLs, PK tiebreak); billing B13 uses it | decisions/D1307.md |
| D1308 | AR | update_all auto-touch documented as differing from Rails; opt-out is the existing .no_touch(); default unchanged | decisions/D1308.md |
| D1309 | AR | guide date(..) grouping, #[lock_version] and Option lock-field snippets are compiled doctests | decisions/D1309.md |
| D1310 | AR | CONVENTIONS section 1: steps run in order on one database per side (not a fresh snapshot per step) | decisions/D1310.md |
| D975 | RF | pre-verify sweep: CTE delete_all stays UnfilteredWrite (test follows D925); p3 diagnostic shortened via do_not_recommend | decisions/D975.md |
| D976 | RF | corpus_diff: scheduling-dependent ids and step isolation (KPI 13) | decisions/D976.md |
| D1252 | AH | 2-row buckets: Oid type + t.oid, SchemaReader pk_and_sequence_for/set_pk_sequence/reset_pk_sequence, constraint-DDL invertibility test; no-trace rows stay deferred (D885); inherited rows stay deferred (D800) | decisions/D1252.md |
| D1253 | AH | filter_attributes spliced from a typed parent trait (`[..Base::defaults("car")]`), `Model::filter_attributes()` names; inherited_test 33/37 rows left deferred (no oracle Car/Computer tables) | decisions/D1253.md |
| D1254 | AH | join_model L332 ported: has_many-through with a has_many custom-pk source (`foreign_key = id, primary_key = category_id`); no framework change; manifest status left per D960 | decisions/D1254.md |
| D953 | SA | PG extensions: `schema.name` in enable/disable_extension, `extensions()` names a non-current schema, `schema().extension_enabled(..)`; tests/pg_extensions.rs; statuses stay per D960 | decisions/D953.md |
| D954 | SA | PG foreign tables: `schema().foreign_tables()` / `foreign_table_exists`, data sources include them, tables do not; model read/write over a foreign table; tests/pg_foreign_table.rs; statuses stay per D960 | decisions/D954.md |
| D955 | SA | PG enum DDL: `drop_enum_if_exists`, schema-qualified `table_exists`; create/drop/rename-value revert, qualified and search_path-scoped enums; tests/pg_enum_ddl.rs; statuses stay per D960 | decisions/D955.md |
| D1101 | HP | Re-blessed 14 conformance ui .stderr files: rustc wording only (same error codes/bounds/spans), no behaviour change. | decisions/D1101.md |
| D912 | CM | ENCRYPTION-PRIMITIVES.md: per-row tests (tests/crypto_rows.rs, 34) for cipher/key/key_generator/encryptor/null/encrypting-only/read-only/scheme; configurable left to AR contexts; no oracle area exists so rows are not oracle-checked | decisions/D912.md |
| D1102 | HP | api_scan 0: new API named in the guide (29 unguided); Fixtures::enum_names takes a typed column instead of table/column strings (2 str-name). | decisions/D1102.md |
| D913 | CM | pg-extensions: schema-qualified enable/disable_extension, extensions() qualifies off-search-path schemas, extension_enabled; tests/pg_extensions.rs (9) | decisions/D913.md |
| D914 | CM | pg-constraint-ddl/pg-expression-index: validate_* ops invert to a no-op (Rails revert semantics) instead of Irreversible; tests/pg_invertible.rs (3 rows) | decisions/D914.md |
| D915 | CM | pg-oid: pg::Oid(u32) PG-only column type + t.oid() migration column; tests/pg_oid.rs (2 rows) | decisions/D915.md |
| D916 | CM | pg-sequence-ops: schema().pk_and_sequence_for / set_pk_sequence / reset_pk_sequence (finds unowned nextval sequences); tests/pg_sequences.rs | decisions/D916.md |
| D917 | CM | prepared-statements-config: ConnectOptions::prepared_statements(bool) + Db::prepared_statements_enabled(); tests/pg_prepared_statements.rs | decisions/D917.md |
| D1150 | HP | api_scan 0 after b152: 29 unguided names documented in the guide (no API change) | decisions/D1150.md |
| D1151 | HP | `Tsvector` column type (`t.tsvector`) with loco-orm-level test; manifest rows untouched (D960) | decisions/D1151.md |
| D1152 | HP | `create_domain`/`drop_domain` migration ops (PG only) with loco-orm-level test; manifest rows untouched (D960) | decisions/D1152.md |
| D1153 | HP | `raw::try_advisory_lock`/`advisory_unlock` on a pinned Connection with loco-orm-level test; manifest rows untouched (D960) | decisions/D1153.md |
| D1450 | BK | pg-session-variables / pg-deferred-constraints re-check: no traces, features built (D889), statuses unchanged | decisions/D1450.md |
| D1451 | BK | KPI 15 extra fault scenarios: statement timeout in a nested savepoint, pool exhaustion with an open savepoint, cancelled insert_many, restart between prepare and execute; 8 tests in kpi15_faults2.rs, all typed, no bug | decisions/D1451.md |
| D1108 | SX | KPI 16 round 1: new `library` corpus app (21 steps, SQLite + PG, 0 differences vs ActiveRecord); 0 loco-orm defects, 2 workload mistakes fixed in the workload | decisions/D1108.md |
| D1109 | SX | KPI 16 round 2: new `ticketing` corpus app (14 steps: concurrency, morph/through, JSON, savepoints, upserts, windows; SQLite + PG, 0 differences vs ActiveRecord); 0 loco-orm defects; 3 guide clarifications | decisions/D1109.md |
| D1110 | SX | KPI 16 round 3: new `shapes` corpus app (14 data-shape steps: unicode, NULLs, decimals, i64 extremes, DST/far dates, long text, collation; SQLite + PG, 0 differences vs ActiveRecord); 1 loco-orm defect (S3: SQLite bigint overflow stored a REAL; fixed with a typeof CHECK) | decisions/D1110.md |
D865: KPI 13 ledger typed-aggregate redo: 13/15 agree on typed API; G07,G13 DIFF = Loco defect (SQLite Decimal bound as TEXT vs numeric SUM)
D866: SQLite Decimal binds as REAL when it round-trips (else TEXT); fixes HAVING SUM <> 0; regression test ag_decimal_aggregate; ledger G07 agrees
D867: aggregate Select already has limit/offset; ledger G10 uses typed limit(10)
D868: ledger write steps G16-G19 typed posting rule; fixed clock both sides; corpus_diff normalises zero-fraction timestamps; 18/19 agree (G13 deferred)
| D1650 | SR | PreventWrites::allowing_writes (nested while_preventing_writes(false)); prevent-writes/pool-config API audit; statuses unchanged per D960 | decisions/D1650.md |
| D1651 | SR | ConnectOptions::{preconnect, max_age_jitter} + PoolSettings preconnect; per-pool jitter | decisions/D1651.md |
| D1652 | SR | Role + Db::connected_to(Role)->RoleDb (reading=replica, read-only); statuses unchanged per D960 | decisions/D1652.md |
| D1653 | SR | ConnectOptions::replica_max_connections + Db::replica_pool_status (per-role pool size) | decisions/D1653.md |
| D978 | RF | reflection round trip test (every column type, both dialects) + typed dump of xml/tsvector/oid/citext | decisions/D978.md |
| D940 | CO | social corpus PG-adopt: base run.rb kept (D929), busy_handler guarded on PG, SCHED_IDS entry for social step 32 (likes/notifications ids are scheduler-chosen); 44 steps 0 diffs on SQLite and PG | - |
| D1600 | CO | built the missing typed `lies_in` (point <@ box/circle/polygon) on GeometricOps, test point_lies_in_box in d971_pg_kinds.rs on PG; the rest of KPI16 listings (ranges, &&, exclusion, point/box, jsonb) was already typed | - |
| D1601 | CO | listings corpus app (R01-R14, guide §320): PG-only tables come from a second migration run only on PG; PG-only steps print n_a on SQLite, jsonb @> prints unsupported there; the exclusion violation is reported as the app label `conflict` (CONVENTIONS has no exclusion label); the constraint is added with add_exclusion_constraint after create_table | - |
| D1602 | CO | listings: 14 steps, 0 differences on SQLite and on PG; invariants listings.inv01-inv03 (inv03 PG only) | - |
| D1036 | BE | KPI 16: telemetry corpus app (14 steps, SQLite+PG clean); one bug: `Json<Value>` object key order (serde_json `preserve_order`), test + guide §15; statuses unchanged | decisions/D1036.md |
| D1037 | BE | KPI 15 faults on telemetry shapes: abort mid chunked `insert_many` (violation, cut, dropped future), `upsert_many` cancelled (statement timeout, pg_cancel_backend), exhausted pool; no partial rows, typed errors; tests/be_fault_telemetry.rs; no code change; statuses unchanged | decisions/D1037.md |
| D1038 | BE | KPI 16 logistics round: new corpus app (recursive CTEs, lock_version state machine, numeric ranges, bulk update + read-back, soft delete, morph events, insert_many returning); corpus_diff SQLite + PG 0 differences; no code change; statuses unchanged | decisions/D1038.md |
| D1603 | CO | full-text family typed: `Tsquery` value + `tsquery` column, `to_tsvector`/`to_tsquery`/`plainto_`/`phraseto_`/`websearch_to_tsquery` (config bound as regconfig), `TsvectorOps` (`@@` matches, ts_rank, setweight, concat, strip, length) and `TsqueryOps` (&&, ||, !!, @>); binary tsquery read decoded to the server's text form; guide §321, test d1603_fulltext (PG live plus both-dialect SQL snapshots) | - |
| D1604 | CO | network family typed: `NetOps` containment now takes an `inet` or a `cidr` against either column; new `NetFuncs` (`<<`, `>>`, `family`, `masklen`, `host_text`, `abbrev`, `network`, `netmask`, `hostmask`, `broadcast`, `set_masklen`, `&`, `\|`, `+`/`-` by i64, `-` between addresses -> i64) and `MacOps` (`trunc`, `&`, `\|`, `~`); read/write/DDL already typed (sr_pg_shapes); SQLite refuses every PG function with `Unsupported`; the prelude now carries the PG op traits; test d1604_network (PG live + both-dialect SQL) | - |
| D1605 | CO | interval family typed: `IntervalOps` (`plus`, `minus`, `times`/`divided_by` by f64, `negate`, `justify_hours`/`justify_days`/`justify`, `epoch_seconds` as `date_part('epoch', ..)` -> f64) and `TimestampShift` (`shifted_by`/`shifted_back_by` an interval); read/write/order/AVG/DDL were already typed (d961, qr_pg_interval); SQLite refuses with `Unsupported`; test d1605_interval_ops (PG live + both-dialect SQL) | - |
| D678 | PY | KPI 16 round: new `newsroom` corpus app (17 steps, SQLite + PG, 0 differences vs ActiveRecord); 0 loco-orm defects, 5 workload mistakes; gap G1 typed full-text match/rank = deferred | decisions/D678.md |
| D679 | PY | Typed full-text (to_tsvector/to_tsquery family, `@@`, ts_rank/ts_rank_cd, setweight, ts_headline), PG only, `Unsupported` on SQLite; closes G1; newsroom ranked search now typed | decisions/D679.md |
| D1550 | PY | Audit-log/event-sourcing KPI 16 round: `auditlog` corpus app (14 steps, 0 differences SQLite+PG), typed `first_value`/`last_value`/`ntile`/`lag`/`lead` offset+default, SQLite `seconds_between` rounding fix; guide 401 | decisions/D1550.md |
| D1551 | PY | Multi-currency payments KPI 16 round: `payments` corpus app (12 steps, 0 differences SQLite+PG), typed SQL `round_mode` (HalfDown/HalfEven/TowardZero/Floor/Ceiling); guide 402 | decisions/D1551.md |
| D1552 | PY | Fixture files for model-less join tables: Fixtures::join_table / join_table_in / join_ref (SQLite+PG); last gap from D1317 | decisions/D1552.md |
| D1553 | PY | querying guide: hidden worlds prelude + 56 ignored blocks now no_run (237 -> 181); Query::stream stays deferred(stream) | decisions/D1553.md |
| D1311 | AR | Merge base 880d04871 with providers: helpers use providers, {} row follows D1349 | decisions/D1311.md |
| D1312 | AR | JsonSerializer follows Rails: hash needs p, {} refused, dump always p+h (supersedes D1349 empty-load) | decisions/D1312.md |
| D1313 | AR | Composite-key relations were already built (D206/D243, cr_features); associations.md §4.2 rewritten from "not implemented" to a compiled doctest, no code change | decisions/D1313.md |
| D1314 | AR | Composite through: dependent=nullify and singular set over composite hops built (Joined takes column lists); guide §350 | decisions/D1314.md |
| D1315 | AR | associations.md audit: stale planned claims corrected, relation blocks compiled; With::into_parts built | decisions/D1315.md |
| D1316 | AR | basics.md audit: bookstore and validate blocks compiled, bookstore.rs matches (db_enum int, composite Tagging) | decisions/D1316.md |
| D1317 | AR | fixtures.md audit: ERB/omap/binary/sequence-reset claims corrected, blocks compiled | decisions/D1317.md |
| D1318 | AR | migrations.md audit: schema-dump claim corrected, header note fixed, data steps listed as unbuilt | decisions/D1318.md |
| D1319 | AR | querying.md audit: only/rewhere/regroup/readonly/unscope claims corrected, blocks compiled | decisions/D1319.md |
| D1320 | AR | querying.md audit: Compare::is(Option) and Query::scope built; eager-load/preload/explain blocks fixed; stream, projection, Row, cte, strict_loading, with_count listed | decisions/D1320.md |
| D1321 | AR | querying.md audit: composite-key claims corrected, 5 more blocks compiled, 227 fragment blocks classified | decisions/D1321.md |
| D1322 | AR | SPEC.md rows (preload, keyset, correlated scalar) and model.rs TODO corrected | decisions/D1322.md |
| D1323 | AR | basics.md soft-delete pointer §70 -> §115 | decisions/D1323.md |
| D1606 | CO | reconciled D1603 with PY's full-text API (guide §400): PY's `TsQuery`, builders, `@@`, ranks, `Weight` kept; my duplicates deleted; kept only the `tsquery` migration column, binary `tsquery` decode, `TsQueryOps` (`&&` `\|\|` `!!` `@>`) and `TsvectorMore` (`strip`, `lexeme_count`); d1603 now uses PY's names | - |
| D1607 | CO | `money` arithmetic and functions (`MoneyOps`: plus/minus/times/divided_by(f64)/ratio/cash_words), PG only, `Unsupported` on SQLite; comparisons, ordering, SUM and typed DDL already covered (D966); guide §324 | decisions |
| D1608 | CO | `bit`/`bit varying` operators and functions (`BitOps`: & \| # ~ << >> concat, bit_length, bit_count, get_bit, set_bit), PG only, `Unsupported` on SQLite; value type, DDL (`t.bit`/`t.bit_varying`) already typed (D794); guide §325 | decisions |
| D1609 | CO | Geometry beyond point/box: typed `AreaOps`/`LengthOps`/`VertexOps`/`PathOps`/`CenterOps`/`CircleOps`/`BoxOps` functions and `ShapeRelations`/`LineRelations` operators (`?#`, `<<`, `>>`, `~=`, `+`, `?\|\|`, `?-\|`) for lseg/path/polygon/circle/line, each limited to the shapes PostgreSQL defines it for; PG only, `Unsupported` on SQLite; value types and DDL already typed (D971); guide §326 | decisions |
| D1610 | CO | `xml` queries: typed `XmlOps` (`xpath_exists`, `xpath` -> `Vec<Xml>`, array decode added for `xml[]`) and `XmlText::is_well_formed_xml`; PG only, `Unsupported` on SQLite; value and DDL already typed (D669); guide §327 | decisions |

## D1611 (CO): multirange deferred
Attempted a typed `PgMultirange<T>` (PgKind, binary decoder, migration DSL, ops). Live PG fails inside sqlx 0.9.1, whose type resolver rejects `typtype = 'm'`, so no prepared statement can mention a multirange. Reverted; nothing shipped. Recorded as a gap in GAPS-PP.md.

## D1612 (CO): multirange built; supersedes the D1611 deferral
`PgMultirange<T>` (int4/int8/num/date/ts/tstz) is built without ever letting sqlx see a multirange OID (sqlx 0.9.1 rejects typtype `m`). Binds go out as text under `CAST(CAST($n AS text) AS int4multirange)` (render/sql.rs). Reads wrap the expression as `CASE WHEN x IS NULL THEN NULL ELSE ARRAY(SELECT unnest(x)) END` (`Func::MultirangeRead`, applied to model column lists, typed projections, eager-load aliases) and decode the builtin range-array in binary; `RETURNING` columns get the same expansion via a marked name. Typed `MultirangeOps` (contains, contains_range, contains_value, contained_by, overlaps, overlaps_range, strictly_left/right_of, adjacent_to, union, intersection, difference, is_empty, lower/upper_bound, merged, range_count); migration DSL `int4multirange` .. `tstzmultirange` and schema dump. PG only, `Unsupported` on SQLite. Guide §328.
| D698 | EA | circular-join-alias: join/left_join back to the query's own table read it under an alias (table_n); eager_load unchanged | decisions/D698.md |
| D699 | EA | clean-tree failures fixed at root: rebuild quotes schema-qualified tables, stale cte delete_all test, rr_features big stack, schema dump writes .collation(..) | decisions/D699.md |
| D704 | EA | Clause::Group + Grouped::unscope; relation scope that groups (group_by/having via records()) read by related/preload, refused by join/with | decisions/D704.md |
| D705 | EA | through-alias with a scoped link in related: already worked since D214; test + guide §421 | decisions/D705.md |
| D706 | EA | pg-hstore: 45 hstore_test rows ported against the recorded run; Key::hstore = store_accessor over an hstore column | decisions/D706.md |
| D707 | EA | pg-geometric: 28 of 29 geometric_test rows ported (ea_pg_geometric, native); test_hash_assignment stays deferred | decisions/D707.md |
| D774 | IN | json[]/jsonb[] array columns as Vec<Json<T>> (Element::Json); port postgresql json test_deserialize_with_array | decisions/D774.md |
| D775 | IN | KPI15 faults on SQLite (held write lock, mid-tx failure, cancelled future, 16 writers, closed pool) and the sixteen-task exhausted pool on both dialects | decisions/D775.md |
| D776 | IN | raw exec_query (empty-read columns, affected_rows, RETURNING) and raw insert (returning, read_back, id_value) | decisions/D776.md |
| D777 | IN | UuidAttr lenient uuid cast, ArrayAttr<T> and PG array-literal parser | decisions/D777.md |
| D778 | IN | public quoting module: quote/quote_string/type_cast/quote_rational/quote_integer wide-int guard | decisions/D778.md |
| D779 | IN | array element types NaiveDateTime/Timestamp/Decimal | decisions/D779.md |
| D1154 | HP | api_scan 0 after b153: 60 unguided names documented; duplicate raw advisory helpers removed (D1153) | decisions/D1154.md |
| D1155 | HP | KPI16 inventory corpus app (24 typed steps, 0 diffs SQLite+PG); row-value gt/ge/lt/le on RowCompare (keyset predicate), guide §410 | decisions/D1155.md |
| D1156 | HP | Numeric promotion: decimal/f64 x integer arithmetic and integer-width ordering comparisons without cast; guide §411 | decisions/D1156.md |
| D1452 | BK | KPI 16 round: warehouse/inventory app, 20 steps agree PG+SQLite (also large shape, racers x3); 0 loco-orm bugs, 3 Ruby-mirror harness fixes | decisions/D1452.md |
| D956 | SA | Maturity round: clinic schedule app (C01-C16, 0 diffs SQLite+PG); SQLite `extract` renders strftime (was invalid EXTRACT); cw_extract now runs both dialects | decisions/D956.md |
| D957 | SA | KPI 15 fault injection on clinic: kill mid-transaction, failed commit, pool timeout; invariants hold on SQLite+PG; no defect found (`clinic faults`) | decisions/D957.md |
| D958 | SA | KPI 16 round on payroll (P01-P15: decimal rounding, recursive/plain CTEs, windows, period-close locking, savepoints; 0 diffs SQLite+PG); no defect found | decisions/D958.md |
| D959 | SA | KPI 8 mutation testing of render/ (mod, dialect, compound, dml: 184 mutants; 25 survivors killed by 13 lib tests, 0 survive; partial coverage) | decisions/D959.md |
| D918 | CM | KPI 12 context battery: tests/kpi12_ctx.rs runs the find/write battery under 14 contexts on SQLite and PG, tagged; 1-way 55→75/303, 2-way 174→458/7650 | decisions/D918.md |
| D919 | CM | KPI 12: conc.2/8/32, tx.failed, cancel, stmt_cache.evict, tz.non_utc under the typed battery on SQLite and PG; 2-way 458→546/7650, 1-way 75→79/303 | decisions/D919.md |
| D921 | CM | b7s_features: all_tables reads every primary key in one statement; SQLite generated-expression expectation updated | decisions/D921.md |
| D922 | CM | qr_virtual_column: test models use i64 ids to match t.id() bigint | decisions/D922.md |
| D923 | CM | pg_extensions: tests create hstore in their own schema, independent of other binaries | decisions/D923.md |
| D1039 | BE | Locale switching for validation/error messages: `Locales` registry, per-call `in_locale`/`translate_in`, per-scope `with_locale`, parent fallback, `UnknownLocale`; SQLite+PG; guide §490; statuses unchanged | decisions/D1039.md |
| D1040 | BE | KPI 17 recruiting round: new corpus app (habtm, counter_cache + reset, window rank, group/having, find_or_create_by, through distinct, nulls last, upsert, subquery update_all, joined sums); corpus_diff SQLite + PG 0 differences; no code change; statuses unchanged | decisions/D1040.md |
| D1041 | BE | layers.py: `locale` rank 6 + `task_local!` allowed in `locale` (own commit 6c73703ac, split out of D1039) | decisions/D1041.md |
| D924 | CM | KPI 12 relation battery (belongs_to/has_one/has_many/through/counter_cache/dependent/attach/detach) across pool, tx, savepoints, pool_size_1, current_thread on SQLite and PG | decisions/D924.md |
| D925 | CM | KPI 12 stream.interleaved: batch iterators with inner operations on the same executor, the pool and a one-connection pool, SQLite and PG | decisions/D925.md |
| D926 | CM | KPI 12 aggregate battery (count_distinct/sum/avg/min/max/group_by/having) across pool, tx, savepoints, pool_size_1, current_thread on SQLite and PG; no src change | decisions/D926.md |
| D927 | CM | Query::stream(db): typed row stream over a driver cursor (SQLite + PG), bounded read-ahead, drop cancels; stream.interleaved cursor battery | decisions/D927.md |
| D928 | CM | KPI 12 lock cells (for_update/for_share/skip_locked/nowait/lock_version) across pool, tx, savepoints, pool_size_1, current_thread plus PG contention; stmt_timeout test made deterministic | decisions/D928.md |
| D1111 | SX | unsaved-owner rows (11): create-shape reads, Graph collects, empty belongs_to read; no new API | decisions/D1111.md |
| D1112 | SX | inverse on related find (2): related(..).with_owner(..).find/find_many | decisions/D1112.md |
| D1113 | SX | custom-pk has_many source row; polymorphic-preload rows left to AH (dup-check) | decisions/D1113.md |
D865: KPI 13 ledger typed-aggregate redo: 13/15 agree on typed API; G07,G13 DIFF = Loco defect (SQLite Decimal bound as TEXT vs numeric SUM)
D866: SQLite Decimal binds as REAL when it round-trips (else TEXT); fixes HAVING SUM <> 0; regression test ag_decimal_aggregate; ledger G07 agrees
D867: aggregate Select already has limit/offset; ledger G10 uses typed limit(10)
D868: ledger write steps G16-G19 typed posting rule; fixed clock both sides; corpus_diff normalises zero-fraction timestamps; 18/19 agree (G13 deferred)
| D1114 | SX | sqlite-config/database-url audit: both built by ST/PY/RF; IPv6 host, hyphenated scheme, bare-name DATABASE_URL added | decisions/D1114.md |
| D1255 | AH | join_model_test rails L328 status deferred(custom-pk-hm-source) -> port (check passes against the oracle; per coordinator ruling) | decisions/D1255.md |
| D1500 | CW | auction corpus app (KPI16): lock_version and FOR UPDATE bids, reserve auto-close, HABTM watchers, counter caches; 3 racers x3 on SQLite and PG, 0 ORM gaps | decisions/D1500.md |
| D1324 | AR | `Query::with_count(rel)`: typed per-row has_many count in one statement, `<rel>_count()` | decisions/D1324.md |
| D1325 | AR | `Rel::limit_per_parent(n)` on `with(..)`: ROW_NUMBER() OVER (PARTITION BY owner key) windowed preload | decisions/D1325.md |
| D1326 | AR | strict_loading: Query/row mark (StrictMark in the load list), Error::StrictLoading on lazy related | decisions/D1326.md |
| D1336 | AR | `#[derive(Row)]` (raw::query by column name, rename, Option) and `#[projection(M)]` + `Query/Grouped::select_as` (named select shape, #[select(expr)]); guide §354 | decisions/D1336.md |
| D1337 | AR | `default_scope` that joins: closure or `Query<M, impl Sized>` scope, joined update_all/delete_all as key subselect, all_queries record writes; guide §355 | decisions/D1337.md |
| D1338 | AR | joining to a scoped model: scope filter+joins in the ON, `left_join_unscoped`, `join_unscoped` drops the scope's joins (`unscopable_joins`) | decisions/D1338.md |
| D1339 | AR | encryption.md included from lib.rs; its Rust blocks compile as guide doctests | decisions/D1339.md |
| D1340 | AR | `default_eager_load = [rel]`: default eager association read from the same joined statement (shares the scope's join); guide §356 | decisions/D1340.md |
| D1341 | AR | `count_for`: `Model::count_for(rel, &parents, db)` / `RelationOps::count_for`, one grouped statement, `Vec<i64>` aligned to the parents; guide §357 | decisions/D1341.md |
| D1342 | AR | filtered `with_count(rel.filter(..))` and nested `with(rel.with_count(..))` via `CountArg`; guide §357 | decisions/D1342.md |
| D1343 | AR | strict_loading `n_plus_one_only` mode and mark propagation into nested includes; guide §358 | decisions/D1343.md |
| D1344 | AR | ui case: a default_scope filtering a table it has not joined (compile error); recorded alone | decisions/D1344.md |
| D1345 | AR | declaration-level strict_loading: `has_many(.., strict_loading)` and `#[model(strict_loading_by_default)]`; guide §353 | decisions/D1345.md |
| D1346 | AR | strict_loading propagation under `MorphWith` and into includes added after the mark (`Adopt` / `AdoptHead`); guide §358 | decisions/D1346.md |
| D1347 | AR | `count_for_keyed`: per-parent counts as `HashMap<Key, i64>` (composite key via `CompositeKey`), beside the aligned `count_for`; guide §357 | decisions/D1347.md |
| D1348 | AR | one relation counted whole and filtered (`count_alias!`, `with_count_as`, `count_as`); typed filter on the eager-joined table after `query()` | decisions/D1348.md |
| D751 | MG | KPI 9 post-b153 re-measure (tip 880d04871): a fresh guide-only agent wrote 12 tasks (the 2 D750 guide-gap tasks plus 10 new): 8/12 compile first try (67%), 12/12 pass after one repair. Both D750 gaps held (`recorded()` compiled first try; the drift task failed only on an import, not on `Drift.column`). Causes of the 4 failures, fixed: `Messages::iter()` added (list-like expectation), guide §20 says `raw` is a module imported with `use loco_orm::raw;` (2 tasks), guide basics 5.4 says `delete` consumes the record, so copy `id` first. Layers ok on 880d04871. Gates: newcomer/2/3 20/20 each, guide doctests 160 passed | decision |
| D1460 | CW | auction corpus app (KPI16): lock_version and FOR UPDATE bids, reserve auto-close, HABTM watchers, counter caches; 3 racers x3 on SQLite and PG, 0 ORM gaps | decisions/D1460.md |
| D1157 | HP | Numeric pairs without cast: integer-left x decimal/f64 arithmetic (ArithRhs/Common), eq/ne across integer widths, decimal vs f64 comparison; guide §412 | decisions/D1157.md |
| D1454 | BK | school (education/LMS) corpus app L01-L15, SQLite+PG agree, no ORM gaps | decisions/D1454.md |
| D708 | EA | hstore rulings: ToString coercion, serde round trip, CodedHstore typed coder (4 ports), to_unsafe_h na(R14) per coordinator; point struct-literal assignment port | decisions/D708.md |
| D720 | EA | extension_enabled matches a bare name in any schema; x1_features dump ignores database-wide extensions; D940 renumbered D703 | decisions/D720.md |
| D979 | RF | Encryption deferred bucket ported as verbatim-id per-row tests (enc_rows_*.rs); protected mode, TextCodec/ContentCodec, stored_forms unique check; impossible-by-type rows listed not marked | decisions/D979.md |
| D980 | RF | Encryption impossible-by-type rows ported as trybuild compile_fail probes (7), coordinator ruling class A | decisions/D980.md |
| D981 | RF | Encryption string attribute names (`Model::column_named`/`DynColumn`), declaration listeners, `Encrypted<S>` serde dump/load; coordinator ruling class C | decisions/D981.md |
| D982 | RF | Encryption rows ruled n/a by coordinator (forced_encoding x7, validate_column_sizes) reported, not edited | decisions/D982.md |
| D983 | RF | encryption type_method row ported: encrypted attribute cast type is the declared LogicalType (Text) | decisions/D983.md |
| D984 | RF | q_bits_on_text.stderr blessed (more bit_and providers); proof_pg spec check normalises std::string::String | decisions/D984.md |
| D1800 | coord | `banned.sh` allows `task_local!` in `encryption_context.rs` only, matching `layers.py` (D1301 encryption contexts) | decisions/D1800.md |
| D1409 | coord | 7 rake-task rows that only assert a mocked `establish_connection`/`clear_active_connections!` are n/a(R09); behaviour covered by `st_db_task_rows.rs` (D1408) | decisions/D1409.md |
| D1801 | coord | 7 encryption forced_encoding rows n/a(R17) (UTF-8-only `String`), validate_column_sizes n/a(R15) (MySQL) — RF D982 | decisions/D1801.md |
| D1802 | coord | `banned.sh` allows `task_local!` in `locale.rs` too (BE D1039 scoped `with_locale`), same as D1800 | decisions/D1802.md |
| D1803 | coord | prevent_writes_handles_class_reloading n/a(R09): no class reloading in Rust; scope covered by st_roles.rs (D1413) | decisions/D1803.md |
| D1804 | coord | PG test_quote_range n/a(R17): range bounds are typed binds, never inlined SQL (EA D721) | decisions/D1804.md |
| D1805 | coord | 7 PG money/infinity/cidr rows testing Ruby string coercion n/a(R17); typed forms stay deferred (EA D722) | decisions/D1805.md |
| D1806 | coord | 6 PG ambient time-zone-awareness rows n/a(R07); zone is fixed by the column Rust type (ST D1419) | decisions/D1806.md |
| D1807 | coord | PG test_mutate_array n/a(R17): in-place Vec mutation has no form on immutable records; the typed change() equivalent is tested dirty (ST D1420). mutate_value_in_array stays open: hstore[] gets built | decisions/D1807.md |
| D1808 | coord | 2 pool keepalive-reaper rows + PG unquoted-schema-name raise n/a(R17): sqlx owns idle/keepalive timers; schema names are always quoted (EA) | decisions/D1808.md |
| D1809 | coord | 5 PG hstore rows (cast-on-write R17, YAML/serialize R09, to_unsafe_h R14) + 9 range time-zone-awareness rows R07 (EA D1851) | decisions/D1809.md |
| D1810 | coord | PG range exclusive-begin ArgumentError row n/a(R17): PgRange takes Excluded on either bound, so the error cannot arise (EA D1952) | decisions/D1810.md |
| D1811 | coord | 4 per-connection pool rows (allow_preconnect flag x3, per-connection jitter) n/a(R17): sqlx pool has no per-connection flags; one max_lifetime per pool (EA D1953) | decisions/D1811.md |
| D1812 | coord | cargo.sh prunes stale test executables (>2h) and incremental dirs when <20 GB free; disk-full stalled verify 116 and two units | decisions/D1812.md |
| D1813 | coord | 12 typed-unrepresentable rows n/a(R17): invalid-UTF-8 SQL (2 prevent-writes), int/float/bool/decimal/rational bound to a string column (10 PG/sqlite bind_parameter); typed form is the trybuild refusal (cw_pg_partials, D1505) | decisions/D1813.md |
| D1423 | coord | verify V4 runs loco-orm PG test binaries in parallel, one database each via pg_isolate.sh (serial 435 s vs parallel-3 140 s); only with FILTER=0, ORM_VERIFY_PG_UNIT_JOBS>1 and pg_isolate.sh present | decisions/D1423.md |
| D1814 | coord | verify V4 Postgres conformance runs each test binary of loco-orm-conformance and -core through pg_isolate.sh under xargs -P 4, longest first (135 s vs 176 s for the 3-part shared-DB split); only with FILTER=0, JOBS_MAX>1, ORM_VERIFY_PG_CONF_JOBS>1 and pg_isolate.sh present | decisions/D1814.md |
| D1815 | coord | 12 typed-unrepresentable rows n/a(R17): encryption 11 (non-string/custom-class inputs, closed Header enum, MessagePack on text, string attribute names, Marshal, cast type, declaration listener) + PG set_constraints invalid value (typed ConstraintMode enum); 8 sibling rows already n/a | decisions/D1815.md |
| D1816 | coord | verify V4 Postgres conformance shards the long binaries through QR's tools/shard.sh (ORM_VERIFY_PG_SHARDS default associations:3 querying:2 migrations:2), each shard its own pg_isolate database, jsonl and `Running <bin> (shard K/N)` chunk, queued first; dormant while shard.sh is absent | decisions/D1816.md |
| D2010 | AR | change_table block: `remove_timestamps()` and `remove_reference(..)` (reversible, SQLite+PG); the 18 deferred(change-table) rows already had passing named tests but no oracle trace (adapters/), statuses unchanged (D960) | decisions/D2010.md |
| D1817 | coord | compile-fail for typed rejections: pg active_schema test_remove_index_with_wrong_option and deferred_constraints test_set_constraints_requires_valid_value (was na(R17)), pinned by BE ui cases | decisions/D1817.md |
| D1818 | coord | compile-fail for pg enum_test test_invalid_enum_update: a string into a typed #[db_enum] column is E0277, pinned by BE ui case be_enum_invalid_value | decisions/D1818.md |
| D1819 | coord | build PG db_warnings_action family (12 rows) via per-call tracing capture of sqlx notices in driver/; not n/a (D205), built traceless (D960); unrecognized OID typed error pinned | decisions/D1819.md |
| D1820 | coord | BE range/uuid audit: range rows stay deferred (D960); schema-dump/type_cast_for_schema not na(R10): build (D129, D205); 4 ui probes → compile-fail | decisions/D1820.md |
| D1821 | coord | resolver test_pool_config_with_invalid_type → compile-fail (ui:ar_resolver_invalid_type, AR) | decisions/D1821.md |
| D1822 | coord | encryptor decrypt-non-string and encrypt-custom-class → compile-fail (AH probes); string attribute names: build, not n/a | decisions/D1822.md |
| D1823 | coord | fixtures test_nil_raises → compile-fail (be_fixture_nil_label); composite fixture accessor: build, drop probe | decisions/D1823.md |
| D1824 | coord | sqlite3 test_connection_no_db, test_bad_timeout → compile-fail (BE probes) | decisions/D1824.md |
| D1836 | XE | corpus sweep of 20 apps (0 diffs) and three new apps (franchise, catalog, workflow); `sti(.., base = B)` for has_many as on an STI subtype | decisions/D1836.md |
| D1832 | XA | rows that record 0 checks on SQLite: PG-only rows marked, volatile/opaque checks built, SchemaMigration, SQLite remove_column keeps index | decisions/D1832.md |
| D1846 | XA | corpus app `locks`: 17 steps (with_lock, lock SQL, optimistic, savepoints, isolation, advisory), 0 diffs on SQLite and PG | decisions/D1846.md |
| D1851 | XA | corpus app `attributes`: 18 steps; Loco fixes: dirty tracking normalizes, `Attr<T>` NOT NULL setters | decisions/D1851.md |
| D1855 | XA | corpus app `scopes`: 18 steps (default scope, named scopes, merge, rewhere/reorder/reselect, none, extending), 0 diffs on SQLite and PG | decisions/D1855.md |
| D1858 | XA | statement-count benchmark, Loco vs ActiveRecord on scopes, lms, ledger (stmt_bench.py); ledger N+1 in app code fixed, xa_stmt_count test | decisions/D1858.md |
| D1862 | XA | corpus app `advquery`: 18 steps (CTEs, subqueries, group/having, pluck/pick/ids, batches, explain); custom-cursor batches read one statement per batch | decisions/D1862.md |
| D1866 | XA | corpus app `cpk`: 18 steps over composite keys (find, tuple where, associations, bulk, query_constraints), 0 diffs on SQLite and PG | decisions/D1866.md |
| D1868 | XA | corpus app `tokens`: 18 steps (secure password/token, signed ids, generated tokens); fixes: token expires at its expiry instant, validate_password | decisions/D1868.md |
| D1878 | XA | corpus app `fixtures`: 15 steps vs FixtureSet; fixes: referential integrity off during load, DEFAULTS is an anchor not a merge, ignore: scalar | decisions/D1878.md |
| D1886 | XA | corpus app `asyncq`: 13 steps vs load_async/async_*; adds sum/min/max/average/ids/pluck/pick `*_async`; Promise maps to `Loading`; in-transaction aggregates return Rails' AsynchronousQueryInsideTransaction error | decisions/D1886.md |
| D1892 | XA | corpus app `ordering`: 18 steps vs in_order_of/NULLS/joins/reverse_order/implicit order; fixes: `Error::IrreversibleOrder` (Rails message), `select(..).reverse_order()` reverses the key | decisions/D1892.md |
| D1905 | XA | corpus app `predicates`: 18 steps vs ranges/NOT with NULL/or-and-not/lists with nil/LIKE; adds `in_range` and `in_list_nullable` | decisions/D1905.md |
| D1909 | XA | corpus app `attrtypes`: 14 steps vs custom attribute types/registry/override/virtual; adds `AttributeType::changed`, `sql::typed_as`/`as_db` | decisions/D1909.md |
| D1923 | XA | corpus app `joinsx`: 18 steps vs nested/left/string joins, association scopes in joins, merge, distinct, one table twice; 0 diffs, no Loco change | decisions/D1923.md |
| D1847 | XA | compile-error quality: `on_unimplemented` on IntoCond/Relation/Executor, `hints` shims (save, update, destroy_all, pluck, update_all); 21 probes, table in compile-errors-xa.md | compile-errors-xa.md |
| D1931 | XA | corpus app `querymethods`: 18 steps vs or+joins, rewhere/reorder/reselect/unscope, only/except, extending, excluding, in_order_of, invert_where; 0 diffs, no Loco change | decisions/D1931.md |
| D2000 | XA | corpus app `storedproc`: 12 steps vs views/materialized views as models, schema-qualified view, from-subquery, CTE/recursive CTE; 0 diffs, no Loco change | decisions/D2000.md |
| D2001 | XA | corpus app `normalizesx`: 14 steps vs normalizes (blank→nil, apply_to_nil, normalize_value_for, finders, encrypted); adds `apply_to_nil` | decisions/D2001.md |
| D2002 | XA | corpus app `stinames` (duplicate of 128, kept as a second verified STI app): 14 steps vs custom inheritance column, sti_name/find_sti_class, becomes/becomes!, store_full_sti_class, association to a subtype; 0 diffs, no Loco change | decisions/D2002.md |
| D2003 | XA | queue 136: va_features::sqlite red was a stale assertion (D1850 validates the whole merged record on update, as Rails); test updated | decisions/D2003.md |
| D2004 | XA | queue 135: so_features stack overflow — delete_mode/delete_in/delete_body boxed per cascade level (no raised stack) | decisions/D2004.md |
| D2005 | XA | corpus app `insertallx2` (141): 12 steps vs insert_all!/upsert_all errors, returning, partial unique_by, record_timestamps; adds `target_where_sql`, a given created_at updated on conflict | decisions/D2005.md |
| D2006 | XA | corpus app `findersx2` (152): 14 steps vs find_by!/find([ids]) errors/find_or_*/create_or_find_by/first!/last!/take!/second..forty_two; 0 diffs, no Loco change | decisions/D2006.md |
| D2011 | AR | change_table/Schema `column_exists`/`index_exists` as live reads (two-pass recording, overlay of the block's own ops); false with no DB | decisions/D2011.md |
| D2012 | AR | change_table `column_exists`/`index_exists` overlay the block's own timestamps/references/morphs (and removals) | decisions/D2012.md |
| D2013 | AR | probes (Schema and change_table) fold the migration's earlier ops over the live read: tables/columns/indexes made, dropped, renamed | decisions/D2013.md |

## D752 (MG) KPI 9 harder set, trials 5 and 6
Trial 5 (newcomer5, 12 tasks): 9/12 first try (75%). Causes: `Page` model name collides with the prelude `Page` (E0659), `as_db` needed `DbEnum` in scope, `change()` consumes the record. Fixes: `DbEnum`/`DbIntEnum`/`DbFloatEnum` now in the prelude; guide notes on `change()` by value, prelude name collisions, enum stored values; basics §6 and the syntax-sketch banner no longer say "not implemented". After one repair 12/12.
Trial 6 (newcomer6, 12 fresh tasks, after those fixes): first-try 6/12 files error-free (50%; a doubled `#[derive]` in the shared common.rs also blocked the target). Causes: derives on `#[db_enum]` (E0119), `kinds_on` is an iterator, `having` after `select`, `from_db`/`find_by` return `Option`, `Error::NotFound` is a struct variant, `Timestamp::now`, `delete`/`change` consume. Fixes: guide notes for each (basics, querying §having). After repair 11/12; t10 left failing: it assumes `#[soft_delete]`, which the guide marks planned. TARGET (>=85% first try) NOT met on this set; the guide-only agent hits Option/struct-variant/derive details the compiler already names but the guide did not state.

## D753 (MG) soft delete already built; guide made it findable, gotchas compiled
git grep over origin/claude/orm-unit-* and HEAD: `#[soft_delete]`, default exclusion, `with_deleted`/`only_deleted`, `restore`, `force_delete` exist (D215, tests/so_features.rs). t10 failed on a timestamp-precision assert, not a missing feature; the guide misled by calling it "planned" in basics §2 and associations. Fixed those, and added basics §460 with 6 compiled examples (Option finders, NotFound struct variant, kinds_on iterator, by-value delete/change, db_enum derives, group_by/having/select order). Nothing rebuilt.

D754 (MG, KPI 9 trial 7, newcomer7). Corrects D752: soft delete already existed (D215, querying §115); t10's failure was a clock assertion, nothing rebuilt. Trial 7 first compile: errors only in common.rs (`Draft::get` Option; helper bound) and t06 (`&Db` helper called with a Transaction), so strict first-try 0/12 (shared common.rs blocks the target); 10/12 task files error-free of their own; 12/12 after one repair. Framework fixes: `Primary`, `InTransaction`, `Transact` now in the prelude; `Transact: Primary + Suits<MultiStatement>` so `&impl Transact` is the one helper bound that takes a Db, a Transaction and a Savepoint for any write (multi-statement included); `Suits` hint names it. Guide basics §460 gains compiled examples: `&impl Primary` helper, `Draft::get`, multi-statement rule. Gates: doctests 168 passed; newcomer5/newcomer/2/3 green. Target (>=85% first-try) NOT met; another fresh trial needed.

D755 (MG, KPI 9 trial 8). Per coordinator: harness changed so every task is a self-contained test target (no shared common.rs), scored per task, 12 fresh MG tasks distinct from kpi9/tasks.md. Result 12/12 first-try (100%) with the D754 guide/prelude/Transact fixes; no failure classes to list. Results in state/kpi9/results-mg-t8.md. 07 and 12 assert once each. Target >=85% met on this set; one more unseen set would confirm it is not set-specific.

D1501 (CW, KPI 9 tasks 11-20). 7/10 first try, 9/10 after one edit; four guide-gap classes fixed in place (index_name_exists arity, one-column raw reads, bind_null turbofish, reserved `key`). See decisions/D1501.md.

D1502 (CW). Guide doctest harness already existed; non-querying guide files pass (89), one more basics block compiled; querying.md §300 failure reported to PY. See decisions/D1502.md.

D1503 (CW). Guide files outside querying.md have 0 ignored blocks; PY tip merged; two basics enum blocks fixed (int enum has no from_db); migrations listing uses the text fence. See decisions/D1503.md.
| D1158 | HP | Mixed integer widths in arithmetic (Common), decimal/f64 value literals in comparisons; so_features stack overflow fixed by splitting/boxing the test futures; guide §413 | decisions/D1158.md |
| D1159 | HP | ui snapshot re-bless (31 files, rustc noise and renamed eq/ne helper traits; no regression) | decisions/D1159.md |
| D930 | CM | KPI 12 migrate and runner cells (up/down/redo/reset/status, auto-invert, failed step, violations, two runners, PG lock) on SQLite and PG; no src change | decisions/D930.md |
| D931 | CM | KPI 12 filter, order and page cells (28 features) on SQLite and PG; pool-only per the space; no src change | decisions/D931.md |
| D932 | CM | KPI 12 column type cells (18 types) on SQLite and PG; pool-only per the space; native PG enum not bound by the model (spec TODO); no src change | decisions/D932.md |
| D1700 | CM | KPI 12 join cells (inner, left, relation, self) on SQLite and PG; pool-only per the space; no src change | decisions/D1700.md |
| D1701 | CM | KPI 12 validation (6) and write-helper (3) cells on SQLite and PG; pool-only per the space; no src change | decisions/D1701.md |
| D1702 | CM | KPI 12 cte/set/window/bulk/expression cells (13) on SQLite and PG; distinct_on has no typed API; no src change | decisions/D1702.md |
| D1703 | CM | KPI 12 soft-delete (5) and hook (3) cells on SQLite and PG, committed and rolled back; no src change | decisions/D1703.md |
| D1704 | CM | KPI 12 relation/tx/conn/filter cells (20 features) on SQLite and PG; no src change | decisions/D1704.md |
| D780 | IN | nullable array elements Vec<Option<T>> | decisions/D780.md |
| D781 | IN | two-dimensional arrays Vec<Vec<T>> via binary decode | decisions/D781.md |
| D782 | IN | native PG enum column #[db_enum(native = "type")] | decisions/D782.md |
| D783 | IN | native enum arrays Vec<Mood> / Vec<Option<Mood>> | decisions/D783.md |
| D784 | IN | contains/overlaps/any on native enum arrays (test) | decisions/D784.md |
| D1705 | CM | kpi12_types: native PG enum + array columns (type.array, enumv.column) | decisions/D1705.md |
| D785 | IN | columns_for_distinct helper | decisions/D785.md |
| D786 | IN | typed Query::distinct_on (PG) | decisions/D786.md |
| D1706 | CM | kpi12_distinct: page.distinct_on in four contexts after merging IN D786 | decisions/D1706.md |
| D1707 | CM | kpi12_elock: lock/violation/race/pool/schema E cells | decisions/D1707.md |
| D1708 | CM | kpi12_efault: connection fault E cells via proxy | decisions/D1708.md |
| D1042 | BE | KPI 17 round 2 museum corpus app: polymorphic as:, STI by discriminator, enums, lock_version, scopes with args, batches, touch, dependent chains; 10 steps 0 diffs SQLite+PG | decisions/D1042.md |
| D1043 | BE | museum moved to real STI (sti(..), #[sti_enum], becomes/becomes_as); STI was already implemented, guide associations §5 rewritten; 0 diffs SQLite+PG | decisions/D1043.md |
| D1044 | BE | deferred(sti) flip ruling: no manifest row has an sti status (all are historical `was:` tags on port rows); nothing to flip | decisions/D1044.md |
| D1045 | BE | KPI 17 round 3 conference corpus app: nested has_many through, preload vs eager_load, merge, or/and/not, calculations over joins; 10 steps 0 diffs SQLite+PG; `missing` NOT EXISTS vs Rails left-join noted | decisions/D1045.md |
| D1046 | BE | `missing()` over a `through` chain follows Rails (left join along the chain, nested EXISTS); 1/2/3-hop tests; C07 uses missing() directly | decisions/D1046.md |
| D1980 | BE | fixtures gaps: `table_dir` (directory tree = one table), path-named format errors, all unknown columns in one Rails-style error; rows stay deferred(fixtures) | decisions/D1980.md |
| D1981 | BE | pg-serial: `serial` reflected only when the default draws `<table>_<column>_seq[N]` (Rails `serial?`, 63-byte truncation); SET CONSTRAINTS multi-name test; extensions/db-error/session-vars audited, no gap; rows stay deferred | decisions/D1981.md |
| D1982 | BE | oracle-trace bucket: NaN reassignment not dirty, PG NaN/Infinity float DDL defaults, IF [NOT] EXISTS rendered for add/remove_index; rows stay deferred | decisions/D1982.md |
| D1983 | BE | trybuild compile-fail probes for remove_index unknown option, add_index algorithm :copy, set_constraints invalid mode; status change to compile-fail proposed | decisions/D1983.md |
| D1115 | SX | structure-dump audit: all 24 rows covered by ST structure.rs and its tests; no gap, no new API | decisions/D1115.md |
| D1116 | SX | KPI17 stockroom corpus round: I01..I10 0 diffs on SQLite and PG, no loco-orm defect | decisions/D1116.md |
| D1117 | SX | insert_many with mixed keys stays lenient: unset column is DEFAULT per row, test on SQLite and PG | decisions/D1117.md |
| D1118 | SX | KPI17 medrecords app 0 diffs SQLite+PG; fixes: -sis plurals (diagnoses), after_validation runs on failed rules | decisions/D1118.md |
| D1119 | SX | inflector is a faithful port of ActiveSupport pluralize/singularize with the ActiveSupport table test; supersedes ad-hoc -sis and courses fixes | decisions/D1119.md |
| D1120 | SX | guide doctests: stray fences/spliced STI block/int-enum API fixed; only querying.md (PY) still fails | decisions/D1120.md |
| D1121 | SX | guide §455 teaches 13 unguided public names; spliced RF stubs removed, 8 sketches ignored; guide doctests 218/0 | decisions/D1121.md |
| D1122 | SX | guide: 4 ignored blocks outside querying.md now compile (no_run); 2 pseudo-code blocks keep ignore with a reason | decisions/D1122.md |
| D1123 | SX | encryption.md joins the guide doctests: 5 blocks, 4 run, 1 no_run | decisions/D1123.md |
| D1124 | SX | guide: runnable examples for prose-only APIs (associations, fixtures, basics, migrations); TextEncryptor import | decisions/D1124.md |
| D1125 | SX | guide: inverse_of / data-step notes un-staled, long-tail and api_scan examples; strict_loading and DynColumn wait on merge | decisions/D1125.md |
| D1126 | SX | change_default_to (one-value, irreversible change_column_default) built; long-tail migration/basics examples | decisions/D1126.md |
| D1127 | SX | sx_unsaved custom-PK test ordered by key (rev order dependence); conformance mig_rec follows ChangeDefault.from Option | decisions/D1127.md |
| D1128 | SX | strict_loading and DynColumn/column_named guide examples (need the b158 base to compile) | decisions/D1128.md |
| D1129 | SX | encryption.md §6 lower-level pieces (stored_forms, TextCodec, providers, modes); hide-proposal for ContentCodec/encrypt_with/decrypt_with/decrypt_scheme | decisions/D1129.md |
| D1130 | SX | querying.md §456 the other PostgreSQL operator traits (geometric/net/bit/xml/multirange/money), to_sql-checked doctest | decisions/D1130.md |
| D1131 | SX | doc(hidden) on ContentCodec, encrypt_with, decrypt_with, decrypt_scheme | decisions/D1131.md |
| D1132 | SX | Guide examples for RangePointOps, create/drop_range_type, drop_database_forced (api_scan 0) | decisions/D1132.md |

## D753 (MG) soft delete already built; guide made it findable, gotchas compiled
git grep over origin/claude/orm-unit-* and HEAD: `#[soft_delete]`, default exclusion, `with_deleted`/`only_deleted`, `restore`, `force_delete` exist (D215, tests/so_features.rs). t10 failed on a timestamp-precision assert, not a missing feature; the guide misled by calling it "planned" in basics §2 and associations. Fixed those, and added basics §460 with 6 compiled examples (Option finders, NotFound struct variant, kinds_on iterator, by-value delete/change, db_enum derives, group_by/having/select order). Nothing rebuilt.
| D929 | CM | KPI 12 preload cells (nested/filtered/count with soft, null, zero-row inputs) across pool, tx, savepoints, pool_size_1, current_thread on SQLite and PG; no src change | decisions/D929.md |
| D709 | EA | pg-range: 30 of 61 rows ported as native tests over `PgRange<T>` (values, create/update, escaped, unbounded, usec, where, update_all, column kinds); 31 stay `deferred(pg-range)` (custom range types, tz-aware attrs, type_cast_for_schema, Ruby string coercion) | decisions/D709.md |
| D710 | EA | `#[cte]` marker: a struct is a keyless read-only common table with `X::from(select)` and `X::recursive(base, step)`; expands to `#[model(table, view)]`; tests on SQLite + Postgres | decisions/D710.md |
| D711 | EA | composite counter caches: probed, already built (create / re-parent / delete over a composite `belongs_to` foreign key on SQLite + PG); regression test only, no library change | decisions/D711.md |

## D1611 (CO): multirange deferred
Attempted a typed `PgMultirange<T>` (PgKind, binary decoder, migration DSL, ops). Live PG fails inside sqlx 0.9.1, whose type resolver rejects `typtype = 'm'`, so no prepared statement can mention a multirange. Reverted; nothing shipped. Recorded as a gap in GAPS-PP.md.

## D1612 (CO): multirange built; supersedes the D1611 deferral
`PgMultirange<T>` (int4/int8/num/date/ts/tstz) is built without ever letting sqlx see a multirange OID (sqlx 0.9.1 rejects typtype `m`). Binds go out as text under `CAST(CAST($n AS text) AS int4multirange)` (render/sql.rs). Reads wrap the expression as `CASE WHEN x IS NULL THEN NULL ELSE ARRAY(SELECT unnest(x)) END` (`Func::MultirangeRead`, applied to model column lists, typed projections, eager-load aliases) and decode the builtin range-array in binary; `RETURNING` columns get the same expansion via a marked name. Typed `MultirangeOps` (contains, contains_range, contains_value, contained_by, overlaps, overlaps_range, strictly_left/right_of, adjacent_to, union, intersection, difference, is_empty, lower/upper_bound, merged, range_count); migration DSL `int4multirange` .. `tstzmultirange` and schema dump. PG only, `Unsupported` on SQLite. Guide §328.

## D1613 (CO): pg-range bucket ported (range-array columns, array casts, row mechanics)
The `adapters/postgresql/range_test` rows (D960: statuses untouched) are ported as typed behaviour in `tests/d1613_range_rows.rs`, extending the existing `PgRange<T>`/`RangeOps` (D960, D963) rather than adding a parallel surface; no other unit tip has range tests (git grep over origin/claude/orm-unit-*). Gaps found and closed: `Vec<PgRange<T>>` is now a column/operand type (`int4range[]` .. `tstzrange[]`, equality, create, read), and `PgKind::Array` casts for ranges and `xml[]` render their own array type instead of `text[]` (a bind into `tstzrange[]` was rejected). Covered: all six range types with normalisation of exclusive discrete bounds, endless/beginless/empty ranges, microsecond and offset fidelity for ts/tstz, range arrays, `=`/`IN` over ranges, `update_all` with a range, migration DDL. Quoting/escaping and `type_cast_for_schema` rows are Rails string-parsing mechanics: values travel as typed binds and binary decode, so they have no equivalent. Infinite timestamp bounds are a typed decode error (chrono cannot hold them); recorded in GAPS-PP.md. Guide §329.

## D1614 (CO): infinite range bounds
`RangeBound` is implemented for `Infinitable<Date>`, `Infinitable<NaiveDateTime>` and `Infinitable<Timestamp>`, so `PgRange<Infinitable<T>>` is a `daterange`/`tsrange`/`tstzrange` column whose bounds may be `-infinity`/`infinity` (binary decode of the `i32`/`i64` sentinels, text encode `infinity`). Combined with `PgRange::{Empty, Bounded{Bound::Included|Excluded|Unbounded}}` this is the typed representation of every PG range shape; round-trips on PG (tests/d1613_range_rows.rs), and a finite `PgRange<T>` still refuses an infinite bound with a decode error. Closes the D1613 gap in GAPS-PP.md.
| D1504 | CW | deferred(fixtures) 95 rows: dup-check clean, every group already built (D649-652, D1552) and tested on SQLite+PG; no new API, rows keep their status (D960); fixed stale Hop calls after cb merge | decisions/D1504.md |
| D1505 | CW | oracle-trace PARTIAL batch 1: pg array/bytea, uuid/numbers, pg enum, bind-parameter native tests; fixed box[] array delimiter and NaN dirty-tracking; native enum API proposed, not built | decisions/D1505.md |
| D787 | IN | StatementEvent::allow_retry | decisions/D787.md |
| D788 | IN | text/binary limit check, table_alias_for, NaN dirty | decisions/D788.md |
| D1506 | CW | 13 UNBUILT pg/array + pg/timestamp rows: 5 pinned on Vec<Vec<T>>/Vec<Option<T>> (cw_pg_array_rows), 8 already ST D1420 / coord D1806 | decisions/D1506.md |
| D1507 | CW | First half of ST PARTIAL rows: 9 built in cw_pg_partials (pk reset, cursors under preventing_writes, cidr nil, citext+json, tsvector/ltree, infinity), rest already built or sent for ruling | decisions/D1507.md |
| D1508 | CW | in_native_enum: the array test gets its own PG type (in_mood_set) so the two tests no longer race | decisions/D1508.md |
| D1984 | BE | enum_test over a PG enum column via CW's native= (no second attribute); invalid enum value is a ui compile-fail probe | decisions/D1984.md |
| D1985 | BE | PG timestamp_test: infinity and BC on timestamp/timestamptz (be_pg_timestamp); audit of quoting/datatype/database_statements | decisions/D1985.md |
| D1986 | BE | type_cast unknown type ui compile-fail probe; PG text column has no length (be_pg_text_limit); quoting tz rows audit | decisions/D1986.md |
| D1987 | BE | db_warnings: Db::warnings (Ignore/Log/Raise/Report/Custom, allowlists by message and code, notice exempt) via per-call capture dispatcher; 12 PG rows + unknown-OID typed error (be_pg_warnings) | decisions/D1987.md |
| D712 | EA | tz-aware tsrange/tstzrange: `PgRange<DateTime<FixedOffset>>`, 9 rows ported | decisions/D712.md |
| D713 | EA | `FromStr`/`TryFrom<&str>`/`Display` for `PgRange` with PG quoting and typed parse errors, 10 rows ported | decisions/D713.md |
| D714 | EA | range defaults round-trip through schema dump, 7 rows ported; numrange infinity deferred | decisions/D714.md |
| D715 | EA | `Infinitable<Decimal>` numrange infinity built; D712-D714 row flips reverted to deferred (no oracle trace for range_test) | decisions/D715.md |

## D1615 (CO): ranges over a user-defined subtype
`Schema::create_range_type`/`drop_range_type` (`CREATE TYPE n AS RANGE (subtype = .., subtype_diff = .., collation = ..)`, DdlOp::CreateRangeType, inverse DropType) and `CustomRangeType` (NAME, MULTI_NAME, Subtype) + `CustomRange<R>` as a `RangeBound` over `PgKind::Composite(name)`, so `PgRange<CustomRange<R>>` is a column, bind (`CAST($n AS name)`) and operand. Subtypes `f64` (float8) and `String` (text, quoting/escapes/empty string via the existing range text). Covers floatrange/stringrange custom_range_values and the seven string_range parse rows (inclusive/exclusive, endless, beginless, quoted, empty string, escapes) plus empty, in tests/d1615_custom_range.rs. No manifest status touched (D960).
| D1988 | BE | PG range_test audit: custom multirange through RETURNING (PgKind::CustomMultirange, be_pg_custom_multirange); 4 range ui compile-fail probes; merged D1615 | decisions/D1988.md |
| D1989 | BE | PG uuid_test audit: be_pg_uuid_rows (inputs, db-generated id/default, formats, find/find_by) | decisions/D1989.md |
| D1990 | BE | Array of custom range (`PgKind::CustomRange`); dumper range-default literals and uuid dump pinned (ruling D1820) | decisions/D1990.md |
| D2030 | BE | postgresql schema_test/adapter_test audit: schema DDL + qualified-table rows; rename_table sequence and remove_index qualified-name fixes | decisions/D2030.md |
| D2031 | BE | base reds root-caused (uuid-ossp search_path, cross-schema relation count, unterminated quote, rustc String spelling); rake_test audit: all rows already covered | decisions/D2031.md |
| D2060 | BE | fixtures_test/file_test audit: PrimaryKeyError, _fixture messages, symbol keys, explicit-id get, ui probes | decisions/D2060.md |
| D1160 | HP | proof_pg diagnostics matcher stable across rustc wording; dedupe querying §410, fix misaligned §300 block | decisions/D1160.md |
| D1709 | CM | kpi12_sval: value-shape S cells on SQLite and PG | decisions/D1709.md |
| D1710 | CM | kpi12_sshape: size and structure S cells on SQLite and PG | decisions/D1710.md |
| D1711 | CM | find_many chunks composite-key lists under the bind limit (inlining a 32k-term OR hangs the PG planner) | decisions/D1711.md |
| D1712 | CM | SQLite check_schema: single-column INTEGER PRIMARY KEY is NOT NULL (rowid alias) | decisions/D1712.md |
| D1161 | HP | Driver: BEGIN/acquire loss is InTransaction/BeforeSend not AutocommitWrite; SQLite BUSY/LOCKED subcodes 262/518/773 | decisions/D1161.md |
| D1162 | HP | Pool-of-1 blackhole recovery unreproduced in 200 loaded runs; no code change | decisions/D1162.md |
| D1163 | HP | pg-infinity: 12 manifest rows ported one by one (hp_pg_infinity.rs, 13 pass); no feature gap; traceless, status unchanged | decisions/D1163.md |
| D1164 | HP | pg-money: 7 manifest rows ported (hp_pg_money.rs, 7 pass); reflection now reports scale 2 for money; traceless, status unchanged | decisions/D1164.md |
| D1165 | HP | pg-interval: 6 rows already ported by QR (qr_pg_interval.rs, D1061); re-run 6 pass; no change | decisions/D1165.md |
| D1166 | HP | pg-network: 9 manifest rows ported (hp_pg_network.rs, 9 pass); no feature gap; traceless, status unchanged | decisions/D1166.md |
| D1167 | HP | pg-bit-string: 6 manifest rows ported (hp_pg_bit_string.rs, 6 pass); no feature gap; traceless, status unchanged | decisions/D1167.md |
| D1168 | HP | pg-citext: 6 manifest rows ported (hp_pg_citext.rs, 6 pass); no feature gap; traceless, status unchanged | decisions/D1168.md |
| D1169 | HP | pg uuid_test: 17 oracle-trace rows ported (hp_pg_uuid.rs, 17 pass); no feature gap; traceless, status unchanged | decisions/D1169.md |
| D1170 | HP | pg bytea_test: 10 oracle-trace rows ported (hp_pg_bytea.rs, 10 pass); binary column accepts limit (<=1GB-1) as Rails; traceless, status unchanged | decisions/D1170.md |
| D1171 | HP | pg connection_test prepare_false_with_binds ported, no gap | decisions/D1171.md |
| D1172 | HP | pg case_insensitive_test ported, no gap | decisions/D1172.md |
| D1173 | HP | pg bind_parameter_test 6 rows ported, pass | decisions/D1173.md |
| D1174 | HP | sqlite3 bind_parameter_test 6 rows ported; quote(Bool) now TRUE/FALSE per Rails | decisions/D1174.md |
| D1175 | HP | sqlite3_adapter_test 12 exec/insert/transaction rows ported; SelectAll decodes by SQLite storage class | decisions/D1175.md |
| D1176 | HP | sqlite3_adapter_test 6 DDL/primary-key rows ported, pass; raw-SQL tables not rebuildable (SPEC 10.6) | decisions/D1176.md |
| D1177 | HP | sqlite3_adapter_test 6 index/AUTOINCREMENT/FK rows ported, pass | decisions/D1177.md |
| D1178 | HP | SQLite rebuild reflects tables unknown to the catalog live (raw-SQL / execute); ColType::Raw; plan stays offline | decisions/D1178.md |
| D2061 | BE | sqlite3_adapter_test: merge HP D1175-1178, strict_strings_by_default (process-wide, explicit wins) | decisions/D2061.md |
| D2062 | BE | Fixtures::composite_key/get_composite; be_sqlite_no_db, be_sqlite_bad_timeout probes; sqlite roundtrip test | decisions/D2062.md |
| D2063 | BE | ui_probe_lint: be_add_index_algorithm_copy / be_remove_index_unknown_option rewritten (E0061 on typed flags), stderr re-recorded; ui suite 39 stale-wording mismatches listed | decisions/D2063.md |

## D1616 (CO): remaining range/multirange rows are Ruby-layer, not loco-orm gaps
Dup-check vs EA (`origin/claude/orm-unit-ea` 784bb2f5f, D709 ea_pg_range.rs): EA ported 30 range rows; D1612-D1615 (CO) cover multirange, range arrays/row mechanics, infinite bounds and custom subtype ranges. What is left of `range_test.toml` / `quoting_test#test_quote_range` has no typed-Rust analogue: the 9 `timezone_awareness_*` rows depend on ActiveRecord's `time_zone_aware_types` attribute decoration (loco-orm values carry no ambient zone, and `PgRange<Timestamp>` already round-trips tstz exactly); the 8 `type_cast_for_schema` rows assert Ruby-literal schema-dump text; the 4 string-coercion rows (`exclude_beginning_for_subtypes_without_succ`, `ranges_correctly_escape_input`, `empty_string_range_values`, `quote_range`) assert Ruby `ArgumentError`/string-to-range coercion, which a typed `PgRange` cannot express (the escaping/empty-string behaviour itself is exercised in d1615_custom_range.rs). No code built, no manifest status touched (D960).
| D1455 | BK | booking corpus B44 window functions + B45 advisory locks, agree SQLite+PG | decisions/D1455.md |
| D1456 | BK | ledger corpus G47-G51: bulk upsert import, check/fk/unique labels, rollup, pluck/pick over joins, deferred FK; agree SQLite+PG | decisions/D1456.md |
| D1457 | BK | audit db-error-classes/truncate/optimizer-hints/multi-database: all 24 rows covered by existing typed APIs; added adapter_truncate.rs manifest-id tests | decisions/D1457.md |
| D716 | EA | D709's 30 range_test rows reverted to deferred(pg-range): no oracle trace (D960) | decisions/D716.md |
| D717 | EA | native tests for infinity_values, endless_range_values and custom-subtype FromStr; statuses unchanged | decisions/D717.md |
| D718 | EA | corpus app observatory (time-series: tstzrange, numrange infinity, hstore/jsonb, geometry, window aggregates, BRIN); 13 steps, 0 diffs SQLite+PG | decisions/D718.md |
| D719 | EA | split RangeType into RangeType/RangePoint; RangeOps now works on PgRange<Infinitable<_>>, point operators in RangePointOps | decisions/D719.md |
| D1950 | EA | pool-config/pg-schema-qualified/change-table/generated-columns audited; new ea_pg_schema_qualified; fixed pre-quoted model table names in render::expr::table_ref; no-typed-form rulings listed; statuses unchanged (D960) | decisions/D1950.md |
| D1951 | EA | ST deferred-audit PARTIAL rows reconciled: serial/citext/ltree built (ea_pg_partial_rows); most others already closed by D721/D722/D1807; hstore/tz-awareness/pool-jitter listed as no-typed-form; statuses unchanged | decisions/D1951.md |
| D1952 | EA | habtm over a schema join table built (ea_pg_habtm_schema); change-table 18 rows verified in qr_pg_change_column (all pass); pg-range exclusive-begin has no typed form; statuses unchanged | decisions/D1952.md |
| D1953 | EA | pool jitter range/spread unit test (exec::jitter_tests); per-connection jitter rows stay deferred(pool-config); statuses unchanged | decisions/D1953.md |
| D1954 | EA | second-half PARTIAL rows: native enum reads (driver get_string), bytea/quoting rows, split_table_name lone-quote fix (in_quoting repaired); enum write + adapter_test retry rows stay deferred; statuses unchanged | decisions/D1954.md |
| D1958 | EA | native-enum-write superseded by CW native db_enum (D782); EA driver/test duplicates dropped on merge; split_table_name fix kept | decisions/D1958.md |
| D1957 | EA | adapter_test reconnect/retry rows: 5 pinned in ea_adapter_retry; retry-deadline row deferred (Retry has no time budget) | decisions/D1957.md |
| D1959 | EA | Retry::deadline (Rails retry_deadline) built; ea_adapter_retry pins adapter_test.rb:886; D1955 native-enum record renumbered D1958 | decisions/D1959.md |
| D2040 | EA | pool-config bucket (51 rows) mapped by behaviour; new ea_pool_keepalive; cmp_owned clippy fixed in macros; nothing to build | decisions/D2040.md |
| D2041 | EA | prevent-writes bucket mapped by behaviour; new ea_prevent_writes_rows (comments, CTE, sqlite read_only); ambient/class-level rows stay deferred | decisions/D2041.md |

## D753 (MG) soft delete already built; guide made it findable, gotchas compiled
git grep over origin/claude/orm-unit-* and HEAD: `#[soft_delete]`, default exclusion, `with_deleted`/`only_deleted`, `restore`, `force_delete` exist (D215, tests/so_features.rs). t10 failed on a timestamp-precision assert, not a missing feature; the guide misled by calling it "planned" in basics §2 and associations. Fixed those, and added basics §460 with 6 compiled examples (Option finders, NotFound struct variant, kinds_on iterator, by-value delete/change, db_enum derives, group_by/having/select order). Nothing rebuilt.

D754 (MG, KPI 9 trial 7, newcomer7). Corrects D752: soft delete already existed (D215, querying §115); t10's failure was a clock assertion, nothing rebuilt. Trial 7 first compile: errors only in common.rs (`Draft::get` Option; helper bound) and t06 (`&Db` helper called with a Transaction), so strict first-try 0/12 (shared common.rs blocks the target); 10/12 task files error-free of their own; 12/12 after one repair. Framework fixes: `Primary`, `InTransaction`, `Transact` now in the prelude; `Transact: Primary + Suits<MultiStatement>` so `&impl Transact` is the one helper bound that takes a Db, a Transaction and a Savepoint for any write (multi-statement included); `Suits` hint names it. Guide basics §460 gains compiled examples: `&impl Primary` helper, `Draft::get`, multi-statement rule. Gates: doctests 168 passed; newcomer5/newcomer/2/3 green. Target (>=85% first-try) NOT met; another fresh trial needed.

D755 (MG, KPI 9 trial 8). Per coordinator: harness changed so every task is a self-contained test target (no shared common.rs), scored per task, 12 fresh MG tasks distinct from kpi9/tasks.md. Result 12/12 first-try (100%) with the D754 guide/prelude/Transact fixes; no failure classes to list. Results in state/kpi9/results-mg-t8.md. 07 and 12 assert once each. Target >=85% met on this set; one more unseen set would confirm it is not set-specific.

D1501 (CW, KPI 9 tasks 11-20). 7/10 first try, 9/10 after one edit; four guide-gap classes fixed in place (index_name_exists arity, one-column raw reads, bind_null turbofish, reserved `key`). See decisions/D1501.md.

D1502 (CW). Guide doctest harness already existed; non-querying guide files pass (89), one more basics block compiled; querying.md §300 failure reported to PY. See decisions/D1502.md.
D756 (MG, KPI 9 trial 9). Harder set, self-contained targets. First compile 1/12; nine failures were one class: `#[model]` rejected `id: Id<Self>` although basics §1 documents it. Macro now rewrites `Self` inside field types to the model name. With it 8/12 pass unedited, 12/12 after one repair each; target not met. Other classes fixed in the guide with compiled examples: key-provider module paths and building an `Encryptor` (encryption.md §1), scope-vs-column name clash (querying §15). Also fenced an unfenced non-Rust block in querying §300 (another unit's text) that broke the guide doctests. Doctests 181 pass; newcomer5/1/2/3/7 green. Results in state/kpi9/results-mg-t9.md.

D757 (MG, KPI 9 trial 10). 12 new self-contained tasks, fresh guide-only solvers. First compile 11/12 (92%, target met); the one failure (07 nested attributes) was `Graph` and `NestedMany` missing from the prelude (guide examples hid the import). Added both to `loco_orm::prelude`; 07 passes unedited. Notes in kpi9/results-mg-t10.md.
| D985 | RF | vault corpus app 0 diffs sqlite+pg; encrypted candidates downcase clean-text on DOWNCASE schemes | decisions/D985.md |

D1502 (CW). Guide doctest harness already existed; non-querying guide files pass (89), one more basics block compiled; querying.md §300 failure reported to PY. See decisions/D1502.md.

D1503 (CW). Guide files outside querying.md have 0 ignored blocks; PY tip merged; two basics enum blocks fixed (int enum has no from_db); migrations listing uses the text fence. See decisions/D1503.md.

## D753 (MG) soft delete already built; guide made it findable, gotchas compiled
git grep over origin/claude/orm-unit-* and HEAD: `#[soft_delete]`, default exclusion, `with_deleted`/`only_deleted`, `restore`, `force_delete` exist (D215, tests/so_features.rs). t10 failed on a timestamp-precision assert, not a missing feature; the guide misled by calling it "planned" in basics §2 and associations. Fixed those, and added basics §460 with 6 compiled examples (Option finders, NotFound struct variant, kinds_on iterator, by-value delete/change, db_enum derives, group_by/having/select order). Nothing rebuilt.

## D1613 (CO): pg-range bucket ported (range-array columns, array casts, row mechanics)
The `adapters/postgresql/range_test` rows (D960: statuses untouched) are ported as typed behaviour in `tests/d1613_range_rows.rs`, extending the existing `PgRange<T>`/`RangeOps` (D960, D963) rather than adding a parallel surface; no other unit tip has range tests (git grep over origin/claude/orm-unit-*). Gaps found and closed: `Vec<PgRange<T>>` is now a column/operand type (`int4range[]` .. `tstzrange[]`, equality, create, read), and `PgKind::Array` casts for ranges and `xml[]` render their own array type instead of `text[]` (a bind into `tstzrange[]` was rejected). Covered: all six range types with normalisation of exclusive discrete bounds, endless/beginless/empty ranges, microsecond and offset fidelity for ts/tstz, range arrays, `=`/`IN` over ranges, `update_all` with a range, migration DDL. Quoting/escaping and `type_cast_for_schema` rows are Rails string-parsing mechanics: values travel as typed binds and binary decode, so they have no equivalent. Infinite timestamp bounds are a typed decode error (chrono cannot hold them); recorded in GAPS-PP.md. Guide §329.

## D1614 (CO): infinite range bounds
`RangeBound` is implemented for `Infinitable<Date>`, `Infinitable<NaiveDateTime>` and `Infinitable<Timestamp>`, so `PgRange<Infinitable<T>>` is a `daterange`/`tsrange`/`tstzrange` column whose bounds may be `-infinity`/`infinity` (binary decode of the `i32`/`i64` sentinels, text encode `infinity`). Combined with `PgRange::{Empty, Bounded{Bound::Included|Excluded|Unbounded}}` this is the typed representation of every PG range shape; round-trips on PG (tests/d1613_range_rows.rs), and a finite `PgRange<T>` still refuses an infinite bound with a decode error. Closes the D1613 gap in GAPS-PP.md.

## D1615 (CO): ranges over a user-defined subtype
`Schema::create_range_type`/`drop_range_type` (`CREATE TYPE n AS RANGE (subtype = .., subtype_diff = .., collation = ..)`, DdlOp::CreateRangeType, inverse DropType) and `CustomRangeType` (NAME, MULTI_NAME, Subtype) + `CustomRange<R>` as a `RangeBound` over `PgKind::Composite(name)`, so `PgRange<CustomRange<R>>` is a column, bind (`CAST($n AS name)`) and operand. Subtypes `f64` (float8) and `String` (text, quoting/escapes/empty string via the existing range text). Covers floatrange/stringrange custom_range_values and the seven string_range parse rows (inclusive/exclusive, endless, beginless, quoted, empty string, escapes) plus empty, in tests/d1615_custom_range.rs. No manifest status touched (D960).

## D1616 (CO): remaining range/multirange rows are Ruby-layer, not loco-orm gaps
Dup-check vs EA (`origin/claude/orm-unit-ea` 784bb2f5f, D709 ea_pg_range.rs): EA ported 30 range rows; D1612-D1615 (CO) cover multirange, range arrays/row mechanics, infinite bounds and custom subtype ranges. What is left of `range_test.toml` / `quoting_test#test_quote_range` has no typed-Rust analogue: the 9 `timezone_awareness_*` rows depend on ActiveRecord's `time_zone_aware_types` attribute decoration (loco-orm values carry no ambient zone, and `PgRange<Timestamp>` already round-trips tstz exactly); the 8 `type_cast_for_schema` rows assert Ruby-literal schema-dump text; the 4 string-coercion rows (`exclude_beginning_for_subtypes_without_succ`, `ranges_correctly_escape_input`, `empty_string_range_values`, `quote_range`) assert Ruby `ArgumentError`/string-to-range coercion, which a typed `PgRange` cannot express (the escaping/empty-string behaviour itself is exercised in d1615_custom_range.rs). No code built, no manifest status touched (D960).
| D1955 | EA | pg-range rows audited: all 61 have a native test (new ea_pg_range_schema for data_type_of_range_types); test_quote_range has no typed form; statuses unchanged (D960) | decisions/D1955.md |
| D1956 | EA | small PG buckets audited (hstore 0, network 10, money 11, infinity 14, schema-ddl 11, foreign-table 10); new ea_pg_network_rows/money_rows/infinity_rows/schema_ddl_errors; no-typed-form rows listed for ruling; statuses unchanged (D960) | decisions/D1956.md |

## D1617 (CO): corpus app `fleet` (vehicle reservations)
New app `loco-orm-corpus/apps/fleet` (dup-check: no `fleet` app existed). 12 steps F01-F12: portable aggregates, JSON paths, a transactional reservation, and PG-only multirange availability, range containment/overlap, a GiST exclusion violation as a typed `Error::ExclusionViolation` with its constraint name, varchar[] operators, a custom `floatrange` and jsonb. Class column named `category` (ActiveRecord rejects `class`). Ruby side uses raw SQL where AR has no multirange/array/custom-range support, plus a `bind_time` helper for SQLite. 0 diffs on SQLite and PG. No manifest status touched (D960).

## D1618 (CO): `varchar[]` array operators cast the column to `text[]`
`ArrayContains`/`ArrayOverlaps` against a bound text array rendered `varchar[] @> text[]`, which PG has no operator for. The renderer now emits `CAST(col AS text[])` on the left when the right is a bound `Element::Text` array (PG; SQLite still `Unsupported`). `LogicalType::Array(Element::Text)` casts render as `text[]`. Test: `loco-orm/tests/d1617_fleet_ops.rs` (both dialects).

## D1619 (CO): custom ranges are `SqlType` and `RangeOps` columns
`RangeSubtype` now requires `SqlType`, and `CustomRange<R>` implements `SqlType` by delegating to its subtype and joins the `column_values!` list, so `contains_value`, `lower_bound` and friends work on `PgRange<CustomRange<R>>` columns, not only the built-in subtypes. Test: `d1617_fleet_ops.rs`.
D758 (MG, KPI 9 trial 11). 12 multi-model tasks (>=3 models each), fresh solvers. First compile 7/12 (58%), target NOT met. Classes: A record moved by `change()`/`delete()` then re-read in one expression (01,04,08); B macro `singular("courses")` gave `cours` (02); C `eq(Some(id))` on a non-null `Id` column (04); D `has_many` needs `foreign_key` when the child's belongs_to is named differently (11). Fixes: B taken from orm-unit-cb/cw (same text, dup-check found it), A/C/D guide notes with a compiled example in basics. After repair 12/12. See state/kpi9/results-mg-t11.md. A trial 12 on fresh tasks is needed to close KPI 9.
D759 (MG, KPI 9 trial 11 follow-up, per COORD). Guide notes alone do not move first-try, so the API changed. A: `Model::change` and `Model::delete` take `&self` (the changeset clones the record as its baseline), so `p.change().stock(p.stock - n)` and `p.delete(db)` then `p.id` compile; this also lets `books[0].change()` work without a clone. C: the `Operand` diagnostic gains a note: a non-null column compares with the value (`.eq(id)`), `Some(..)` is for a nullable column. D: a model's single `belongs_to(owner: User)` also defines the conventional `user_id` const as an alias of `owner_id` (never over an existing name, and not when two `belongs_to` target the same parent), so `has_many(documents: Document)` resolves without `foreign_key`. B: SX's D1119 inflector merged in (supersedes the cb/cw `singular`). Tests: loco-orm/tests/mg_fk_alias.rs, newcomer11 targets 01/02/04/08/11, guide doctests (215 pass, 12 base-owned querying failures).
| D1714 | CM | KPI 12 app-run cells (F/S/C/E x A) derived from each app's source and SPEC; messaging M40 reactions.id masked | decisions/D1714.md |

## D1620 (CO): lms quiz_attempts key-order diff was the Ruby literal, not the encoder
The L06 document on the AR side listed `meta` first, while the Loco `json!` writes `q1,q2,q3,meta`. With D1036 (`preserve_order`) both sides keep insertion order, so the encoder was right; the Ruby step was reordered to match. No corpus-side compare hack.

## D1621 (CO): workspace clippy `--all-targets --all-features -D warnings` is 0
Fixed in code (type aliases for `type_complexity`, let-chains, dead code removed, redundant clones dropped). Only allows: `wrong_self_convention` on the `PathOps`/`XmlText` predicate-style DSL traits in `pg_func.rs` (public names `is_closed`, `is_open`, `is_well_formed_xml`) and `result_large_err` on two test handlers (`http_error_derive.rs`, `controller/middlewares.rs`), each with a reason comment. No crate-level allows.
| D986 | RF | rf_reflect_roundtrip compares fmt-insensitively (ae34d1c34 cargo fmt stripped blank line before `}`); no dump change | decisions/D986.md |
| D987 | RF | Typed Fixtures::encrypted/join_table/join_*_ref; guide §314 names encryption plumbing | decisions/D987.md |

D1970 (MG, KPI 9 trial 12). 12 new multi-model tasks (>=3 models), fresh guide-only solvers. First compile and pass 4/12 (33%), target NOT met; 12/12 after one repair. Classes: E (07, 08, 09) child struct omitted the `belongs_to` fk field, and the solver wrote `.recipe(id)` on the create shape; F (10, 11, 12) `find_by(..).await?.required()` (Option has no `required`); G (07, 08, 09) migration `t.timestamps()` with no `created_at`/`updated_at` fields; H (11) counter_cache column not `#[column(default)]`; I (02, 06, 08, 12) solver inventions (`ProductNew`, `id.get()` in a sort key, `Query::<M>::sum`, `Model::with_deleted()`, `UnfilteredWrite` unit). API: `Required` is also implemented for `Option<M>`; the create shape of a lone-fk `belongs_to` gains the relation-named setter; the missing-fk-field error says which field to add. Guide: basics 2.2 states that the struct lists fk, timestamp and counter columns. Not done: auto-injecting the fk field, defaulting a counter column from the child's declaration (the parent cannot see it).

## D1615 (CO): ranges over a user-defined subtype
`Schema::create_range_type`/`drop_range_type` (`CREATE TYPE n AS RANGE (subtype = .., subtype_diff = .., collation = ..)`, DdlOp::CreateRangeType, inverse DropType) and `CustomRangeType` (NAME, MULTI_NAME, Subtype) + `CustomRange<R>` as a `RangeBound` over `PgKind::Composite(name)`, so `PgRange<CustomRange<R>>` is a column, bind (`CAST($n AS name)`) and operand. Subtypes `f64` (float8) and `String` (text, quoting/escapes/empty string via the existing range text). Covers floatrange/stringrange custom_range_values and the seven string_range parse rows (inclusive/exclusive, endless, beginless, quoted, empty string, escapes) plus empty, in tests/d1615_custom_range.rs. No manifest status touched (D960).

D1972 (MG, per COORD ruling D1971, "declarations imply columns"). The `#[model]` macro now injects the columns its declarations name, before field parsing, and a field the struct lists itself always wins (no existing model changes). (1) A lone `#[belongs_to(rel: Parent)]` adds `rel_id: Id<Parent>` (or the `foreign_key = col` name); a new `optional` flag makes it `Option<Id<Parent>>`; composite `foreign_key = (..)`, `primary_key = ..` and `through` links are never injected. A parent whose key is not `i64` lists the field (`Id<Parent, Uuid>`) because the macro cannot read the parent's key type. (2) `#[model(timestamps)]` adds `created_at` / `updated_at: Timestamp`; the existing implicit-managed rule by name sets them on create and update. (3) `has_many(.., counter_cache)` / `counter_cache = col` adds `col: i64` with `#[column(default)]`; a child-side `belongs_to(counter_cache = ..)` cannot inject (the parent is another struct). Tests: `loco-orm/tests/mg_implied_columns.rs`; compile-fail `tests/ui/mg_implied_fk_conflict.rs` (a listed `parent_id: String` is the author's own and is refused; its .stderr is recorded by the verify pass). Guide basics 2.2 rewritten.

D1973 (MG, KPI 9 trial 13). After D1972 (declarations imply columns), 12 new multi-model tasks by fresh guide-only solvers: 12/12 first-try compile and pass, target >=85% MET with no repair. Results in kpi9/results-mg-t13.md. KPI 9 can close; next is `#[diagnostic::on_unimplemented]` pointers to guide sections on the core traits.
| D2014 | AR | structure dump/load audit (24 deferred(structure-dump) rows): schemas_from, flags_by_driver, typed CreateOptions | decisions/D2014.md |
| D2015 | AR | deferred(database-url) audit (27 rows): IPv6 host without port, hyphenated scheme, sqlite authority form, typed param_as | decisions/D2015.md |
| D2016 | AR | adapter alias registry: `Adapters`, `DatabaseUrl::parse_with` (D205 gap from D2015) | decisions/D2016.md |
| D2017 | AR | change-table audit (18 rows): `remove_if_exists`, column `if_not_exists` in change_table | decisions/D2017.md |
| D2018 | AR | generated-columns (17) + collation (8) audit: covered by existing tests, no gap; PG18 VIRTUAL unverifiable on PG16 | decisions/D2018.md |
| D2042 | EA | loco-orm + macros clippy -D warnings clean (all-targets) on sr 04dc87370 + EA tip; mechanical fixes | decisions/D2042.md |
| D2043 | EA | sqlite-config bucket (33 rows) mapped by behaviour; new ea_sqlite_config_rows; nothing else to build | decisions/D2043.md |
| D2044 | EA | encryption bucket (211 rows) mapped: 196 id-named tests, 8 + 7 type-system impossible (enc_rows_ea.impossible.txt); nothing to build | decisions/D2044.md |
| D1825 | IN | pg-infinity audit: Infinitable FromStr, datetime/timestamptz tests | decisions/D1825.md |
| D1826 | IN | pg-money/network/serial audit: Money::cast, network dirty, serial long names | decisions/D1826.md |
| D1827 | IN | PG index opclass: builder, render, reflect, dump | decisions/D1827.md |
| D1509 | CW | pg_parallel.sh 3 full run: 7 red binaries, cw_pg_partials fixed, 5 owned, kpi15_faults2 load flake reported | decisions/D1509.md |

## D1836

XE: corpus differential sweep. The 20 apps analytics..messaging had 0 differences on SQLite and PostgreSQL (state/corpus-sweep-xe.md). New apps written to hit what they do not: `franchise` (composite keys, query_constraints; 18 steps, 0 diffs), `catalog` (3-level STI, polymorphic belongs_to / has_many as / has_many through, counters, touch chains; 18 steps, 0 diffs), `workflow` (enums, optimistic locking, nested attributes, callbacks, transactions; 18 steps, 0 diffs after the fixes below). Loco fix: `has_many(.., as = field)` on an STI subtype now works with `sti(column = kind, kinds = [..], base = Product)`; the polymorphic name stored is the base class name, as Rails `polymorphic_name` (`book.reviews` asks `reviewable_type = 'Product'`). Test `tests/xe_sti_morph_has_many.rs` (both dialects). `workflow` found three order divergences, fixed: nested-attribute entries ignored the `autosave(relation)` marker (saved after `after_save`), the `dependent` cascade always ran after every `before_destroy` (new `chain.dependents()` marker), and a destroy queued its commit callbacks after its dependents' (now before). Test `tests/xe_callback_order.rs` (both dialects). Left, flagged: Loco's named savepoints are transaction-aware (`after_rollback` for writes inside a savepoint rolled back to), Rails' raw `create_savepoint` / `rollback_to_savepoint` are not, and Rails folds records of one class and id in `commit_records`, so the callbacks cannot be compared across dialects; the `workflow` step compares rows only. Also left: the lock column cannot be named in `update_all` (`update_all(lock_version: 50)`; the changeset has no setter, by design). Not changed, reported: Loco's `change().col(v).update_all(db)` stamps `updated_at` unless `.no_touch()` (guide section 178), while Rails `update_all` never does. ActiveRecord 8.1.4.1 limits left out of the corpus: `counter_cache` on a belongs_to over a composite key emits `WHERE ()`, and `where(pk => [])` over a composite key emits `WHERE ()`; `insert_all` / `upsert_all` stamp with the database clock (insert_all.rb:221).

D1836 savepoints: `tx.transaction(async |sp| ..)` (Rails `transaction(requires_new: true)`) drops the `after_commit` of the writes inside it and runs their `after_rollback`; corpus step workflow.14 (inner Rollback in a requires_new block, SQLite and PG) matches ActiveRecord 8.1.4.1 exactly. The named `tx.savepoint("a")` / `rollback_to()` / `release()` is Rails' raw `create_savepoint` / `rollback_to_savepoint` / `release_savepoint` (connection-level, the transaction manager never hears of them), where Rails keeps the `after_commit` of a record written inside the rolled-back part and folds records of one class and id (`commit_records`, `prepare_instances_to_run_callbacks_on`); the named form was not changed, workflow.16 compares rows only.

D1836 savepoints, decided (coordinator ruling, Rails wins): `Savepoint::rollback_to()` (the named `tx.savepoint("a")`, Rails raw `rollback_to_savepoint`) no longer drops the `after_commit` of the writes inside or runs their `after_rollback`; the rows are undone, the callbacks follow the outer transaction. Loco already folds records of one class and id into one commit (`Deferred::of`), so `workflow.16` now matches ActiveRecord on SQLite (Rho's id is reused by Sigma: 2 commits) and on PostgreSQL (3 commits) with the callback log compared. Test `tests/xe_raw_savepoint.rs`; `w2b_persistence` named_savepoints updated to the Rails behaviour per dialect.
| D1842 | XJ | newcomer trial: tracker app from the guide alone; habtm join rows survive a soft delete; guide fixes, §517; ranked leftovers | decisions/D1842.md |
| D1852 | XJ | corpus app inheritance: 18 steps, STI custom column, abstract via trait, becomes, delegated_type, polymorphic over STI; optional morph preload | decisions/D1852.md |
| D1880 | XJ | corpus app views: 12 steps; materialized views (PG), refresh, schema dump of views, views() counts matviews | decisions/D1880.md |
| D1890 | XJ | corpus app normalizes: 9 steps; `normalize = f, apply_to_nil`; encrypts+normalizes; finders normalize | decisions/D1890.md |
| D1897 | XJ | corpus app aliases: 8 steps; alias_attribute generates the const and the create/changeset setters | decisions/D1897.md |
| D1900 | XJ | corpus app concurrency: 9 steps; Stale carries attempted_action; advisory_lock_wait; guide advisory-lock names fixed | decisions/D1900.md |
| D1907 | XJ | corpus app nplusone: 7 steps; strict_loading option guards the association (Rails), by_default on plain records, violation action :log + event | decisions/D1907.md |
| D1913 | XJ | corpus app inverses: 9 steps; lazy related() fills the declared inverse; automatic/polymorphic inverse documented | decisions/D1913.md |
| D1834 | XC | deferred-audit part 2 (PostgreSQL families + prevent-writes): stale audit mostly built; fixed weak deferred-constraints test, schema-qualified rows, `t.serial`/`t.ltree` + dump, schema-qualified `remove_index` name | decisions/D1834.md |
| D1839 | XC | Rails-parity audit of D1-D799: habtm `replace` repeated target linked per occurrence (Rails has_many through); 30 s/5 s default PG timeouts reported (owner ruling) | decisions/D1839.md |
| D1843 | XC | corpus app `marketplace` (decimal precision/rounding, 22 steps, 0 differences on SQLite and PG) | decisions/D1843.md |
| D1845 | XC | corpus app `bulkops` (19 steps): upsert with a custom `.set` no longer stamps `updated_at` (Rails raw update SQL); 4 expected update_all stamping diffs until D1835 | decisions/D1845.md |
| D1848 | XC | corpus app `callbacks` (18 steps): touch now runs in a transaction (after_touch, before_commit, after_commit order); around after half on inner halt needs a Finish signature change (reported) | decisions/D1848.md |
| D1853 | XC | corpus app `replicas` (18 steps, 0 differences SQLite+PG): a read `execute` through a reading-role executor runs; gaps listed | decisions/D1853.md |
| D1856 | XC | corpus app `counters` (18 steps, 0 differences SQLite+PG): counter_cache create/destroy/reassign, polymorphic, custom column, touch, reset_counters, update_counters | decisions/D1856.md |
| D1859 | XC | corpus app `nested` (18 steps, 0 differences SQLite+PG): accepts_nested_attributes_for, validation errors, dependent options; gaps listed | decisions/D1859.md |
| D1917 | XC | corpus app `callbackhalt` (12 steps, 0 differences SQLite+PG, 5 expected): one list per event for before/around/after, `Chain::prepend`, halt messages, update_columns | decisions/D1917.md |
| D1833 | XB | deferred-audit part 1 (non-PG families): from_utf8_lossy, SQLite pragma value checks, restored adapter-alias lookup, stale ignore_case test fixed; deferred-audit-xb.md | decisions/D1833.md |
| D1876 | XB | enumsx corpus app: EnumLabels, validate::enum_label, Option enum reads unknown stored value as None (supersedes D191 for Option); 14 steps, 0 diffs | decisions/D1876.md |
| D1883 | XB | calcs corpus app (12 steps, 0 diffs): avg_distinct_decimal, REAL to Decimal 16-digit truncation | decisions/D1883.md |
| D1894 | XB | composedof corpus app (9 steps, 0 diffs): composed_of traits and Attr<AttributeType> already cover it; nothing built | decisions/D1894.md |
| D1896 | XB | tenancy corpus app (9 steps, 0 diffs): default_scope + task-local tenant, scoped unique, table_prefix models, search_path per pool / SET LOCAL block; nothing built | decisions/D1896.md |
| D1899 | XB | explain corpus app (8 steps, 0 diffs): ExplainOptions, explain_with, explain_collected_with, JSON plan text | decisions/D1899.md |
| D1904 | XB | defaults corpus app (8 steps, 0 diffs); generated columns: stale after update, NULL after SQLite insert (Rails) | decisions/D1904.md |
| D1910 | XB | datetimes corpus app (7 steps, 0 diffs): SQLite time-of-day stored as Rails does; time zones stay application code (D1849 is XF) | decisions/D1910.md |
| D1916 | XB | dupclone corpus app (9 steps, 0 diffs): new_from setters on set columns, lock_version starts at 0, becomes_as_changes from NULL kind; n_a list in SPEC | decisions/D1916.md |
| D1921 | XB | pagination corpus app (9 steps, 0 diffs): aggregates keep limit/offset like Rails (limit 0 or offset>0 = no row); negative limit/offset n_a | decisions/D1921.md |
| D1841 | XI | corpus apps guild / estate / archive (associations): every DIFF fixed in Loco with an `xi_*` regression test | decisions/D1841.md |
| D1860 | XI | corpus app preload: statement counts per step; through preloads hop by hop; strict-loading npo mode recorded as a gap | decisions/D1860.md |

## D1841 (XI): corpus apps on associations (guild, estate, archive)

Three new whole apps, each written twice (Loco and ActiveRecord 8.1.4.1) and diffed step by step on SQLite and Postgres.
Findings and fixes are in `decisions/D1841.md`.
| D1838 | XG | Rails-parity audit of D800-D1699: insert_many refuses mixed keys, encryption keys PBKDF2 like Rails; SQLite BUSY mapping reported | decisions/D1838.md |
| D2019 | AR | SQLite remove_column of a missing column raises the typed error; TableBuilder foreign_key_exists / check_constraint_exists | decisions/D2019.md |
| D2020 | AR | database_configurations url rows: DatabaseConfigs::env_url (url: sub-key beats DATABASE_URL) and resolve_all (current env only); 27 id-named tests | decisions/D2020.md |
| D2021 | AR | invalid-type compile-fail probe recorded; virtual_column, foreign_table and connection_adapters deferred rows audited, already covered | decisions/D2021.md |
| D2022 | AR | prevent-writes (26) and create-database/database_exists (5) rows id-named over existing behaviour; ReadOnly message-text divergence kept | decisions/D2022.md |
| D2023 | AR | database-url (27, D2020), change-table (18) and generated-columns (17) rows: all id-named; qr_virtual_column.rs gained the 17 dialect-qualified ids | decisions/D2023.md |
| D2024 | AR | small PG buckets (serial 6, enum-ddl 6, collation 8, extensions 9) id-named; six other buckets already named; no lib change | decisions/D2024.md |
| D2050 | AH | schema-qualified rename_table renames the owned sequence via its schema (was: bare name, failed on PG); live PG schema DDL/index/FK tests; pg-schema-* rows stay deferred (no traces, D960) | decisions/D2050.md |
| D2051 | AH | postgresql/quoting_test audit: all behaviours already live-tested in in_quoting.rs; fixed its table-name assertion to Rails' quote_column_name; inverse L611/L619 already port (D1112) | decisions/D2051.md |
| D2052 | AH | deferred(pool-config) audit: 36 hash_config rows already ported by QR/ST tests, all agree with PoolSettings; 3 compile-fail proposals; statuses unchanged | decisions/D2052.md |
| D2053 | AH | sqlite3 transaction_test (8) + create_folder (1) audit: already built and passing; D2052 compile-fail proposals withdrawn (Rails accepts -1/false/"500") | decisions/D2053.md |
| D2054 | AH | encryption audit (cipher 10, encryptor 12, schemes 13, extended queries 14): 49 of 52 already ported and passing on sqlite and postgres; 3 impossible rows proposed | decisions/D2054.md |
| D2055 | AH | string attribute-name lookup `Model::where_attribute` (typed `UnknownAttribute` error, works with deterministic encryption); row ported, status unchanged | decisions/D2055.md |
| D1510 | CW | kpi15_faults2 cancelled_insert_many: settle the row count before TRUNCATE, outside the timed region; bound unchanged | decisions/D1510.md |
| D2064 | BE | merge SR 48f25a9fd; ui suite on 1.98 has one mismatch (be_range_string_needs_custom_type, help list), re-recorded | decisions/D2064.md |
| D2065 | BE | lib clippy clean on 1.98; parse_with alias lookup restored; D1990-AH removed | decisions/D2065.md |
| D2066 | BE | render lib tests green at 48f25a9fd: ddl golden (PG NaN/inf literals, schema-qualified sequence rename) and two seeded select digests (ad4fb2e31 text[] cast) re-pinned, no code change | decisions/D2066.md |
| D2067 | BE | Cursor reads (DECLARE/FETCH/MOVE/CLOSE) pass preventing_writes: test-only, closes last prevent-writes PARTIAL | decisions/D2067.md |
| D2025 | AR | KPI12 FC: extended shared context battery; FC 771->924, 2-way 1935/7650 | decisions/D2025.md |
| D2026 | AR | KPI12 FC pass 2: rel/preload/soft/misc batteries in remaining contexts; FC 924->1154, 2-way 2165/7650 | decisions/D2026.md |
| D2027 | AR | KPI12 FC pass 3: tx.failed/cancel for rel/preload/soft; FC 1154->1200, 2-way 2211/7650 | decisions/D2027.md |
| D1715 | CM | SQLite live rebuild replays the rebuilt table's triggers (sqlite_master) after the rename | decisions/D1715.md |
| D1828 | coordinator | b160 merge: DECISIONS.md id clean-up. 77 identical rows pasted twice by merges removed; stale EA D721/D722 rows dropped (already D1955/D1956 by c35241037; GAPS-PP refs updated); stale D1954 copy of the D720 row dropped; IN's D789/D790/D792 renumbered D1825/D1826/D1827 (files and in_pg_* / guide §501-502 refs moved), SR keeps D789/D790/D792 and its decision files are restored from b049675ba/653490125/1227e6a47 | decisions/D1828.md |
| D1829 | coordinator | verify 119 (b160) fixes: (1) SQLite `remove_column` of a column the catalog does not know rebuilds again and raises nothing, as Rails' sqlite3 `alter_table` does (migration_test L283 `assert_nothing_raised`); supersedes D2019 part 1, part 2 (foreign_key_exists / check_constraint_exists) stays. (2) generated column `eq`/`ne` (`compare_ordered`) cast the left side to `text[]` against a text array, as `Compare::eq` does (`varchar[] = text[]` had no operator on PG). (3) merge debris in guide fences (basics.md restored, associations §5 duplicate fence, querying §510/§511 compiled against the bookstore, §512 a marked sketch). (4) conformance ui stderr re-recorded on rustc 1.98 (help-list drift only) | decisions/D1829.md |
| D1830 | coordinator | verify 120 (b160) fixes. (1) `Model::delete` takes the record by value again; `change` keeps borrowing (D759 part A narrowed). D759's borrowing `delete` made 5 compile-fail rows compile (write/increment/assign after destroy, double destroy, double destroy in one transaction), all errors in Rails (FrozenError / RecordNotSaved / ActiveRecordError): KPI5 outranks reading `id` after delete. No caller in the workspace relied on the borrow. (2) `ColumnBuilder::if_not_exists` inside `change_table` removed (D2017): Rails raises ArgumentError for `if_not_exists:` there (`raise_on_if_exist_options`, change_table_test L401); the conditional is `t.column_exists(..)`. Follow-up: `t.remove_if_exists` is the same case (L393) and should go too. (3) `remove_index` with a schema-qualified index name (`be_q2.things_Index`) quotes the name's own schema instead of prefixing the table's (be_pg_schema_rows). | decisions/D1830.md |
| D1831 | coordinator | full loco-orm run fixes after b160: be_pg_warnings owns its warning stream; loco-orm ui re-recorded on 1.98 (delete(self)); d972 follows D985's downcased clean-text candidate (Rails clean_text_scheme); ea range dump expects typed PgRange defaults (D1990); binary limit > 1GB-1 refused only on PostgreSQL at render (Rails PG adapter; builder check from D1169 removed); oversized debug test futures boxed (kpi12_rel, cr_features); kpi15 SQLite cancel asserts atomicity (COMMIT in flight may land). Wave 3 units XA-XG take D1832-D1838. | decisions/D1831.md |
| D1861 | coordinator | DDL type parity with Rails 8.1: PG default pk bigserial (identity opt-in); timestamps/soft_delete follow datetime_type (default timestamp(6)); no loco_len/loco_range CHECKs on SQLite (supersedes the SQLite CHECK emulation). Queue 48-50 after base merge. | decisions/D1861.md |
| D1919 | coordinator | verify.sh gives each run that reaches V3 its own PostgreSQL database (orm_verify_<N>_<pid>, dropped at exit; ORM_VERIFY_SHARED_DB=1 keeps the shared one) and starts a stopped cluster up front. Leftover tables/extensions in the shared orm_test caused a third of recent reds (116, 121, 122, 124). From coord/process-review.md P1. | — |
| D1920 | coordinator | bootstrap.sh installs the Rails oracle gems (Gemfile incl. activerecord 8.1.4.1, sqlite3) and psycopg when missing and prints ok/FAIL each, so a container restart is caught at bootstrap, not 40 min into V3. From coord/process-review.md P2. | — |
| D1928 | XJ | corpus app hasone: 10 steps; belongs_to required checks the derived key; conformance fallout of the polymorphic inverse fixed | decisions/D1928.md |
| D1924 | XC | corpus app `serialize` (12 steps, 0 differences SQLite+PG): serialize JSON/YAML/custom coders, store over text and json columns, per-key dirty, JSON attribute; `Key::text_json`, NULL `attribute_was` | decisions/D1924.md |
| D1934 | XC | corpus app `migrationsx` (16 steps, 0 differences SQLite+PG): change_column/null/default, renames with indexes, references, checks, join table, revert; join-table column names use Rails singularize | decisions/D1934.md |
| D1936 | XC | corpus app `dependentx` (10 steps, 0 differences SQLite+PG): has_one/has_many/through/belongs_to dependent, destroy callback order across a tree, destroyed_by_association; `chain.dependents_here()`, belongs_to dependent not by association | decisions/D1936.md |
| D1925 | XI | corpus app callbackscope: Draft::current, dependents before before_destroy hooks, first_or_initialize_with; skip/inherit/saved_change gaps | decisions/D1925.md |
| D1932 | XB | persistx corpus app (10 steps, 0 diffs): validation failure message is Rails' "Validation failed: Title can't be blank, .." | decisions/D1932.md |
| D1941 | XB | own transaction control in driver/opentx.rs (no sqlx Transaction): COMMIT/ROLLBACK carry the query-log comment; drop-safe rollback on a task; QL16 equal, EXPECTED_DIFF removed | decisions/D1941.md |
| D1935 | XI | corpus app enumx2: enum dirty tracking, in_order_of, find_or_create_by, insert_all, mapping, grouping (15 steps, 0 differences) | decisions/D1935.md |
| D2607 | XG | updated_at regression is update_all going bare (queue 80), not save; corpus Loco sides stamp explicitly | decisions/D2607.md |
| D2100 | XB | tokensx2 corpus app (9 steps, 0 diffs): blank secure_token value is generated on create (Rails) | decisions/D2100.md |
| D2101 | XB | nested transaction blocks box their body: savepoint_d5 runs on the default 2 MB debug stack (queue 123) | decisions/D2101.md |
| D1942 | coord | mappings.toml: ActiveRecord::IrreversibleOrderError = Error::IrreversibleOrder (D1892 raises the real variant; XA report) | decisions/D1942.md |
| D1943 | coord | rulings: nullrel NR03/NR06 Rails wins (no or-folding, parenthesised OR); insert_all stamps with ctx.clock (accepted divergence); SQLite DDL text Rails order (queue 125); throughx scope | decisions/D1943.md |
| D2203 | XC | reference columns: integer on SQLite (bigint on PostgreSQL) as Rails | decisions/D2203.md |
| D2204 | XC | change_column keeps the default unless given (PostgreSQL and the SQLite rebuild) | decisions/D2204.md |
| D2200 | XC | corpus app `validationsx2` (10 steps, 0 differences SQLite+PG): numericality order and `in_range`, `when`/`unless` on a field, length/format options | decisions/D2200.md |
| D2901 | XJ | corpus app habtmx2: 9 steps; habtm set_ids keeps a repeated id | decisions/D2901.md |
| D2902 | XJ | corpus app countersx2: 11 steps; reset_counters through a has_many through | decisions/D2902.md |
| D2102 | XB | #[transient] rules run in a changeset validate (Draft::__effective), errors filed as `nickname`; rr_features and va_features green | decisions/D2102.md |
| D2104 | XB | cr_features and so_features run on a big-stack thread (guide-page futures passed 2 MB in debug) | decisions/D2104.md |
| D2103 | XB | dbdefaults corpus app (8 steps, 0 diffs): #[column(default_function)] leaves a nil out of the INSERT (Rails partial inserts) | decisions/D2103.md |
| D2201 | XC | va_features::sqlite red: the test predates D1850 (an update validates the whole record); test and guide fixed | decisions/D2201.md |
| D2202 | XC | corpus app `delegatedtype` (8 steps, 0 differences SQLite+PG): delegated_type predicates, scopes, ids, loads, second declaration, build, dependent; `morph_to(.., dependent = delete)` | decisions/D2202.md |
| D2205 | XC | corpus app `autosavex` (10 steps, 0 differences SQLite+PG): autosave on all three relation kinds, errors, index_errors, destroy; autosave + validate = false writes the child unvalidated | decisions/D2205.md |
| D2800 | XI | i18nerr2 corpus app (18 steps, 0 diffs): message catalog formats (`errors.format`, model/attribute formats behind customize), `%{value}`/`%{model}`, `errors.attributes` scope, `lookup_ancestors` for messages, plural model names, `%{errors}` | decisions/D2800.md |
| D2105 | XB | txcallbacksx2 corpus app (7 steps, 0 diffs): rollback callbacks run once per row in first-seen order | decisions/D2105.md |
| D2106 | XB | scopingx corpus app (8 steps, 0 diffs): default scope all_queries, scoping, unscope in scopes; hidden-record writes are NotFound (Rust-forced), guide sentence corrected | decisions/D2106.md |
| D2903 | XJ | corpus app uuidx2: 9 steps; uuid keys under polymorphic, batches, implicit order; no diffs | decisions/D2903.md |
| D2107 | XB | securepass2 corpus app (7 steps, 0 diffs): Rails 8 password reset token built (ResetsPassword, ResetToken, reset_token options); bcrypt in the AR Gemfile | decisions/D2107.md |
| D2904 | XJ | corpus app cpkx2: 10 steps over composite keys; no diffs | decisions/D2904.md |
| D2108 | XB | run_after_transaction_callbacks_in_order_defined on ConnectOptions/Db, default true (written order); chain commit_in_reverse_order; corpus Ruby true, conformance false | decisions/D2108.md |
| D2801 | XI | enumprefix corpus app (16 steps, 0 diffs): `#[label("red")]` for a text enum whose Rails key is not its stored text | decisions/D2801.md |
| D2206 | XC | migrationsx2 corpus app (8 steps, 0 diffs): boolean DDL defaults are TRUE/FALSE on SQLite, change_column_comment / change_table_comment raise on SQLite (Rails NotImplementedError) | decisions/D2206.md |
| D2207 | XC | callbacksx3 corpus app (10 steps, 0 diffs, X01-X05 expected): around_*_or_skip with Yield::Skip, belongs_to touch runs after the model's own after_* callbacks and not for a parent being destroyed | decisions/D2207.md |
| D2109 | XB | associationsx3 corpus app (6 steps, 0 diffs): custom primary/foreign keys, optional belongs_to, inverse_of, has_one order/scope, collection reload/reset; no library change | decisions/D2109.md |
| D2110 | XB | asyncx2 corpus app (6 steps, 0 diffs); Loading::then (Rails Promise#then) | decisions/D2110.md |
| D2111 | XB | nplusonex corpus app (6 steps, 0 diffs): reload keeps the strict_loading mark; strict_loading!(false) and the class-level mode reported as not built | decisions/D2111.md |
| D2112 | XB | scopesx3 corpus app (4 steps, 0 diffs): merge conflicts, unscoped, has_many through scopes; no library change | decisions/D2112.md |
| D2113 | XB | storex corpus app (6 steps, 0 diffs): empty store is NULL (AsText<Serialized<T>>), Key::text_serialized | decisions/D2113.md |
| D2802 | XI | dirtyx2 corpus app (18 steps, 0 diffs): `clear_changes()` (Rails clear_changes_information) on a changeset | decisions/D2802.md |
| D2208 | XC | touchx corpus app (8 steps, 0 diffs): a counter_cache + touch parent is touched in the counter UPDATE only (no after_touch, no commit callbacks, no cascade); a touched parent runs after_touch before its commit callbacks | decisions/D2208.md |
| D2114 | XB | strict loading off switch (`strict_loading_off`) and class-level `strict_loading_mode = "n_plus_one_only"`; nplusonex N06 checked | decisions/D2114.md |
| D2906 | XJ | corpus app joinsx2: no diffs, no library change | decisions/D2906.md |
| D2907 | XJ | corpus app polymorphicx3: no diffs, no library change | decisions/D2907.md |
| D2908 | XJ | corpus app callbacksorderx: no diffs, no library change | decisions/D2908.md |
| D2115 | XB | storex Z06 checked: `stored_attributes` registry (`#[column(stored(..))]`) and `Stored` key reads | decisions/D2115.md |
| D2116 | XB | transactionsx3 corpus app (7 steps, 0 diffs): rollback callbacks stop at the first raising record, SQLite isolation messages as Rails | decisions/D2116.md |
| D2117 | XB | calcx3 corpus app (6 steps, 0 diffs); built `Grouped::offset` | decisions/D2117.md |
| D2118 | XB | serializex2 corpus app (8 steps, 0 diffs): `Coded<C>` writes NULL for the coder default | decisions/D2118.md |
| D2803 | XI | attrtypes2 corpus app (12 steps, 0 diffs): `DecimalAttr`/`BooleanAttr`/`DateAttr`/`JsonAttr`, `cast::date` forms, an attribute default is a change of a new record | decisions/D2803.md |
| D2119 | XB | encryption conformance ports, group 1 (keys, key generator, message, properties, cipher, encryptors; 41 rows -> port) | decisions/D2119.md |
| D2209 | XC | nestedattrsx2 corpus app (8 steps, 0 diffs): has_one replace, allow_destroy on has_one, _destroy with reject_if, several index_errors, limit counts attributes, nested saves in a failing transaction; no Loco defect | decisions/D2209.md |
| D2210 | XC | dependentx2 corpus app (8 steps, 0 diffs): a has_one dependent delete/nullify writes only when a row exists | decisions/D2210.md |
| D2804 | XI | decimalx corpus app (10 steps, 0 diffs): `numericality` on a Decimal column, decimal(p,s) cast in projections | decisions/D2804.md |
| D2909 | XJ | conformance: adapters test binary wired for adapter/postgresql/sqlite3 ports | decisions/D2909.md |
| D2805 | XI | validatesx3 corpus app (11 steps, 0 diffs): `allow_nil`/`allow_blank`/`strict` beside the rules of a field | decisions/D2805.md |
| D2121 | XB | encryption ports group 2 (serializers; 12 rows -> port); `ErrorKind::Encoding` | decisions/D2121.md |
| D2806 | XI | PG conformance mismatches group 1: through/habtm preload sorts an owner's targets by the final statement order when the scope orders (Rails preload_index); halted delete accepted as NotDestroyed in the b2 port | decisions/D2806.md |
| D2910 | XJ | pg-infinity: 12 rows ported against the PG traces; in_range with infinite ends is 1=1 | decisions/D2910.md |
| D2122 | XB | check_raised reads the Encryption::Errors mappings; ForbiddenClass rows stay typed-away (decision) | decisions/D2122.md |
| D2123 | XB | encryption ports group 3 (key providers; 18 rows -> port); key_id = SHA-1 first 4 hex as Rails | decisions/D2123.md |
| D2124 | XB | encryption ports group 4: contexts (9 rows -> port) | decisions/D2124.md |
| D2212 | XC | allow_retry follows the query: a raw SQL fragment or a non-aggregate function is not retryable (Rails payload[:allow_retry]); raw::condition(..).retryable() | decisions/D2212.md |
| D2125 | XB | encryption ports group 5: encryptable_record_api (19 rows -> port) | decisions/D2125.md |
| D2126 | XB | encryption ports group 6: extended deterministic queries (14 rows -> port); crypto.rs test updated for Errors::Encoding | decisions/D2126.md |
| D3100 | XL: conformance fallout (keyless reload, NotDestroyed, through order, habtm validation, stale equivalences) | decisions/D3100.md |
| D3101 | XL: assigned-parent touch with counter_cache (create/destroy), through includes join the batch plan | decisions/D3101.md |
| D2127 | XB | encryption ports group 7: unencrypted attributes, uniqueness, msgpack binary (10 rows -> port) | decisions/D2127.md |
| D2911 | XJ | pg-interval/citext/money/network: 26 rows ported against the PG traces | decisions/D2911.md |
| D2213 | XC | Db::with_raw_connection (retry within a deadline), advisory_locks option, Transaction invalidation by rollback errors; check_completes harness check | decisions/D2213.md |
| D2214 | XC | loco_orm::multiparameter (multiparameter attribute assignment, Error::MultiparameterAssignment, Casted::assembled), migrate::type_to_sql | decisions/D2214.md |
| D2216 | XC | OrderAst.bare: reverse_order of raw order text follows Rails reverse_sql_order; raw fragment in ORDER BY written bare | decisions/D2216.md |
| D2218 | XC | unsafe_raw_sql string/Arel.sql rows: raw_expr in order/select, RawCond::expr | decisions/D2218.md |
| D2219 | XC | sanitize disallow_raw_sql! rows: compile-fail probe + raw_expr port | decisions/D2219.md |
| D2220 | XC | Query::join_sql / from_text, IrreversibleOrderText; joins/from text rows | decisions/D2220.md |
| D2221 | XC | order text across tables with eager_load, distinct text order columns, Select count under eager has_many, unscope with Arel.sql | decisions/D2221.md |
| D2222 | XC | references_values / is_eager_loading; with(..) promoted to a join when the query names its table | decisions/D2222.md |
| D2223 | XC | string joins: duplicate join text is one join, raw joins in UPDATE FROM, order_values, readonly and scoping rows | decisions/D2223.md |
| D2224 | XC | Select::with_related (belongs_to preloaded under a projection), Keyed::find_present | decisions/D2224.md |
| D2225 | XC | raw SQL beside an include: from text with eager_load, with+references+order text, tables_in_string for join text, blank order dropped | decisions/D2225.md |
| D2226 | XC | Scope join text on every association read path (`HopScope.raw_joins`); string-join / from(relation) / arel node ports; Ruby-protocol arel node rows na(R09) | decisions/D2226.md |
| D2227 | XC | arel node values: Cte/TableName/Fragments, raw statement PartialEq and update order/limit/key; factory_methods ported | decisions/D2227.md |
| D2007 | XA | R17 association rows (248): inventory + proposed caller-owned `Target<R>` design (proposal only, nothing built) | see research/orm-eval/state/decisions/D2007.md |
| D2128 | XB | encryption ports group 8: encryption_schemes (13 rows -> port) | decisions/D2128.md |
| D2129 | XB | encryption ports group 9: leftovers (6 rows -> port); Encryptor::compressor_id/compress | decisions/D2129.md |
| D2130 | XB | encryption ports: fixtures (2 rows -> port); json-column fixture row open | decisions/D2130.md |
| D2912 | XJ | pg-range: 39 rows ported, 8 type_cast_for_schema na(R10) | decisions/D2912.md |
| D2619 | XG | audit of na(R11) and na(R13): 20 of 115 rows re-triaged to port (explain 7, SCHEMA logs_name 7, query cache 1, ignored/permitted columns 4, custom-key read_attribute 1); the rest keep their reason with this decision | decisions/D2619.md |
| D2913 | XJ | cidr + leftover adapter rows (datatype, active_schema, bind_parameter, connection, case_insensitive) ported; index order text | decisions/D2913.md |
| D2131 | XB | EncryptedDocument (encrypted json column) + Fixtures::encrypted_document; encrypted_fixtures json row -> port | decisions/D2131.md |
| D2920 | XJ | R07 audit: connection behaviour reachable through an explicit Connection ported (is_active, disconnect, reconnect, reset) | decisions/D2920.md |
| D2921 | XJ | postgresql_adapter rows that stub the PG client library: na(R14) | decisions/D2921.md |
| D2132 | XB | scheme_test validates_config_options -> compile-fail (3 probes); try_with_compressor | decisions/D2132.md |
| D2619 | XG | audit of na(R11) and na(R13): 20 of 115 rows re-triaged to port (explain 7, SCHEMA logs_name 7, query cache 1, ignored/permitted columns 4, custom-key read_attribute 1); the rest keep their reason with this decision | decisions/D2619.md |
| D3302 | XN | audit of na(R04): 47 rows ported (SQLite+PG), type.integer casting AR models compile-fail, cast::time and cast::datetime clock forms | decisions/D3302.md |
| D2807 | XI | audit of na(R12)/(R01)/(R18)/(R05): strict_loading rows ported (eager_load marks strict associations, `strict_loading = false`, mode predicates, violation message), nested attributes report deprecated associations, 4 Arel compile-fail probes, 3 fixtures rows; kept groups written | decisions/D2807.md |
| D3302 | XN | audit of na(R04): 98 of 110 rows ported or made compile-fail probes (SQLite+PG), cast::time, quote drops zero usec, select_all reads dates as text | decisions/D3302.md |
| D2922 | XJ | Error::NoDatabase; unreachable server / refused login at connect is ConnectionLost(BeforeSend) | decisions/D2922.md |
| D2133 | XB | R14 audit batch 1: PostgreSQL utils_test (7 rows) -> port via QualifiedName | decisions/D2133.md |
| D2134 | XB | R14 audit batch 2: invalid adapter, hash_config validate/inspect, encryption config required keys (4 rows -> port); Debug of ConnectOptions/DatabaseUrl redacts the password | decisions/D2134.md |
| D2135 | XB | R14 audit batch 3: DATABASE_URL merge/resolve rows (25 -> port); 3 stay R14 | decisions/D2135.md |
| D3102 | XL: na(R15) audit, 422 rows: kept groups, one port (index length) | decisions/D3102.md |
| D2136 | XB | DbConfig::from_url + QueryCacheSetting; url_config_test 6 rows port; resolver unknown_symbol_key port | decisions/D2136.md |
| D2137 | XB | R14 audit batch 4: fixtures_test accessors (33 -> port, 1 compile-fail, 15 stay), statement_pool (4 stay); Fixtures::table_as | decisions/D2137.md |
| D3103 | XL: na(R16) audit, 67 rows: old commit-callback config built, 2 compile-fail probes, kept groups decided | decisions/D3103.md |
| D2923 | XJ | R07 audit 2: reconnect on next statement; standalone/pooled rows ported; unconnected stays na(R07) | decisions/D2923.md |
| D2924 | XJ | postgresql timestamp_test timestamp-with-zone rows (5) ported against the recorded value | decisions/D2924.md |
| D2925 | XJ | schema_authorization_test: 5 rows ported with Connection::set_session_auth; tables_in_current_schemas stays na(R07) | decisions/D2925.md |
| D2138 | XB | copy_table (SQLite) + temporary-table reflection; copy_table_test 10 rows port; na(R14) audit finished | decisions/D2138.md |
| D2926 | XJ | WITHDRAWN by D2931: database_configurations_test na(R14) | decisions/D2926.md |
| D2927 | XJ | R07 audit: multiple_db stays na(R07); shard_keys and multi-connection fixtures rows deferred(multidb-typed) | decisions/D2927.md |
| D2928 | XJ | R07 audit last 27 rows: 3 ported (disable_prepared_statements, synchronized), 10 deferred (conn-transactions, db-version), rest na with reasons | decisions/D2928.md |
| D2929 | XJ | Connection-level transaction state (begin/materialize/restore/transaction); 9 adapter_test rows ported | decisions/D2929.md |
| D3104 | XL | Migration compatibility levels (Compat V4_2..V8_0, Change::compat): 53 compatibility_test rows ported, 4 kept na with reasons | decisions/D3104.md |
| D2139 | XB | EncryptionContext::frozen_encryption; two frozen_encryption rows port; serializer tests follow Rails (Encoding) | decisions/D2139.md |
| D2930 | XJ | schema().database_version; standalone_connection database_version row ported | decisions/D2930.md |
| D2931 | XJ | database_configurations_test (9) ported on DatabaseConfigs (configs_for, find_db_config, hidden configs) | decisions/D2931.md |
| D2932 | XJ | Registry shard_keys/sharded/route_all_shards/connect_writing_only; shard_keys (6) + 2 fixtures rows ported | decisions/D2932.md |
| D3303 | XN | na(R13) audit: SQL log line colours, ASYNC form, verbose query source and benchmark built; 14 rows ported, 23 kept with reasons | decisions/D3303.md |
| D2933 | XJ | TimeWithZone class lines checked via loco_orm::zone; Vec<Attr<ZonedAttr>> array columns; array timezone_awareness row ported | decisions/D2933.md |
| D2140 | XB | na(R17) audit batch 1: 19 type-guaranteed rows -> compile-fail with probes | decisions/D2140.md |
| D3303 | XN | na(R13) audit: SQL log line colours, ASYNC form, verbose query source and benchmark built; 14 rows ported, 23 kept with reasons | decisions/D3303.md |
| D2141 | XB | inheritance_test na(R17) rows reviewed one by one: 8 port (sti_name, base_class_name, is_base_class, descends_from_base), 14 stay with reasons | decisions/D2141.md |
| D2008 | XA | STI kind on association build is typed: invalid/unrelated kind compile-fail (6 rows), implicit/explicit/subclass ported (9) | decisions/D2008.md |
| D2934 | XJ | schema_authorization tables_in_current_schemas ported; tables() lists current_schemas(false); check_unordered absorbs masked entries | decisions/D2934.md |
| D3303 | XN | na(R13) audit: SQL log line colours, ASYNC form, verbose query source, benchmark, fallible subscribers and ensuring_owner_was built; 16 rows ported, 21 kept with reasons | decisions/D3303.md |
| D2140 | XB | na(R17) audit batch 1: 19 type-guaranteed rows -> compile-fail with probes | decisions/D2140.md |
| D3303 | XN | na(R13) audit: SQL log line colours, ASYNC form, verbose query source and benchmark built; 14 rows ported, 23 kept with reasons | decisions/D3303.md |
| D3105 | XL | Migrations set-aside rows: adapter tasks registry (AdapterTask, register_task), migrate clears the schema cache; database_tasks 11 rows ported | decisions/D3105.md |
| D2141 | XB | inheritance_test na(R17) rows reviewed one by one: 8 port (sti_name, base_class_name, is_base_class, descends_from_base), 14 stay with reasons | decisions/D2141.md |
| D2142 | XB | na(R17) audit batch 2: 6 forbidden-attributes rows + update_columns_changing_id compile-fail; normalization-once port; reviewed keeps | decisions/D2142.md |
| D2935 | XJ | Db::pool_id / Routed::pool_id; fixtures writing_and_reading same rows (2) ported | decisions/D2935.md |
| D2936 | XJ | connection_handler_test: 16 rows ported on Registry/DatabaseConfigs (default_env, pool lookups, cleanup); rest keep na(R07) with reasons | decisions/D2936.md |
| D2143 | XB | na(R17) audit batch 3: 4 attribute/validation rows that need no connection -> port | decisions/D2143.md |
| D2937 | XJ | connection_handlers_multi_db: 10 writing/reading rows ported (Registry configs, pool_ids, acquire_role); 3 custom-role rows stay | decisions/D2937.md |
| D3031 | XK | relations find_all_with_join: assert_includes checks compared as sets (reverse-order fix) | decisions/D3031.md |
| D2143 | XB | na(R17) audit batch 3: 4 attribute/validation rows that need no connection -> port | decisions/D2143.md |
| D3032 | XK | R17 audit: transaction_instrumentation broken_subscription + numericality aliased_attribute compile-fail; 3 failed_rollback/reconnect keeps reasoned | decisions/D3032.md |
| D2808 | XI | association R17 rows (inverse_associations first batch): 21 compile-fail probes (shared instance: assigning through the accessor's &), 4 ports, kept rows with reasons | decisions/D2808.md |
| D2809 | XI | inverse 629/848/915 and eager_load_includes_full_sti_class (8) ported: Graph::inverse_size/inverse_loaded, per-model polymorphic names | decisions/D2809.md |
| D2810 | XI | has_one assignment failures: Error::HasOneNotSaved, set/set_new in a savepoint with validated release; 4 rows | decisions/D2810.md |
| D2811 | XI | has_one_through 383/398 stale_target ported as FK change + re-read | decisions/D2811.md |
| D2812 | XI | belongs_to_associations_test 465/1541/1622/1631 ported | decisions/D2812.md |
| D2813 | XI | inverse_associations 519/527/706/971/983/993 and inheritance 60/64/161/180 ported; compute_type, AbstractModel/Base, Instantiable (310/317 compile-fail) | decisions/D2813.md |
| D2814 | XI | associations 136/146/751/759/767/774/781/788 and has_many 137/155/307/894/905/917/2662 ported; HopScope references, before_add_count, polymorphic inverse_loaded | decisions/D2814.md |
| D2811 | XI | has_one_through stale_target/through rows ported, Graph::through_parent | decisions/D2811.md |
| D3304 | XN | small deferred buckets: type_casting_nested_joins on STI models, 5 AES-GCM cipher rows, polymorphic exists ported; optimizer_hints (no pg_hint_plan) and MySQL-only rows kept with reasons | decisions/D3304.md |
| D3305 | XN | na(R14) re-judged: bind_parameter log rows and fixture_class_names ported (raw-SQL bind names added); the rest keep their Ruby-only reasons | decisions/D3305.md |
| D2145 | XB | na(R17) batch 4: 2 partial-insert rows + 2 rekey rows -> port (D278 stale); update_columns_changing_id probe removed | decisions/D2145.md |
| D2146 | XB | Db::unprepared_statement scope; 2 bind_parameter rows port | decisions/D2146.md |
| D2147 | XB | transaction events on a held Connection; reconnect-restart and failed-rollback rows port; 2 stay | decisions/D2147.md |
| D2938 | XJ | base_test connected_to/connecting_to/connected_to_many: 7 rows ported; the rest keep na(R07) with reasons | decisions/D2938.md |
| D3033 | XK | dbconsole traces (sqlite3 + postgresql, 6 tests each) recorded for XN | decisions/D3033.md |
| D2148 | XB | encryptable_record R17 rows reviewed: 2 port (lossy bytes, cast type), 5 keep with reasons | decisions/D2148.md |
| D3034 | XK | registration_test re-recorded with its isolated pre-7.2 test (ORACLE_NO_ISOLATION) for XN | decisions/D3034.md |
| D3035 | XK | Isolation tests: reload_models_test recorded (ORACLE_ISOLATION_CARRY); list of rows unlocked | decisions/D3035.md |
| D2149 | XB | na(R17) batch 5: 6 runtime-table_name rows -> compile-fail; other reviewed keeps listed | decisions/D2149.md |
| D2939 | XJ | database_selector: 4 rows ported; a read request prevents writes even on the writing role | decisions/D2939.md |
| D3034 | XK | registration_test re-recorded with its isolated pre-7.2 test (ORACLE_NO_ISOLATION) for XN | decisions/D3034.md |
| D3035 | XK | Isolation tests: reload_models_test recorded (ORACLE_ISOLATION_CARRY); list of rows unlocked | decisions/D3035.md |
| D3036 | XK | query_logs: ConnectionId in QueryContext (tag sees the executing connection), 2 ports + invalid-encoding compile-fail; query_logs complete | decisions/D3036.md |
| D3037 | XK | ConnectionId from the pooled slot (distinct while held, stable on reuse); reconnect takes a new slot | decisions/D3037.md |
| D3038 | XK | Arel recorder records assert_raises (`raises`) in arel traces (BoundSqlLiteral BindError) | decisions/D3038.md |
| D3039 | XK | Nested test runs record into the outer test; fixtures_test database_env_variable re-recorded (2 assertions) | decisions/D3039.md |
| D3040 | XK | pg array test_mutate_array ported (trace existed; was na(R17)) | decisions/D3040.md |
| D3041 | XK | Arel recorder records value assertions (`assertions`); table_test literal SQL + sql_literal_test kind_of | decisions/D3041.md |
| D3042 | XK | WhereClause assertion values recorded as SQL (`__where_clause`), 6 files, sqlite+pg | decisions/D3042.md |
| D3044 | XK | Arel traces record all value assertions; nodes as whole-node SQL (observed: node_sql), 772 tests, 59 files | decisions/D3044.md |
| D3045 | XK | Column definitions recorded as comparable parts + `equal`; sqlite3_adapter column equality rows re-recorded | decisions/D3045.md |
| D3046 | XK | Arel nodes as SQL, address-keyed hashes as __pairs; where_clause_test ast rows + hash equality re-recorded | decisions/D3046.md |
| D3047 | XK | Arel traces: subject node SQL on class assertions; bound_sql for Attribute.new(nil,nil) nodes | decisions/D3047.md |
| D3048 | XK | Arel traces: per-test `subjects` (tables, attributes, managers built by the test) compiled as node SQL | decisions/D3048.md |
| D3049 | XK | bind_parameter too_many_binds x2 ported; reselect_with_default_scope_select manifest back to port | decisions/D3049.md |
| D3050 | XK | adapter_prevent_writes x2, numeric NaN, aggregations x2: R17 -> compile-fail probes | decisions/D3050.md |
| D3051 | XK | MessageVerifiers public lookup + STI inheritance (SignedFamily); signed_id verifier rows ported | decisions/D3051.md |
| D3052 | XK | test_fixtures_test: nested Minitest classes recorded; transactional rows ported (Cx::tx rolled back vs cx.db kept) | decisions/D3052.md |
| D3053 | XK | token purposes keyed by base class; token_for finds-through-subclass ported | decisions/D3053.md |
| D3054 | XK | R10/R13 second pass: pg enum schemas x4, schema_cache marshal/encode_with, deprecation warn-mode x2 ported | decisions/D3054.md |
| D3056 | XK | arel select_manager/table/update_manager string-operand rows (12) as compile-fail probes | decisions/D3056.md |
| D3057 | XK | last 8 arel R12 rows: 5 ported on node SQL, 3 compile-fail probes | decisions/D3057.md |
| D2940 | XJ | Registry::disconnect_all; disconnect_all row ported; end of the global-connection pass with per-row reasons | decisions/D2940.md |
| D2941 | XJ | Role::Named, Registry::connect_named / with_default_roles / setup_shared_connection_pool; 7 role rows ported | decisions/D2941.md |
| D2150 | XB | delete_all_with_unpermitted_relation: distinct refused, CTE delete_all is an intentional superset; row stays | decisions/D2150.md |
| D2620 | XG | query_cache_test and postgresql/range_test "one global connection" rows re-checked: 16 + 1 probe + 9 ported (QueryCacheSetting, CacheGroup, zone-aware ranges); the rest keep reasons | decisions/D2620.md |
| D3612 | XL | adapters/sqlite3 set-aside rows: SQLite index reader follows Rails' regexp, virtual tables honour ignore, quoting/virtual table/collation dump rows ported; 14 kept na with reasons | decisions/D3612.md |
| D2623 | XG | oracle mapping Psych::SyntaxError -> Error::Decode; yaml_column load_doesnt_swallow_yaml_exceptions becomes a port |
| D2622 | XG | R11 second pass: 16 rows ported or probed (yaml, virtual-attribute dirty, query_cache threads, becomes), rest stay na with reasons |
| D2624 | XG | serialization sprint: yaml_serialization_test 7 port, 3 compile-fail; Coded<C> serde impls |
| D2625 | XG | R11 sprint: 17 run-time attribute/serialization rows become compile-fail probes |
| D2626 | XG | record wire formats (Rails YAML, MessagePack) and the two oracle mappings they need |
| D2627 | XG | check_coded_columns: serialize over a json/array column is refused (ColumnNotSerializableError), 3 rows |
| D2628 | XG | yaml_column refusals: ArgumentError may be Decode, Psych::DisallowedClass is Decode |
| D2632 | XG | oracle mapping AsynchronousQueryInsideTransactionError -> Error::AsynchronousQueryInsideTransaction |
| D2151 | XB | held Connection health bookkeeping (verified, last_activity, clean, interrupt); 4 adapter_test verification rows port (D2928 reversed) | decisions/D2151.md |
| D2152 | XB | `ActiveRecordError` also maps to `Error::Unsupported` in oracle/mappings.toml (own commit) | decisions/D2152.md |
| D2153 | XB | delete_all through a CTE raises (Rails wins); persistence/misc/transactions R05/R10/R11/R15/R16/R18 na rows re-checked: 4 ports, 4 compile-fail, rest kept with reasons | decisions/D2153.md |
| D2154 | XB | compile-fail audit batch 1: locking rows `*_when_preventing_writes` port (a locked read through `preventing_writes()` is `Error::ReadOnly`); family-by-family reasons for the rest; batch 2: 2 probe-less rows ported (range infinity, sqlite no-db URL is Configuration), 9 probes written | decisions/D2154.md |
| D2155 | XB | sprint batch 1: readonly joins/scoping, uniqueness inside scoping, insert_all missing-index errors port; touch readonly column compile-fail | decisions/D2155.md |
| D2156 | XB | sprint: reflection_test and inheritance_test: 12 na rows become compile-fail probes; Ruby-constant, autoload and abstract-class rows stay na with reasons | decisions/D2156.md |
| D2157 | XB | sprint: associations_test: 4 target-merging rows port; 13 rows in all: Graph::load_target keeps built and marked records through a load | decisions/D2157.md |
| D2158 | XB | sprint (compile-checked only): cache_key over a raw select, birds_with_add_load rows, touch_later without before_committed | decisions/D2158.md |
| D2159 | XB | arel/visitors/to_sql_test na rows classified (Ruby collector, Ruby text, generic visitor, untyped nodes); decision ids set | decisions/D2159.md |
| D2160 | XB | sprint: relation_test skip_preloading port, values-hash probe (rest already ported upstream) | decisions/D2160.md |
| D2161 | XB | sprint: to_sql retryable ×5, relations_test finders/references flips, test_fixtures doesnt_rely port; rest kept na | decisions/D2161.md |
| D2163 | XB | closed-list equivalence reasons `compound-member-wrap` and `xor-spelling` (SQLite forces both), raw compound squash | decisions/D2163.md |
| D3306 | XN | multidb-typed: 9 multi_db/sharding_db rows ported on Registry/Scope, connected_to() without arguments is a compile-fail probe | decisions/D3306.md |
| D3307 | XN | fixtures leftovers: most already ported; logger_level_invariant ported; pool rows stay na(R14); database_env row waits on a trace | decisions/D3307.md |
| D3308 | XN | oracle mappings: NameError = Error::Configuration; sqlite collation stays na (NoMethodError) | decisions/D3308.md |
| D3309 | XN | relations_test / where_clause_test sprint rows: ported, compile-fail probes, na reasons | decisions/D3309.md |
| D3310 | XN | habtm / has_one sprint rows | decisions/D3310.md |
| D3311 | XN | has_one set_tracked, touch rows, new_with_values; build_and_create na (no ambient scope) | decisions/D3311.md |
| D3312 | XN | has_many_through sprint rows: build_through, through_targets, Shared | decisions/D3312.md |
| D3313 | XN | REMAINING XN rows: opaque rows check a held observable, pg xml/timestamp/bytea ports | decisions/D3313.md |
| D2942 | XJ | ShardKey::int + Registry default_shard; integer-keys row and uses_writing_connection_for_fixtures ported | decisions/D2942.md |
| D2151 | XB | held Connection health bookkeeping (verified, last_activity, clean, interrupt); 4 adapter_test verification rows port (D2928 reversed) | decisions/D2151.md |
| D2943 | XJ | connection_handling (11), adapter_leasing (3), unconnected (3) ported on the task-scoped lease; with_connection_preventing_permanent, PermanentCheckout | decisions/D2943.md |
| D2944 | XJ | Model-level `database = ..`, Registry::route_model, Error::connection_pool; multiple_db_test 5 ported, 1 compile-fail | decisions/D2944.md |
| D2945 | XJ | StatementEvent::connection_pool; instrumentation 2 and migration_test 2 connection rows ported | decisions/D2945.md |
| D2946 | XJ | Db::routed_by: polymorphic preload reads each target from its model's database; associations_test multi-db preload ported | decisions/D2946.md |
| D2947 | XJ | PostgreSQL driver-stub rows (reconnection_error, bad_connection, check_version x2) ported on real failed connections | decisions/D2947.md |
| D2948 | XJ | ShardSelector + Scope::shard_swapping_prohibited; shard_selector_test 5 rows ported | decisions/D2948.md |
| D2949 | XJ | connection-handler rows: multi_pool_config, sharding tasks, leasing, pooled remove, standalone async fallback; two compile-fail | decisions/D2949.md |
| D2950 | XJ | Db::with_executor (Executor.wrap with pool hooks); connection_management_test 8 ported | decisions/D2950.md |
| D2951 | XJ | base_test class-level connects_to/connected_to rows and handler overrides are compile-fail | decisions/D2951.md |
| D3306 | XN | multidb-typed: 9 multi_db/sharding_db rows ported on Registry/Scope, connected_to() without arguments is a compile-fail probe | decisions/D3306.md |
| D3612 | XL | adapters/sqlite3 set-aside rows: SQLite index reader follows Rails' regexp, virtual tables honour ignore, quoting/virtual table/collation dump rows ported; 14 kept na with reasons | decisions/D3612.md |
| D2313 | XD | Preload scheduling: `distinct` on the last hop of a through stays hop-by-hop; hop-mode includes expect their stages so sibling branches merge (ping_pong 4/12 -> 8 statements); scope-with-preload and scope inversing follow | decisions/D2313.md |
| D1970 | coord | Sprint mode: units port every remaining row in batches and push even if some new ports fail (listed in coord/sprint/<unit>.txt); verify.sh ORM_KEEP_GOING=1 runs all tiers past a test failure; fix phase after | decisions/D1970.md |
| D2314 | XD | Sprint: has_many/belongs_to rows that were na (R17/R09) ported on the typed API: snapshot reload/reset, build shapes | decisions/D2314.md |
| D3693 | XK | Arel assertion occurrence is counted per line (recorder + 33 Arel traces corrected) | decisions/D3693.md |
| D3750 | coord | KPI scoring credits compile-fail probes of every area prefix, not only six (145 rows were never counted) | decisions/D3750.md |
| D3760 | XD | 14 zero-check XD rows: 9 Fiber-class module variants na(R19) (Rails always skips them), 5 rows scoped to the dialect that records them or given a counted check_held | decisions/D3760.md |
| D3694 | XK | Recorder: type objects, Structs and value objects are recorded by class and state instead of __opaque (type_test, type_map_test, adapter_specific_registry_test re-recorded) | decisions/D3694.md |
| D3695 | XK | Single-dialect rows carry dialects (PG exec_insert x4, cache_version x2); PG exec_insert/collision rows re-recorded on a fresh database | decisions/D3695.md |
| D3770 | XK | optimizer_hints_test (5) and virtual_column PG 18 rows (2) recorded on PostgreSQL 18 + pg_hint_plan and spliced alone; `replace_tests.rb --add` | decisions/D3770.md |
| D3771 | XK | 7 PG rows ported on a PostgreSQL 18 server (`ORM_PG18_URL`, `Cx::pg18`, `Mig::pg18`, skip when unset); `Select::explain`; hinted count normalises | decisions/D3771.md |
| D3792 | XP | scripts/orm/mutants.sh (cargo-mutants shard over render/ and write.rs -> mutants.json) and eval.sh (fresh-agent attempts -> eval.json), written, not run | decisions/D3792.md |
| D3790 | XI | macro expansion size cut: `#[model]` marks its generated functions `#[inline]` (no codegen roots), 30-model build 16.75 s → 11.57 s; macro lints 0 | decisions/D3790.md |
| D3798 | XI | batch 2: `__bind_at` one-column reads, `Joined` helpers declare `Send` once, compile-time find/insert/update SQL checked against the renderer, macro crate split | decisions/D3798.md |
| D3796 | XB | batch 2: insert_all/upsert_all are one multi-row statement per batch and PostgreSQL already uses COPY above 5,000 rows (D145); no change | decisions/D3796.md |
| D3781 | XJ | loco-orm-bench `--allocs` counts raw sqlx too (ratios); serde_json >=1.0.157 / non-yanked serde; chrono, chrono-tz, unsafe-libyaml stay (no drop-in, reasons) | decisions/D3781.md |
| D3780 | XF | driver prepares and keeps bound INSERT/UPDATE/DELETE (Rails registry unchanged); one-lock checkout of an idle slot; driver lints | decisions/D3780.md |
| D3793 | XJ | `scripts/orm/cargo.sh` uses sccache as RUSTC_WRAPPER when installed (opt-out ORM_NO_SCCACHE=1) | decisions/D3792.md |
| D3797 | XJ | bench batch 2: concurrent 8/32/128 + bulk-1000 vs sqlx (`--extra`), PG `--allocs` reseeds per contender, duplicate crate versions all upstream/loco-orm-owned | decisions/D3791.md |
| D3795 | XC | PostgreSQL `IN` lists of >= 100 same-typed binds render as one `= ANY($1)` array bind (one statement text per shape); text of shorter lists unchanged | decisions/D3795.md |
| D3791 | XF | typed pool slots (no Box<dyn Any> per checkout); SQLite inline_limit without temporaries; SQLite defaults confirmed as Rails 8 | decisions/D3791.md |
| D3796 | XC | D3795 reverted: PG IN lists keep one bind per value (ANY($1) generic plan scans linearly: b5 5.7 ms -> 77-240 ms); D262 literals at the bind limit stand | decisions/D3796.md |
| D3799 | COORD | bootstrap installs the corpus Gemfile's locked gems (`bundle install`) and cargo-mutants; verify 148 lost kpi12_apps 108/108 and V5 mutants to their absence | decisions/D3799.md |
| D3800 | COORD | verify.sh pg_unit_parallel exports `.cargo/config.toml`'s RUST_MIN_STACK: binaries run outside cargo, and grp_aw_correlate + grp_in_m (438 tests) overflowed the stack on PG in verify 148 | decisions/D3800.md |
| D3801 | COORD | mutants.sh gives each mutant copy its own target dir: bootstrap's config.toml target-dir made parallel mutants share one build tree (verify 150: 0 caught of 52) | decisions/D3801.md |
| D3802 | COORD | banned.sh allows `thread_local!` in write/shapes.rs only: the P5 partial-write text memo is checked against the renderer per shape and changes no behaviour; per thread so hits take no lock | decisions/D3802.md |
| D3803 | COORD | mutants.sh runs lib plus 10 integration binaries, builds incrementally with debug off, 1 job, shard 0/50: lib-only caught 3/15 viable (verify 151); the trial caught 12/13 at ~1.5 min per mutant | decisions/D3803.md |
| D3804 | Owner (15 Dec) | SQLite reads step statements directly via loco-orm-sqlite-ffi on loco-orm's own connection; writes, transactions, migrations, pooling and Postgres stay on sqlx. Supersedes D145 for SQLite reads only | decisions/D3804.md |
| D3805 | COORD | banned.sh allows `thread_local!` in render/mod.rs (read-label cache) and write/probe.rs (P9 default-callback cache): both are per-thread copies of shared, deterministic results, not ambient state | decisions/D3805.md |
| D3806 | Owner (15 Dec) | Postgres stays on sqlx: its client overhead is the accepted floor; no custom Postgres driver | decisions/D3806.md |
| D3807 | Owner (15 Dec) | The results page is not made public for now; it stays a private draft for the owner | decisions/D3807.md |
| D3808 | Owner (15 Dec) | APPS may install the Ruby `pg` gem so the Rails app runs on Postgres in the three-way comparison | decisions/D3808.md |
| D3809 | Coordinator (16 Dec) | layers.py classifies the col and set_at modules | decisions/D3809.md |
| D3810 | Coordinator (16 Dec) | A full verify.sh run ends with the bench and kpi.py | decisions/D3810.md |
| D3811 | Coordinator (16 Dec) | loco-orm tests are 12 suites plus ui; verify/mutants run one module per process | decisions/D3811.md |
| D3812 | Coordinator (16 Dec) | verify.sh unit list: no trailing blank, so xargs runs every loco-orm unit | decisions/D3812.md |
| D3813 | Coordinator (16 Dec) | kpi.py scores adapter-only rows on their own dialect; compile-fail rows without trybuild output are unscored | decisions/D3813.md |
| D3814 | Coordinator (16 Dec) | kpi.py: a row Rails itself skips on a dialect (oracle rails_skipped) is not scored there | decisions/D3814.md |
| D3816 | Owner (17 Dec) | F4: 10x where the engine allows, within 25% of raw sqlx elsewhere; engine-bound cells recorded with a profile | decisions/D3816.md |
| D3815 | Coordinator (17 Dec) | mutants.sh runs cargo-mutants on the pinned +1.98 toolchain | decisions/D3815.md |
| D3819 | Coordinator (17 Dec) | Run 159 gate waived: 3 pg flakes, non-regressions, green alone; ends when the suite_h schema-per-test fix and the serial pg group land | decisions/D3819.md |
| D3818 | Coordinator (17 Dec) | verify V4 runs the timing-sensitive Postgres tests in a serial group after the parallel jobs | decisions/D3818.md |
| D3820 | Coordinator (17 Dec) | verify.sh V5 runs loco-rs Postgres tests on the local server (LOCO_TEST_POSTGRES_URL); loco_rs_tally.py reports the fixed list loco_rs_no_docker.txt (48 Redis tests, the cap) as "not run: no Docker" when there is no Docker daemon; kpi.py records the count | decisions/D3820.md |
| D390 | Coordinator | `scripts/orm/precheck.sh`: a fast pre-check every unit runs before its full verify (index row for the § D390 entry below, added 17 Dec so the ratchet finds it) | decisions/D390.md |
| D3821 | Coordinator (17 Dec) | Ratchet re-baselined at verify run 160 after a passing check; no metric lower; per-metric diff in the note | decisions/D3821.md |
| D3822 | CORE (17 Dec) | Terminals resolve the executor in this order: explicit `.on(&db)` / `.on(&tx)` → task-local `db.scope(fut)` (a tx inside `transaction(..)` scopes itself) → process default set by the first `Db::connect` (held weakly; `db.set_default()` overrides) → `Error::Configuration` naming the three ways to supply one. Option A (`Current`, explicit argument kept) first; option B (drop the argument) planned in the note | decisions/D3822.md |
| D3823 | Coordinator (17 Dec) | kpi.py counts the guide's Rust code blocks by kind (run / no_run with reason / no_run without reason / ignored) in KPI 7; target 0 ignored and 0 no_run without reason | decisions/D3823.md |
| D3825 | Coordinator (17 Dec) | Maturity workstream stalled before M1 (not M3): round is not applicable in verify evidence; gate fix lands with round.sh when the workstream starts; KPI 12/16 open | decisions/D3825.md |
| D3826 | VERIFY (18 Dec) | Maturity workstream started: `maturity.phase` (M1) and taxonomy_version 1.0.0-draft in STATE.json; verify.sh gate reads phase; new round.sh writes rounds/<N>/ and records missing instruments as fail; kpi.py reads rounds/<N>/ and labels KPI 17; round 0 calibration: corpus 0.44/s sqlite, 0.32/s pg, 172/181 agree | decisions/D3826.md |
| D3827 | VERIFY (18 Dec) | Trace feed: round.sh step 6 joins the tagged loco-orm tests of the verify run at HEAD with tags.toml (report.py) into rounds/<N>/traces/; step 7 coverage.py reads only that dir. report.py reads grouped suite logs and writes full ids; 57 tags split off excluded F×C cells. On verify 163 logs: 1-way 301/303, 2-way 2841/7650, 3-way 356/4140 | decisions/D3827.md |
| D3829 | CORE (18 Dec) | pg JSON path reads cast the document to jsonb (`CAST(x AS jsonb)`), so a `json` column works (was 42883); a Loco extension, AR has no path DSL. `@>` stays uncast as in Rails: a cast failed Arel conformance, and json vs jsonb is not known at render time. Per-type functions rejected. jsonb normalizes object text (key order, duplicates, `1e2`→`100`); accepted because the DSL reads scalars only, and recorded in a test | decisions/D3829.md |
| D3828 | VERIFY (18 Dec) | verify.sh round hook: reads state/STATE.json (was STATE.json, silently empty) and fails when it is missing or unreadable; passes round.sh N = maturity.round + 1 and --verify-run for the run in progress | decisions/D3828.md |
| D3830 | VERIFY (18 Dec) | round.sh step 1 runs data_seeds_per_app: derived seeds in seeds.json, a seed check per app, seeded diffs for seed-sensitive apps only, sensitive count in summary.json; steps 2-4 run instruments/<name>/run per INSTRUMENTS.md | decisions/D3830.md |
| D3831 | VERIFY (18 Dec) | round.sh step 7 runs maturity/tools/corpus_traces.py first: per-step corpus traces (step-1 logs joined with SPEC `Cov:` ids) in rounds/<N>/traces/corpus-<dialect>.jsonl; its failure fails step 7 | decisions/D3831.md |
| D3824 | CORE (18 Dec) | banned.sh exempts exactly two declarations in `src/exec.rs`, implementing D3822: `tokio::task_local! { static SCOPED: Arc<dyn DynExec>; }` (`Db::scope`) and `static DEFAULT: RwLock<Option<WeakDb>> = RwLock::new(None);` (the weak process default, holds no pool). Exact-line match, no broader regex; the self-test shows the same lines still fail in any other file. task_local! count 4 → 5. PLAN §6 KPI 6 and KPIS row 6 record the exception | decisions/D3824.md |
| D3832 | CORE (18 Dec) | A dropped `Migrator` run stops its statement before the lock connection is released: pid / interrupt token read at session open; on drop SQLite `sqlite3_interrupt` (safe fn in loco-orm-sqlite-ffi) and PostgreSQL `pg_cancel_backend` from a non-pool connection bounded by the client timeout, one try, connection discarded either way. Rerun gets the lock in <1 s on both dialects | decisions/D3832.md |
| D3833 | CORE (18 Dec) | SQLite `starts_with` / `ends_with` compare bytes: `substr(CAST(col AS BLOB), ..)` against the pattern bound as `Bind::Bytes`, since SQLite `length`/`substr` of TEXT stop at a NUL. Matches the oracle ([59] for "a\0b"); Rails raises or over-matches here. PostgreSQL unchanged. Test `r3_features::sqlite_affix_with_nul`. | [D3833](decisions/D3833.md) |
| D3835 | CORE (18 Dec) | `Current` holds the process default as a `Db` (no `Arc` per resolve), and async calls through `Current`/`Erased` reach a bare `Db` unboxed through hidden `Executor::__as_db`; wrappers keep the boxed dyn path. `Db::scope` is an inlined fn returning `TaskLocalFuture`. The rare branches of `Keyed::find` (uncached) and `Db::__fetch_first` (default isolation) are boxed, so the find future goes from 6856 to 3040 bytes. Default-path allocs per find 9 → 8 (same as `&db`). Scope overhead on an SQLite point read +297 → +84–95 ns; `scope(Current)` +342 → +116–129 ns (70 ns not met: per-scope `Arc` plus one driver-future move). Adds public `Current::db() -> Option<Db>`: the resolved database, the pool behind a transaction scope, for `loco_rs::spawn` | [D3835](decisions/D3835.md) |
| D3836 | Coordinator (18 Dec) | verify.sh V5 sets LOCO_TEST_REDIS_SERVER=1 for the loco-rs suites (Redis tests run on a local redis-server, no Docker) and fails without redis-server; loco_rs_tally.py counts every failure; loco_rs_no_docker.txt deleted; kpi.py reports ignored in place of not run | decisions/D3836.md |
| D3837 | CORE (18 Dec) | `Db::connect` builds the handle's `Db::scope` slot (`Arc<dyn DynExec>`) once, in a private field; `scope` clones that `Arc` instead of allocating, and derived handles (isolation, query context, routing, guards, default upgrade) leave it `None` and allocate per scope as before. Scoped finds go from 9 to 8 allocations; `scope(explicit)` +84–95 → +73 ns median | [D3837](decisions/D3837.md) |
| D3838 | CORE (18 Dec) | Adds public `Db::scope_with(\|\| fut)`: the scoped future is built inside the scope, not moved into it, so the two ~328 Ir copies of the multi-KB handler future per scope are gone (scoped − explicit +1,302 → +334 Ir on an SQLite point read; memcpy Ir equal to explicit). `scope(fut)` stays `SCOPED.scope(slot, fut)`; both run inside tokio's `TaskLocalFuture`, so cancelled futures drop inside the scope. loco-rs request scope, `db_scope` (tasks, inline workers), `JobScope::run` and `loco_rs::spawn` use it. D3837's pin-projected `Scoped` and `pin-project-lite` are removed | [D3838](decisions/D3838.md) |
| D3839 | Coordinator (18 Dec) | Verify covers the loco-new starters: verify.sh V5 runs every case of loco-new `wizard::new::test_starter_combinations` (generate, build and test each starter app), with `DATABASE_URL` unset; V5 fails if any case fails or none passes | [D3839](decisions/D3839.md) |
| D3840 | Coordinator (19 Dec) | Six expressible `na` query-method rows become `port` (ext e26b ports); `count_selected_arel_attributes` stays na(R15) | [D3840](decisions/D3840.md) |
| D3841 | Coordinator (19 Dec) | banned.sh task-local whitelist names `static SCOPED: TaskScope;` (the type changed; still exactly one allowed task-local) | [D3841](decisions/D3841.md) |
| D3842 | Owner (19 Dec) | verify.sh writes the checked commit to `$D/HEAD` | [D3842](decisions/D3842.md) |
| D3843 | Owner (19 Dec) | mutants.sh default `MUTANTS_TESTS` adds suite_k | [D3843](decisions/D3843.md) |
| D3844 | Coordinator (22 Dec) | banned.sh exempts the `thread_local!` in `src/exec/erased.rs` (call site, set and restored around each poll) and `src/console.rs` (runtime of the script's own thread); layers.py ranks `console` 6 | [D3844](decisions/D3844.md) |
| D3845 | Coordinator (23 Dec) | every in-scope Rails file recorded again on both databases, the second pass 565 days ahead, so values that depend on the date are marked and dates a test names stay compared; 17 files hold another answer, all from how the old recording was made (missing database link, machine paths, worker database names, id sequences not rewound, nested tests) | [D3845](decisions/D3845.md) |
| D3850 | Owner (23 Dec) | manifest.py, ormlib.py, kpi.py and port_backlog.py also cover the ActiveModel suite: `manifest/am/`, ids `am__…`, area `activemodel`, all rows `untriaged` | [D3850](decisions/D3850.md) |
| D3851 | ActiveModel base (23 Dec) | manifest.py lint fails when a `*_test.rb` file of a covered suite is neither in the manifest nor in `manifest/files-without-tests.toml` | [D3851](decisions/D3851.md) |
| D3852 | ActiveModel base (23 Dec) | the 58 ActiveModel files are recorded in `oracle/traces/am/` by `oracle/record_am.sh`; TRACES.sha256 gains 58 lines, no other trace changes | [D3852](decisions/D3852.md) |
| D3854 | ActiveModel base (23 Dec) | oracle_lint.py also rejects a literal expected value in `check_errors` | [D3854](decisions/D3854.md) |
| D3855 | ActiveModel base (23 Dec) | one file per porting group for error mappings (`oracle/mappings.d/`), gaps (`state/gaps/`) and decisions (`state/DECISIONS.d/`); ratchet.py protects mappings.d as it does mappings.toml, ormlib.py reads both decision places | [D3855](decisions/D3855.md) |
| D3856 | merge (23 Dec) | scope.py finds ormlib under `python3 -I`, as verify.sh runs it | [D3856](decisions/D3856.md) |
| D3853 | ActiveModel base (23 Dec) | scope.py writes `loco-orm-conformance/SCOPE.md` from the manifest; verify.sh fails when the file is not current | [D3853](decisions/D3853.md) |
| D4550 | association writers (26 Dec) | `clear`, `delete_all`, `replace`, `set_ids` and `dependent` take out the rows the association reads and no others; amends D146.2 and D146.8 | [D4550](decisions/D4550.md) |
| D4551 | inspect (26 Dec) | a model's own `Inspect` also writes its `Debug` and the texts of new, changed and partly read records | [D4551](decisions/D4551.md) |
| D4552 | array columns (26 Dec) | an array column keeps its element's length and precision, in migrations and in the dump | [D4552](decisions/D4552.md) |
| D4553 | fixtures (26 Dec) | every fixture load and clear is one transaction, or a savepoint of the open one | [D4553](decisions/D4553.md) |
| D4830 | ranges (26 Dec) | an infinite end is no bound, with Rails' SQL; a range that can hold nothing stays `1=0` | [D4830](decisions/D4830.md) |
| D4831 | PostgreSQL ranges (26 Dec) | a blank string is an error to parse, and `None` for a nullable column | [D4831](decisions/D4831.md) |
| D4832 | callbacks (26 Dec) | a write returns what its callbacks wrote to the row; association creates of a model with callbacks are one transaction | [D4832](decisions/D4832.md) |
| D4833 | filters (26 Dec) | every model's `Debug` follows the filters; errors, events and keys show no secret; amends D254 | [D4833](decisions/D4833.md) |
| D4834 | delete of a through (26 Dec) | `delete` runs the remove callbacks for the record given; `delete_all` differs from Rails in nothing | [D4834](decisions/D4834.md) |
| D4835 | partial inserts (26 Dec) | not built: the stored row would be the same | [D4835](decisions/D4835.md) |
| D4836 | wire formats (26 Dec) | MessagePack keeps loaded relations, YAML keeps changes and new records | [D4836](decisions/D4836.md) |
| D4837 | built records (26 Dec) | `owner` of a built row and in its validations | [D4837](decisions/D4837.md) |
| D4838 | migrations (26 Dec) | equal names are refused; `remove_constraint`; a sequence by name | [D4838](decisions/D4838.md) |
| D4839 | untyped NULL (26 Dec) | written as text in raw conditions and fixture sets | [D4839](decisions/D4839.md) |
| D4250 | dirty tracking (26 Dec) | in-place edits (4 rows of dirty_test, was na(R09) by D3607) and the row read with a column list (was compile-fail) are ports, over `Tracked` and `select_partial` | [D4250](decisions/D4250.md) |
| D4251 | conformance rows (26 Dec) | corrects rows of D163, D262, D392, D395, D3611 and D3631: six exempt rows are ports, three ports check the real behaviour, two gaps are open again | [D4251](decisions/D4251.md) |
| D4840 | `pluck` and `includes` (26 Dec) | `pluck` and `pick` join the includes as Rails does; `select` and `preload` do not | [D4840](decisions/D4840.md) |
| D4841 | STI base class (26 Dec) | `sti(.., base = Self)`; a signed id names the base class | [D4841](decisions/D4841.md) |
| D4842 | stored ciphertext (26 Dec) | `ciphertext_for` of an unchanged value is the stored text; `IgnoreCase::read` of a clear column | [D4842](decisions/D4842.md) |
| D4843 | conformance rows (26 Dec) | four rows are `compile-fail` again, one is `na(R17)` | [D4843](decisions/D4843.md) |
| D4844 | building from an unsaved owner (26 Dec) | `built-record-inverse` stays a gap: an unsaved record has no association to build from; `Graph` holds both | [D4844](decisions/D4844.md) |
| D4845 | ambient state the ORM keeps (26 Dec) | six task-local or thread-local declarations are allowed by file; none holds a connection | [D4845](decisions/D4845.md) |
| D4846 | the scope of the running task (27 Dec) | a thread-local slot swapped for each poll, in place of tokio's task-local | [D4846](decisions/D4846.md) |
| D4847 | PostgreSQL value types in JSON, and what fits a column (27 Dec) | text forms, an interval as ISO 8601 and not Rails' whole seconds; `check_schema` accepts what is written and read back | [D4847](decisions/D4847.md) |
| D4848 | the scope of a statement (27 Dec) | made at the first poll, so where a statement is awaited decides, not where it is built | [D4848](decisions/D4848.md) |
