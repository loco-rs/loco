# Unit checks (D94)

Every unit brief points here. Cargo only through `scripts/orm/cargo.sh`; build-lock waits are normal.

**While working:** run only the test binaries you touch, on the dialect you are changing
(`ORM_DIALECT=sqlite|postgres`, `ORM_PG_URL=postgres://orm:orm@localhost/orm_test`).
Every new port must fail under `ORACLE_PERTURB=1`.

**Before handing back (required):**

    scripts/orm/verify.sh unit --through V4

It runs the coordinator's verify tiers on your worktree (static lints, check, all tests on
SQLite, SQLite with reversed unordered selects, `ORACLE_PERTURB=1`, and Postgres) and prints
the KPI lines. It records nothing and changes no tracked file. Hand back only when the summary
reads `"V4": "pass"` and KPI 4 reads `0 of N still pass`. Quote those two lines in your report.
If it fails, fix and rerun; do not report a failing run as done.

**Not required until hardening:** `rustfmt` and `clippy`. Do not spend tokens on lint
cleanups. (`verify.sh N --strict` enforces both; the coordinator turns it on in W7.)

**Shared files:** DECISIONS.md and GAPS-PP.md are append-only; add your own `## D<n>` block.
Do not edit `KPI.md`, `kpi-history.jsonl`, `STATE.json` or `verify/`.
