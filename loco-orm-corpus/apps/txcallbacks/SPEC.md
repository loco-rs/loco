# txcallbacks — save, commit and rollback callbacks across transactions (D1912)

`notes(title)`; `Note` logs `save <title>`, `commit create|update|destroy <title>`, `rollback <title>` and, for the
title `boom`, raises in an `after_commit` (Rails `raise "boom"`, Loco `try_after_commit` returning an error). Each step
prints the event log and the rows. Fixed NOW 2026-03-01 12:00Z.

| step | covers |
|---|---|
| T01 | no transaction: save then commit at once for create, update, destroy |
| T02 | two creates in one transaction: the commit callbacks run after the block, not inside it |
| T03 | a savepoint (`requires_new: true`) rolled back: `rollback inner`, the outer records commit |
| T04 | a nested block without `requires_new` joins the parent; a `Rollback` inside it rolls nothing back (Loco: no block opened) |
| T05 | created then updated in one transaction (one `commit create`), updated twice (one `commit update`), created then destroyed |
| T06 | an error inside `after_commit`: the row is stored, the error leaves the block |
| T07 | a rolled-back transaction leaves no row and names the rolled-back record |

Not compared: Rails restores `id` and `new_record?` on a record after a rollback (`restore_transaction_record_state`).
A Loco record is an immutable value returned by `create`, so there is nothing to restore; T07 prints only what can
be observed on both sides (the rows and the events). Rails-visible `id` after rollback has no Loco counterpart.
