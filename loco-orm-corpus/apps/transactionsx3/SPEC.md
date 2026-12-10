# transactionsx3: transactions, third round (D2116)

Same tables and callbacks as `txn` (`accounts` with two `after_commit` and one `after_rollback` logging callbacks; `journal`), plus `Ledger` over `journal` whose callbacks raise on the memos `raise_commit` / `raise_rollback`.

| step | covers |
|---|---|
| T01 | three levels of `requires_new`: the innermost fails, the middle and the outer commit |
| T02 | a savepoint rolled back, then the outer raises: all gone, each record rolls back once |
| T03 | `Rollback` swallowed by the block that raised it; the values the blocks return (nil for the rolled-back one) |
| T04 | isolation levels: what the transaction sees (PG), the SQLite refusals, refused inside a transaction |
| T05 | `after_rollback` that raises: the error reaches the caller, the records after it run no callback |
| T06 | `after_commit` that raises: committed, the error reaches the caller |
| T07 | a transaction after every idle connection was dropped (`disconnect!` is `Db::flush_idle(0)`) |

Rails wins (T04, T05): SQLite refuses a level other than `read_uncommitted` with `TransactionIsolationError: SQLite3 only supports the `read_uncommitted` transaction isolation level` and `read_uncommitted` without shared cache with `You need to enable the shared-cache mode in SQLite mode ..` (messages aligned); a rollback callback that raises stops the callbacks of the records after it (`rollback_records`).
Result: 7 steps, 0 differences on SQLite and PostgreSQL.
