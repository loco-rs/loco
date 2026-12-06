# Forge timing trial (v0.1.0)

Throwaway timing-only trial. No project file changed except this one.

## Machine
4 vCPU (nproc=4), 16 GB RAM (15.5 GB free), no swap, idle (load 0.00), Linux 6.18, cargo toolchain 1.98 (lld, debug=0 via bootstrap.sh cargo config). PostgreSQL 16 online (not used by the SQLite test run).
Forge v0.1.0 uses its own pinned toolchain **nightly-2026-11-13 (rustc 1.102.0-nightly)**, not 1.98 (`forge` ignores `+1.98`). That is a confound for every comparison below.

## Results
Command: `cargo +1.98 test --no-run -p loco-orm -p loco-orm-macros -p loco-orm-conformance` vs `forge test --no-run <same -p flags>`, 3 runs each unless marked, `/usr/bin/time` wall seconds, median.

**Default forge** (`--power auto` = "leaves 4 cores free": on this 4-core box cargo was spawned with `-j 1`):

| Scenario | cargo median | forge median | ratio (forge/cargo) |
|---|---|---|---|
| cold (cargo clean; forge store warm after run 1) | 128.98 (121.3/129.4/129.0) | 363.50 (393.6/360.0/363.5) | 2.8x slower |
| cold, `--no-store` (n=1) | n/a | 403.88 | 3.1x slower |
| warm no-op | 0.22 | 0.18 | ~same |
| incremental (blank comment in loco-orm/src/lib.rs) | 26.39 (29.6/26.0/26.4) | 86.07 (88.4/86.1/85.3) | 3.3x slower |
| `test -p loco-orm` run (SQLite; first run builds, excluded) | 65.33 (135.5*/64.4/65.3) | 61.24 (237.5*/59.2/61.2) | 0.94x (test binaries are run by libtest either way) |

**`forge ... --power max`** (added, because the default throttle dominated):

| Scenario | cargo median | forge median | ratio |
|---|---|---|---|
| cold (cargo clean, forge store warm) | 128.98 | 146.99 (n=1) | 1.14x slower |
| warm no-op | 0.22 | 0.17 (0.34/0.18/0.17) | ~same |
| incremental | 26.39 | 25.60 (25.7/25.6/24.2) | 0.97x (noise) |

**Second worktree, fresh target dir** (`git worktree add --detach ../wt2`, `CARGO_TARGET_DIR` overridden because ~/.cargo/config pins an absolute target-dir; n=1 each, forge `--power max`, store already warm with 508 units):

| Scenario | cargo | forge | ratio |
|---|---|---|---|
| fresh target (build from empty) | 144.78 | 147.03 | 1.02x |
| then incremental | 27.37 | 28.60 | 1.04x |

Store afterwards: 508 units, 594 MB, "reused 485 times, 156.1 s of rustc skipped". Despite this, a cold build from a warm store was no faster than stock cargo here (the cold forge run with a warm store, 147 s, vs the first-ever run, 394 s at default power, mostly reflects the -j 1 throttle).

## Verdict (one line)
On this 4-core box Forge v0.1.0 did not beat stock cargo: at default settings it was ~3x slower (throttled to `-j 1`), and at `--power max` it was roughly equal (0.97x-1.14x), so no speed-up from the no-LLVM backend or the store on these crates.

## Install friction
- `curl | sh` was first blocked by this session's permission classifier; it ran after explicit user approval. I read install.sh beforehand (SHA-256-verified release tarball, rustup nightly install, `forge setup`).
- Install took 22 s (including the nightly toolchain download), `forge doctor`: all pass, 0 warnings.
- `forge` does not honour `+1.98`; it forces its pinned nightly. PATH was set for my commands only; no rc file edited.
- `/usr/bin/time` was missing and was installed via apt (`time`).
- `--power auto` default is a trap on small machines: "leaves 4 cores free" means `-j 1` on 4 cores.

## Test-count differences (step 5)
| | cargo 1.98 | forge (nightly), `test -p loco-orm` | forge, `--no-fail-fast` |
|---|---|---|---|
| passed | 314 | 227 | 313 |
| failed | 0 | 1 (`ui`, trybuild) | 1 (`ui`) |
| ignored | 4 | 0 | 4 |

Differences:
1. The trybuild `ui` test fails under forge: every `tests/ui/*.rs` case reports `mismatch` (stderr snapshot differs). Most likely cause is rustc 1.102-nightly diagnostic text vs the 1.98 snapshots, not codegen; not verified (I did not run stock cargo on the nightly to separate the two).
2. Without `--no-fail-fast`, the run stops at that failure, so later test binaries never ran (227 vs 314). With `--no-fail-fast`: 313 passed + 1 failed = 314, matching cargo's 314 passed. The 4 ignored match.
Everything else: same test binaries, same per-binary counts.

## Crashes / miscompiles
None observed. No crash or wrong-output failures other than the `ui` snapshot mismatches above.

## Caveats
n=1 for several rows (marked); first cold forge run had an empty store; machine was not otherwise loaded. The 90-minute time-box was approximately used up; the `--power max` cold build was measured once.
