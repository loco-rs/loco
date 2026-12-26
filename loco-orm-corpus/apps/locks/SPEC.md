# Locks corpus app (D1846)
Accounts with an optimistic `lock_version` (`#[lock_version]` / AR's default locking column) and an entries
table the savepoint steps write. Steps K01..K17 follow CONVENTIONS; one database per side, steps in id order,
so a step sees the earlier ones' writes (account 1 is at version 1 after K01, and so on).

| step | covers | SQLite | PostgreSQL |
|---|---|---|---|
| K01 | `with_lock`: re-read `FOR UPDATE` in a transaction, change, save Cov: C.tx | same | same |
| K02 | `lock` / `lock(true)` / `lock("FOR SHARE")` SQL: the clause is present or not | none (as Rails) | `FOR UPDATE`, `FOR SHARE` |
| K03 | `lock!` re-reads the row after another write Cov: E.race.stale | same | same |
| K04 | optimistic conflict: the second writer is `stale` Cov: E.race.stale, E.race.lost_update | same | same |
| K05 | retry a stale write from a fresh read (2 attempts) Cov: E.race.stale | same | same |
| K06 | `update_all` and `update_counters` against `lock_version` Cov: E.race.stale | same | same |
| K07 | `touch` moves `lock_version` Cov: E.race.stale | same | same |
| K08 | stale delete Cov: E.race.stale | same | same |
| K09 | an error inside `with_lock` rolls the block back Cov: C.tx, C.tx.failed | same | same |
| K10 to K13 | `requires_new` savepoints: rollback of the inner only, two levels, error rescued outside, outer rollback after a released savepoint | same | same |
| K14, K15 | `isolation: :serializable`, `:repeatable_read` (`SHOW transaction_isolation`) | `{"unsupported":true}` (both ORMs refuse) | the level |
| K16 | session advisory locks: second session cannot take a held key Cov: C.conc.2 | `{"unsupported":true}` | `true, false, true` |
| K17 | `lock_version` of a new row (0), an update (1), a save with nothing to write Cov: E.race.stale | same | same |

Errors print the label of CONVENTIONS section 4 (`stale`). Coverage: `C.tx`, `C.savepoint.d1`, `C.savepoint.d2`, `E.none`.
