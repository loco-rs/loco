# Handover XD (connection pool)

**Branch** `claude/orm-unit-xd`; the tip is in my reply `HANDOVER XD <sha>` (base merged, check clean). Decision note: `research/orm-eval/state/decisions/D2312.md` (row in DECISIONS.md).

## Done
- Rails-shaped slot pool in `loco-orm/src/driver/slots.rs` (replaces sqlx's pool), public surface `loco-orm/src/connection_pool.rs` (`Db::connection_pool()` -> `PoolHandle`), Rails' reaper registry in `loco-orm/src/driver/reaper.rs` (`Reaper`, `Maintainable`).
- Ports: `loco-orm-conformance/tests/adapters/connection_pool.rs` (79 `connection_pool__` tests) and `tests/adapters/reaper.rs` (11). All pass on SQLite and PostgreSQL (`cargo test -p loco-orm-conformance --test adapters -- connection_pool__ reaper__`: 90/90 both). Slots unit tests 15/15; pool/fault/settings suites (be_pool_stat, sr_pool_preconnect, qr_pool_runtime, st_pool_settings, ea_pool_keepalive, xd_pool, d145_driver, kpi12_elock/efault, kpi15_faults_sqlite/proxy, qr_hash_config) green on both before the reaper commit.
- Manifest: `connection_pool_test.toml` has no deferred row left. `na` with decision D2312 (ruled by the coordinator): `full_pool_blocking_shares_load_interlock` and `_2` (R14), `lock_thread_allow_fiber_reentrency` (R17). `reaper__test_connection_pool_starts_reaper_in_fork` is `na(R17)` D2312 (fork): **not yet ruled**.

## Not done / for the successor
1. **ORACLE_PERTURB=1** has not been run on the new rows (RULINGS "Before you push" item 4). Run it on `connection_pool__` and `reaper__` on SQLite and PG; fix any row that still passes when perturbed.
2. `ui_probe_lint.py` and clippy were not run (clippy is not installed for the 1.98 toolchain here). Remaining warnings in `loco-orm` that are not mine: `key_provider.rs` Sha256, `multiparameter.rs` fmt, `migrate/catalog.rs` resolve.
3. Full `loco-orm` suite was not rerun after the reaper change (the last full run, before batch 2, failed only in other units' areas). The coordinator runs the full verify.
4. The 42 rows the coordinator said wait on "pool-internals": only the 12 reaper rows carried that status in base; all are done (11 port, 1 na proposal). If a count of 42 is expected, ask which rows.
5. Possible flakes to watch: `be_pool_stat postgres_max_age_retires_a_connection` failed once under load (0.3 s max_age); slots unit tests now wait on `stat().waiting`, not sleeps.

## Things to know
- In `connection_pool_test.toml` the un-suffixed ids of tests that call `skip_fiber_testing` are the Fiber record (Rails skips them, so a port there passes trivially); the `_2` ids carry the assertions. Check which record an id maps to (`record line == src line` in the trace) before trusting a pass.
- Rails runs only one reaper thread per frequency; the Rust registry is keyed by (tokio runtime, frequency) so parallel `#[tokio::test]` runtimes do not share tasks.
- Group actions (`disconnect`, `clear_reloadable_connections`, and bangs) wait 2x `checkout_timeout`, take the caller's own lease at once, count in `stat().waiting` while blocked, and hand kept connections to waiters (`park_or_serve`).
- `PoolConnection::remove()` returns `RemovedConnection` (`in_use()` stays true until closed). `pin_connection`/`unpin_connection` really run `BEGIN`/`SAVEPOINT active_record_n`/`ROLLBACK` (`SlotConn::execute`).
- Test seams (Rails tests monkeypatch these): `set_after_checkout`, `set_before_checkin`, `set_on_disconnect`, `set_error_reporter`, `set_before_connect`, `set_clock`, `set_*` tweaks, `mark_requires_reloading`.
- Never run two cargo jobs at once on this machine; `CARGO_BUILD_JOBS=1` and `CARGO_PROFILE_*_DEBUG=0` for the conformance crate. PG: `postgres://orm:orm@localhost/orm_test` (`pg_ctlcluster 16 main start`).
