# XQ: plan for a per-Db one-shot BEGIN/COMMIT/ROLLBACK fault hook (Opus planner, not implemented)

Rows it unblocks (transactions_test, all `na(R09)` today): `rollback_dirty_changes_even_with_raise_during_rollback_removes_from_pool` (233), `..._doesnt_commit_transaction` (251),
`connection_removed_from_pool_when_commit_raises_and_rollback_raises`, `..._when_begin_raises_after_successfully_beginning_a_transaction`, `..._when_thread_killed_in_begin_...`.

- `loco-orm/src/driver/mod.rs`: `#[doc(hidden)] enum TxStep {Begin,Commit,Rollback}`, `enum Fault {Fail(String), Hang}`, `pub(crate) struct Faults` (armed Vec, fired Vec of (step, slot id), Notify; `take`, `fire`, async `wait`).
  Injected error: `Error::Database` with no code, the given message, the statement text.
- `driver/opentx.rs` (macro): field `uncertain` (true from before BEGIN is sent until it returns; a Drop while uncertain discards the connection instead of rolling back),
  `slot()` via `LeaseOps::id`, `throw_away(self)` (mark ended, `conn.discard()` so the slot leaves the pool). `Hang` fault: fire after BEGIN, then `pending().await`.
- `Tx::materialize` / `commit_with` / `rollback_with` take `Option<&Faults>`: Begin Fail after a real BEGIN -> fire, throw_away, `Gone`, Err; Commit Fail with Rollback Fail armed -> throw_away, Err(rollback msg);
  Commit Fail alone -> real ROLLBACK, Err(commit msg); Rollback Fail -> throw_away, Err.
- `exec.rs`: `DbInner.tx_faults: Arc<Faults>`; `Db::fail_next_tx(step, fault)` and `async Db::tx_fault_fired(step) -> slot` (doc-hidden); pass `Some(&faults)` at the materialize (~3942), commit (~4512) and rollback (~4526) sites; add `pool` to the TxCore destructuring (~4600).
- Tests use `Cx::isolated_file` (SQLite in-memory dies with its only connection), check the slot is gone from `db.connection_pool().connections()`, the error message, and the row unchanged.
- Risk: the `uncertain` Drop changes behaviour for any future dropped during BEGIN (today it rolls back and keeps the connection, deliberately, opentx.rs:30); check the reaper and `relation__load_async` tests first.
  Faults armed but never fired carry over to the next transaction on the same Db.
