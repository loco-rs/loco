# sea-query 1.0.2 panic audit (G2 exit, SPEC §13)

Every non-test `panic!`, `unimplemented!`, `unreachable!`, `todo!`, `assert!` and
`assert_ne!` in `sea-query-1.0.2/src` (94 sites), and why `render/` cannot reach it.
`render/` (including `render/legacy/`, where the sea-query renderer lives during the D142 port) is the only module that names `sea_query` (`scripts/orm/layers.py`). Bare `mod.rs`/`ddl.rs` below mean `render/legacy/mod.rs`/`render/legacy/ddl.rs`.

Classes:

- **U1–U7 — unreachable**: the panicking path needs an input render never builds.
  The APIs that lead there are listed in the guard test
  `render::tests::renderer_avoids_panicking_builder_apis`, which fails if
  `render/legacy/mod.rs` or `render/legacy/ddl.rs` ever names them (ddl.rs has its own list, plus
  checks that the only sea-query index is the PK, every sea-query `ColumnType` is `custom`, and every `ALTER TABLE` carries
  exactly one option).
  - U1 compile-time constant · U2 `Value` getters · U3 disabled feature (MySQL, `audit`)
  - U4 DDL builders, re-audited for W4's `render/legacy/ddl.rs`: ddl.rs hands sea-query only
    `CREATE TABLE` (unaliased `Alias` names, `ColumnType::custom` + `extra`, PK index of
    plain columns, inline FKs, named checks), `DROP TABLE`, `RENAME TABLE`, and `ALTER TABLE`
    with exactly one `add_column`/`drop_column`/`rename_column`. Everything else (indexes,
    later FKs/checks, column changes, enums, views) is text written by ddl.rs itself
  - U5 Postgres enum arrays · U6 `ANY`/`SOME`/`ALL` · U7 builder API render never calls
- **G1 — guarded by a check with a test.**

Capability checks that are not panics but silent mis-renders, also guarded:

| sea-query behaviour | Guard | Test |
|---|---|---|
| SQLite builder drops `FOR UPDATE`/`FOR SHARE` silently | `lock_clause` returns `Error::Unsupported` on SQLite | `render::tests::row_locks_are_a_capability_check`, `tests/w1_query.rs` |
| a lock on a compound (`UNION …`) select is invalid SQL | `compound_statement` returns `Unsupported` | `render::tests::row_locks_are_a_capability_check` |
| a lock on a derived / `DISTINCT` / grouped select is rejected by PG | `lock_clause` returns `Unsupported` | same |
| `reverse_order` with nothing to reverse | `SelectAst::pending` → `Unsupported` | `query::compose` unit test, `tests/w1_query.rs` |
| DDL: a foreign key's name is written between quotes without doubling an embedded `"` (both builders) | `create_table` returns `Unsupported` for a FK name containing `"` | `render::ddl::tests::foreign_key_name_with_a_quote_is_a_capability_check` |
| DDL: SQLite builder drops `CONSTRAINT "<name>"` before an inline foreign key (PG keeps it) | none — accepted: SQLite never reports FK names, the catalog keeps them, and removing one on SQLite is a rebuild | `render::ddl::tests::sqlite_inline_foreign_key_name_is_dropped` pins it |

Also checked for ddl.rs's ops and found harmless: SQLite ignores `IF [NOT] EXISTS` on
`ADD`/`DROP COLUMN` and `DROP TABLE` options (ddl.rs sets none); sea-query writes
`ColumnType::Custom` and `extra` verbatim on both dialects, and quotes check names via
`prepare_iden` (escaped).

Not counted: the builders' `.unwrap()` on `write_str`/`write!` into a `String`, which
cannot fail; and the `WITH` clause's `search`/`cycle` unwraps, which render never sets
(guard test forbids `search(`/`cycle(`).

