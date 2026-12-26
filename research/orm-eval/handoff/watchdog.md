# ORM watchdog handoff (2026-12-19 12:46 UTC)

F6 = `find loco-orm/src loco-orm-macros/src loco-inflector/src -name '*.rs' | xargs cat | wc -l`, measured in a worktree at the exact SHA. Baseline 144,518; cap 145,905. A batch merges at its measured net, and the gap becomes debt the next batch pays.

History: aac4aa301 144,957 (debt 439) → 04a7d7fd9 143,754 (paid) → 38063501a 143,806 → 0cb561a33 143,868 → dd8dbef8c 143,868 (−650 vs baseline).

## Probe

For each changed branch:
1. Run `git merge-tree --write-tree $INT $BRANCH`. On a conflict, report the files.
2. Make a simulation commit with `git commit-tree`.
3. In a scratch worktree, run F6 and `cargo +1.98 fmt --all --check`.
4. Remove the worktree.

## Pending on dd8dbef8c

- shrink 4ab61b895: 143,746 (−122)
- core bd092c566: 144,141 (+273, in exec.rs; look for an offset)
- perf-pg 1ff673e05: 143,946 (+78). Boxed futures add one allocation per query, so it needs a bench before merging.
- perf-sqlite 3700d2cdf: 143,866
- gen, apps, pgrows: 143,868

## Open

- VERIFY V0–V5 at a single SHA.
- qgen runs at 90% (214,200 / 21,420). Restore 238,000 / 23,800 once qgen runs on release builds.
- Two reverted red statement-count rows need an owner.
- Owner-gated: c12, ratchet re-baseline, Step B.
- Backlog:
  - `#[model]` re-check
  - citext/ltree rerun safety
  - codemod deletion with Step B
  - F4 Amber
  - the PG speed gap

## Each cycle

- Run `git ls-remote`.
- Measure only the changed branches, merged onto integration.
- Re-verify integration F6 yourself.
- Check the fmt gate.
- Check a unit's results before calling it stalled.
- For any SHA you are given, run `git cat-file` and check its ancestry.
