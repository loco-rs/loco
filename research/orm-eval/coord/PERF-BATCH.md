# Performance and quality batch (2026-12-13), from QUALITY-2026-12-12.md KPIs 11-29

The owner asked for all fixes at once. Each unit owns the files listed and changes no other file.
Rules: write it all, then compile only (`scripts/orm/cargo.sh check/clippy`; no test runs). The coordinator runs
one full verify plus `loco-orm-bench/run.sh` and sends fix lists. Rails behaviour must not change: every row
that passes now must still pass. Protected files only in their own commit with a decision file and a
DECISIONS.md row. Push to `claude/orm-unit-<x>` and reply `FIX DONE <sha>`.

## Every unit, in its own files

1. 0 rustc warnings and 0 default clippy warnings.
2. 0 of these clippy lints: `format_push_string` (use `write!`), `significant_drop_tightening`,
   `needless_pass_by_value`, `assigning_clones`, `or_fun_call`, `format_collect`, `redundant_clone`,
   `future_not_send` (public async fns must be `Send`).
3. `missing_docs`: every public item documented.
4. No `unwrap`/`expect`/`panic!` reachable from caller input; an invariant keeps a one-line `// reason`.
Command: `scripts/orm/cargo.sh clippy -p loco-orm -p loco-orm-macros --lib --message-format=short -- -W missing_docs -W clippy::format_push_string -W clippy::significant_drop_tightening -W clippy::needless_pass_by_value -W clippy::assigning_clones -W clippy::or_fun_call -W clippy::format_collect -W clippy::redundant_clone -W clippy::future_not_send`, then filter to your files.

## Ownership and the unit's own targets

| Unit | Files (loco-orm/src unless said) | Own target |
|---|---|---|
| XF | `driver/**` | Prepare and cache INSERT/UPDATE/DELETE in the driver (PG and SQLite) while the Rails-visible statement pool keeps today's behaviour (D1901 rows in adapters/statement_pool, statement_cache, unprepared must still pass): new decision D3780. `is_cached_read` without allocating; `prepare` allocates nothing when no parameter is untyped. SQLite find-by-key is 1.27× raw sqlx with equal CPU work (callgrind): find the wait (pool checkout, worker hand-off) and remove it. Target ≤1.10× raw sqlx on every op |
| XA | `exec.rs`, `exec/**`, `connection_pool.rs`, `pool_settings.rs` | per-call overhead on the find path (Arc clones, hooks, instrumentation when nothing subscribes) |
| XB | `migrate/**`, `structure.rs`, `fixtures.rs`, `raw.rs`, `raw/**`, `unprepared.rs`, `insert_select.rs`, `upsert.rs` | lint sites (14 migrate, 12 raw.rs, 5 fixtures) |
| XC | `render/**`, `query.rs`, `query/**`, `statement_cache.rs`, `ast.rs`, `ast/**`, `expr.rs`, `filter.rs`, `scope.rs`, `scope/**` | a repeated query shape is not re-rendered: render (next) is 10 allocs / ~600 B today, target ≤2. Fewer allocations building the AST |
| XD | `types.rs`, `types/**`, `pg_value.rs`, `load.rs`, `model.rs`, `model/**`, `present.rs`, `serialized.rs`, `serializable.rs` | row decode: list 100 is 5.5 allocs per row, eager 8.2 per row; target ≤3 per row (eager ≤4). Avoid copying string binds where a borrow works |
| XG | `write.rs`, `write/**`, `validate.rs`, `constraints.rs`, `integrity.rs` | insert 64 allocs, update 84; target ≤40 each |
| XH | every other file in `loco-orm/src` | lint sites, docs, panics |
| XI | `loco-orm-macros/**` | clean build of the 30-model crate grew 12.7 s → 15.6 s; find the cause and cut it (target ≤12.7 s, `loco-orm-bench/compile_time.py`); generated code must not add warnings |
| XJ | `loco-orm-bench/**`, `Cargo.lock` | run the `--allocs` count for raw sqlx too, so allocations get a ratio; `cargo update -p serde_json` (≥1.0.157, RUSTSEC-2026-0649/0650/0659) and move off the yanked serde 1.0.229; record in a decision why chrono / chrono-tz / unsafe-libyaml stay or replace them if a maintained drop-in exists |

Not in this batch: splitting long functions and big files (KPIs 7-9), mutation testing (KPI 5).
