# Upstream ledger — bugs and gaps found in open-source dependencies

Every defect we hit in a dependency gets a row here, with a minimal reproduction, so it can be
contributed back. Nothing is filed or opened upstream without the owner's say-so; this ledger
is what we would submit.

Status: `suspected` (seen in our tests, not yet reduced) → `confirmed` (minimal repro against
the released version) → `checked-upstream` (searched upstream issues/PRs and main; still open)
→ `ready` (repro + patch + test prepared here) → `submitted` (owner approved; link) → `fixed`.

| # | Project / version | What happens | Where | Our workaround | Status | Repro / patch |
|---|---|---|---|---|---|---|
| U1 | sqlx-postgres 0.9.1 | Dropping a `COPY FROM STDIN` (`PgCopyIn` / the future driving it) part way leaves the connection out of step: later use of that connection fails. `Drop for PgCopyIn` (src/copy.rs:308) only queues `CopyFail` and never drains the server's reply. The docs (copy.rs:31-33) do say `finish`/`abort` must be called, so it may be documented behaviour rather than a bug; a future cancelled mid-`send` (a partial `CopyData` frame) is the likely real defect. | loco-orm D145 review (dropped-future test) | `driver/mod.rs` `detached`: COPY runs on its own task and cannot be cancelled | suspected | — |
| U2 | sea-query 1.0.2 | The SQLite query builder silently drops `FOR UPDATE` / `FOR SHARE` instead of rejecting it. | render/PANIC_AUDIT.md | `lock_clause` returns `Unsupported` on SQLite | suspected | — |
