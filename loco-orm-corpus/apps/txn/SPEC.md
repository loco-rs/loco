# txn: transactions and their callbacks (queue 25, D1864)

Nested transactions, `requires_new`, `joinable: false`, `Rollback`, commit/rollback callback order across nesting,
isolation, `touch` callbacks and transaction return values. Written from the guide against Rails 8.1.4.1.
Tables: `accounts` (name unique, balance, timestamps), `journal`. Three accounts a, b, c. Account has two
`after_commit` and one `after_rollback` callback that log `commit1:<name>`, `commit2:<name>`, `rollback:<name>`
(Rails runs `after_commit` in reverse registration order: commit2 before commit1).
A record's in-memory state after a rollback (Rails restores `id`/`new_record?`) has no typed twin: a returned row is a
value, so the steps print whether the row exists.

| step | covers |
|---|---|
| X01 | `transaction` returns the block's value; `Rollback` gives nil Cov: C.tx |
| X02 | commit and rollback callbacks of a create Cov: C.tx |
| X03 | `requires_new` inner failure: inner rolled back, outer commits; callback order Cov: C.savepoint.d1, C.tx.failed |
| X04 | joined inner block that "rolls back" is swallowed: both rows kept Cov: C.tx |
| X05 | `joinable: false` parent: inner `Rollback` rolls the inner back Cov: C.tx.failed |
| X06 | commit order across nesting and records |
| X07 | `touch` inside a transaction runs the commit callbacks Cov: C.tx |
| X08 | an error leaves the block: rollback, callbacks, error propagates Cov: C.tx.failed |
| X09 | isolation level inside the transaction (PG; n/a on SQLite) Cov: C.tx.repeatable_read |
| X10 | destroy rolled back keeps the row Cov: C.tx.failed |
