# Diesel REPORT (saved by the lead from the diesel agent's hand-back; content verbatim in substance)

Conventions: `ext/diesel/...` = clone (HEAD 244d1b0, 2026-12-01). `crate/...` = scratchpad/orm-bench/diesel/. `reg/...` = ~/.cargo/registry/src/index.crates.io-*/diesel-2.4.0/.

Version: crates.io diesel =2.4.0, diesel_migrations =2.4.0; clone is 2.4.0 (ext/diesel/diesel/Cargo.toml:3) + Unreleased section (CHANGELOG.md:13-30; 2.4.0 released 2026-11-13 at :33), none touching APIs used. Features sqlite, chrono, returning_clauses_for_sqlite_3_35. System libsqlite3 3.45.1. diesel_cli NOT installed; schema.rs hand-written.

## Summary
1. diesel =2.4.0 sync SqliteConnection, embedded migrations.
2. Per table: SQL migration + table! block + usually two structs (read, insert). print-schema needs sqlite_integer_primary_key_is_bigint for i64 pk (diesel_cli/src/infer_schema_internals/sqlite.rs:359-374, config.rs:336-344; not run).
3. 6/7 probes compile errors (p1,p2,p3,p4,p6,p7); p5 not expressible (no relation fields; E0609).
4. Error length: p1/p7 type mismatch = 188-193 stderr lines, 7 diagnostics; first line correct, 6 follow-on trait errors + "long type written to file" notes. Others 8-77 lines.
5. Compiles but wrong: tuple-insert form gives runtime NOT NULL error (p4b); `post.body = None; save_changes()` silently keeps old value since AsChangeset skips None by default (diesel_derives/src/lib.rs:84-86) (p6b).
6. Compile: cold debug build 80 crates 30.6 s, `diesel` crate alone 15.14 s (syn 5.80, diesel_derives 4.76). Incremental: touch scenario.rs + check lib 0.84 s; probes 134-171 ms. Release incl deps 38.0 s; own crate release 2.26 s. Measured under contention.
7. Connection explicit `&mut conn` (query_dsl/mod.rs:1812 load, :1685 execute, :2011 get_result, :2072 first; transaction connection/mod.rs:333). Rows decoded by index from sqlite3_value, no map (sqlite/connection/row.rs:155, sqlite_value.rs:24,373-374, sqlite/types/mod.rs:97-100). Dynamic on hot path: bind enum Vec<(SqliteBindValueRef, SqliteType)> (bind_collector.rs:19,173-187), Box<dyn QueryFragment<Sqlite>> per stmt (stmt.rs:355), Box<dyn StatementCacheStrategy> keyed by TypeId or SQL string (statement_cache/mod.rs:129,562-600; strategy.rs:60), &dyn DebugQuery instrumentation (instrumentation.rs:115-124). Name lookup only for QueryableByName (row.rs:185).
8. Eager: belonging_to → WHERE user_id IN (ids) (associations/belongs_to.rs:392-395), grouped_by HashMap in Rust (:309-330); users→posts 2 queries, posts→user inner_join 1; eager_statement_count 3. save_changes writes all non-pk columns then re-SELECTs on SQLite (save_changes_dsl.rs:100-103). SQLite batch insert = N single-row INSERTs in a txn (insert_with_default_for_sqlite.rs:313-322). No paginator (repo example hand-rolls: examples/postgres/advanced-blog-cli/src/pagination.rs:7). Targeted update().set() gives `UPDATE posts SET title = ? WHERE id = ?` (debug_query only).
9. Bench µs/op (release, median of 5): b1 find 3.65, b2 list100 141.96, b3 insert 45.79, b4 update one column (targeted update().set()) 16.66, b5 eager 100 users 1463.19.
10. Size: 119,699 lines ORM crates (diesel/src 100,951; diesel_derives 13,967; diesel_migrations 1,518; migrations_internals 111; migrations_macros 376; diesel_table_macro_syntax 266; dsl_auto_type 1,129; diesel_attribute_parser 1,381); diesel_async 7,332 and diesel_cli 11,360 not counted. Example Cargo.lock 80 packages. Tests: 2,126 functions (`grep -rhoE '#\[(diesel_test_helper::|tokio::)?test(\([^]]*\))?\]' --include=*.rs . | wc -l`) + 133 trybuild compile-fail cases (diesel_compile_tests/tests/fail). CI matrix postgres/sqlite/mysql/mariadb on Ubuntu/macOS/Windows/ARM + beta/nightly, real DB servers, compile tests, wasm sqlite, ASAN (.github/workflows/ci.yml:37-64,92-141,359,383-409,487,516-529).

