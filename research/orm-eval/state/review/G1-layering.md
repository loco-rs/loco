# G1 — Layering review of loco-orm

Scope: `loco-orm/src/**`, `loco-orm-macros/src/lib.rs`, `loco-orm/Cargo.toml`.
Intended layers: API (query, model, load, write, expr, scope, raw) > exec > driver > render > ast > types > error.
Import rules: sea-query only in `render/`, sqlx only in `driver/`.

How the claims were checked: I read the code, ran `cargo check -p loco-orm --tests` (it passes cleanly), and built a throwaway probe crate outside the repo against SQLite. Probe results are cited as P1–P8.

**Counts: 7 must-fix, 20 notes.**

## Summary of verified layering facts

- **sea_query is confined to `render/`.** No other module imports it, and no public signature names a sea_query type.
- **sqlx is confined to `driver/`.** `Pool`, `Conn`, `Tx` and `RowInner` sit in a private module, and `Row.0` is `pub(crate)`. No public signature exposes an sqlx type.
- **No std `MutexGuard` is held across an `.await` in exec.rs.** The tokio mutex in `TxCore` is held across awaits, which is the intended use.
- **`Db::transaction` futures are `Send`.** The UI test `ok_transaction_closure_send.rs` asserts this.

---

## Must-fix

### M1 — Cancelling a savepoint rollback silently commits the savepoint's work
- **Location:** `loco-orm/src/exec.rs:631-644` (`Savepoint::commit`, `Savepoint::rollback`) and `:647` (`Drop`).
- **Problem:** Both methods set `self.open = false` *before* awaiting the `RELEASE` / `ROLLBACK TO` statement. If the future is dropped mid-await (`tokio::time::timeout`, `select!`, a client disconnect in axum), the statement never runs. `Drop` then sees `open == false` and does not queue the rollback either.
- **Verified (P6):** I called `sp.rollback()` while a slow query held the transaction lock and cancelled it with a 1 ms timeout. After the outer commit, the savepoint's insert was persisted (row count went from 2 to 3).
- **Why it matters:** This is a cancellation-safety bug. A rollback the caller explicitly asked for turns into a commit. That is data corruption.
- **Fix:** Clear `open` only after the statement succeeds. Alternatively, keep a drop-guard during the await that re-queues `ROLLBACK TO` on cancellation. `commit` should do the same and re-queue a rollback, not a release.

### M2 — `set_rollback_only()` is ignored by `commit()`
- **Location:**
  - `loco-orm/src/exec.rs:526`: sets `rollback_only`.
  - `:536`: `Transaction::commit` never reads the flag.
  - `:569`: only the private `finish` checks it.
  - `:620` and `:631`: the savepoint guard's `commit` behaves the same way.
- **Problem:** A caller marks the transaction rollback-only, and an explicit `tx.commit()` commits anyway.
- **Verified (P5):** `tx.set_rollback_only(); tx.commit().await` raised the row count from 1 to 2.
- **Why it matters:** The flag exists so that lower layers can veto a commit. The public method ignores it, so the invariant is not upheld.
- **Fix:** In `commit()`, if `rollback_only` is set, roll back and return a dedicated error (e.g. `Error::RolledBack`). Route all commit paths through `finish`.

### M3 — `after_commit` callbacks registered inside a rolled-back savepoint still fire
- **Location:** `loco-orm/src/exec.rs:625-627`. A `TODO` there admits the gap.
- **Problem:** A callback registered in a savepoint is pushed onto the transaction-level list. When the savepoint rolls back, the callback is not removed.
- **Verified (P7):** A callback registered in a closure savepoint that returned `Err` still ran after the outer commit.
- **Why it matters:** Side effects run for work that never committed: emails, enqueued jobs, cache invalidation.
- **Fix:** Store callbacks per savepoint depth. On `ROLLBACK TO`, truncate the list to the length it had when the savepoint opened. On `RELEASE`, keep them.

### M4 — The public `write::insert` and `raw::execute` bypass the `Suits`/`Primary` write guard
- **Location:**
  - `loco-orm/src/write.rs:231`: `pub async fn insert<M, E: Executor>`, with no `Suits<M::Write>` bound. It is reachable as `loco_orm::write::insert` and through `__private` at `lib.rs:86`.
  - `loco-orm/src/raw.rs:43,53`: `RawSql::execute<E: Executor>` and `raw::execute`.
  - `loco-orm/src/exec.rs:387`: `Replica::__execute` writes to the *primary* pool.
