# pagination: limit, offset, keyset and batches (D1921)

`items` (id 1..25, name `nNN`, grp = id % 4), seeded by gen.rs. Rails: `limit`, `offset`, `where("id > ?").order(:id).limit`, `in_batches(of:, start:, finish:, order:)`, `find_each`/`find_in_batches`, `each_slice`, `count` on a limited relation. Loco: `limit`, `offset`, `filter`, `in_batches(of).start().finish().order()`, `find_each`, `find_in_batches`, `chunks`, `count`.

| step | covers |
|---|---|
| P01 | `offset` without `limit` (SQLite `LIMIT -1 OFFSET`, PG bare `OFFSET`), offset 0, past the end |
| P02 | `limit(0)`: rows, `count`, `exists?`, `sum` |
| P03 | negative limit and offset (n_a, below) |
| P04 | `limit` with `offset`: middle, partial last page, past the end, limit above the row count |
| P05 | keyset pages: `id > last` ascending, `id < last` descending, composite `(grp, id)` |
| P06 | `in_batches(of:)` batch ids with `start:`, `finish:`, `order: :desc`, a limit (bounds the total), a filter, `load: true` |
| P07 | `find_each(batch_size:)` then `each_slice(3)`; `find_in_batches`; `start:`/`finish:`; `order: :desc` |
| P08 | `count` on a limited relation (a subquery), with offset, `count(:name)`, `distinct.count`; `limit(n).sum` sums every row; `exists?` with offset |
| P09 | `in_batches.delete_all` (last: destructive), including a limited relation |

Unrepresentable under the type state (both sides print `{"n_a": ..}`, Rails checking its own claim first):
- **P03 negative limit/offset.** `limit` and `offset` take `u64`. Rails sends the number (SQLite reads a negative limit as unlimited, PostgreSQL raises).
