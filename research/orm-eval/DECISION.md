# Loco ORM strategy: decision

Written 2026-12-02 against Loco `d1d2689f`. It supersedes `ANALYSIS.md`: every performance and compile-time argument is dropped, Diesel is not a candidate, and the Toasty and Sea-ORM results are folded in.

Citation prefixes:
- `E/` = `/home/user/loco/research/orm-eval`
- `R/` = `/root/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f`
- `X/` = `/tmp/claude-0/-home-user-loco/69229850-1641-5808-a6b1-0555f9c79887/scratchpad/ext`

## 1. Recommendation

**Option 1: Loco owns the whole model layer, and sea-query 1.0.2 is a private SQL renderer underneath it.** Anchor the build on the ActiveRecord and Arel tests, which is the one useful idea in option 2.

Strongest reason: every correctness failure the probes found sat above the SQL AST, in the model and typing layer or in a from-scratch query compiler. None sat in sea-query or sqlx. Options 2 and 3 rewrite the layer that did not fail.

## 2. Scorecard

| Criterion | 1. Own model layer on sea-query | 2. From scratch on sqlx, ported reference | 3. From scratch on sqlx, fresh design |
|---|---|---|---|
| Developer experience | Set by the owned layer. Sea-ORM's typed `COLUMN` constants over the same sea-query turn p1 and p7 into compile errors (`E/sea-orm/data/p1t.build.txt`, `p7t.build.txt`). Message wording is Loco's to write. | Best measured: 5 of 7 probes fail to compile, with messages like "a `i64` column can't be compared with `&str`" (`E/laravel/probes/p1.err.txt:1`). That quality comes from `#[diagnostic::on_unimplemented]` on the column traits (`X/rust-framework/crates/database/src/model/column.rs:567,607`), not from owning the SQL writer. | Same ceiling as 2, with no reference to copy. Toasty: p4 is a runtime error, p5 a panic (`E/toasty/REPORT.md:278`). |
| High-level API | Owned, so identical to 2. A typed column wrapper over sea-query is proven: `NumericColumn<E>` with a `V: Into<Value> + NumericValue` bound (`R/sea-orm-2.0.4/src/entity/column/types.rs:17,119-123`). Scoping a condition to its model (p3) is unverified. | Laravel's own p3 compiles and fails at runtime, because `Condition` carries no model (`E/laravel/probes/p3.run.txt:1`; `expr.rs:1204`). Its p5 panics (`E/laravel/probes/p5.run.txt`). | Toasty's p3 compiles and runs wrong SQL (`E/toasty/probes/out/p3.txt`). |
| Robust, correct implementation | Reuses a renderer with 669 `#[test]`s (grep over `X/sea-query/src tests`). No wrong SQL in the scenario (`E/sea-orm/REPORT.md:299`). It is not bug-free: 8 rendering fixes sit unreleased (`X/sea-query/CHANGELOG.md:80-95`). | Must rewrite the renderer. Laravel's is 1,627 + 2,093 lines (`compile.rs`, `expr.rs`), 8 weeks old, with fixes such as "Fix MySQL JSON null checks with binary collations" (`E/laravel/REPORT.md:185`). | Same rewrite with no oracle. Toasty has 199 `todo!()` and "recent fixes for queries that silently dropped predicates" (`E/toasty/REPORT.md:228,283`). |
| Features | SQL-level features come free: ON CONFLICT, subqueries, window, CASE, DDL for three dialects (`R/sea-query-1.0.2/src/expr/enum.rs:21-38`; `E/sea-orm/REPORT.md:245,250`). Model-level features (polymorphic, soft delete, timestamps, validations) must be built in every option. | Laravel has the broadest ActiveRecord-style list, but it is missing soft delete, optimistic locking, composite keys, counter cache and rollback (`E/laravel/REPORT.md:150-176`). Every SQL feature was hand-built. | Toasty has `count()` only and no group/having (`E/toasty/REPORT.md:197`). |
| Reliability | sea-query is 1.0.x and its CI runs examples and binder tests against MySQL, MariaDB and Postgres services (`X/sea-query/.github/workflows/rust.yml:279-439`). Sea-ORM above it has 561 tests on 4 engines (`E/sea-orm/REPORT.md:186-204`). | 385 ORM tests, default `sqlite::memory:`, 75 targeted Postgres/MySQL/MariaDB tests (`E/laravel/REPORT.md:210-212`). The project is 2 months old. | Toasty is pre-1.0, went 0.2 to 0.11 in about 6 months, and has 153 fix commits (`E/toasty/REPORT.md:283`). |