Totals: G1 1, U1 1, U2 30, U3 15, U4 34, U5 2, U6 3, U7 8 — 94 sites, 0 reachable.
W4 re-audit: all 34 U4 sites stay unreachable through `render/legacy/ddl.rs` (reasons per row);
`table_ref_builder.rs:10` (U7) also holds for ddl.rs, which never builds a `TableRef`.

D75 re-audit (query features; no site became reachable, the totals stand). New
sea-query surface named by `render/legacy/mod.rs`, and the sites next to it:

| New call | Used for | Nearest site | Why it stays unreachable |
|---|---|---|---|
| `BinOper::Escape`, `BitAnd`, `BitOr`, `LShift`, `RShift`, `Custom("ILIKE" / "#" / "@>" / "&&" / …)` | `ESCAPE`, bitwise operators, `ILIKE`, `IS [NOT] DISTINCT FROM`, array operators | `backend/query_builder.rs:713` (U7) | every one is a named variant with its own arm; the wildcard needs a variant of a newer sea-query |
| `Expr::cust_with_exprs` (helper `tpl`) | window calls and `OVER (…)`, aggregate `FILTER`, `= ANY(…)`, SQLite emulations | — | the custom-expression writer has no panicking branch; the templates are `'static` text of render, `?` count equal to the operands passed |
| `Expr::Case` / `CaseStatement` | `case()` | — | no panicking branch; the typed builder cannot produce a `CASE` without a `WHEN` |
| `Func::cust` | window function names | `backend/query_builder.rs:794` (U7) | `Func::cust` is `Function::Custom`, not `PgFunction` (guard test forbids `PgFunction`) |
| `Func::cast_as` with an `Alias` of `<element>[]` | array binds, `CAST($n AS integer[])` | `backend/postgres/query.rs:86`, `:395` (U5) | the array travels as a `Value::String` in PostgreSQL's text form; render still never builds `Value::Array` (guard test) |
| `SelectStatement::expr_as` | projection alias | — | no panicking branch |
| `InsertStatement::values` called once per row | `insert_many` | `query/insert.rs:304` (U7) | the internal `unreachable!` is dead on every call; a row of another length is `Err`, mapped by `build!`, and `write::InsertMany` only groups rows with one column list |
| `OnConflict::new().do_nothing()` | `on_conflict_ignore` | — | no target and no update: the builders write `ON CONFLICT  DO NOTHING` and have no panicking branch |

D79 re-audit (unit Q2; no site became reachable, the totals stand):

| New call | Used for | Nearest site | Why it stays unreachable |
|---|---|---|---|
| `Expr::cust("TRUE" / "FALSE")`, `tpl("? BETWEEN ? AND ?")`, `tpl("CASE ? WHEN ? THEN ? … END")` | constants, `between`, `case_of` | — | custom expressions, as in D75; the `?` count equals the operands pushed beside each `WHEN ? THEN ?` |
| `SelectStatement::join_as` with a `Condition` | `join_as` / `left_join_as` | `backend/query_builder.rs:1035` (U7) | the `ON` is always `JoinOn::Condition`; render never builds `JoinOn::Columns` |
| `Expr::SubQuery(None, ..)` | `select.scalar()` | — | the operator-less arm writes `(…)` and has no panicking branch |
| a `SelectStatement` with no `from` | `select(..)` | — | the writer skips `FROM` when there is none |
| `CommonTableExpression` without `columns` | a common table whose select names its columns | `backend/query_builder.rs:892` (G1) | the column list is optional in the writer; the empty-`WITH` guard is unchanged |

Array constructs on SQLite are refused by render (`bind_expr`, the three operators)
and by both drivers before any builder runs.

