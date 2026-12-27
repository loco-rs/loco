# readonlyx — readonly records, strict_loading, refused writes (D1898)

Authors and books (`Author` has_many `books` and a `readonly` relation `frozen_books`). Fixed NOW
2026-03-01 12:00Z; no DB clock. Rails 8.1 has no implicit readonly for `joins` (no `implicit_readonly`
in `activerecord/lib`), so a joined record is writable.

| step | covers |
|---|---|
| R01 | `readonly?` by load: plain, `.readonly`, `joins`, `readonly(false)`, a readonly association scope, `strict_loading`, both. Loco: whether the load's row type is `Readonly<M>` |
| R02 | a joined record and a `readonly(false)` record are written |
| R03 | `strict_loading` + `readonly`: the lazy association read is refused, message `` `Book` is marked for strict_loading. The Author association named `:author` cannot be lazily loaded. ``; Loco adds one sentence naming the fix, left out of the comparison (Rails prints the object's `#<Book:0x..>`; the address is masked) |
| R04 | `while_preventing_writes` / `preventing_writes()`: update, destroy, create, update_all, delete_all are `ReadOnlyError` / `read_only` with `Write query attempted while in readonly mode: <sql>` Cov: E.read_only_write |

Rails' `ActiveRecord::ReadOnlyRecord` ("Book is marked as readonly") has no run-time form here: a
`Readonly<M>` row has no write method, so the refusal is a compile error (D219). The step prints
what can run: which loads are readonly, and the runtime refusals.
