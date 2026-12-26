# V0-V5 runbook (run at the frozen release SHA, not before)

Setup (fresh container): `bash scripts/orm/bootstrap.sh` (creates PG role `orm`, db `orm_test`, installs gems; the
`orm` role was missing in a fresh container and every PG leg failed until it was created).
Env: `export PATH=/usr/lib/postgresql/16/bin:$PATH; pg_ctlcluster 16 main restart; export ORM_PG_URL=postgres://orm:orm@localhost/orm_test`
Rust: `rustup component add --toolchain 1.98 rustfmt clippy` if missing. One cargo job at a time.

| Tier | Command | Runtime (measured) |
|---|---|---|
| V0-V4 | `bash scripts/orm/verify.sh N --through V4 --strict` (unit form: `verify.sh unit --through V4`, unrecorded) | cold build ~20 min + tests ~35 min here (conformance sqlite 313 s, rev 190 s, perturb ~130 s, PG ~100 s); D258 measured 16 min warm |
| V2 clippy | included with `--strict` (skipped without it) | a few min warm; conformance clippy cold 8 min |
| V5 | `bash scripts/orm/verify.sh N` (full: V5 = guide_cov, mutants.sh, api_scan, 3x repeat, loco-rs suites, eval.sh, KPI bench) | not measured in this round |
| loco-rs lib | `LOCO_TEST_REDIS_SERVER=1 LOCO_TEST_POSTGRES_URL=postgres://orm:orm@localhost DATABASE_URL=$ORM_PG_URL bash scripts/orm/cargo.sh test -j2 -p loco-rs --lib --features postgres` | 4m47 warm, 1064 tests |
| maturity fault | `cd loco-orm-corpus/maturity && instruments/fault/run --round 1 --dialect sqlite\|postgres --seed <hex16> --out DIR --round-toml round.toml [--pg-url postgres://orm:orm@localhost/postgres] --budget-seconds 3085` | sqlite 1294 s (10,437 cases); postgres hits the 3085 s budget at 5,734 cases (truncated, exit 1) |
| maturity qgen | `instruments/qgen/run ...` same flags; needs `qgen-loco` built (release preferred) and gems | ~43-56 units/s here; see handoff notes |
| bench | `research/orm-eval/release-bench.sh 3` | ~9 min per pass |