| Site | Macro | Class | Why render cannot reach it |
|---|---|---|---|
| `value.rs:367` | `panic!` | U1 | compile-time `const fn` size check; evaluated by rustc, never at run time |
| `value/postgres_array.rs:189` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/postgres_vector.rs:28` | `unimplemented!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/value_tuple.rs:162` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/value_tuple.rs:178` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/value_tuple.rs:195` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/value_tuple.rs:217` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_bigdecimal.rs:16` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_chrono.rs:150` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_chrono.rs:157` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_chrono.rs:164` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_chrono.rs:171` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_chrono.rs:178` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_chrono.rs:185` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_chrono.rs:197` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_ipnetwork.rs:13` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_ipnetwork.rs:20` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_jiff.rs:61` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_jiff.rs:68` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_jiff.rs:75` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_jiff.rs:82` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_jiff.rs:95` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_json.rs:13` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_mac_address.rs:13` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_rust_decimal.rs:16` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_time.rs:58` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_time.rs:71` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_time.rs:84` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_time.rs:97` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_time.rs:119` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `value/with_uuid.rs:54` | `panic!` | U2 | typed getter/`ValueType`/`ValueTuple` conversion on a user-held `Value`; render never calls these (it matches `sq::Value` variants directly in `value_to_bind`) |
| `backend/index_builder.rs:84` | `panic!` | U4 | `IndexColumn::Expr`; the only index ddl.rs hands sea-query is the composite primary key, built with `.col(Alias)` → `IndexColumn::TableColumn`; expression indexes are written as text (guard test (`ddl.rs` section) forbids `IndexColumn`) |
| `backend/query_builder.rs:713` | `unimplemented!` | U7 | `BinOper` wildcard; render only uses the named `BinOper` variants |
| `backend/query_builder.rs:794` | `unimplemented!` | U7 | `Func::PgFunction`; render never builds it (guard test); functions go through `Func::cust` |
| `backend/query_builder.rs:892` | `assert_ne!` | G1 | `assert_ne!` on an empty `WITH` clause; `with_clause` returns early when `ctes` is empty — test `render::tests::empty_with_clause_is_never_built` |
| `backend/query_builder.rs:1035` | `unimplemented!` | U7 | `JoinOn::Columns`; render joins with `Condition` only (guard test) |
| `backend/table_builder.rs:112` | `panic!` | U4 | aliased `TableRef` in `CREATE`/`DROP`/`ALTER`/`RENAME TABLE`; ddl.rs passes only `Alias::new(name)` (unaliased `TableRef::Table`) (guard test (`ddl.rs` section) forbids `TableRef`, `.as_(`) |
| `backend/table_ref_builder.rs:10` | `panic!` | U7 | `TableRef` with values in an `IDEN`-only position (DDL/`table_ref_iden`); render never passes a subquery `TableRef` there (guard test on `TableRef::SubQuery`) |
| `backend/mysql/foreign_key.rs:10` | `panic!` | U3 | MySQL backend: feature `backend-mysql` is not enabled; render builds only `SqliteQueryBuilder`/`PostgresQueryBuilder` |
| `backend/mysql/index.rs:60` | `panic!` | U3 | MySQL backend: feature `backend-mysql` is not enabled; render builds only `SqliteQueryBuilder`/`PostgresQueryBuilder` |
| `backend/mysql/index.rs:67` | `panic!` | U3 | MySQL backend: feature `backend-mysql` is not enabled; render builds only `SqliteQueryBuilder`/`PostgresQueryBuilder` |
| `backend/mysql/index.rs:88` | `unreachable!` | U3 | MySQL backend: feature `backend-mysql` is not enabled; render builds only `SqliteQueryBuilder`/`PostgresQueryBuilder` |
| `backend/mysql/query.rs:207` | `panic!` | U3 | MySQL backend: feature `backend-mysql` is not enabled; render builds only `SqliteQueryBuilder`/`PostgresQueryBuilder` |
| `backend/mysql/table.rs:129` | `unimplemented!` | U3 | MySQL backend: feature `backend-mysql` is not enabled; render builds only `SqliteQueryBuilder`/`PostgresQueryBuilder` |
| `backend/mysql/table.rs:130` | `unimplemented!` | U3 | MySQL backend: feature `backend-mysql` is not enabled; render builds only `SqliteQueryBuilder`/`PostgresQueryBuilder` |
| `backend/mysql/table.rs:131` | `unimplemented!` | U3 | MySQL backend: feature `backend-mysql` is not enabled; render builds only `SqliteQueryBuilder`/`PostgresQueryBuilder` |
| `backend/mysql/table.rs:132` | `unimplemented!` | U3 | MySQL backend: feature `backend-mysql` is not enabled; render builds only `SqliteQueryBuilder`/`PostgresQueryBuilder` |
| `backend/mysql/table.rs:133` | `unimplemented!` | U3 | MySQL backend: feature `backend-mysql` is not enabled; render builds only `SqliteQueryBuilder`/`PostgresQueryBuilder` |
| `backend/mysql/table.rs:134` | `unimplemented!` | U3 | MySQL backend: feature `backend-mysql` is not enabled; render builds only `SqliteQueryBuilder`/`PostgresQueryBuilder` |
| `backend/mysql/table.rs:155` | `panic!` | U3 | MySQL backend: feature `backend-mysql` is not enabled; render builds only `SqliteQueryBuilder`/`PostgresQueryBuilder` |
| `backend/mysql/table.rs:294` | `panic!` | U3 | MySQL backend: feature `backend-mysql` is not enabled; render builds only `SqliteQueryBuilder`/`PostgresQueryBuilder` |
| `backend/mysql/table.rs:300` | `panic!` | U3 | MySQL backend: feature `backend-mysql` is not enabled; render builds only `SqliteQueryBuilder`/`PostgresQueryBuilder` |
| `backend/postgres/foreign_key.rs:103` | `panic!` | U4 | aliased FK `TableRef`; `to_tbl`/`from_tbl` take `Alias::new(name)` only (guard test (`ddl.rs` section) forbids `TableRef`) |
| `backend/postgres/index.rs:80` | `panic!` | U4 | standalone `CREATE INDEX` table ref; ddl.rs writes `CREATE INDEX` as text; its one `Index::create()` is the PK passed to `TableCreateStatement::primary_key` (guard test asserts exactly one, forbids `IndexCreateStatement`/`.index(`); the PK index inside `CREATE TABLE` goes through `prepare_table_index_expression`, which renders no table |
| `backend/postgres/index.rs:83` | `panic!` | U4 | same as `postgres/index.rs:80` (database-qualified table on a standalone index) |
| `backend/postgres/index.rs:103` | `panic!` | U4 | `DROP INDEX` table ref; ddl.rs writes `DROP INDEX` as text (guard test (`ddl.rs` section) forbids `Index::drop`) |
| `backend/postgres/index.rs:111` | `panic!` | U4 | same as `postgres/index.rs:103` |
| `backend/postgres/query.rs:86` | `panic!` | U5 | `Value::Array(ArrayType::Enum)`; render never constructs `Value::Array` or `Value::Enum` (guard test) |
| `backend/postgres/query.rs:395` | `panic!` | U5 | `Value::Array(ArrayType::Enum)`; render never constructs `Value::Array` or `Value::Enum` (guard test) |
| `backend/postgres/table.rs:116` | `unimplemented!` | U4 | `ColumnType::Year`; ddl.rs builds only `ColumnType::custom(..)` with the type text from `type_sql` (guard test (`ddl.rs` section): every `ColumnType::` is `custom(`) |
| `backend/postgres/table.rs:128` | `panic!` | U4 | `ALTER TABLE` with no option; each of ddl.rs's three `alter(table)` calls chains exactly one of `add_column`/`drop_column`/`rename_column` (guard test checks; `render::legacy::ddl::tests::sea_query_ddl_paths_render_on_both_dialects` renders all three) |
| `backend/postgres/table.rs:249` | `panic!` | U4 | `PartitionBy::Key`; ddl.rs never partitions (guard test (`ddl.rs` section) forbids `partition`) |
| `backend/postgres/table.rs:272` | `panic!` | U4 | `PartitionValues::LessThan`; same as `postgres/table.rs:249` |
| `backend/postgres/table.rs:311` | `unimplemented!` | U4 | `auto_increment` on a non-integer type; ddl.rs never sets sea-query's `auto_increment` — identity is text in `ColumnDef::extra` (guard test (`ddl.rs` section) forbids `auto_increment`) |
| `backend/postgres/table.rs:318` | `unimplemented!` | U4 | same as `postgres/table.rs:311` |
| `backend/sqlite/foreign_key.rs:15` | `panic!` | U4 | aliased FK `TableRef`; `Alias::new(name)` only (guard test (`ddl.rs` section) forbids `TableRef`) |
| `backend/sqlite/foreign_key.rs:26` | `panic!` | U4 | FK drop outside `CREATE TABLE`; ddl.rs never builds `ForeignKey::drop`/`drop_foreign_key` (forbidden); SQLite removal is `pg_only` → rebuild |
| `backend/sqlite/foreign_key.rs:46` | `panic!` | U4 | FK add outside `CREATE TABLE`; ddl.rs adds sea-query FKs only via `TableCreateStatement::foreign_key` (`Mode::Creation`); `add_foreign_key` is its own text and `pg_only` (guard test (`ddl.rs` section) forbids `.add_foreign_key(`) |
| `backend/sqlite/index.rs:39` | `panic!` | U4 | standalone `CREATE INDEX` table ref; same as `postgres/index.rs:80` |
| `backend/sqlite/query.rs:16` | `panic!` | U6 | `SubQueryOper::{Any,Some,All}`; render never uses `SubQueryOper` (guard test); `in_query`/`exists` render as `IN (SELECT …)` / `EXISTS (…)` |
| `backend/sqlite/query.rs:17` | `panic!` | U6 | `SubQueryOper::{Any,Some,All}`; render never uses `SubQueryOper` (guard test); `in_query`/`exists` render as `IN (SELECT …)` / `EXISTS (…)` |
| `backend/sqlite/query.rs:18` | `panic!` | U6 | `SubQueryOper::{Any,Some,All}`; render never uses `SubQueryOper` (guard test); `in_query`/`exists` render as `IN (SELECT …)` / `EXISTS (…)` |
| `backend/sqlite/table.rs:33` | `panic!` | U4 | `TRUNCATE`; never built (guard test (`ddl.rs` section) forbids `truncate`) |
| `backend/sqlite/table.rs:38` | `panic!` | U4 | `ALTER TABLE` with no option; same as `postgres/table.rs:128` |
| `backend/sqlite/table.rs:41` | `panic!` | U4 | `ALTER TABLE` with several options; each `alter(table)` line chains exactly one (guard test checks) |
| `backend/sqlite/table.rs:57` | `panic!` | U4 | `modify_column`; never called — `change_column` is text and `pg_only` (guard test (`ddl.rs` section) forbids it) |
| `backend/sqlite/table.rs:70` | `panic!` | U4 | `drop_foreign_key` alter option; forbidden by guard test (`ddl.rs` section) |
| `backend/sqlite/table.rs:75` | `panic!` | U4 | `add_foreign_key` alter option; forbidden by guard test (`ddl.rs` section) |
| `backend/sqlite/table.rs:80` | `panic!` | U4 | `drop_constraint` alter option; forbidden by guard test (`ddl.rs` section); constraint removal is text and `pg_only` |
| `backend/sqlite/table.rs:152` | `unimplemented!` | U4 | non-SQLite `ColumnType` (Interval/Array/Vector/…); ddl.rs builds only `ColumnType::custom(..)`, and `type_sql` returns `Unsupported` for arrays on SQLite (guard test (`ddl.rs` section): every `ColumnType::` is `custom(`) |
| `backend/sqlite/table.rs:183` | `unimplemented!` | U4 | non-SQLite `ColumnType` (Interval/Array/Vector/…); ddl.rs builds only `ColumnType::custom(..)`, and `type_sql` returns `Unsupported` for arrays on SQLite (guard test (`ddl.rs` section): every `ColumnType::` is `custom(`) |
| `backend/sqlite/table.rs:184` | `unimplemented!` | U4 | non-SQLite `ColumnType` (Interval/Array/Vector/…); ddl.rs builds only `ColumnType::custom(..)`, and `type_sql` returns `Unsupported` for arrays on SQLite (guard test (`ddl.rs` section): every `ColumnType::` is `custom(`) |
| `backend/sqlite/table.rs:185` | `unimplemented!` | U4 | non-SQLite `ColumnType` (Interval/Array/Vector/…); ddl.rs builds only `ColumnType::custom(..)`, and `type_sql` returns `Unsupported` for arrays on SQLite (guard test (`ddl.rs` section): every `ColumnType::` is `custom(`) |
| `backend/sqlite/table.rs:186` | `unimplemented!` | U4 | non-SQLite `ColumnType` (Interval/Array/Vector/…); ddl.rs builds only `ColumnType::custom(..)`, and `type_sql` returns `Unsupported` for arrays on SQLite (guard test (`ddl.rs` section): every `ColumnType::` is `custom(`) |
| `backend/sqlite/table.rs:187` | `unimplemented!` | U4 | non-SQLite `ColumnType` (Interval/Array/Vector/…); ddl.rs builds only `ColumnType::custom(..)`, and `type_sql` returns `Unsupported` for arrays on SQLite (guard test (`ddl.rs` section): every `ColumnType::` is `custom(`) |
| `backend/sqlite/table.rs:188` | `unimplemented!` | U4 | non-SQLite `ColumnType` (Interval/Array/Vector/…); ddl.rs builds only `ColumnType::custom(..)`, and `type_sql` returns `Unsupported` for arrays on SQLite (guard test (`ddl.rs` section): every `ColumnType::` is `custom(`) |
| `backend/sqlite/table.rs:189` | `unimplemented!` | U4 | non-SQLite `ColumnType` (Interval/Array/Vector/…); ddl.rs builds only `ColumnType::custom(..)`, and `type_sql` returns `Unsupported` for arrays on SQLite (guard test (`ddl.rs` section): every `ColumnType::` is `custom(`) |
| `backend/sqlite/table.rs:190` | `unimplemented!` | U4 | non-SQLite `ColumnType` (Interval/Array/Vector/…); ddl.rs builds only `ColumnType::custom(..)`, and `type_sql` returns `Unsupported` for arrays on SQLite (guard test (`ddl.rs` section): every `ColumnType::` is `custom(`) |
| `backend/sqlite/table.rs:191` | `unimplemented!` | U4 | non-SQLite `ColumnType` (Interval/Array/Vector/…); ddl.rs builds only `ColumnType::custom(..)`, and `type_sql` returns `Unsupported` for arrays on SQLite (guard test (`ddl.rs` section): every `ColumnType::` is `custom(`) |
| `audit/select.rs:266` | `todo!` | U3 | `audit` feature is not enabled |
| `query/condition.rs:677` | `panic!` | U7 | mixing `and_where`/`or_where` with `cond_where`; render only calls `and_where`/`and_having` (guard test) |
| `query/condition.rs:702` | `panic!` | U7 | mixing `and_where`/`or_where` with `cond_where`; render only calls `and_where`/`and_having` (guard test) |
| `query/insert.rs:304` | `unreachable!` | U7 | internal: the branch just assigned `InsertValueSource::Values`, so the `else` is dead |
| `query/select.rs:1121` | `assert!` | U7 | `Query::select().from_values` on an empty list; render never calls `from_values` (guard test) |
