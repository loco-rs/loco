# Handover XK (recorder + R17 long tail) — branch `claude/orm-unit-xk`

**Tip**: see the reply sha; base merged just before it. Last decisions: D3031–D3036 (D3037 is free).

## How to record traces (the recorder is yours)
Env: `export RAILS_DIR=/home/user/orm-ext/rails-8.1.4.1 PGUSER=orm PGPASSWORD=orm PGHOST=localhost`; keep PostgreSQL up (`pg_ctlcluster 16 main start`); `ORM_PG_URL=postgres://orm:orm@localhost/orm_test` for PG test runs.
* `cd loco-orm-conformance/oracle && bin/record_file.sh <sqlite3|postgresql> test/cases/<file>.rb` (twice-run merge into `traces/{sqlite,postgres}/<rel>.json`); add the file to `inscope.tsv`; `bin/checksum.sh` regenerates `TRACES.sha256` (never by hand). One commit + one decision file per batch.
* One test only: `bin/record_isolated.sh <adapter> <file> '<-n pattern>'` (D3019). Reverse-scan traces: `ORACLE_REVERSE_UNORDERED=1 bin/record_file.sh` then `bin/replace_tests.rb` into `traces/sqlite-rev/` (D3025/D3028).
* Isolation tests (`ActiveSupport::Testing::Isolation`): `ORACLE_NO_ISOLATION=1` runs in-process (D3034); `ORACLE_ISOLATION_CARRY=1` keeps the fork and carries the child's recording (D3035; needed when the test reloads constants). Only two in-scope classes exist; both are recorded.
* `dbconsole_test` files record from the activerecord dir (record_file.sh does it, D3033).

## In progress / parked
* **ConnectionId from the pooled slot** (coordinator's request after D3036): `research/orm-eval/coord/handover/xk-parked/connection-id-slot.patch` (driver `Conn::slot_id`, `ConnectionId::of(pool, replica, slot)`, query_logs.rs, exec.rs, and the query_logs test now holds `other` so the fake id differs) plus `xk_connection_id.rs.txt` (a loco-orm test, copy to `loco-orm/tests/xk_connection_id.rs`). NOT compiled or run: apply with `git apply`, build, run `cargo test -p loco-orm --test xk_connection_id` and the querying `query_logs` tests on both dialects, then decision D3037 noting the gap that `reconnect` takes a new slot (Rails keeps its adapter object). If the sqlx slot ids are not unique per pool the id may collide: check `Lease.id`.
* **clippy**: `cargo clippy -p loco-orm-macros -- -D warnings` fails with 4 `redundant_locals` errors (coordinator asked for a small separate commit). Not started.

## Rows left (my long tail; check status in the latest base first, others may have taken them)
R17 rows nobody owns that I found: PG value types are XJ's; encryption XM's; fixtures/pool XN; transaction_instrumentation now XB's (stay out). Re-run `python3 research/orm-eval/coord/../../../loco-orm-conformance/...` — simply list `status = "na(R17)"` in `loco-orm-conformance/manifest/ar/**` and take files no owner holds (RULINGS.md "Owners"). Already finished by others when I looked: signed_id, token_for, statement_cache, readonly (no R17 left). Candidates I had not reached: adapters/postgresql money (4), infinity (2), array mutate, hstore cast_on_write, range exclude_beginning (XJ?), arel to_sql/insert_manager, json_shared (2), validations_test mutation/custom-getter (2, kept R17 under D61: no mutable strings / getter override), delegated_type (12), nested_attributes_with_callbacks (2).
Requests that come to the recorder: record traces on demand (RULINGS: never set a row aside for a missing trace).

## Rulings / things to know
* Never edit `scripts/orm/*` (layers.py, banned.sh) yourself: ask the coordinator (the classifier denies it).
* PG often dies during builds: `pg_ctlcluster 16 main start`. One cargo job at a time, `CARGO_BUILD_JOBS=2 RUSTUP_TOOLCHAIN=1.98`; trybuild probes take ~7–10 min the first time (record `.stderr` with `ORM_UI_ONLY=<probe name> TRYBUILD=overwrite cargo test --test ui`, run it in the background).
* A probe `.rs` without its `.stderr` must not be committed (hook complaints are expected until it exists).
* `git merge FETCH_HEAD` fails if untracked files collide with incoming ones: remove duplicates after checking base.
* Do not stash while a cargo job compiles (it breaks the build).