## Probes
| Probe | Result | First error | stderr lines/diagnostics |
|---|---|---|---|
| p1 votes vs "10" | compile error | E0277 `&str: AsExpression<BigInt>` not satisfied | 193 / 7 |
| p2 posts::subject | compile error | E0425 cannot find value `subject` in module `posts` | 8 / 1 |
| p3 users::email on posts no join | compile error | E0271 `<table as AppearsInFromClause<table>>::Count == Once` (no join hint) | 27 / 1 |
| p4 NewPost without title | compile error (struct literal) | E0063 missing field `title` | 8 / 1 |
| p4b column-tuple insert without title | runtime | NotNullViolation posts.title | – |
| p5 post.user | not expressible | E0609 no field `user` | 10 / 1 |
| p6 title.eq(None::<String>) | compile error | E0277 `Option<String>: AsExpression<Text>` | 77 / 3 |
| p6b body=None; save_changes | silently wrong | body stays Some("b") | – |
| p7 published_at.gt(i64) | compile error | E0277 `i64: AsExpression<Nullable<Timestamp>>` | 188 / 7 |

## Other facts
- Migrations: raw SQL up/down, embed_migrations! (migrations_macros/src/lib.rs:123), run_pending_migrations (migration_harness.rs:31), table __diesel_schema_migrations; 2.4 adds Rust-code migrations (diesel_migrations/src/lib.rs:36,65). No schema DSL.
- Async: diesel sync only; diesel-async 0.10.0 (ext/diesel/diesel_async) native Postgres (tokio-postgres) and MySQL (mysql_async); SQLite only via SyncConnectionWrapper on spawn_blocking (diesel_async/Cargo.toml:84; sync_connection_wrapper/mod.rs:42-46). Pools bb8/deadpool/mobc/r2d2. Not run.
- Backends: PostgreSQL, SQLite (incl wasm), MySQL, MariaDB.
- No timestamps set automatically (opt-in trigger helper only). None in Insertable = DEFAULT, so per-row SQL differs in a batch (diesel_derives/src/lib.rs:383-386).
- Friction: SimpleConnection import needed for batch_execute (E0599 twice); no pagination; no changed-columns save; None skipped silently; i64 pk flag; two structs per table; no relation fields, eager = belonging_to + grouped_by + zip. Scenario compiled on first check; nothing impossible.
- LOC: scenario.rs 179, models.rs 46, schema.rs 29 (normally generated), migrations SQL 19, lib.rs 26, main.rs 48, bench.rs 113.
- SQL capture: Connection::set_instrumentation recording StartQuery.

## Unverified
print-schema output; diesel-async runtime; compile scaling with table count; cold build timings under contention.

## 13. Feature matrix vs ActiveRecord (added after CRITERIA.md; paths relative to ext/diesel, crate/ = orm-bench/diesel)

| Feature | Diesel 2.4 | Evidence |
|---|---|---|
| belongs_to | yes | `#[diesel(belongs_to(Parent))]` (diesel_derives/src/lib.rs:248) + `joinable!`; crate/src/models.rs:23-24 |
| has_one | no | no declaration; `Child::belonging_to(&parent).first()` (diesel/src/associations/belongs_to.rs:376); "only one" not enforced |
| has_many | partial | reverse of belongs_to: `belonging_to` + `grouped_by` (belongs_to.rs:392-395,309-330); no parent-side declaration |
| has_many :through / m2m | partial | manual via join struct (examples/sqlite/relations/src/main.rs `m_to_n_relations`; model.rs:15) |
| polymorphic | no | FK maps to one parent via `joinable!` (diesel/src/macros/mod.rs:100) |
| self-referential | partial | `alias!` (diesel/src/query_source/aliasing/macros.rs:83); `joinable!` can't self-join |
| nested eager loading | partial | one hand-written belonging_to+grouped_by+zip per level; no `includes(a: :b)` |
| scopes | yes | `#[dsl::auto_type]` (diesel_derives/src/lib.rs:2112), `into_boxed()` (query_dsl/mod.rs:1462), `BoxedCloneQuery` (CHANGELOG 2.4.0) |
| validations | no | none in diesel/src; DB constraint errors only (p4b NotNullViolation) |
| callbacks/hooks | no (model) | only SQLite connection hooks on_commit/on_update/on_authorize/on_trace (CHANGELOG 2.4.0) |
| enums | yes | `#[derive(diesel::Enum)]` (diesel_derives/src/lib.rs:3046; CHANGELOG.md:63) |
| auto timestamps | no | opt-in SQL trigger `diesel_manage_updated_at` (sqlite/connection/mod.rs:792-803) |
| soft delete | no | grep 'deleted_at\|soft' diesel/src → none |
| optimistic locking | no | grep 'lock_version\|optimistic' → none; `for_update()` exists (query_dsl/mod.rs:1216) |
| upsert / ON CONFLICT | yes | upsert/on_conflict_extension.rs:99,311,532; SQLite ≥3.24 caveats (upsert/mod.rs:1-14) |
| bulk insert | yes (SQLite: N single-row INSERTs in a txn) | insert_with_default_for_sqlite.rs:313-322; PG batch UPDATE in 2.4 (CHANGELOG.md:38) |
| find_each | partial | `load_iter` streaming (query_dsl/mod.rs:1955); no keyset batching |
| pagination | no | repo example hand-rolls it (examples/postgres/advanced-blog-cli/src/pagination.rs:7) |
| aggregates/group/having | yes | aggregate_folding.rs:79; query_dsl/mod.rs:1180; grouping compile-checked |
| subqueries | yes | expression/exists.rs:33; global_expression_methods.rs:155; single_value_dsl.rs:20 |
| typed joins + joined select | yes | query_dsl/mod.rs:596,694; left-join columns become Nullable |
| typed raw SQL | yes | `sql_query` (query_builder/functions.rs:781) + `QueryableByName` (diesel_derives/src/lib.rs:940) |
| nested txn / savepoints | yes | connection/mod.rs:333; transaction_manager.rs:346-348,403 |
| JSON | yes | sqlite/types/json.rs:12,27 (serde_json feature) |
| UUID keys | partial | PG/MariaDB only (pg/types/uuid.rs:9,16; mariadb/types/uuid.rs:8,17); none for SQLite |
| composite keys | yes | `#[diesel(primary_key(a, b))]` |
| counter cache | no | – |
| dirty tracking | no | save_changes writes all non-pk cols (save_changes_dsl.rs:100-103); None skipped |
| migrations DSL + rollback | partial | rollback yes (migration_harness.rs:66,92); raw SQL, no schema DSL |
| multiple databases | partial | connections are values; `MultiConnection` derive (diesel_derives/src/lib.rs:1782); no per-model routing |
| read replicas | no | – |
| pool config | yes | diesel::r2d2 (r2d2.rs:34-40); diesel-async: bb8/deadpool/mobc |