- **Problem:** The macro-generated `create` correctly requires `E: Executor + Suits<Model::Write>`, but the free function it calls is public and unbounded. Raw writes accept any executor. Together, a `Replica` handle can write.
- **Verified:**
  - P3: `loco_orm::write::insert::<Thing,_>(…, &db.replica())` succeeded.
  - P3b: `raw::execute("DELETE …", &db.replica())` returned `Ok(1)`.
- **Why it matters:**
  - A public item lets users break the read/write invariant that the type system is meant to enforce.
  - With a real read replica, a "replica" executor that writes to the primary also breaks read-your-writes assumptions.
  - Once `MultiStatement` is used, the same gap will let multi-statement writes run outside a transaction.
- **Fix:**
  - Make `write::insert` `pub(crate)`, or add the `Suits<M::Write>` bound.
  - Have the macro call a bounded entry point.
  - Require `E: Primary` (or `Suits<SingleStatement>`) for `raw::execute`.
  - Make `Replica::__execute` return an error, or remove the write path from `Replica`.

### M5 — Arithmetic and operands drop the right-hand side's nullability, so NOT NULL is unsound
- **Location:**
  - `loco-orm/src/expr.rs:344-353`: `impl Operand for Expr<S,T,N>` discards `N`.
  - `loco-orm/src/expr.rs:796-802`: `arithmetic` returns `Expr<V::Out, X::Type, X::Null>`, the left side only.
  - `loco-orm-macros/src/lib.rs`: the column operator impls produce `type Output = Expr<R::Out, #ty, #null>`. The changeset setters bound `V: Present + Operand<…>` and ignore the operand's nullability.
- **Problem:** `NOT_NULL_col + NULLABLE_col` is typed NOT NULL. A nullable expression can also be assigned to a NOT NULL column.
- **Verified (P1):** Selecting `Thing::a + Thing::b` with `b` NULL type-checked as `i64` and failed at runtime with `Decode { "NULL in an expression typed NOT NULL" }`.
- **Why it matters:** The nullability tracking is a soundness promise. Here it fails at runtime on a path the types said was safe.
- **Fix:** Carry `N` through `Operand` (an associated `type Null`) and combine both sides with an `Or<N1,N2>` type-level join for arithmetic output. Setters on NOT NULL columns should require `Operand::Null = NotNull`.

### M6 — The public `from_node` constructors and `__private::Node` let users forge scope, type and nullability
- **Location:**
  - `loco-orm/src/expr.rs:49`: `Expr::from_node`.
  - `loco-orm/src/expr.rs:81` and `:90`: `Cond::from_node` and `Cond::node`.
  - `loco-orm/src/lib.rs:69-88`: `__private` re-exports `ast::{Node, BinOp}`.
  - All of these are `pub` with only `#[doc(hidden)]`.
- **Problem:** Any user can build `Cond::<Thing>::from_node(Node::column("others", …))` and attach it to a `Thing` query. No `Within` check applies, and an arbitrary SQL type or nullability can be asserted.
- **Verified (P4):** The forged condition compiled and failed at runtime with "no such column".
- **Why it matters:** `#[doc(hidden)]` is not a safety boundary. These are public items that let users break the scope and type invariants that the `Within<S,I>` / `NotNull` machinery exists to enforce.
- **Fix:**
  - Mark the constructors `unsafe fn`, or give them an unforgeable token parameter (`__private::Token`, with a private field and constructed only by macro-emitted code through a `const`).
  - Better: give the macro a narrower, safe surface, such as `Column::<M,T,N>::new(table, name)`, and keep `Node` out of `__private`.

### M7 — Changeset setters accept columns from another table
- **Location:**
  - The changeset setter generation in `loco-orm-macros/src/lib.rs`, around `:1455` and `:1473`. Each setter calls `self.__set(…)` with a bound `V: Present + Operand<module::ident, ty>` that never constrains `V::Out` to the model's scope.
  - `loco-orm/src/write.rs:274`: the public `Changes::__set` takes a raw `Node`.
- **Problem:** `t.change().name(Other::label).update()` type-checks.
- **Verified (P2):** That call compiled and failed at runtime with "no such column: others.label".
- **Why it matters:** The scope invariant is broken on the write path. On Postgres, a correlated or ambiguous name could resolve to a *different* column instead of erroring.
- **Fix:**
  - Add `V::Out: Within<Self::Scope, _>` (single-table scope) to the setter bound.
  - Make `Changes::__set` `pub(crate)` or token-gated, as in M6.

