# asyncx2: background queries, second round (D2110)

`authors` (3) and `posts` (9, `belongs_to :author`, views, published), `Ghost` (no table). Complements `asyncq` (D1886). Rails runs on its global thread pool inside an async query session (the Ruby side opens it once); Loco's `Loading<T>` handle is the promise.

| step | covers |
|---|---|
| B01 | `load_async` over a preload (`includes` / `with`): the association rides with the load; reading it sends nothing; a has_many preload |
| B02 | a count, a sum, a pluck and a row load started together, read in the opposite order Cov: C.conc.2 |
| B03 | promises chained: `async_count.then { n * 2 }.then { n + 1 }`, a pluck mapped; `pending?` after the read (before it the answer depends on the clock) |
| B04 | a failed promise (no table): the error shows at the read, the `then` block never runs |
| B05 | empty results (count 0, sum 0, min / max / average nil), multi-column pluck and pick, pick of nothing Cov: S.rows.empty, S.null.all |
| B06 | a joined relation's async count, a distinct count, async ids Cov: S.dup.values |

Built (D205): `Loading::then` (Rails `ActiveRecord::Promise#then`): a handle for `f` applied to the result when read; the query keeps running in the background; `f` is skipped when the query failed. Test `tests/xb_loading_then.rs`.
Result: 6 steps, 0 differences on SQLite and PostgreSQL.
