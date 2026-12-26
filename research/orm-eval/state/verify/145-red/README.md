# Verify 145 (base 6b0ec67b5, 2026-12-12), keep-going, CARGO_BUILD_JOBS=1

Tiers: V0 pass, V1 pass, V2 skipped (not --strict), V3 fail (loco_rs only), V4 fail, V5 fail (mutants.sh and eval.sh missing).

Rails rows (10,200 in scope), scored with real2.py: a row must pass, with real checks, on every dialect where Rails runs it (oracle `rails_skipped` excludes a dialect):
- 9,468 pass; 706 na; 7 deferred (PostgreSQL 18 / pg_hint_plan, blocked on an install); 16 fail; 3 run but check nothing.
- That is 9,468 / 9,487 applicable = 99.8%.

The 16 failures and 3 zero-check rows are in failing.txt and were routed: XP got the 15 ui probes (rustc's implementor-list
drift) and the 2 arel lateral rows; XI eager string_keys (PG); XK the 3 type rows (PG); XA statement_pool interruption
(PG); XN advisory lock.

loco-orm, guide and macros suites: 0 failures on SQLite and PostgreSQL. loco_rs: 122 failures on each database, all in
the framework (Redis session store and OAuth snapshots), not the ORM. Repeat runs: the same 3 failures in each of the 3 runs.
Raw output: coordinator scratchpad verify145-raw (22 MB, not committed).