sqlx sits under all three, so it does not separate them. It has 727 tests, CI on real SQLite, Postgres, MySQL and MariaDB, and 94 "Fixed" entries in 12 months (`E/sqlx-raw/REPORT.md:83-95,138-141`).

### Do options 2 and 3 collapse?

**Yes, as architecture.** Laravel for Rust is not a port of Eloquent's API or tests:
- The clone contains zero mentions of "eloquent" (`grep -rli eloquent X/rust-framework --exclude-dir=.git` returns 0).
- It has no sea-query or Diesel in `Cargo.lock` (grep count 0).
- It replaced string `where` clauses with typed `Column<M, T>` and `filter(a & b)` (`model/column.rs:101,162`).
- It dropped lazy loading (`docs/model-relationships.md:86`).
- Its builder tests are its own SQL-string assertions (`tests/database_query_builder.rs:39-42`).

What it kept from Laravel is vocabulary and the feature list: `with`, `morph_*`, `belongs_to_many`, `chunk`, `upsert`, factories. That is option 3 with a feature checklist.

The only real separator is the one you named: whether an external, countable test suite defines "done". That separator is independent of the foundation, so option 1 can use it too. The decision therefore has two axes: who owns AST and rendering (1 against 2/3), and whether there is an external anchor (2 against 3). I recommend option 1 with option 2's anchor.

## 3. Does a tight ORM need the whole stack?

**No, not on the criteria in scope.** Here is each observed failure and the layer it lived in:

| Failure | Layer | Citation |
|---|---|---|
| Sea-ORM p1 and p7 compile; p7 silently returns `[]` | Sea-ORM entity layer: `ColumnTrait::gt<V: Into<Value>>` | `R/sea-orm-2.0.4/src/entity/column.rs:13-21,135-138`; `E/sea-orm/data/p7.run.txt` |
| The same p7 is silently wrong in raw sqlx and in ActiveRecord | The database (SQLite stores timestamps as TEXT) plus no typed column | `E/sqlx-raw/REPORT.md:29`; `E/activerecord/REPORT.md:19` |
| Sea-ORM p5d: unloaded relation reads as empty | Sea-ORM relation type | `R/sea-orm-2.0.4/src/entity/compound/has_many.rs:48-69`; `E/sea-orm/data/p5d.run.txt` |
| Sea-ORM p6b: public `set` panics | Sea-ORM ActiveModel | `E/sea-orm/data/p6b.run.txt` (`active_model.rs:45`) |
| Sea-ORM p4: missing `title` is a runtime NOT NULL error | Sea-ORM ActiveModel | `E/sea-orm/REPORT.md:71` |
| Laravel p3: runtime 500 | Owned condition type, not scoped to a model | `E/laravel/probes/p3.run.txt` |
| Laravel p5: panic through `Deref` | Owned relation type | `X/rust-framework/crates/database/src/model/loaded.rs:487-496` |
| Laravel p0: panic outside app scope | Owned connection lookup (task-local) | `X/rust-framework/crates/core/src/context/mod.rs:31`; `E/laravel/REPORT.md:47` |
| Toasty p3: wrong SQL, 0 rows, no error | Owned query compiler | `E/toasty/probes/out/p3.txt` |

Three conclusions follow:
- **Nothing failed in sea-query or sqlx.** The two stacks that own everything above the driver, Laravel and Toasty, produced the panics and the only silently wrong SQL.
- **Owning the stack did not change the internal shape.** Laravel's own builder also binds through a `Value` enum (`db/neutral/value.rs:47`) and decodes by column name (`E/laravel/REPORT.md:91-93`).
- **Sea-ORM cannot be configured into correctness.** The compact format gets p5 right (compile error E0609, `E/sea-orm/data/p5.build.txt`) and p1/p7 wrong; the dense format is the reverse. That is the argument for owning the model layer. It is not an argument for owning the renderer.

The earlier case in `ANALYSIS.md` §4.8 for owning down to the driver rested on bind and decode cost and compile time. Those are out of scope and are not used here.

### Is a typed API over sea-query possible without string leaks?

