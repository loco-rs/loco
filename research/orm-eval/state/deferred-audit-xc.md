# Deferred audit XC, part 2: PostgreSQL families and prevent-writes (D1834)

Row counts are the manifest's `deferred(<feature>)` counts at eb4004d0 (they match the brief). `deferred-audit.md`
(D1416) is stale: every PARTIAL/UNBUILT row it lists for these features has been built since (CW D1507, EA D1956-D1961,
ST D1418-D1425, SA D953-D955, AH D1990, HP, QR, BK). Method: for each feature, the loco-orm tests that name the Rails row
were read against the Rails test (`/home/user/orm-ext/rails-8.1.4.1/activerecord/test/cases`), then the PostgreSQL tests were run
(`ORM_PG_URL=postgres://orm:orm@localhost/orm_test`). "Sampled" = read side by side; where a feature has 5 rows or fewer all were read.
No manifest status changed. Environment: this container's PostgreSQL cannot load `hstore.so` and `plpgsql.so`
(undefined symbol), so `ea_pg_hstore` and the `rename_table` DO block fail here; both are independent of this unit.

| feature | rows | API | tests | sampled rows | verdict | built |
|---|---|---|---|---|---|---|
| prevent-writes | 41 | `Db::preventing_writes()`, `allowing_writes()`, `is_preventing_writes`, `is_read_statement`, `ConnectOptions::read_only`, `Scope::role_preventing` | `bk_prevent_writes`, `ea_prevent_writes_rows`, `st_prevent_writes`, `sr_prevent_writes_nested`, `st_roles`, `cw_pg_partials` | 12: insert/update/delete, select, CTE, `/* */` and `--` prefixes (read and write), EXPLAIN, empty txn, predicate, SHOW/SET, leading-chars, cursors, sqlite `read_only` x4, replace, nested role granularity | covered; encoding-error x2 are impossible-by-type (D1507) | `xc_prevent_writes`: FETCH returns rows under the guard (cursor row already in `cw_pg_partials`) |
| pg-range | 47 | `PgRange<T>`, `PgMultirange`, `Infinitable` | `d963_range`, `d1613_range_rows`, `d1615_custom_range`, `ea_pg_range*` | 9: data_type_of_range_types, custom_range_values, the 5 timezone rows, exclusive begin w/o succ, type_cast_for_schema (dump round trip), escape/unescape | covered | nothing |
| pg-schema-qualified | 21 | `#[model(table = "s.t")]`, `Schema::{table,index_name_exists}`, `ConnectOptions::schema_search_path`, `remove_index` | `ea_pg_schema_qualified`, `st_pg_schema_rows`, `m2_features`, `ah_pg_schema` | all 21 | **gap**: 11 rows had no behaviour test (prefixed/capitalised/search-path reflection, no/nil search path, qualified where/pluck, four qualified classes, uppercase and qualified index removal); `remove_index` with a qualified index name was an SQL error | `xc_pg_schema_qualified`; `remove_index` accepts `s.idx` (Rails `schema_statements.rb:570`) |
| pg-infinity | 12 | `Infinitable<T>`, `FromStr` | `hp_pg_infinity`, `ea_pg_infinity_rows`, `d965_infinity` | all 12 (float string cast, update_all float/datetime, between on both, BC dates, tz-aware) | covered | nothing |
| pg-schema-ddl | 11 | `create_schema{,_force,_if_not_exists,_with}`, `drop_schema{,_if_exists}`, `rename_schema` | `ah_pg_schema`, `ea_pg_schema_ddl_errors` | all 11 (live DDL, force, both-options error, missing/existing targets) | covered | nothing |
| pg-foreign-table | 10 | `Schema::{foreign_tables,foreign_table_exists}` | `pg_foreign_table`, `bk_foreign_tables` | all 10 | covered | nothing |
| pg-network | 9 | `Inet`, `Cidr`, `MacAddr` | `hp_pg_network`, `ea_pg_network_rows`, `in_pg_network_serial` | all 9 incl. changed-with-nil, prefix dirty, mac case, dump | covered | nothing |
| pg-extensions | 9 | `enable_extension`, `disable_extension`, `Schema::extensions` | `pg_extensions_cm`, `bk_extensions`, `pg_extensions` | 9 (named after the Rails rows; cascade, dependent objects, schema) | covered | nothing |
| pg-money | 7 | `Money`, `Money::cast` | `hp_pg_money`, `ea_pg_money_rows`, `d966_money` | column scale 2, default, sum/pluck with cast, update_all numeric | covered | nothing |
| pg-bit-string | 6 | `BitString`, `t.bit*` | `hp_pg_bit_string`, `sr_pg_bits`, `st_pg_bit_prepare` | all 6 incl. quote_bit_string (typed refusal) and the dump | covered | nothing |
| pg-citext | 6 | `Citext`, `t.citext` | `hp_pg_citext`, `d968_citext` | all 6 (no LOWER() in the comparison) | covered; dump now round-trips | in `xc_pg_dump_types` |
| pg-enum-ddl | 6 | `create_enum`, `drop_enum`, `rename_enum_value` | `pg_enum_ddl`, `d962_enum_schema` | all 6 (schema-scoped, explicit schema, reversible) | covered | nothing |
| pg-interval | 6 | `PgInterval`, `IntervalText` | `qr_pg_interval`, `d1605_interval_ops` | 5 (column `interval(3)`, type, invalid string, numeric, average) | covered | nothing |
| pg-serial | 6 | `DbColumn::serial`, `t.serial`/`t.bigserial` (new) | `be_pg_serial`, `d967_serial`, `in_pg_network_serial` | all 6 (serial vs foreign sequence, collided, 63-byte names) | reflection covered; **gap**: dump lost the serial type and a foreign `nextval` default (Rails `serial_test` dump rows) | `t.serial/bigserial/smallserial`, dump fix, `xc_pg_dump_types` |
| pg-session-variables | 5 | `ConnectOptions::session_variable`, `SessionValue` | `bk_pg_session` | all 5 (true/false/nil/default/timezone, hostile name) | covered | nothing |
| pg-composite | 4 | `Composite<T>`, `create_type` | `qr_pg_composite` | all 4 | covered; `test_column` read `information_schema`, not ORM reflection | `xc_pg_reflected_types` |
| pg-deferred-constraints | 4 | `constraints::set_constraints`, `ConstraintMode` | `qr_pg_connection`, `be_pg_constraints`, `bk_pg_session` | all 4 | **weak**: the block was `?`-chained, so a no-op `DEFERRED` (insert failing at once) also passed; Rails asserts the insert succeeds and `IMMEDIATE` raises | `xc_pg_deferred_constraints` (each step pinned, plus repair before COMMIT) |
| pg-ltree | 3 | `Ltree`, `descendant_of`/`ancestor_of`, `t.ltree` (new) | `st_ltree`, `ea_pg_partial_rows`, `cw_pg_partials` | all 3 | covered; dump wrote a raw `ALTER TABLE` | `t.ltree`, dump, `xc_pg_dump_types` |
| pg-oid | 2 | `Oid` | `pg_oid` | both | covered | reflected `oid` in `xc_pg_reflected_types` |
| pg-domain | 2 | `create_domain` | `d1152_pg_domain` | both | **gap**: `test_column` (type :decimal, sql_type = domain name) was read from `information_schema`; ORM reflection reported `Other` | reflection reads the domain's base type (`pg_columns` SQL + `reflect.rs`), `xc_pg_reflected_types` |
| pg-tsvector | 2 | `Tsvector` | `d1151_tsvector`, `cw_pg_partials` | both | covered | nothing |
| pg-constraint-ddl | 2 | `add_check_not_valid`, `validate_check`, `add_foreign_key_to(..).validate(false)` | `pg_invertible` | both | covered | nothing |
| pg-sequence-ops | 2 | `reset_pk_sequence`, `set_pk_sequence`, `pk_and_sequence_for` | `pg_sequences` | both | covered | nothing |
| pg-expression-index | 1 | `add_index(..).expression(..)` | `pg_invertible` | the row | covered | nothing |

## Reported, not changed
- `Error::ReadOnly` carries no SQL; Rails' message is "Write query attempted while in readonly mode: INSERT ..." (`base_prevent_writes_test.rb:78`). A shared error type: needs a ruling.
- `t.id()` is an identity column, so a dumped `bigserial` key reloads as identity (the dump keeps `t.id()`).
- Failing at this base and unrelated: three `loco-orm --lib` snapshot tests (NaN DDL literal, seeded select digests), `mg_features::remove_missing_column..` (SQLite message), `ea_pg_hstore` and `m2_features::schema_qualified_migration_operations_on_postgres` (this container's broken `hstore.so` / `plpgsql.so`).
