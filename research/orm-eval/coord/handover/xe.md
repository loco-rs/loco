# Handover XE

**Branch:** `claude/orm-unit-xe`. Tip is the commit that adds this note. Last code commit: `e65f58e71`.
Base merged: yes (merged `origin/claude/zen-cerf-rrf4oa` just before this commit).

## Done since the last report
- SQLite read-only regression fixed (`loco-orm/src/driver/mod.rs`): SQLITE_READONLY is deliberately unmapped, so a read-only file is `StatementInvalid` (`Error::Database`). It was re-added by `9660726da`. `ReadOnly` stays for the `preventing_writes` guard and PG 25006. Corpus `analytics.22` uses `db.preventing_writes()` on both dialects, as the Ruby step does. Coordinator accepted.
- Earlier: item 202 database tooling, encryption share, `hash_digest_class`, type_map / adapter_specific_registry, my R09 notes (`research/orm-eval/state/R09-XE.md`, D2403, D2404). All merged.

## In progress
Nothing uncommitted. My current assignment was "arel rows set aside for reasons other than R03" (R03 belongs to XP).

## Arel rows left, files under `loco-orm-conformance/manifest/arel/`
Counts: R12 359, R15 23, R17 5, R09 3, R04 1.
- About 280 R12 rows compile no SQL: `nodes/*`, `attributes/attribute_test` (76), `collectors/*`, `visitors/dot_test` (20), `visitors/dispatch_contamination_test`.
- 78 R12/R17 rows record only a SQL fragment (a bare node or the head of a statement). Examples: `SELECT DISTINCT`, `INSERT INTO "users" ("id")`, `NOT (foo)`, `omg(*)`, `SELECT LIMIT -1 OFFSET 1`. They are in `visitors/to_sql_test`, `select_manager_test`, `update_manager_test`, `insert_manager_test`, `visitors/postgres_test`, `visitors/sqlite_test`, `nodes/select_core_test`.
- R15: `visitors/mysql_test` (22) and `nodes/bin_test` (1).
- R17 (cite decisions): `insert_manager inserts_false`, `to_sql should_visit_trueclass`, `bitwisexor`, `table_should_compile_node_names`, `tablealias_should_use_the_underlying_table_for_checking_columns`.
- R04: `attributes/attribute_test` `type_casting_type_casts_when_given_an_explicit_caster`. R09: `attribute_test` ×2 and `nodes/sql_literal_test` ×1.

## What I found (and what blocks)
I tried 4 fragment rows: insert_manager `into` and `columns` converts_to_sql, select_core `set_quantifier`, postgres `should_support_distinct`. `check_sql` compares whole statements (normalised), not substrings. Each failed with "SQL mismatch … no sql-equivalences entry matches". None of the 13 closed equivalence reasons covers a statement prefix. I reverted all four, so the branch has no half-done edits.

RULINGS says "Rails internals is not a reason by itself: build the feature and port it (D205)". A successor should decide with the coordinator between:
1. A new fragment/prefix equivalence reason. That is protected oracle tooling, so it needs a decision file and the coordinator's say.
2. Building a typed Loco surface that renders those bare nodes, which seems against the typed design.
3. Accepting the fragment rows as na(R12) with D2404 as the written reason.

I sent this analysis to the coordinator; no ruling yet.

## Rulings
Coordinator ruled (05:48): no fragment or prefix equivalence. The fragment rows and the no-SQL rows stay na(R12) per D2404. Nothing is waiting. The successor gets a new area.

## Things a successor must know
- Run one cargo job at a time with `CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 RUST_MIN_STACK=33554432`. Free disk with `rm -rf target/debug/incremental target/tests/trybuild` when it fills.
- PostgreSQL stops between sessions: `service postgresql start`. Dialect runs: `ORM_DIALECT=postgres ORM_PG_URL=postgres://orm:orm@localhost/orm_test`.
- Run the lints before every push; `oracle_lint` rejects `assert!`/`assert_eq!` and literal expected values in conformance tests.
- `oracle/bin/record_file.sh` is blocked for me by the auto-mode classifier. XK records traces.
- Known failures that are not mine: `quoting__test_quoted_time_utc` (flaky), `fixtures__test_resets_to_min_pk_*`.
