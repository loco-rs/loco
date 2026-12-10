# Upstream ledger — bugs and gaps found in open-source dependencies

Every defect we hit in a dependency gets a row here, with a minimal reproduction, so it can be
contributed back. Nothing is filed or opened upstream without the owner's say-so; this ledger
is what we would submit.

Status: `suspected` (seen in our tests, not yet reduced) → `confirmed` (minimal repro against
the released version) → `checked-upstream` (searched upstream issues/PRs and main; still open)
→ `ready` (repro + patch + test prepared here) → `submitted` (owner approved; link) → `fixed`.

| # | Project / version | What happens | Where | Our workaround | Status | Repro / patch |
|---|---|---|---|---|---|---|
| U1 | sqlx-postgres 0.9.1 (latest; main identical) | Dropping a `PgCopyIn` without `finish`/`abort` (also after a cancelled `send`) desyncs the connection protocol: `Drop` (src/copy.rs:308) queues `CopyFail` but does not increment `pending_ready_for_query_count`, so the next use does not drain the server's ErrorResponse + ReadyForQuery. On one connection: next query gets the CopyFail error, the one after a wrong "no rows returned"; after a dropped transaction, "expected ParseComplete, got CommandComplete". Through a pool it is drained on release (no defect). Partial `CopyData` frames are cancel-safe (not a bug). | loco-orm D145 review | `driver/mod.rs` `detached`: COPY runs on its own task | ready | research/orm-eval/upstream/u1-sqlx-copy-drop/ (FINDINGS.md with draft issue, tests/copy.rs, fix.diff: one line in Drop, verified with a [patch.crates-io] override) |
| U2 | sea-query 1.0.2 | The SQLite query builder silently drops `FOR UPDATE` / `FOR SHARE` instead of rejecting it. | render/PANIC_AUDIT.md | `lock_clause` returns `Unsupported` on SQLite | suspected | — |
| U3 | sqlx-core 0.9.1 (`TransactionManager`) | `Transaction::commit` / `rollback` send the constant text `COMMIT` / `ROLLBACK`; a caller cannot add a comment (query-log tag) without sending its own `COMMIT` and desynchronising the transaction's depth bookkeeping | loco-orm/src/exec.rs `TxCore::control`; D250 | `BEGIN`, `SAVEPOINT`, `RELEASE`, `ROLLBACK TO` are tagged; `COMMIT` / `ROLLBACK` stay bare | suspected |

## CM D1708: connection fault findings
- A transaction whose first statement hits a dead idle pooled connection sometimes reports `ConnectionLost{AutocommitWrite}` (outcome unknown, not retryable) though the lazy BEGIN went out with it and nothing applied; `BeforeSend`/`InTransaction` expected (~1 in 4 runs, `kpi12_efault::e_conn_drop_before_stmt`).
- With `max_connections(1)`, after a blackhole is healed without resetting sockets, the pool can answer `PoolTimeout` for 30 s+: a connect started into the blackhole seems to hold the only slot with no connect timeout (~1 in 14 runs).

## CM D1709: SQLite integer overflow clamps
- `update_all` with `n + 1` at i64::MAX (or `n - 1` at i64::MIN) returns Ok and stores the clamped bound; PG returns `ValueOutOfRange`. `sum` past i64 returns `Some(i64::MAX)` on SQLite with no error (`kpi12_sval::s_int_overflow`, `// BUG:` comments).

## CM D1710: shape findings (ours)
- Composite-key `find_many` / `filter_keys` are not chunked past the bind limit (SQLite "too many SQL variables", PG 65536 arguments); single-key `in_list` chunks fine.
- SQLite `check_schema` reports `NullabilityMismatch` on `id INTEGER PRIMARY KEY AUTOINCREMENT` with no explicit NOT NULL.
- D1711/D1712: fixed (find_many chunks composite keys; rowid-alias PK is NOT NULL). filter_keys past the limit stays the driver error.
CM KPI12 (migration.interrupted): fixed. A migration runner whose future was dropped between two statements returned its connection to the pool still inside the migration's transaction, holding the advisory lock (PostgreSQL) or the write lock (SQLite); the next runner got `MigrationLocked`. `Session` now retires its connection when dropped before `release`. Test: `kpi12_migrate::migrate_interrupted`.
CM KPI12 apps (open, not fixed): `corpus_diff.py legacy --pg` shows 47 differences. Loco panics at L08 (`Customer::find("ALAP")` NotFound on the fixed-width `char(8)` key CUSTNO) while AR returns the row, so the PG tier of the legacy app is not adopted and `kpi12_apps::app_legacy` runs SQLite only. Likely a bpchar-vs-text comparison or pg_load padding; needs a look from whoever owns the legacy app.
CM KPI12 apps: D1036 (Json keeps key order) made the saas/cms table dumps and analytics A20 differ from AR's sorted keys; `corpus_diff.py` now compares JSON text cells as documents and analytics A20 sorts keys (CONVENTIONS section 3), 0 differences again.
CM KPI12 apps (resolved): the legacy --pg diffs (47, L08 char(8) key NotFound) did not reproduce on a freshly built legacy binary: 43 steps, 0 differences on PG three runs in a row. Cause was a stale binary, not a loco-orm bpchar bug; app_legacy runs on PG again.
XH sqllog (D1889): `payload[:statement_name]` has no sqlx equivalent: sqlx prepares and caches statements internally (persistent statements) and exposes no statement name on the connection or the query result. Workaround: none; `StatementEvent` has no `statement_name`. Status: suspected.
XF D1871 (suspected): sqlx `Transaction::commit` / `rollback` send their own fixed `COMMIT` / `ROLLBACK` text (sqlx-core transaction manager), so the query-log comment Rails puts on every statement of a transaction (`COMMIT /*application:blog*/`) cannot be added to those two statements; loco-orm tags BEGIN, SAVEPOINT, RELEASE and ROLLBACK TO itself (`TxCore::control`). Workaround: none without bypassing the sqlx `Transaction` (running `COMMIT` by hand leaves the sqlx transaction open and it sends ROLLBACK on drop). Corpus `querylogs` QL16 is an `EXPECTED_DIFF` for it.
UPSTREAM.md row `XF D1871` is closed by XB D1941: no sqlx change needed, the driver sends its own transaction-control text.
