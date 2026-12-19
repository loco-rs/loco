# APPS track handoff

Branch: `claude/orm-unit-apps` (repo loco-rs/loco). Last functional commit before this note: `ca579ec3e`.

## State
- Corpus apps (197) are converted to the e9 API (terminals lose the trailing db arg; `.on(&exec)` for explicit handles; `Db::scope_with` for spawned tasks).
- kpi12 was last green (197 apps, 394 runs, 0 known-failing, 0 retried, 0 XPASS) on integration `04a7d7fd9`. Not re-run on anything newer.
- Seeded sqlite differential over all 197 apps was clean at `341e743ce`; seeded pg 30-app set clean at `da2f6c0d1`.
- Conformance ui test passed at `341e743ce` with no `.stderr` changes.

## Triage closed
- multidb sqlite (J1): VERIFY harness leak of DATABASE_URL into the Rails side. `corpus_diff.py` now drops it for the AR subprocess (`ca579ec3e`).
- ticketing pg T13 `section_stats.id`: PG burns a sequence value per racer, so the id depends on scheduling in Rails too. Masked in `corpus_diff.py` RACY (`d85a73a9b`). Not reproduced before the fix, diagnosis from code reading; 6 pg runs clean after.
- lockingx L02 (fixed earlier, `793f41451`): `.on(db)` inside a transaction runs in that tx (Rails semantics), so the SKIP LOCKED read now uses `db.acquire()`.

## Open
- Polymorphic corpus app (`#[polymorphic]`: create, load, JSON round-trip of the key, both dialects): not started; waits on CORE `fbfa0c760` being green.
- Final re-apply on CORE's final SHA: drop the db arg inside tx / cached / pinned closures where ambient-handle support makes it redundant; rerun the conformance ui test.
- kpi12 retries still hide rare races; they are now printed (with first-attempt DIFF lines) only under `--nocapture`.
- qgen main must not be wrapped in a big-stack thread until CORE has looked at the debug stack overflow.
- Templates (loco-new / loco-gen) belong to GEN.

## How to run
- Build: `scripts/orm/cargo.sh build -p loco-orm-corpus --bins` (or `--bin <app>`). corpus_diff does not rebuild.
- Differential: `BUNDLE_GEMFILE=$PWD/research/orm-eval/activerecord/Gemfile RUBYOPT=-rbundler/setup python3 -I loco-orm-corpus/scripts/corpus_diff.py <app> [--pg postgres://orm:orm@localhost/postgres] [--seed 889009914738395832]`
- Postgres: check `pg_isready`; if down, `bash scripts/orm/bootstrap.sh` (the "VIOLATION stray build dirs" warning is harmless).
- kpi12 (about 10-14 min; an XPASS fails it): `ORM_PG_URL=postgres://orm:orm@localhost/postgres LOCO_ORM_KPI_APPS=1 scripts/orm/cargo.sh test -p loco-orm --all-features --test suite_l -- kpi12_apps:: --nocapture`
- Conformance ui: `scripts/orm/cargo.sh test -q -p loco-orm-conformance --test ui`
- Format with `cargo +1.98 fmt`.