Yes, with four known leak points that must be fenced off:
- **Values** are a closed enum with typed variants (`R/sea-query-1.0.2/src/value.rs:241`). `SqlWriter::push_param` accepts only `Value` (`src/prepare.rs:6-7`). Type safety therefore has to be enforced at the facade, as Sea-ORM's typed columns do.
- **Identifiers** are `DynIden(Cow<'static, str>)`, and `&'static str` and `String` both convert to it (`src/types/iden/core.rs:40,74,104`). Macro-generated constants keep strings out of user code.
- **`Expr` is `#[non_exhaustive]`** with string variants `Custom` and `CustomWithExpr` (`src/expr/enum.rs:20-38`). Loco cannot add AST nodes; the only extension is `Expr::cust*` or an upstream patch.
- **Unsupported dialect constructs panic**, for example `panic!("Mysql does not support FULL OUTER JOIN")` (`src/backend/mysql/query.rs:207`). The crate has 67 `panic!` and 23 `unimplemented!`.

### Where to cut

| Layer | Decision | What |
|---|---|---|
| Model macro, typed columns, conditions, query type, relations and loading, create/update shapes, row decoding, errors, executor trait | **Own** | New Loco crate. Public API exposes no `sea_query`, `sea_orm` or `sqlx` type. |
| DML AST and SQL rendering | **Borrow, private** | `sea-query` 1.0.2, confined to one internal module. |
| Bind conversion `Value` to sqlx | **Borrow** | `sea-query-sqlx` 0.9.1, or Sea-ORM's executor during coexistence. |
| Execution during coexistence | **Borrow** | Sea-ORM `ConnectionTrait::query_all_raw` (`R/sea-orm-2.0.4/src/database/connection.rs:20-49`) and `QueryResult::try_get_by_index` (`src/executor/query.rs:163`). `AppContext.db` is a `DatabaseConnection` (`/home/user/loco/src/app.rs:266`), so apps keep one pool and one transaction. |
| DDL and migrations | **Borrow, unchanged** | `sea-orm-migration` (which depends on sea-orm, `R/sea-orm-migration-2.0.4/Cargo.toml:139`). Loco's `src/schema.rs` is 1,114 lines on top of it. |
| Driver, pool, protocol | **Borrow** | sqlx 0.9. |
| Escape hatch | **Explicit module** | One named module that hands out sea-query for queries the typed API cannot express. |

Hiding sea-query makes the choice reversible. Replacing the renderer with an owned Arel port later is an internal change checked by the same conformance suite.

## 4. Guardrails

Each rule is a CI check.

**Types, not strings**
1. A trybuild case per probe p1–p7 plus variants, with stderr snapshots committed. Laravel already has 34 `compile_fail` doctests in its database and macro crates (grep), but no trybuild suite.
2. Public-API scan from rustdoc JSON, which Loco already produces for `skills/loco/api-index.md`. It fails on `sea_query::*`, `sea_orm::*`, `sqlx::*`, `dyn Any`, or a `&str`/`String` parameter in a column, table or relation position.
3. clippy `disallowed-methods` and `disallowed-types` in the model crate: `Expr::cust*`, `Alias::new`, and `Value` construction are allowed in exactly one module.
4. No coercion. Tests that assert Ruby coercion become compile-fail tests. ActiveRecord's `where(votes: "ten")` binds NULL and returns `[]` (`E/activerecord/REPORT.md:13`).

**No Ruby idioms**
5. No ambient state: a grep gate on `task_local!`, `thread_local!` and static connections. Every call takes `&impl Executor`.
6. No lazy loading and no `Deref` on relations. An unloaded read is either a compile error or a `Result`; it never panics and never reads as empty.
7. One method returning `Result` per operation. No `save`/`save!` pairs, no `nil`, no dynamic finders, no callbacks on the model trait by default.

**No ball of mud**
8. One-way layer dependencies, checked by a test: model → query → render → sea-query.
9. Deny `clippy::panic`, `unwrap_used`, `expect_used`, `todo`, `unimplemented` in the runtime crate. Laravel has 27 `panic!` and 64 `.expect(` (`E/laravel/REPORT.md:195-198`).
10. sea-query's dialect panics must be unreachable. The facade checks capability and returns `Err`, with a test per dialect per construct.
11. Differential test: run the BRIEF scenario through `E/activerecord/scenario.rb` and the Rust layer and diff `out.json`.

### How Arel's layering maps

| Arel / ActiveRecord | Rust | Owner |
|---|---|---|
| `Relation` (composable, lazy) | `Query<M>`, with explicit execution | Loco |
| `Attribute` plus runtime type caster (`X/rails/activerecord/lib/arel/table.rb:122-127`) | `Column<M, T>`; the caster disappears into the type | Loco |
| Nodes and managers | `SelectStatement`, `Expr` | sea-query |
| Visitors per dialect | `QueryBuilder` backends | sea-query |
| Collector (`add_bind`, `to_sql.rb:793`) | `SqlWriter::push_param(Value)` | sea-query |

