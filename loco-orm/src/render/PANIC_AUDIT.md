# sea-query 1.0.2 panic audit (G2 exit, SPEC §13)

Every non-test `panic!`, `unimplemented!`, `unreachable!`, `todo!`, `assert!` and
`assert_ne!` in `sea-query-1.0.2/src` (94 sites), and why `render/` cannot reach it.
`render/` is the only module that names `sea_query` (`scripts/orm/layers.py`).

Classes:

- **U1–U7 — unreachable**: the panicking path needs an input render never builds.
  The APIs that lead there are listed in the guard test
  `render::tests::renderer_avoids_panicking_builder_apis`, which fails if
  `render/mod.rs` ever names them.
  - U1 compile-time constant · U2 `Value` getters · U3 disabled feature (MySQL, `audit`)
  - U4 DDL builders (none in W1; **W4 must re-audit when it adds DDL rendering**)
  - U5 Postgres enum arrays · U6 `ANY`/`SOME`/`ALL` · U7 builder API render never calls
- **G1 — guarded by a check with a test.**

Capability checks that are not panics but silent mis-renders, also guarded:

| sea-query behaviour | Guard | Test |
|---|---|---|
| SQLite builder drops `FOR UPDATE`/`FOR SHARE` silently | `lock_clause` returns `Error::Unsupported` on SQLite | `render::tests::row_locks_are_a_capability_check`, `tests/w1_query.rs` |
| a lock on a compound (`UNION …`) select is invalid SQL | `compound_statement` returns `Unsupported` | `render::tests::row_locks_are_a_capability_check` |
| a lock on a derived / `DISTINCT` / grouped select is rejected by PG | `lock_clause` returns `Unsupported` | same |
| `reverse_order` with nothing to reverse | `SelectAst::pending` → `Unsupported` | `query::compose` unit test, `tests/w1_query.rs` |

Not counted: the builders' `.unwrap()` on `write_str`/`write!` into a `String`, which
cannot fail; and the `WITH` clause's `search`/`cycle` unwraps, which render never sets
(guard test forbids `search(`/`cycle(`).

Totals: G1 1, U1 1, U2 30, U3 15, U4 34, U5 2, U6 3, U7 8 — 94 sites, 0 reachable.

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
| `backend/index_builder.rs:84` | `panic!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/query_builder.rs:713` | `unimplemented!` | U7 | `BinOper` wildcard; render only uses the named `BinOper` variants |
| `backend/query_builder.rs:794` | `unimplemented!` | U7 | `Func::PgFunction`; render never builds it (guard test); functions go through `Func::cust` |
| `backend/query_builder.rs:892` | `assert_ne!` | G1 | `assert_ne!` on an empty `WITH` clause; `with_clause` returns early when `ctes` is empty — test `render::tests::empty_with_clause_is_never_built` |
| `backend/query_builder.rs:1035` | `unimplemented!` | U7 | `JoinOn::Columns`; render joins with `Condition` only (guard test) |
| `backend/table_builder.rs:112` | `panic!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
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
| `backend/postgres/foreign_key.rs:103` | `panic!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/postgres/index.rs:80` | `panic!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/postgres/index.rs:83` | `panic!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/postgres/index.rs:103` | `panic!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/postgres/index.rs:111` | `panic!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/postgres/query.rs:86` | `panic!` | U5 | `Value::Array(ArrayType::Enum)`; render never constructs `Value::Array` or `Value::Enum` (guard test) |
| `backend/postgres/query.rs:395` | `panic!` | U5 | `Value::Array(ArrayType::Enum)`; render never constructs `Value::Array` or `Value::Enum` (guard test) |
| `backend/postgres/table.rs:116` | `unimplemented!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/postgres/table.rs:128` | `panic!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/postgres/table.rs:249` | `panic!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/postgres/table.rs:272` | `panic!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/postgres/table.rs:311` | `unimplemented!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/postgres/table.rs:318` | `unimplemented!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/sqlite/foreign_key.rs:15` | `panic!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/sqlite/foreign_key.rs:26` | `panic!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/sqlite/foreign_key.rs:46` | `panic!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/sqlite/index.rs:39` | `panic!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/sqlite/query.rs:16` | `panic!` | U6 | `SubQueryOper::{Any,Some,All}`; render never uses `SubQueryOper` (guard test); `in_query`/`exists` render as `IN (SELECT …)` / `EXISTS (…)` |
| `backend/sqlite/query.rs:17` | `panic!` | U6 | `SubQueryOper::{Any,Some,All}`; render never uses `SubQueryOper` (guard test); `in_query`/`exists` render as `IN (SELECT …)` / `EXISTS (…)` |
| `backend/sqlite/query.rs:18` | `panic!` | U6 | `SubQueryOper::{Any,Some,All}`; render never uses `SubQueryOper` (guard test); `in_query`/`exists` render as `IN (SELECT …)` / `EXISTS (…)` |
| `backend/sqlite/table.rs:33` | `panic!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/sqlite/table.rs:38` | `panic!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/sqlite/table.rs:41` | `panic!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/sqlite/table.rs:57` | `panic!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/sqlite/table.rs:70` | `panic!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/sqlite/table.rs:75` | `panic!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/sqlite/table.rs:80` | `panic!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/sqlite/table.rs:152` | `unimplemented!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/sqlite/table.rs:183` | `unimplemented!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/sqlite/table.rs:184` | `unimplemented!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/sqlite/table.rs:185` | `unimplemented!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/sqlite/table.rs:186` | `unimplemented!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/sqlite/table.rs:187` | `unimplemented!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/sqlite/table.rs:188` | `unimplemented!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/sqlite/table.rs:189` | `unimplemented!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/sqlite/table.rs:190` | `unimplemented!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `backend/sqlite/table.rs:191` | `unimplemented!` | U4 | DDL builder; W1 render builds no DDL statement (guard test). **Owned by W4 (migrations): re-audit at merge** |
| `audit/select.rs:266` | `todo!` | U3 | `audit` feature is not enabled |
| `query/condition.rs:677` | `panic!` | U7 | mixing `and_where`/`or_where` with `cond_where`; render only calls `and_where`/`and_having` (guard test) |
| `query/condition.rs:702` | `panic!` | U7 | mixing `and_where`/`or_where` with `cond_where`; render only calls `and_where`/`and_having` (guard test) |
| `query/insert.rs:304` | `unreachable!` | U7 | internal: the branch just assigned `InsertValueSource::Values`, so the `else` is dead |
| `query/select.rs:1121` | `assert!` | U7 | `Query::select().from_values` on an empty list; render never calls `from_values` (guard test) |
