# VERIFY handoff: maturity round 1

Round 1 ran at `11023395abe4e806913b499f66712455a7295648`. Verdict: **fail**.

The files from the round's output that are small enough to keep are in `handoff/round1/`. The full output (64 MB, mostly qgen cases and traces) was not committed.

## How round 1 was run

`scripts/orm/round.sh` was not run as a single command. Its steps were run by hand, one job at a time, in a detached worktree at the SHA above:

| job | step | command (inside the worktree) |
|---|---|---|
| J1 | 1 | the round.sh step-1 loop: corpus, corpus-seed-check, corpus-data-seeds |
| J2, J3 | 2 | `loco-orm-corpus/maturity/instruments/qgen/run`, sqlite then postgres |
| J6, J7 | 4 | `instruments/edge/run`, sqlite then postgres |
| J4, J5 | 3 | `instruments/fault/run`, sqlite then postgres |
| J8 | 5-7 + tail | round.sh from step 5 to the end, verbatim, with `VRUN=168` |

The steps ran in the order shown in the table. Fault ran after edge because the fault instrument builds its own binary inside its time budget, and it had to wait until verify's cargo work had finished. Row order in `steps.jsonl` does not affect the verdict.

`round1/hand-run.log` has every command with its exit code.

## Results

| step | instrument | sqlite | postgres |
|---|---|---|---|
| 1 | corpus (197 apps) | pass after correction (197/197) | fail: 196/197, `ticketing` |
| 1 | corpus-seed-check | pass | – |
| 1 | corpus-data-seeds | pass after correction (196/196) | pass |
| 2 | qgen | fail: truncated, 243600/261800 cases, 0 failed | fail: truncated, 147250/261800 cases, 0 failed |
| 3 | fault | fail: instrument does not compile | fail: same |
| 4 | edge | fail: 1 finding / 2235 | fail: 5 findings / 2245 |
| 5 | novelty | missing (round run without `--novelty`) | |
| 6 | traces | fail: no verify run with a `HEAD` file (see below) | |
| 7 | curve | fail (rc 1) | |

`summary.json` lists two corpus apps that disagree: `multidb` and `ticketing`.
- `multidb` is listed only because the original failing sqlite rows stay in `corpus-results.txt` alongside the corrections; both re-runs passed. See the correction below.
- `ticketing` on postgres is a real failure and has not been triaged: in `section_stats` row 3, loco-orm returns `[7,3,4,8]` and ActiveRecord returns `[6,3,4,8]`. It passes on postgres with the data seed.

### Correction: multidb on sqlite

The job environment exported `DATABASE_URL`; round.sh itself does not set it. multidb's ActiveRecord side (`apps/multidb/ruby/run.rb`, which uses `RAILS_ENV=test` configurations) merges `DATABASE_URL` into its primary connection. So it connected to Postgres and failed with "relation widgets does not exist".

Both multidb sqlite legs were re-run with `env -u DATABASE_URL`. Both pass with 0 differences, and correction rows were appended to `steps.jsonl`; the original rows were left in place. No other instrument reads `DATABASE_URL`, and qgen's ActiveRecord side passes an explicit config hash. Details are in `round1/corrections.txt`.

### qgen calibration note

Both qgen runs hit the per-instrument budget: 3085 s, which is `budget_seconds / 7`. An instrument that hits its budget writes `"truncated": true` and exits 1, so the step fails (INSTRUMENTS.md). Neither run found anything: 0 cases failed and there were 0 findings.

- sqlite reached 93% of the configured volume (238000 read trees + 23800 write sequences).
- postgres reached 56%. It shared the CPU with verify 167's build and tests for most of its run, so its throughput is understated. Don't use it for sizing.

`round.toml` on integration (34b7fa0fc6) has since cut the volume by about 90%, to 214200 / 21420. That fits sqlite. Whether it fits postgres is not known: first measure postgres on an idle machine with `round.sh N --calibrate`.

### fault: the instrument does not build

At this SHA, `loco-orm-fault` fails to compile with 76 errors. 75 of them are E0061, "this method takes 0 arguments but 1 argument was supplied", on calls such as `raw::query::<..>(s).all(db)` and `raw::execute(s).run(db)` in `loco-orm-corpus/maturity/fault/src/ops.rs`. The build log is in the full round output under `logs/fault-sqlite.log` and was not committed.

rustc names `loco-orm/src/raw.rs:95`, `run(mut self, db: &E)`, which does take an argument. That points to another zero-argument method resolving first. This has not been checked.

Fault needs a SHA where the crate compiles before it can give a result.

### edge findings