## 14. Reliability evidence

Window: clone's oldest commit 2025-12-01, so the 12 months are covered.
- `git log --since=2025-12-02 --no-merges --format=%s | wc -l` → 892; `| grep -icE 'fix|bug'` → 217 (307 incl. merges). Many are CI/lint; correctness/safety examples: use-after-free leaking SQLite load iterator; use-after-free in MySQL backend; OOB read in MySQL raw SQL; queryid for static batch inserts; SQLite blob handles closed twice; panics in copy_from.
- CHANGELOG (CHANGELOG.md:13-232): Unreleased Fixed 6 (:21-30) — incl. **SQLite auto-rollback (ON CONFLICT ROLLBACK / RAISE(ROLLBACK) / IO error) not detected, later statements could be committed (:26) — NOT in crates.io 2.4.0**; QueryableByName ignored `#[sql_name]` (:23). 2.4.0 Fixed 42 (:86-131): SQLite use-after-free reading a value twice, failed top-level COMMIT left txn open, SQL injection via diesel_manage_updated_at, double free with auto-extensions, load_iter re-executing, wrong prepared statement reused for batch inserts, PG/MySQL OOB/panics. 2.3.5–2.3.14: 58 bullets, 39 matching fix|unsound|panic|use after free|leak|regression|undefined|injection|invalid|wrong (e.g. 8 unsoundness fixes in 2.3.8 incl. SqliteValue::read_text :207-211; wrong results from custom aggregates called twice on SQLite :183; print-schema SQL injection :186; MySQL unsigned decoded wrong :157).
- Reading: high fix volume, mostly memory-safety/edge-case hardening in the C-FFI backends found by fuzzing + ASAN (fuzz.yml, cflite_*.yml; ci.yml:516-529); few wrong-result bugs in the query builder.

Markers (`grep -rE <pat> --include=*.rs` over the ORM crates): todo! 9 (8 in doc examples, 1 in proc macro sql_function.rs:1275); unimplemented! 8 (2 non-test: pg/metadata_lookup.rs:44 MultiConnection, mysql_like/connection/bind.rs:817); panic! 46 (mostly tests); unreachable! 46; FIXME 12 (design notes); TODO 14; HACK 0; .unwrap() 2581 / .expect( 196 (mostly tests/doctests, unclassified).
Public-API-reachable panics (non-test): begin_test_transaction/test_transaction (connection/mod.rs:349,410, test helpers, documented); OOM while reading SQLite value/row (sqlite_value.rs:101; row.rs:106,133); Drop when SQLite fails to close blob/connection (sqlite_blob.rs:47; raw.rs:1002); deprecated serialized_database as_slice (:88). where_clause.rs:90, raw.rs:1143 are const-block compile errors. None reachable from ordinary queries except OOM/close failure.

Tests: diesel_tests compiled per backend; cfg-gated backend tests: postgres 293, mariadb 153, mysql 132, sqlite 92; per-backend schemas in diesel_tests/tests/schema/. CI real PG/SQLite/MySQL/MariaDB on ubuntu/macos/windows/arm × stable/beta/nightly (ci.yml:37-39,92-141,359), compile-fail UI (133), wasm SQLite, ASAN, fuzz.

Hit while writing the scenario: p6b `body = None; save_changes` keeps Some("b") (documented: treat_none_as_null default false, diesel_derives/src/lib.rs:84-86); None in Insertable = DEFAULT (:383-386). No wrong SQL, panics or wrong results in the 10 scenario ops.

Unverified: runtime behaviour of UUID/enum/upsert/savepoint/JSON/pool (source only); reachability of the unwraps.
