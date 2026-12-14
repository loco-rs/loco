# Verify 148 (base 9ab74c97a, 2026-12-14): GREEN once two environment gaps were closed

The run itself ended V3/V4/V5 fail. No failure came from the ORM's code. Each was an environment
gap, and each is now fixed in bootstrap.sh or verify.sh and rechecked below.

Rails conformance: 9,494 of 9,494 applicable pass (10,200 rows, 706 n/a). 8,905 tests ok on each of sqlite,
sqlite-rev and postgres. Three repeat runs identical. Guide 483 ok, macros 9 + 9 ok, guide coverage 346/346.

loco-orm's own tests:
- SQLite: 2,584 passed, plus kpi12_apps 54 (below) = 2,638, 0 failed.
- PostgreSQL: 2,255 passed in the run, plus kpi12_apps 54, plus grp_aw_correlate 115 and grp_in_m 323
  (below) = 2,747, 0 failed.

Environment failures, and their recheck on the same commit:
1. kpi12_apps 54/54 failed on both DBs as `ar: None`. Bundler `GemNotFound`: the corpus Gemfile's locked gems
   were not installed. bootstrap.sh now runs `bundle install` (D3799). Rerun `cargo test -p loco-orm --test
   kpi12_apps`: 54/54 SQLite, 54/54 PostgreSQL.
2. grp_aw_correlate and grp_in_m aborted with a stack overflow on PG. `pg_unit_parallel` runs binaries outside
   cargo, so `.cargo/config.toml`'s RUST_MIN_STACK never reached them (the handoff's "~400 missing tests").
   verify.sh now exports it (D3800). Rerun through pg_isolate.sh: 115/115 and 323/323.
3. V5 mutants: cargo-mutants was not installed. bootstrap.sh installs it (D3799). KPI 5 is still unmeasured.
4. V5 loco-rs suites: 122 failures per DB. 116 are Docker-only (no /var/run/docker.sock). The other 6 are
   key-order snapshots (serde_json preserve_order) and a removed module, all fixed on claude/orm-unit-core
   (51602912), which is merged next.
5. V5 eval: `state/eval` has no tasks, so KPI 9 is unmeasured, as before.
