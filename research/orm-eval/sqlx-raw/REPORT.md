(Saved by the lead from the sqlx-raw+activerecord agent's hand-back.)

# REPORT — `$BENCH/sqlx-raw` (floor: hand-written SQL, sqlx 0.9.1)

**Version.** crates.io `sqlx = "=0.9.1"` (`sqlx-raw/Cargo.toml`). This matches the workspace version in `ext/sqlx/Cargo.toml:31` and the sqlx in loco's `Cargo.lock` (0.9.1). The clone is shallow (1 commit, 2026-11-24), so I could not verify that it is byte-identical to the 0.9.1 tag. sqlx source citations below refer to `~/.cargo/registry/src/*/sqlx-*-0.9.1/` (the compiled code).

**Commands.** All run in `sqlx-raw/`:
- scenario: `cargo run --bin sqlx-raw-bench > out.json`
- bench: `cargo run --release --bin bench > bench.json`
- probes: `cargo build --example pN|mN`
- macro probes need `DATABASE_URL=sqlite://$BENCH/sqlx-raw/data/schema.db` (a migrated copy).

All 10 ops produce the expected results:
- filter [B1, A2]
- count {alice: 3, bob: 1}
- paginate [A3, B1], total 4
- txn leaves 0 rows
- delete leaves 3

## 1. What the user writes per table
- **Model:** one `#[derive(FromRow)]` struct per table (`src/models.rs:3-21`; User is 6 lines, Post is 10).
- **Schema:** hand-written SQL in `migrations/0001_init.sql` (19 lines for both tables).
- **SQL:** every query is hand-written SQL in `src/scenario.rs`.
- **Generated:** only the `FromRow` impl. It is generated from the struct, which is the only "source of truth" in Rust. Nothing ties the struct to the schema at compile time except the `query!` macros (see §2).

## 2. Compile time vs runtime (probes; full output in `probes/results/`)

| probe | runtime `query_as` + bind | `query_as!` macro (checks the SQL against the DB at build time) |
|---|---|---|
| p1 votes vs "10" | compiles, **silently "correct"** `[A2,A3,B1]` (SQLite type affinity coerces '10') | **compiles** (`m1`), same result. SQLite bind parameters are not type-checked |
| p2 column `subject` | runtime `SqliteError { code: 1, message: "no such column: subject" }` | **compile error**, 17 lines: `error: error returned from database: (code: 1) no such column: subject` |
| p3 users.email, no join | runtime `no such column: users.email` | **compile error**, 17 lines: `error: error returned from database: (code: 1) no such column: users.email` |
| p4 insert without title | runtime `code: 1299, NOT NULL constraint failed: posts.title` | compiles; same runtime error (`m4`) |
| p5 unloaded relation | not expressible: there is no relation concept. `post.user` fails with `error[E0609]: no field \`user\` on type \`Post\`` (10 lines) | same E0609 (10 lines) |
| p6 NULL title | `.bind(None::<String>)` compiles; runtime NOT NULL constraint failed (the `Post.title: String` field itself cannot hold None) | `query!(.., None::<String>)` **compiles**; same runtime error (`m6`) |
| p7 timestamp vs int | compiles, **silently wrong**: `[A1,A2,B1]` (in SQLite every INTEGER sorts below TEXT) | **compiles** (`m7`), same silent wrong result |

Macro friction, both confirmed:
- `query_as!(Post, "SELECT * ...")` does not compile (41 lines): `error[E0277]: the trait bound \`Option<DateTime<Utc>>: From<Option<NaiveDateTime>>\` is not satisfied`. The macro infers SQLite `DATETIME` as `NaiveDateTime` first (`sqlx-sqlite-0.9.1/src/type_checking.rs:35-42`). You must list every column with an override such as `published_at as "published_at: DateTime<Utc>"`, in every query. A `const` cannot be used because the macro needs a literal (`probes/m0.rs`).
- `RETURNING *` infers `id` as nullable: `error[E0277]: the trait bound \`i64: From<Option<i64>>\`` (58 lines; `probes/results/m4.selectstar.build`). It needs `id as "id!"`.

## 3. Relations
None. Eager loading is written by hand:
- users with posts = **2 statements**: `SELECT * FROM users ORDER BY id`, then `SELECT * FROM posts WHERE user_id IN (?, ?) ORDER BY title`. The IN list is built with `QueryBuilder::separated` (`src/scenario.rs:138`). Grouping happens in Rust.
- posts with email = **1 JOIN** (`:159`).
- Total for the op: 3 statements (`out.json` `sql.eager`).
- Unloaded access cannot happen (E0609, see p5).

## 4. Connection
Passed explicitly as `&SqlitePool` or `&mut *tx` (any `SqliteExecutor`; `src/scenario.rs:30`). There is no global.

## 5. Writes
Explicit SQL. With no change tracking, the author chooses the columns: `UPDATE posts SET title = ? WHERE id = ?` (`out.json` `sql.update`, `src/scenario.rs:125`). Timestamps are never set automatically; the scenario uses fixed 2026-01-01.

## 6. Row decoding
- Each row is copied into owned values: `SqliteRow::current` `sqlite3_value_dup`s every column into `Box<[SqliteValue]>` (`sqlx-sqlite-0.9.1/src/row.rs:31-52`).
- On the SQLite worker thread, each row is sent over a bounded flume channel (`connection/worker.rs:166-210`, `:407`; default `row_channel_size: 50`, `options/mod.rs:216`).
- The derived `FromRow` calls `row.try_get("<field name>")` for each field (`sqlx-macros-core-0.9.1/src/derives/row.rs:107`). That is a `HashMap<UStr, usize>` lookup per column per row (`row.rs:18,69-75`).
- So there is no Value map, but there is a per-row heap copy, a string-keyed index, and a cross-thread channel hop.

## 7. Dynamic representations on the hot path
- Bind arguments: `Vec<SqliteArgumentValue>` enum (`sqlx-sqlite-0.9.1/src/arguments.rs:13-29`).
- Encode errors are boxed `BoxDynError`.
- Column lookup by name (see §6).
- The statement cache is on by default.

## 8. Migrations, async, backends
- Migrations: `sqlx::migrate!("./migrations")` embeds the SQL files at compile time and creates `_sqlx_migrations` (`out.json` `sql.migrate`).
- Async only (tokio here). SQLite is run on a dedicated OS thread per connection (`worker.rs:108-115`).
- Backends: Postgres, MySQL/MariaDB, SQLite (crates in the clone).

## 9. Size
- `find <dir> -name '*.rs' | xargs cat | wc -l` in ext/sqlx: sqlx-core 17,764, sqlx-sqlite 10,689, sqlx-postgres 21,007, sqlx-mysql 9,240, sqlx-macros-core 4,532, sqlx-macros 101, src 1,412. **Total 64,745.**
- One proc-macro crate: `sqlx-macros` (`sqlx-macros/Cargo.toml:12`).
- `Cargo.lock` of sqlx-raw: **166 packages** (`grep -c '^name = ' Cargo.lock`).

## 10. Tests
- `grep -rhoE '#\[(sqlx(_macros)?::test|tokio::test|async_std::test|test)\b' --include='*.rs' .` gives: 347 `sqlx_macros::test`, 51 `sqlx::test`, 320 `test`, 8 `tokio::test`, 1 `async_std::test`. **Total 727.**
- Per directory: tests/sqlite 129, tests/postgres 154, tests/mysql 82, tests/any 12, tests/mssql 17. There is no mssql driver crate and no mssql job in `sqlx.yml` (`grep -c mssql` → 0), so those tests are dead.
- The count is static; `test_type!` macros (37 uses in `tests/sqlite/types.rs`) expand into more tests.
- CI is `.github/workflows/sqlx.yml`, with a real backend per job:
  - `sqlite:` (`:134`), bundled and unbundled, `DATABASE_URL: sqlite:tests/sqlite/sqlite.db` (`:175`)
  - `postgres: [17, 13]` (`:260`)
  - `mysql: [8]` (`:489`)
  - `mariadb: [verylatest, 11_8, 11_4, 10_11, 10_6]` (`:728`)
  - plus ssl/isolated variants
  - Unit tests per crate: `cargo test -p sqlx-core/-p sqlx-mysql/-p sqlx-postgres/-p sqlx-sqlite` (`:83-117`).

## 11. Friction
- The `query_as!` friction in §2 (DATETIME → NaiveDateTime, nullable `RETURNING` ids, no `SELECT *`).
- IN-lists need `QueryBuilder`; SQLite cannot bind arrays.
- In 0.9, a dynamic SQL `String` must be wrapped in `AssertSqlSafe` (`sqlx-core-0.9.1/src/sql_str.rs:47-114`). I avoided it.
- `BEGIN` / `ROLLBACK` / `COMMIT` are **not** emitted on the `sqlx::query` log target: the worker runs them with `conn.handle.exec` (`worker.rs:238-240`). So `out.json` `sql.txn` shows no transaction statements, and the migration transaction is invisible too.
- SQL capture: a `tracing_subscriber` Layer on target `sqlx::query` (fields `summary` and `db.statement`, `sqlx-core-0.9.1/src/logger.rs:94-150`; `src/sqllog.rs`).
- A pool reconnect `PRAGMA journal_mode = WAL; ...` shows up under `seed`.
- Everything in the scenario was expressible.

## 12. LOC
After rustfmt (`wc -l`):
- `src/scenario.rs` **242**
- `src/models.rs` **21**
- `migrations/0001_init.sql` 19
- supporting files: `main.rs` 24, `lib.rs` 18, `sqllog.rs` 51

## Bench (`bench.json`, release, µs/op, median of 5)
The 4-core box was shared with other agents' builds and benches, at load ≈ 3.5–4.4.

| | b1 find pk | b2 list 100 | b3 insert | b4 update 1 col | b5 eager 100 users |
|---|---:|---:|---:|---:|---:|
| final run | **88.6** | **1148** | **153.7** | **78.1** | **14,536** |
| earlier runs, same code | 87.8–91.6 | 1353–1461 | 137–156 | 108–120 | 14,918–17,088 |

- b4: the post is loaded once; each op is one `UPDATE posts SET votes=? WHERE id=?`.
- b5: 2 statements plus grouping in Rust.
- After b3, untimed, `DELETE FROM posts WHERE id > 1000` restores 100×10. Without it, b3's 25k inserts for user 1 broke b5 (first attempt panicked: `left: 25010, right: 10`).

**Pool vs connection breakdown** (`src/bin/diag.rs`, release, current_thread runtime; `diag.json` + `diag_runs.txt`, 6 runs):

| op | via `SqlitePool` | via one `SqliteConnection` |
|---|---:|---:|
| find by pk | 50–81 µs | 8.7–25.8 µs (usually 9–14) |
| `SELECT 1` | — | 4–12 µs |
| list 100 posts | 537–1551 µs | 460–1374 µs |
| list 100 posts, timestamps decoded as String | — | 346–1284 µs |

- The pool adds about **40–70 µs per query**. With the sqlx default `test_before_acquire: true` (`sqlx-core-0.9.1/src/pool/options.rs:149`), every acquire runs `conn.ping()` (`pool/inner.rs:486-488`), an extra round trip to the worker thread. That this is the main cause is **likely but unverified**: I did not re-run with `test_before_acquire(false)`.
- list-100 figures vary 3× between runs because of the per-row cross-thread channel under CPU contention. Parsing chrono timestamps is not the dominant cost.
- So the sqlx "floor" through the default pool is **slower than ActiveRecord on reads** on this box: b1 88.6 vs 59.4 µs, b2 1148 vs 567 µs. Through a single connection it is far faster (pk ≈ 9 µs).

## 14. Reliability evidence (sqlx)
**Bug-fix volume.** `git log` cannot answer this: the clone is shallow (`git rev-list --count HEAD` → 1, `is-shallow-repository` → true), so the commit count is **unverified**. From the CHANGELOG, both releases fall in the last 12 months:
- 0.9.1 (2026-11-17): **41** `### Fixed` bullets
- 0.9.0 (2026-05-06): **53** `### Fixed` bullets
- Total **94**; 20 of them mention sqlite.
- Command: `awk 'NR>=a&&NR<=b' CHANGELOG.md | awk '/^### Fixed/{f=1;next} /^###|^## /{f=0} f&&/^\* /{n++}END{print n}'` with ranges 8–164 and 165–536.
- 0.9.0 also has **23 `### Breaking`** bullets.
- Examples: `#4205 bugfix: streamline and fix AnyQueryResult::last_insert_id() for SQLite`; `#4289 fix(pool): prevent num_idle underflow that wedges maintenance in a CPU spin` (CHANGELOG.md:57-60).

**Markers.** Command: `grep -rE '<pat>' --include=*.rs <dir> | wc -l`.

| crate | `todo!(` | `unimplemented!(` | `panic!(` | `unreachable!(` | FIXME/XXX/HACK | TODO |
|---|---:|---:|---:|---:|---:|---:|
| core | 3 | 26 | 10 | 1 | 4 | 9 |
| sqlite | 1 | 0 | 9 | 1 | 0 | 2 |
| postgres | 1 | 0 | 6 | 7 | 8 | 13 |
| mysql | 1 | 0 | 0 | 0 | 1 | 3 |
| macros-core | 0 | 0 | 2 | 1 | 0 | 0 |

- The 14 `unimplemented!` in `pool/inner.rs:670+` are a test `StubBackend`.
- The core `todo!`s are in doc examples (`decode.rs:32,37`, `raw_sql.rs:90`).
- The one real `todo!` is `SqliteTestSupport::snapshot` (`sqlx-sqlite/src/testing/mod.rs:30`), test-fixture API.
- The sqlite `panic!`s are FFI invariant checks, e.g. `statement/handle.rs:434 SQLITE_MISUSE => panic!("misuse!")` and `type_info.rs:84` unknown type code.

**Per-backend testing:** see §10. Every backend runs against a real server in CI, with per-backend test targets (`Cargo.toml:310-356` sqlite-*).

**Correctness issues hit:**
- No wrong SQL or panics from sqlx.
- Silent wrong results came from SQLite semantics passing through unchecked (p1 and p7, both APIs, including the "checked" macros).
- Instrumentation gap: transaction statements are missing from the query log (§11).
- The macro type inference (§2) stopped correct code from compiling; it did not produce wrong code.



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
