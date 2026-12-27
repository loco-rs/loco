# Unit checks (D94)

Every unit brief points here. Cargo only through `scripts/orm/cargo.sh`; build-lock waits are normal.

**While working:** run only the test binaries you touch, on the dialect you are changing
(`ORM_DIALECT=sqlite|postgres`, `ORM_PG_URL=postgres://orm:orm@localhost/orm_test`).
Every new port must fail under `ORACLE_PERTURB=1`.

**Before handing back (required):**

    scripts/orm/verify.sh unit --through V4

It runs the coordinator's verify tiers on your worktree (static lints, check, all tests on
SQLite, SQLite with reversed unordered selects, `ORACLE_PERTURB=1`, and Postgres) and prints
the KPI lines. It records nothing and changes no tracked file. Since D155 each test tier builds once, then runs its test processes concurrently: V3's SQLite runs together, then V4's Postgres runs (split in 3) together. Warm, V3+V4 take about 5 minutes instead of about 17 on 4 cores; `ORM_VERIFY_JOBS=1` runs serially, `ORM_VERIFY_PG_SPLIT=n` sets the Postgres split. A compile
error is in `target/unit-verify/v3-build-*.log` or `v4-build-*.log`, not in `tests-*.txt`. Hand back only when the summary
reads `"V4": "pass"` and KPI 4 reads `0 of N still pass`. Quote those two lines in your report.
If it fails, fix and rerun; do not report a failing run as done.

**Not required until hardening:** `rustfmt` and `clippy`. Do not spend tokens on lint
cleanups. (`verify.sh N --strict` enforces both; the coordinator turns it on in W7.)

**Shared files:** DECISIONS.md and GAPS-PP.md are append-only; add your own `## D<n>` block.
Do not edit `KPI.md`, `kpi-history.jsonl`, `STATE.json` or `verify/`.

**Scoped check, sharding, timeout (D133):** the coordinator owns the full verify; a unit may scope its check:

    scripts/orm/verify.sh unit --through V4 --only proof_pa,transactions

runs V0, V1 and only those test binaries in V3/V4 (`bin` or `pkg/bin`; `lib` = a crate's unit tests,
`doc` = conformance doctests). Quote its summary and KPI lines as above; KPIs cover only that slice.
A full verify can be sharded: `verify.sh N --through V4 --shard i/n` (i = 1..n, each on its own
checkout of the same commit) writes `verify/N.shard-i/`; `scripts/orm/verify_merge.sh N n` merges the
shard dirs into `verify/N/` (a tier fails if any shard failed it) and `kpi.py --verify verify/N` then
reads it like an unsharded run. Every conformance test aborts the process with an `ORM_TEST_TIMEOUT:
test <id> ...` line after `ORM_TEST_TIMEOUT_SECS` (default 300, 0 = off); treat that as a failed test.