---

## Notes

### N1 — The savepoint pending queue is drained before it is executed
- **Location:** `loco-orm/src/exec.rs:444-462` (`take_pending`, `TxCore::fetch`, `TxCore::execute`).
- **Problem:** The whole queue of `ROLLBACK TO` / `RELEASE` statements is moved out first and then run one by one with `?`. If the first one fails, or the future is cancelled between them, the rest are lost.
- **Verified (P8):** This did not reproduce on SQLite, because the sqlite worker finishes a command once it is sent. It remains a code-level risk on Postgres and on the error path.
- **Fix:** Pop and execute statements one at a time, removing each only after it succeeds. On error, poison the transaction (`rollback_only`).

### N2 — Layering inversion: `types` depends on `driver`
- **Location:** `loco-orm/src/types.rs:12` (`use crate::driver::Row`), `:89` (`SqlType::decode(row: &Row, …)`) and `:306` / `:325` (`decode_required`, `decode_nullable`).
- **Problem:** `types` is meant to sit below `driver`. `write.rs:221` (`decode_returned`) and `query.rs` (`Projection::decode`) also reach into `driver::Row` directly.
- **Fix:** Define a small `RowAccess` trait in `types`. Have `driver::Row` implement it, so `types` depends on nothing above it.

### N3 — `Dialect` lives in `error.rs`
- **Location:** `loco-orm/src/error.rs:5`, re-exported from exec.
- **Problem:** `Dialect` is a driver/render concept placed in the bottom layer to dodge a cycle.
- **Fix:** Move it to `types` (or a tiny `dialect.rs`).

### N4 — The public `Executor` trait exposes the private `Statement` type
- **Location:** `loco-orm/src/exec.rs:136-139` (`__fetch`, `__execute`).
- **Problem:** The methods are hidden and the trait is sealed, so this is not exploitable. It is still a private-in-public smell and blocks a future unsealing.
- **Fix:** Move these methods to a crate-private supertrait or an extension trait.

### N5 — The marker traits `Suits<W>` and `Summable` are not sealed
- **Location:** `loco-orm/src/exec.rs:178` and expr.rs.
- **Problem:** Users can write `impl Suits<SingleStatement> for MyExec` or extend `Summable` to non-numeric types.
- **Fix:** Seal both, as `Executor` is.

### N6 — `driver::translate` hard-codes the error phase
- **Location:** `loco-orm/src/driver/mod.rs:238-261`, with a TODO at `:261`.
- **Problem:** `sqlx::Error::Io` is always mapped to `ConnectionLost { phase: AutocommitWrite }`. A read should be reported as `BeforeSend`/read, and a failure inside a transaction as `InTransaction`. The caller cannot tell whether a write may have been applied.
- **Fix:** Pass the phase in from exec, which knows whether it is in a transaction or doing a write.

### N7 — `Error` loses its source chain
- **Location:** `loco-orm/src/error.rs:338` (`impl std::error::Error for Error {}`, with no `source()`) and `driver/mod.rs` (other sqlx errors become `Database` built from `to_string()`).
- **Problem:** SQLSTATE codes, constraint names and the underlying error are flattened to a string.
- **Fix:** Store a boxed source plus a structured `code` / `constraint`, and implement `source()`.

### N8 — Errors carry empty or placeholder context
- **Location:**
  - `error.rs:279`: `Error::decode` uses model `""` and column `"#index"`.
  - `query.rs:662`: `Select::one` reports model `"row"`.
  - The `NotFound` raised in `model.rs` and in load.rs (`One::collect`) has no key.
  - `error.rs:268`: `in_column` is pub and `#[doc(hidden)]`, used to patch context afterwards.
- **Fix:** Thread the model and column into the decode sites. Include the key in `NotFound`.

### N9 — Dead code
- **Location:**
  - Error variants that are never constructed: `Phase::BeforeSend`, `Phase::InTransaction`, `TimeoutSource::Client`, `Irreversible`, `MigrationLocked`, `MigrationDirty` (error.rs).
  - `MultiStatement` is never used, because the macro always emits `type Write = SingleStatement` (`loco-orm-macros/src/lib.rs:773`).
  - `#[allow(dead_code)] fn disabled` (`driver/mod.rs:41`).
  - `#[allow(unused_imports)]` (`render/mod.rs:5`).
- **Fix:** Delete these, or wire them up (N6 would use the `Phase` variants).

