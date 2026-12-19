# Driver future-size handoff (branch `claude/orm-unit-perf-pg`)

Head: 47cd1d9b6 (bf6d47949 merged with integration b12ad6ba9). F6 = 144,065.

## What changed

Release builds do not share generics, so every downstream crate generated its own copy of the driver's `async fn` bodies. The driver entry points are now plain `#[inline(never)]` functions that return `Fut<'_, T>` (`Pin<Box<dyn Future + Send>>`, from `driver/slots.rs`). Each body is a `Box::pin(async move { .. })` block.

A boxed future pays a heap allocation. The rule is to keep each boxed future at or under about 1 KB: above glibc's tcache limit (a 1032-byte request), every allocation takes the slow `_int_malloc` and free path.

How the futures are kept small:

- **The Postgres driver calls the executor's own boxed future.** `postgres::fetch`, `fetch_first` and `execute` call `executor.fetch_all(query)`, `fetch_optional(query)` and `execute(query)` directly, before the `async` block. sqlx's `Query::fetch_all` wrapper would hold the 160-byte query several times over.
- **Wrappers take the work by `Pin<&mut F>`.** `bounded` and `warnings::watch` take it this way and callers use `std::pin::pin!`. A future passed by value is stored twice: once as an upvar and again as the awaitee.
- **No scrutinee lives across an `await`.** Use `if let Some(..) = ... { return ..; }` and `if let Some(tx) = slot.as_mut()`, not `match` on a `Result` or `Option`.
- **Use a block, not an inner `async fn`.** An `async fn` keeps a second copy of its `Statement` argument.
- **Slow paths are boxed on their own.** `SlotPool::checkout_within` and the copy path (`copy_in`, `detached`) are examples.
- **`Pool::fetch` and `Pool::execute` return `driver::Quick`.** It is a lazy future: on the first poll it tries SQLite's direct path, which has no `await`. Only the waiting path is boxed (`fetch_slow`, `execute_slow`), so a direct answer allocates nothing.

To check a size:

```
RUSTC_BOOTSTRAP=1 cargo rustc -p loco-orm --release --features sqlite,postgres --lib -- -Zprint-type-sizes
```

Then grep the output for `async block@loco-orm/src/driver/`.

Hot sizes at 47cd1d9b6:

| Future | Size |
|---|---|
| `Pool::fetch` | 640 B |
| `Pool::fetch_waited` | 672 B |
| `Pool::execute` | 632 B |
| `Conn::fetch` | 600 B |
| `Tx::*` | ≤ 984 B |

## Measured at 47cd1d9b6

Instructions per op (callgrind, difference of totals between two iteration counts), against base 3fa0dfb2b's driver:

| Op | SQLite | Postgres |
|---|---|---|
| create | −0.5% | −0.4% |
| update | −0.3% | −0.9% |
| find | −0.7% | −4.0% |
| c2 | +0.4% | +0.3% |
| c12 | −1.4% | −1.1% |

`cargo llvm-lines` on `e9_overhead` went from 448,805 to 303,959 lines (−32.3%).

Gate: fmt, layers, banned and clippy are clean. lib 194 ok, ui ok, conformance on SQLite clean. Conformance on Postgres is 125/2; the two failures are the known `transaction_isolation` pair.

## Next step: `Pool::fetch_first`

`Pool::fetch_first` (`driver/mod.rs`) is still an `async fn`, so each crate that calls it generates it again. An earlier attempt to box it made find 6.5% slower, because its future was large at the time.

`postgres::fetch_first` now calls the executor's boxed future, so the Postgres future is small. Convert `Pool::fetch_first` the same way as `Pool::fetch`:

- Return `Quick<'_, Option<Row>>`.
- `direct`: `pool.try_direct(statement).map(|rows| rows.into_iter().next())` on SQLite, `None` on Postgres.
- `waited`: an `#[inline(never)] fn fetch_first_slow(&self, Statement) -> Fut<'_, Result<Option<Row>>>` holding the current body, minus the `try_direct` check.

The only caller, `exec.rs` `__fetch_first`, just `.await`s the result, so it needs no change.

Accept rule: every cell in the table above, both databases, stays at most +1% against the parent. Also confirm the new future is under about 1 KB with `-Zprint-type-sizes`.

## Other leads

- `cancel_key` (1272 B), and the spawned or connect futures at about `mod.rs:922`, `:947`, `:1000`, `:1189` and `postgres.rs:82`, are still over 1 KB. They are cold or `tokio::spawn`ed, so they matter less.
