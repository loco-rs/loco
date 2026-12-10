# txcallbacksx2: commit and rollback callbacks, second round (D2105)

`notes(title)`, seeded with two rows. `Note` declares, in this order: `after_commit on: [:create, :update]`, `after_save_commit`, `after_create_commit`, `after_update_commit`, `after_destroy_commit`, `after_rollback on: :create / :update / :destroy` and a plain `after_rollback`; each logs `<name> <title>`. Complements `txcallbacks` (D1912). Fixed NOW 2026-03-01 12:00Z.
Order: the Ruby side keeps ActiveRecord's own default `run_after_transaction_callbacks_in_order_defined = false` (callbacks of one event run in reverse of the declaration); loco-orm does the same (`after_commit_prepend` is the way to put one first). A Rails app that sets `true` (`load_defaults 7.1`) gets the written order; loco-orm has no switch for it yet.

| step | covers |
|---|---|
| Z01 | which of the `on:` lists fire for a create, an update, a destroy, and in what order |
| Z02 | created then updated in one transaction (the create callbacks, once, with the last title); updated then destroyed (destroy only) |
| Z03 | a rolled-back create, update, destroy: the `on:` rollback callbacks; the block returns nil |
| Z04 | a committed savepoint under an outer rollback: both records roll back, no commit callback |
| Z05 | a rollback two savepoints deep: only the innermost writes go; the others commit; the outer value is returned |
| Z06 | what a block returns: its value, a nested block's value, nil after a rollback; an error propagates |
| Z07 | several writes to the same rows in a rolled-back transaction: one rollback callback per row, rows in first-seen order, `on:` from the row's whole life (created and updated = create; created and destroyed = destroy) |

Rails wins (Z07): `after_rollback` ran once per write; Rails runs it once per record (`unique_records`) with the record's whole-transaction action, and a row keeps the place it first had (commit side too). `Deferred::dedupe` now keeps the first position and every rollback path (transaction, savepoint, an error leaving a block) dedupes.
Result: 7 steps, 0 differences on SQLite and PostgreSQL.