Three things do not map:
- Arel nodes are open classes; sea-query's `Expr` is closed.
- `Arel.sql`/`SqlLiteral` is a `String` subclass (`nodes/sql_literal.rb:5`); its equivalent `Expr::cust` is banned outside the escape hatch.
- Load-on-enumeration is not ported.

Arel is also private API in Rails (`module Arel # :nodoc: all`, `nodes/node.rb:3`). That supports hiding the AST.

## 5. The anchor

| Target | Count | Use |
|---|---|---|
| Probes p1–p7 and variants | 7 plus variants | Compile-fail contract |
| BRIEF scenario | 10 operations | Differential against ActiveRecord's `out.json` |
| Arel tests | 754 cases in 61 files | SQL-string conformance for rendering on 3 dialects |
| ActiveRecord tests, in scope | 6,505 | Behaviour conformance |
| ActiveRecord tests, out of scope | 4,917 | Not ported |

- **Arel count.** `grep -rcE "^\s*(it|test) ['\"]|^\s*def test_"` over `X/rails/activerecord/test/cases/arel` gives 754. By the same pattern `to_sql_test.rb` has 133, `postgres_test.rb` 45, `mysql_test.rb` 25 and `sqlite_test.rb` 8.
- **In-scope ActiveRecord areas** (`E/activerecord/REPORT.md:64-70`): associations 2,461; querying 2,915; persistence and dirty tracking 739; transactions 153; validations 142; callbacks 95.
- **Out of scope:** migrations 1,077 (they stay on sea-orm-migration); adapters and pools 2,099; the rest 1,741.
- The total is 11,422 static tests in 451 files (`E/activerecord/REPORT.md:58`). The count is static, and shared modules run in several classes.

**Porting without importing Ruby semantics.** Keep a manifest with one row per source test and exactly one status:
- `ported`: same fixtures, same observable result (rows or SQL), written with the typed API.
- `ported-as-compile-fail`: the Ruby test asserts coercion, a missing column, or a wrong type.
- `not-applicable` with a reason code: lazy load, dynamic finder, string or hash condition, STI, `default_scope`, ambient connection, implicit transaction.
- `deferred`, with the feature it waits on.

An agent ports the fixtures and the expected result, never the Ruby call shape. The loop metric is the percentage triaged and the percentage of `ported` passing per dialect.

## 6. Staged plan

**Now, whichever option wins**
- Check the p1–p7 probes into Loco CI against the starter's generated models, pinned to today's outcomes, and run them on Postgres as well.
- Do not flip the generator to `--entity-format dense`. The flag exists (`R/sea-orm-cli-2.0.4/src/cli.rs:173`; `R/sea-orm-codegen-2.0.4/src/entity/writer.rs:198`) and Loco does not pass it (`/home/user/loco/src/db/entities.rs:18-30`). It fixes p1 and p7 but trades the compact format's p5 compile error for silently empty relations.
- Commit the conformance manifest skeleton with all 754 + 6,505 rows untriaged.

**Stage 1: spike**
- Build the owned model crate for the BRIEF scenario on SQLite and Postgres through Sea-ORM's `ConnectionTrait`.
- Gate G1, all required:
  - The 10 scenario values equal `E/activerecord/out.json`.
  - No probe is silent or panics, and at least 6 of 7 are compile errors whose first line names the column and the type.
  - p5 is a compile error or a `Result`.
  - The API scan shows no borrowed types.
- No-go: p3 scoping or the p5 design cannot be made to compile with readable errors.

**Stage 2: rendering conformance**
- Triage all 754 Arel cases; run the `ported` ones on SQLite, Postgres and MySQL.
- Gate G2: 100% triaged; 100% of `ported` pass; the share needing `Expr::cust*` or an upstream patch is counted.
- This gate measures the option 1 against option 2 question directly.

**Stage 3: behaviour conformance**
- Work the in-scope areas in this order: persistence 739; querying 2,915; associations 2,461; transactions 153; validations and callbacks 237.
- Gate G3 per area: 100% triaged; `ported` green on all three engines; zero new public panics.

