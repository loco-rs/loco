# Async queries corpus app (D1886)
Posts (author_id, title, views, published) read through Rails' `load_async`, `async_count`, `async_sum`, `async_minimum`, `async_maximum`, `async_average`, `async_pluck`, `async_pick`, `async_ids` and Loco's `*_async` family on `Query`/`Select`. Rails runs on its global thread pool inside an async query session; the Ruby side opens that session once. Steps A01..A13 follow CONVENTIONS.

| step | covers |
|---|---|
| A01 | `loaded?`/`scheduled?` before and after reading |
| A02..A09 | each async form returns what the sync form returns (rows, count, sum, min, max, average, pluck, pick, ids) |
| A10 | inside a joinable transaction `load_async` runs in the foreground and every async aggregate raises `AsynchronousQueryInsideTransactionError` Cov: C.tx |
| A11 | a relation loaded async and read many times is one statement |
| A12 | `reset` loads again (two statements) |
| A13 | ordering, offset, group survive the async form Cov: S.sort.ties, S.page.boundaries |

Promise mapping: Rails' `Promise`/`FutureResult` is Loco's `Loading<T>`: started when `*_async(&db)` is called (spawned on the runtime; lazy on a single-connection executor), read with `.get()` / `.wait().await`. A failure shows at read time, in both.
Inside a joinable transaction Rails raises `AsynchronousQueryInsideTransactionError` for the async aggregates (`async_count`, ..., `async_pluck`, `async_pick`, `async_ids`) and Loco returns `Error::AsynchronousQueryInsideTransaction` from the same calls; `load_async` runs in the foreground in both.
