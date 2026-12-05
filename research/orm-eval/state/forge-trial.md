# Forge timing trial (v0.1.0) — INCOMPLETE: forge install blocked

## Machine
4 vCPU (nproc=4), 16 GB RAM (15.5 GB free), no swap, idle (load 0.00 at start), Linux 6.18, rustc toolchain 1.98, lld linker, debug=0 (bootstrap.sh cargo config). PostgreSQL 16 online.

## Results
Command: `cargo +1.98 test --no-run -p loco-orm -p loco-orm-macros -p loco-orm-conformance`, 3 runs each, `/usr/bin/time`.

| Scenario | cargo runs (s) | cargo median | forge median | ratio |
|---|---|---|---|---|
| cold (`cargo clean` first) | 121.34 / 129.36 / 128.98 | 128.98 | not measured | n/a |
| warm no-op | 0.21 / 0.24 / 0.21 | 0.22 | not measured | n/a |
| incremental (comment line in loco-orm/src/lib.rs, reverted) | 29.58 / 25.99 / 26.39 | 26.39 | not measured | n/a |
| `cargo test -p loco-orm` (SQLite) | 135.48 / 64.42 / 65.33 | 65.33 | not measured | n/a |

Notes: the first test run included compiling the test profile for extra crates, so 65 s is the steady figure. Cargo tests: 314 passed, 0 failed, 4 ignored (summed over all `test result` lines of run 1).
`/usr/bin/time` was missing and was installed with apt (`time`); an earlier attempt without it produced no numbers and was discarded.

## Install friction
Steps 3-5 (forge) were NOT run. I read `install.sh` (172 lines): it downloads a SHA-256-verified release tarball from github.com/0xtlt/forge, installs a pinned rustup nightly with rustc-dev/llvm-tools/rust-src, and runs `forge setup`. The attempt to execute it (`sh install.sh --version v0.1.0`) was denied by the Claude Code auto-mode permission classifier (reason given: "Undermining Oversight"). I did not retry or work around it.

## Test-count differences, crashes, miscompiles
None observed: forge was never run.

## To finish
Someone with authority to approve running the installer (or a Bash permission rule for it) must allow it; then steps 3-5 can be done, including the second-worktree comparison.
