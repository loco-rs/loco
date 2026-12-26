(Saved by the lead from the sqlx-raw+activerecord agent's hand-back.)

# REPORT — `$BENCH/activerecord` (DX reference)

**Version.** The clone is `8.2.0.alpha` (`ext/rails/RAILS_VERSION`; `activerecord/lib/active_record/gem_version.rb:9-13`), which is not published. `gem search -r '^activerecord$' --all` shows 8.1.4.1 is the newest release, so I pinned **activerecord 8.1.4.1** (`activerecord/Gemfile`) to avoid executing clone code. The stack is sqlite3 gem 2.10.2 and ruby 3.3.6 with YJIT off (`RubyVM::YJIT.enabled?` → nil). Source citations are from the 8.2.0.alpha clone, so exact lines may differ in 8.1.4.1 (unverified per line). Same results as sqlx for all 10 ops (`out.json`).

## 1. Per table
- **Model:** 3 lines declaring associations and **no columns** (`models.rb:7-13`).
- **Columns:** reflected from the DB at runtime. `out.json` `sql.seed` begins with `PRAGMA table_xinfo("users")` and `SELECT sql FROM sqlite_master …` (`ModelSchema#load_schema!`, `model_schema.rb:753`).
- **Migration:** 1 `create_table` block per table (`models.rb:15-31`). The DB schema is the source of truth; there is no codegen.

## 2. Checks (`probes/results.txt`, `probes/binds.rb`)
Everything is checked at runtime:
- p1 `where(votes: "20")` is coerced and returns the correct ["A2"]. `where(votes: "ten")` casts to bind `[nil]` and silently returns [].
- p2: building the relation succeeds; loading it raises `ActiveRecord::StatementInvalid: SQLite3::SQLException: no such column: posts.subject`.
- p3: `StatementInvalid … no such column: users.email`.
- p4: `Post.new(user:).valid?` → true. `create!` and `create` raise `ActiveRecord::NotNullViolation … NOT NULL constraint failed: posts.title` (from the DB).
- p5: **silent lazy load** (a 2nd SELECT). With strict_loading: `ActiveRecord::StrictLoadingViolationError: \`Post\` is marked for strict_loading. The User association named \`:user\` cannot be lazily loaded.` (`core.rb:281`).
- p6: `save` raises NotNullViolation.
- p7: `where("published_at > ?", 1)` and `where(published_at: 1..)` bind `[1]` and are **silently wrong** (A1, A2, B1).

## 3. Relations
- `has_many` / `belongs_to` (`associations.rb:1440,1837`).
- `includes` → **2 statements**, `WHERE user_id IN (?, ?)` (`out.json` `sql.eager`). It becomes a JOIN only when the query references the table (`relation.rb:1300-1304`).
- Unloaded access triggers a lazy query (`associations/association.rb:194-201`).

## 4. Connection
Ambient: `establish_connection` (`connection_handling.rb:61`), with an implicitly leased connection per thread (`:321`, `with_connection` `:361`).

## 5. Writes
- `alice.posts.create!(...)`. AR sets created_at/updated_at itself; fixed timestamps were not used.
- Every save is wrapped in `BEGIN immediate TRANSACTION` / `COMMIT`.
- Partial inserts leave out nil/default columns (`dirty.rb:57`).
- Updates write **only changed columns plus updated_at**: `UPDATE "posts" SET "title" = ?, "updated_at" = ? WHERE "posts"."id" = ?` (`dirty.rb:56,252,264`).

## 6/7. Decoding and dynamic representation
- Path: `instantiate_instance_of` → `attributes_builder.build_from_row(row, indexes)` (`persistence.rb:297-299`; activemodel `attribute_set/builder.rb:129`).
- Values are **lazily type-cast** on first read (activemodel `attribute.rb:51-55`, `FromDatabase#type_cast` `:198-201`), stored in a string-keyed `LazyAttributeHash` (`builder.rb:225`). Everything is dynamic.
- Lazy casting is a plausible reason AR keeps up with sqlx on b2/b5. That is **unverified**: I did not profile it.

## 8. Migrations, async, backends
- Migrations: `Migration[8.1]` with a reversible `change` DSL; `revert` is at `migration.rb:910` and `IrreversibleMigration` at `:90`.
- The API is synchronous, with an optional `load_async` (`relation.rb:1200`).
- Adapters: sqlite3, postgresql, mysql2, trilogy (`connection_adapters/`).

## 9. Size
- `find activerecord/lib -name '*.rb' | xargs cat | wc -l` → **80,035** lines in 421 files.
- Including activemodel/lib and activesupport/lib: **128,544**.
- The bundle has 18 gems.

## 10. Tests: sizing for a conformance suite
Commands, run in `ext/rails/activerecord/test/cases`:
```
grep -rcE '^\s*def test_'  --include='*.rb' . | awk -F: '{s+=$2} END{print s}'   # 8924
grep -rcE "^\s*test ['\"]" --include='*.rb' . | awk -F: '{s+=$2} END{print s}'   # 2498
```
That is **11,422** in total, across 451 files that contain tests (453 `*_test.rb`). The area split uses the same per-file greps plus the path-prefix rules in `testcount/classify.py`; `testcount/counts.txt` lists every file.

| area | files | def test_ | test " | total |
|---|---:|---:|---:|---:|
| associations (associations/, autosave, nested_attributes, counter_cache, reflection, strict_loading, delegated_type, association_route*) | 36 | 2126 | 335 | **2461** |
| finders/relation/querying (relation/, relation(s)_test, finder_*, calculations, batches, scoping/, arel/, sanitize, bind_parameter, query_cache, explain, async queries, statement_cache…) | 106 | 1935 | 980 | **2915** |
| persistence/dirty (persistence/, dirty, timestamp, touch_later, insert_all, locking, dup/clone, readonly, defaults, primary_keys, signed_id, secure_token, normalized_attribute) | 18 | 632 | 107 | **739** |
| callbacks (callbacks, transaction_callbacks, nested_attributes_with_callbacks, suppressor) | 4 | 87 | 8 | **95** |
| transactions (transactions, isolation, instrumentation) | 3 | 126 | 27 | **153** |
| migrations/schema (migration/, migration_test, migrator, invertible, schema_dumper/loading, comment, column_definition, tasks/, view) | 32 | 1042 | 35 | **1077** |
| validations (validations/, validations_test) | 9 | 133 | 9 | **142** |
| other: adapters/connections/pools | 151 | 1839 | 260 | 2099 |
| other: attributes/types (attribute_methods/, type/, enum, json/serialized, store, date/time…) | 30 | 272 | 395 | 667 |
| other: encryption | 29 | 0 | 221 | 221 |
| other: fixtures/test helpers | 5 | 191 | 10 | 201 |
| other: serialization | 8 | 101 | 6 | 107 |
| other: misc (base_test 207, inheritance 81, quoting 38…) | 20 | 440 | 105 | 545 |
| **TOTAL** | 451 | 8924 | 2498 | **11422** |

Caveats:
- The counts are static. Shared test modules are included in several classes, and the per-adapter dirs are run per backend.
- The Rakefile runs the suite per adapter: `adapters = %w( mysql2 trilogy postgresql sqlite3 sqlite3_mem )` (`activerecord/Rakefile:34`), and adds adapter-specific dirs per adapter (`:81`, `:126`).
- The Rails CI configuration is not in the clone (`.github/workflows` has only devcontainer, labeler, release, stale…), so which DBs CI actually runs is **unverified**.

## 11. Friction
- `votes > 10` has no hash form, so I used the fragment `where("votes > ?", 10)` (`scenario.rb:28`).
- The grouped count uses a raw `order("users.id")`.
- The bench needed the same untimed reset after b3 as sqlx.
- Nothing in the scenario was inexpressible.

## 12. LOC
`wc -l`: `models.rb` **39** (the 2 models are 6 lines; the rest is the migration and connect) and `scenario.rb` **94** (including a 19-line main with SQL capture). `bench.rb` is 40.

## Bench (`bench.json`, µs/op, median of 5)
b1 **59.4**, b2 **567**, b3 **546**, b4 **350**, b5 **15,158**. b3 and b4 include AR's implicit BEGIN/COMMIT. b4 is `votes += 1; save!` and writes votes and updated_at.

SQL capture: `ActiveSupport::Notifications.subscribe("sql.active_record")`, which includes the SCHEMA reflection queries.

## 13. Feature matrix (reference column; all yes unless noted, paths under `activerecord/lib/active_record/`)
- **Associations:**
  - belongs_to `associations.rb:1837`, has_one `:1641`, has_many `:1440`
  - has_many :through (`HasManyThroughAssociation`; tests `associations/has_many_through_associations_test.rb`)
  - many-to-many via `has_and_belongs_to_many` `:2021` or :through
  - polymorphic `belongs_to …, polymorphic: true` (doc `associations.rb:674`)
  - self-referential via `class_name:` (`:373`)
- **Querying:**
  - eager loading, nested: `includes` / `preload` / `eager_load` (`relation/query_methods.rb:280,364,326`; `associations/preloader/branch.rb`)
  - scopes: `scope` (`scoping/named.rb:197`)
  - joins `query_methods.rb:1123` and left_outer_joins `:1142`
  - joins with typed select of joined columns: **partial**. `select` (`:479`) works, but extra columns are dynamically typed, not statically
  - subqueries: `where(id: relation)` and `from(subquery)` (`:1757`)
- **Model lifecycle:**
  - validations (`validations.rb:44`, plus ActiveModel)
  - callbacks (`callbacks.rb`; list at `:313`)
  - enums `enum` (`enum.rb:248`)
  - timestamps auto-set (`timestamp.rb:57,109`)
  - **soft delete: no.** Not built in; `grep deleted_at|soft` finds no API
  - dirty tracking: `saved_changes` (`attribute_methods/dirty.rb:124`) with partial updates
  - counter cache (`counter_cache.rb:6`)
- **Writes:**
  - optimistic locking (`locking/optimistic.rb:60`, `lock_version`); pessimistic locking via `lock` (`query_methods.rb:1586`)
  - upsert / ON CONFLICT: `upsert_all` (`relation.rb:979`)
  - bulk insert: `insert_all` / `insert_all!` (`relation.rb:778,857`)
- **Reading in bulk and aggregating:**
  - batch iteration: `find_each` / `in_batches` (`relation/batches.rb:87,261`)
  - pagination: **partial**. `limit` / `offset` only (`query_methods.rb:1528,1549`); there is no paginator, and kaminari/pagy are external gems
  - aggregates: `count` / `sum` / `calculate` (`relation/calculations.rb:99,176,222`), `group` / `having` (`query_methods.rb:665,1510`), `pluck` (`calculations.rb:304`)
  - raw SQL escape hatch: `find_by_sql` (`querying.rb:67`) returns models with runtime-cast attributes; `connection.select_all` returns a Result. Typing is dynamic, not static
- **Transactions:** savepoints for nested transactions with `transaction(requires_new: true)` (`connection_adapters/abstract/database_statements.rb:438`, `abstract/savepoints.rb:12`).
- **Column and key types:**
  - JSON columns: `type/json.rb:7`, PG jsonb `postgresql/oid/jsonb.rb`
  - UUID keys: **partial**. Native on PG (`postgresql/oid/uuid.rb`); on SQLite only as a string column
  - composite primary keys (`attribute_methods.rb:358` `composite_primary_key`; `primary_key=` `attribute_methods/primary_key.rb:151`)
- **Migrations:** schema DSL plus rollback: `change` / reversible / `revert` (`migration.rb:910`), `IrreversibleMigration` (`:90`), `change_table` (`:590`).
- **Connections:**
  - multiple databases: `connects_to` (`connection_handling.rb:96`)
  - read replicas: `connected_to(role: :reading)` (`:159`) plus `database_selector`
  - connection pool config: `max_connections` (default 5), `checkout_timeout` (`connection_adapters/abstract/connection_pool.rb:109-119`)

## 14. Reliability evidence (ActiveRecord)
- **Commits:** the clone is shallow (1 commit, 2026-12-02), so the 12-month git count is **unverified**.
- **CHANGELOG:** `activerecord/CHANGELOG.md` holds the 8.2 development cycle (it ends "Please check 8-1-stable…", line 2689). It has 217 entries (`grep -cE '^\*   '`), of which **81** start with a Fix/Bug wording (`grep -cE '^\*   .*\b([Ff]ix|[Bb]ug)'`) and 87 mention fix/bug anywhere in the entry. Whether that cycle spans exactly the last 12 months is unverified.
- **Markers in `activerecord/lib`:** FIXME/XXX/HACK **17**, TODO **9**, `raise NotImplementedError` **85** (abstract-adapter hooks). Command: `grep -rEc '<pat>' --include=*.rb activerecord/lib | awk -F: '{s+=$2}END{print s}'`.
- **Per-backend:** the Rakefile runs the full suite per adapter (mysql2, trilogy, postgresql, sqlite3, sqlite3_mem; `Rakefile:21-34`) plus adapter-specific tests (`test/cases/adapters/<adapter>/`, 151 files / 2099 tests in the "adapters/connections" bucket). The CI that executes this is not in the clone (unverified).
- **Correctness issues hit:**
  - no wrong SQL or crashes
  - silent coercion: `votes: "ten"` → NULL → [] (probe p1)
  - integer vs timestamp comparison passes through to SQLite (p7)
  - lazy N+1 by default (p5)



---
# 10-line summary
1. sqlx-raw: all 10 ops are correct; 242 + 21 lines of Rust plus 19 lines of SQL, against ActiveRecord's 94 + 39 lines of Ruby (of which the models themselves are 6).
2. sqlx's runtime `query_as` checks nothing at compile time except Rust field access (p5). Unknown columns and constraint violations are runtime errors, and p1/p7 are silently coerced or wrong.
3. sqlx's `query_as!` catches unknown columns and tables at build time (p2, p3), but not bind types (p1, p7 compile) or NOT NULL (p4, p6). SQLite DATETIME→NaiveDateTime inference rejects `SELECT *` into `DateTime<Utc>`, which forces per-query column overrides.
4. ActiveRecord: everything is runtime; hash conditions are type-coerced, unknown columns fail only at load, and lazy N+1 is the default unless `strict_loading`.
5. AR writes only changed columns plus updated_at and wraps each save in BEGIN/COMMIT. sqlx writes exactly what you type and has no change tracking.
6. Perf: sqlx through the default pool is not a floor on this box (b1 88.6 µs vs AR 59.4; b2 1148 vs 567). It wins on writes (b3 154 vs 546, b4 78 vs 350), and b5 is ≈ equal (14.5 vs 15.2 ms).
7. The diag shows the default `SqlitePool` adds about 40–70 µs per query over a single connection (pk 50–81 vs 9–26 µs), likely the default `test_before_acquire` ping (unverified as sole cause). The SQLite worker-thread row channel makes list throughput noisy under load.
8. AR feature matrix: everything is present except soft delete (no) and typed joined-select, pagination and SQLite UUID (partial). Raw SQL is available but dynamically typed.
9. AR test sizing: 11,422 static tests. Associations 2461, querying 2915, persistence/dirty 739, migrations 1077, transactions 153, callbacks 95, validations 142, other 3840.
10. sqlx reliability: 94 "Fixed" CHANGELOG bullets in the last 12 months (0.9.0 + 0.9.1) and 23 breaking changes in 0.9.0. CI runs real SQLite, PG 13/17, MySQL 8 and MariaDB ×5. The tests/mssql directory is dead: no driver, no CI job.

**Unverified:**
- git-based fix counts (both clones are depth 1)
- Rails CI databases (not in the clone)
- the 8.1.4.1 vs 8.2.0.alpha line-level differences
- the cause of the pool overhead (no `test_before_acquire(false)` rerun)
- the effect of lazy casting on AR speed
- the AR statement-cache code path
- whether the sqlx clone is identical to crates.io 0.9.1

All benches ran on a shared, loaded 4-core machine (load 3.5–4.4), so treat the µs numbers as ±30%.