**Stage 4: Loco integration**
- Move generators, starter and skills over; Sea-ORM entities keep working beside the new layer on the same connection.
- Gate G4: the starter's `users.rs` (382 lines today) is rewritten with no `sea_orm` import, and the Loco test suite is green. There are 221 `sea_orm` references under `/home/user/loco/src` to migrate.

## 7. Risks and what would flip the decision

**Risks**
- sea-query's closed `Expr` blocks a needed node. The only outs are a string `cust` or an upstream patch.
- sea-query has rendering bugs of its own (8 unreleased fixes), and Loco inherits its release cadence.
- The Sea-ORM clone shows 186 commits since 2026-06-07 (`E/sea-orm/REPORT.md:266`); maintainer concentration is unverified.
- `Value` is closed. A user type must map to an existing variant.
- Two model APIs exist in Loco during transition.
- The AR test count is static, so real porting effort per area is unknown until triage.
- Polymorphic relations are where typing slips back to runtime. In Laravel for Rust the public API is typed (a `morph_to` target is a closed enum of models, decoded from the type and id columns), but the eager loader underneath stores each variant's query as `dyn Any` keyed by `TypeId` and gets it back with `downcast_ref().expect(..)` (`X/rust-framework/crates/database/src/model/morph.rs:366-369,815,866-871`). That is a panic path held shut only by an internal invariant. Loco's design must keep the closed-enum surface and replace the `TypeId` map with per-variant typed fields generated by the macro; guardrail 9 (no `expect`) then catches any regression.

**Flip to option 2 (owned renderer, ported from Arel's 5,131 lines) if:**
- G2 shows more than about 10% of in-scope Arel cases need `Expr::cust*` or an upstream change. The threshold is my judgement; set it before running.
- A sea-query rendering bug blocks a `ported` test and cannot be worked around inside the private module.
- Postgres probes show the `Value` path loses type information that produces wrong results, not just errors.
- Conformance failures cluster in rendering, not in the model layer, reversing the table in section 3.

**Nothing in the evidence supports option 3.** It is option 2 without the oracle, and Toasty is what that looks like.

## 8. Claims I could not verify

- That a model-scoped condition (p3) and a type-state loaded relation (p5) compile over sea-query's `Expr` with readable errors. Nothing was compiled. The proven fallback for p5 is the compact-format shape: no relation field, loaders return tuples.
- p1 and p7 behaviour on Postgres or MySQL for any stack. All probes ran on SQLite.
- Whether Laravel for Rust was looped against Eloquent's PHP tests privately. The repository shows no trace; the 1,802 of 2,369 Amp commits I confirmed with `git log --format=%an`.
- Whether sea-query's own 669 tests execute SQL. They appear to be string assertions; live databases are used by the examples and the sqlx binder tests in CI.
- Whether clippy `disallowed-methods` can ban trait methods such as `ColumnTrait::gt` in generated apps.
- Reachability of sea-query's 67 `panic!` from a typed facade. Many are `Value` unwrap helpers; I did not audit each.
- Fix-commit volumes for sqlx, Rails and sea-query: all three clones are shallow.
- All sizing. I give no effort estimate; the reference sizes are Laravel's 44,767 ORM lines and Arel's 5,131.
- Toasty's `todo!()` count is 199 in the report's five crates; my grep over all of `X/toasty/crates` gives 239. I did not check which are reachable.
- Sea-ORM maintainer concentration (the first pass said 123 of 186 commits by one person; I did not re-derive it).
- That polymorphic eager loading (`morph_to` over N target models, each with its own nested loads) can be generated with per-variant typed fields and no `dyn Any`, with readable compile errors. Nothing was compiled; the Laravel for Rust code shows the runtime-typed version only.

## Addendum, 2026-12-02: the "Laravel rewrote itself in Rust" post

A post by \@ihxnnxs (x.com/ihxnnxs/status/2127921376707166231) reran Laravel's benchmark with Symfony 8.2, Swoole and Doctrine scalar hydration and matched Laravel Rust's ~1,990 RPS (Laravel PHP: 137). Its argument, that architecture carried across a language rewrite stays slow, is about performance, which this decision leaves out. Its source claims check out against the clone at 3693a2dc: soft delete exists only as a schema helper (`crates/database/src/db/schema/blueprint.rs:333`, no model behaviour); the service container resolves by `TypeId` and downcast (`crates/core/src/container/services.rs`, 13 uses); relations load as separate queries, as ActiveRecord's `preload` does. The one finding that bears on this decision is the polymorphic-relation risk now listed in section 7. It does not change the recommendation.
