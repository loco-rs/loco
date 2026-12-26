# callbacks — callback order, commit/rollback callbacks and halting (D1848)

Fixed NOW 2026-03-01 12:00Z. `posts` (`title`, `hits`, managed timestamps) with a callback at every point of
Rails' chain, each appending its name to a log the step prints; `entries` is a log table written from
`after_save` on the write's transaction (so it lives and dies with it). A title `halt:<stage>` makes that
stage `throw(:abort)`; `raise` raises in `after_save`; `cond` selects the `if:` / `unless:` callbacks.

| step | covers |
|---|---|
| C01-C04 | create, update, update with nothing changed (no `after_commit on: :update`), destroy |
| C05 | `touch`: `after_touch`, `before_commit`, then the commit callbacks |
| C06-C10 | `throw(:abort)` in before_validation, before_save, before_create, before_update, before_destroy |
| C11 | `update_all` / `delete_all` run no callbacks |
| C12-C14 | several records in one transaction (commit order), a rolled back transaction (`after_rollback`), a rolled back savepoint inside a committed transaction |
| C15 | an exception in `after_save` rolls back and runs `after_rollback` Cov: C.tx, C.tx.failed |
| C16 | conditional callbacks (`if:`, `unless:`) |
| C17 | around callbacks nested around update and destroy |
| C18 | the log table: rows of a rolled back transaction are gone Cov: C.tx, C.tx.failed |

Note: Loco callbacks are synchronous closures with no connection, so the order is recorded in memory on
both sides; only the `entries` table (written from `after_write_in`) is a database log.

Result: 18 steps, 2 differences each on SQLite and PostgreSQL (C08, C09), both EXPECTED_DIFF: Rails runs an
`around_save` after half when an inner `before_*` halts (the yield returns false and the block goes on);
`Finish<M>` takes the stored row, which a halted write has not got. Needs a public signature change
(`Finish<M> = Box<dyn FnOnce(Option<&M>)>`), reported. Fixed: `touch` ran its commit callbacks before
`after_touch` and without `before_commit` (no transaction); `tests/xc_callbacks_touch.rs`.