### N10 — The "empty set" check is written in several places
- **Location:** `ast.rs:208` defines `SelectAst::is_empty_set`. The same `matches!(filter, Some(Node::Const(false)))` is repeated at `write.rs:365`, `write.rs:424` and `query.rs:55` (`count_rows`).
- **Problem:** The copies treat `limit == Some(0)` differently.
- **Fix:** Use one helper on the AST.

### N11 — Unique-key dedup is implemented three times
- **Location:** `model.rs` (`find_many`), `load.rs:228` (`Loaded::load`) and `load.rs:396` (`load_by_keys`).
- **Fix:** Move it into one `pub(crate) fn dedup_keys`.

### N12 — AND/OR can each be written three ways
- **Location:** expr.rs: `Cond::and`, `both()` and `BitAnd` (`&`), and likewise for OR.
- **Fix:** Pick one public spelling and deprecate the others.

### N13 — The `db_enum` macro duplicates `Error::decode` and reaches into `Row` getters
- **Location:** The `db_enum` decode in `loco-orm-macros/src/lib.rs` rebuilds the Decode error inline and calls `row.get_string`. Those getters are pub `#[doc(hidden)]` (`driver/mod.rs:316-350`).
- **Fix:** Have the macro call a single `__private::decode_enum::<T>(row, idx)` helper.

### N14 — The macro hard-codes `::loco_orm::__private`
- **Location:** `loco-orm-macros/src/lib.rs:617`, `806`, `1058`, `1114`, `1258`, `1289` and others.
- **Problem:** Generated code breaks if the crate is renamed in Cargo.toml or used only through a `loco-rs` re-export.
- **Fix:** Support a `#[model(crate = path)]` override, or resolve the crate name with `proc-macro-crate`.

### N15 — The generated column module's `use super::*` lets field names shadow crates
- **Location:** `loco-orm-macros/src/lib.rs:1034`, with `pub enum #ident {}` emitted per field at `:818`.
- **Problem:** A field named after a crate shadows that crate's path.
- **Verified:** `pub uuid: uuid::Uuid` fails with `error[E0223]: ambiguous associated type`.
- **Fix:** Generate field marker types with a non-colliding naming scheme (e.g. `__col_uuid`), or emit absolute paths for field types (`::uuid::Uuid` via `syn` path rewriting).

### N16 — `has_trait` matches generics by string search
- **Location:** `loco-orm-macros/src/lib.rs`, `head.to_string().contains("Loaded")`.
- **Problem:** Any type whose name contains "Loaded" is misclassified.
- **Fix:** Match on the `syn::Path` last segment.

### N17 — `loco_orm::Loaded` clashes with `Model::Loaded<L>`
- **Location:** `load.rs`. The public `struct Loaded<R,N>` (the relation preload) is re-exported at the crate root, while `Model::Loaded<L>` is an associated type with a different meaning.
- **Fix:** Rename the struct, e.g. `Preloaded` or `Preload`.

### N18 — Preload `IN` lists are unbounded
- **Location:** `load.rs` (`load_by_keys`).
- **Problem:** Large parent sets exceed the bind limits (SQLite 32766, Postgres 65535) and fail at runtime.
- **Fix:** Chunk the keys, e.g. 1000 per query.

### N19 — Several modules are oversized and do two jobs
- **Location:**
  - `loco-orm-macros/src/lib.rs`: 1778 lines. It covers model, relations, changesets, enums and scopes.
  - `expr.rs`: 838 lines. It covers expressions, operands, assignment, ordering and aggregates.
  - `exec.rs`: 674 lines. It covers pool and connect options as well as transactions and savepoints.
  - `query.rs`: 667 lines. It covers `Query` as well as `Projection`/`Select`/`Grouped`.
- **Fix:** Split along those seams, e.g. `exec/{pool,tx}.rs`, `expr/{ops,agg,order}.rs` and `query/{query,select}.rs`. Split the macro crate into modules.

### N20 — Minor API inconsistencies
- **Location:**
  - `Page.total` is `i64` while `total_pages` is `u64` (query.rs).
  - `pub type BoxFuture` and `PoolStatus` are pub in exec but not re-exported at the crate root.
  - `Between` renders `inner` twice in `render/mod.rs`, which duplicates binds for a parameterised inner expression.
  - `scope.rs` stops at 6 tables, with a TODO.
- **Fix:** Use `u64` for both page counts. Re-export the two types or make them crate-private. Render `Between` once (or document the duplicated binds). Extend the scope impls or document the limit.
