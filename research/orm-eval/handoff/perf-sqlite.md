# Handoff: SQLite read/insert performance (perf-sqlite)

Branch `claude/orm-unit-perf-sqlite`. Goal: bring loco-orm SQLite row reads and inserts to ≤1.5x of the raw engine on cells c2, c3, c5 and b2.

## State

- Tip `3700d2cd`: merge of integration `38063501a6`, clean, no conflicts. Nothing uncommitted. Fully pushed.
- Gate on `3700d2cd`: `layers.py` ok, `banned.sh` ok, `cargo test -p loco-orm --lib` 194 passed / 0 failed, `cargo test -p loco-orm-conformance` (sqlite + postgres) 0 failures, `cargo test -p loco-orm --test ui` ok, `clippy -p loco-orm -p loco-orm-macros --all-targets -D warnings` clean, `cargo +1.98 fmt --all` applied.
- F6 (`find loco-orm/src loco-orm-macros/src loco-inflector/src -name '*.rs' | xargs cat | wc -l`): 143804. Integration `38063501a6` is at 143806, so the branch is net −2.

## Commits on this branch (beyond integration)

| SHA | Change |
|---|---|
| `f60b1f3e` | Through-walks keep keys by position instead of cloning binds per level. Fetched chunks are spliced, not extended. SQLite getters are inlined. |
| `704dc6fc` | PERF-HUNT record of `f60b1f3e`. |
| `dd443f65` | Polymorphic preload: a row is moved out of its key map when each key was asked for once (`load::morph_take`, and the `fetch_all` / `attach_arms` code in `loco-orm-macros/src/gen_module.rs`, nested loader included). Shared rows are still cloned. Insert rows are sized from the last shape's width (`write.rs` `stored_row_hinted`). Adds an `op_of` helper. |
| `a965d75f` | Merge of integration `04a7d7fd97`. |
| `d4f93d07` | `morph_take` made hasher-generic and shortened (F6). |
| `3700d2cd` | Merge of integration `38063501a6`. |

## Numbers

Callgrind Ir per 2 runs, loco-orm vs floor (floor = raw SQLite C API, same pragmas):

| Cell | Base | Now | Floor | Ir ratio |
|---|---|---|---|---|
| c2 has_many through | 411.6M | 378.1M | 266.0M | 1.42 |
| c3 polymorphic preload | 217.5M | 192.8M | 150.1M | 1.28 |
| c5 bulk insert | 185.5M | 179.0M | 165.0M | 1.08 |
| b2 100-row decode | 532.3k/op | 511.9k/op | | |

c5 minor page faults went from 12371 to about 9450 with the exact-capacity insert rows.

Wall clock, 10 paired runs, `taskset` cpu 0, median loco/floor. Measured before the c3 move-out, which has **not** been timed yet:

| Cell | Original | Last measured |
|---|---|---|
| c2 | 1.62 | 1.53 (range 1.48–1.66) |
| c3 | 1.81 | 1.53 |
| c5 | 2.10 | 1.44 |
| b2 | 1.52 | 1.43 |

c5 and b2 meet the target. c2 and c3 are just over 1.5 (c3 should now be lower).

`PERF-HUNT.md` has the `f60b1f3e` line. The c3 move-out line (Ir 210.2M → 192.8M per 2 runs) and the c5 line (minflt 12371 → ~9450, wall 1.52 → 1.44) still need adding once wall timings are re-run.

## Next steps

1. Re-run the 10 paired wall runs on `3700d2cd` for c2/c3/c5/b2 and add the PERF-HUNT lines above.
2. c2 (needs ~1.42 → <1.35 in Ir to clear 1.5 wall). Rust self-cost over the floor is ~516K Ir/op. The largest parts:
   - `ReadConn::query` 73K
   - `walk_stages` 40K
   - `parse_naive_fast` 38K
   - `DirectRow::cell` 36K (marked `#[inline]` but not inlined)
   - i64 decode 31K
   - `Include::load` 29K
   - `HashMap<BindKey,()>` 27K
   - `Bind` drops 24K

   Concrete leads:
   - Redundant `BindKey` dedup sets. There are 320 inserts/op, from `Plan::add_tagged` (120), a filter distinct (100) and a `Vec<(Bind, Id)>` (100).
   - The `walks` cache in `load.rs::walk_stages` does `owners.to_vec()`, which causes 380 `Bind` drops/op.
   - `bkey` is called 1520 times/op and `decode_key` 840 times/op.
   - c2 must stay at 3 statements (posts, taggings, tags).
3. c3: re-profile after the move-out. The nested polymorphic loader still clones rows into `__rows` before `LoadSet::load`.
4. Profile with `valgrind --tool=callgrind` on the release `bench` binary from `research/orm-eval/loco-orm` (`cargo build --release --bin bench`). Run the bench cell alone with the floor binary for comparison.

## Rules this track ran under

- No edits to `scripts/orm/*`, `oracle/`, `TRACES.sha256`, `manifest/reasons.toml` or `research/orm-eval/state/api-index.txt`.
- Stay out of `loco-orm/src/exec.rs`, `loco-orm/src/exec/` and `loco-orm-macros/src/terminals.rs`.
- sqlx only under `loco-orm/src/driver/`; `unsafe` only in `loco-orm-sqlite-ffi`. No new crates.
- F6 net ≤0 vs integration.
- Merge integration (`claude/zen-cerf-rrf4oa`) before each push. No force-push.