The findings are in `round1/edge/<dialect>/findings.jsonl`. Each line includes a replay command.

- **S1, both dialects.** On an empty table, the aggregates return `[count 0, min None, max None, sum Some(0), avg null, first false, exists false]`. The instrument flags this; the likely trigger is `sum` returning `Some(0)`.
- **S3, postgres only (4 findings).** Calling `min` or `max` on a boolean column sends `min(boolean)` / `max(boolean)`, and Postgres has no such functions.

None of the findings has been triaged.

## Verify runs at the round SHA

| run | PATH | V0 | V1 | V2 | V3 | V4 |
|---|---|---|---|---|---|---|
| 167 | default (`psql` 18, `pg_dump` 16) | pass | pass | pass (clippy skipped without `--strict`) | fail: 4 tests | skipped |
| 168 | `/usr/lib/postgresql/16/bin` first | pass | pass | pass | pass | fail: 3 tests |

Verify 167's V3 failures:

- **Three structure-load tests** (`ag_structure_options::postgres_schemas_flags_env_and_failures`, `st_structure::postgres_structure_round_trip`, `st_structure_flags::postgres_schema_selection_and_driver_flags`). All three fail with `unrecognized configuration parameter "transaction_timeout"`. That parameter exists only from Postgres 17, and psql 18 was being used against the PG16 server. With the PG16 tools first on PATH, all three pass alone (`round1/verify/167-reruns-pg16.txt`). These failures were environmental.
- **`qr_pg_integrity::…test_all_foreign_keys_valid_having_foreign_keys_in_multiple_schemas`**. It fails with: constraint `fk_rails_…` does not exist. It passes alone 5 times out of 5, passes in the whole `suite_a` run (252/252), and passes in verify 168. The likely cause, not proven, is that J3 qgen postgres was running against the same server at the same time.

Verify 168's V4 failures (`round1/verify/168-v4-failures.txt`), none of them triaged:

- `transaction_isolation__test_repeatable_read` (postgres conformance): Rails returns `"jon"`, loco-orm returns `"emily"`.
- `transaction_isolation__test_with_transaction_isolation_level_explicit_transaction` (postgres conformance): Rails returns 2, loco-orm returns 1.
- `kpi12_elock::e_lock_timeout` (suite_g, postgres): a timing assertion failed at 251 ms.

`perturb.txt` also contains failures, but those are the intended output of the perturbation check.

### Why step 6 cannot pass

round.sh step 6 looks for `state/verify/<K>/HEAD` with a value that is a prefix of the round HEAD. `verify.sh` never writes that file, and neither does anything else under `scripts/orm`. So step 6 fails with "no verify run at HEAD", even when `--verify-run` is given. It also needs non-empty `tests-loco-orm-{sqlite,postgres}.txt`; verify 168 has both. This gap is between two protected scripts and is left for whoever owns them.

## Rules for the next runner

1. **PG16 client tools first.** Put `/usr/lib/postgresql/16/bin` at the front of `PATH` for every Postgres run. The default `psql` is 18 while the server on port 5432 is 16.
   PG env: `ORM_PG_URL=postgres://orm:orm@localhost/orm_test` and `ORM_PG18_URL=postgres://orm:orm@localhost:5433/orm_test`. If a cluster is down: `pg_ctlcluster 16 main start` (and 18).
2. **No `DATABASE_URL` for round jobs.** round.sh does not set it, and multidb's ActiveRecord side reads it.
3. **One heavy job at a time.** Never run an instrument while verify or another cargo job is running: budgets are wall-clock, and contention shows up as truncation. Use `scripts/orm/cargo.sh` for all cargo work; it holds the shared lock.
4. **Expect the fault instrument to fail until its crate compiles at the round SHA.**

## How to run a round

```sh
# in a clean worktree at the SHA under test
export PATH=/usr/lib/postgresql/16/bin:$PATH
export ORM_PG_URL=postgres://orm:orm@localhost/orm_test ORM_PG18_URL=postgres://orm:orm@localhost:5433/orm_test
unset DATABASE_URL
bash scripts/orm/verify.sh <K> --through V4                    # gives step 6 its test logs (see the HEAD gap above)
bash scripts/orm/round.sh <N> --novelty none --verify-run <K>  # add --calibrate to measure throughput
```

round.sh writes `research/orm-eval/state/maturity/rounds/<N>/` and exits with:
- 0 if every step passed;
- 1 if any step failed;
- 2 on a usage or setup error;
- 3 if any step was missing.

The step-by-step definitions are in the round.sh header and in `loco-orm-corpus/maturity/INSTRUMENTS.md`.
