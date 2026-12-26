# GEN handoff

## State
- Branch `claude/orm-unit-gen`, code tip `b45d981de` (this file is the only commit on top).
- Includes integration `38063501a6` (merged as `f5f971014`), the polymorphic
  generator (`3423420bf`), and scaffold fixes 6-9 (`b45d981de`).
- `scripts/orm/layers.py` reports ok on the tip.
- The spike branch `claude/orm-unit-gen-s13spike` is divergent old history: do not merge it.

## Verified on `f5f971014`
- e2e matrix (saas, saas-client, rest, advanced x sqlite, postgres): all 8 PASS.
- loco-new `test_embedded_assets_serverside_builds` and `test_starter_combinations` (6 cases): PASS.

## Verified on `b45d981de`
- loco-gen `--all-features` tests, default-toolchain `cargo fmt --all -- --check`, e2e saas sqlite: PASS.
- NOT run: the full 8-combo matrix on this tip; clippy on loco-gen (not installed for 1.98).

## Matrix procedure
- `loco-new/e2e-orm.sh`, env: `WORK`, `DBS` (sqlite|postgres), `STARTERS`
  (saas|saas-client|rest|advanced), `CARGO_TARGET_DIR`, `ORM_PG_URL=postgres://orm:orm@localhost`.
  Also set `RUSTC_WRAPPER= SCCACHE_DISABLE=1 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2`.
- Run one combo at a time and record each result; a container restart kills a running matrix.
- Result line: `PASS e2e_<starter>_<db>` or `FAIL e2e_... (step: X, log: ...)`; per-combo logs in `$WORK`.
- Postgres: `pg_ctlcluster 16 main start`; role `orm` needs CREATEDB
  (`su postgres -c "psql -qc 'ALTER ROLE orm CREATEDB'"`). A "cannot create database" FAIL means postgres was down.
- loco-gen tests: `cargo +1.98 test -p loco-gen --all-features` (without `--all-features` the db scaffold tests don't run).
  Snapshots: `INSTA_UPDATE=always`, then strip `assertion_line:` lines and delete `*.snap.new`.

## Toolchain note
- UI `.stderr` snapshots are rustc-version specific: use `cargo +1.98` for them.
- The loco-new starter-build tests shell out to `cargo clippy`, which is not installed on 1.98:
  run them on the default 1.97 toolchain (`cargo test --all-features <name>` in `loco-new`).
  `test_starter_combinations` takes ~38 min, the serverside test ~6.5 min.
- Format with the default toolchain: `cargo fmt --all -- --check`.

## Next steps
- Run the full 8-combo matrix on the final tip.
- Run clippy on loco-gen with the default toolchain.
- A generated polymorphic model has not been compiled in a real app.
- Open, low priority: `generate model` adding the table to the seed hook/fixture yml; docs note on short
  column names; an ownership (403) test in the generated request test.
