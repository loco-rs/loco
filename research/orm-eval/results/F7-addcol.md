# F7: rebuild after adding one column

**Command** (`research/orm-eval/results/F7/f7.sh`, with `edit.sh` and `cargo.sh` beside it):

```
S=<dir holding c2/ sea/ edit.sh cargo.sh> research/orm-eval/results/F7/f7.sh
```

One run = add one migration plus one field on `posts` (`edit.sh <app> addcol N`), then
`cargo +1.98 build --lib --bins -j4`, incremental on, `CARGO_PROFILE_DEV_DEBUG=0`
(the template default for the app crate is `line-tables-only`), wall seconds. Both apps are warmed
first, then 5 pairs run interleaved (loco, sea, loco, sea, ...) on the same 4-core box. Median of 5.

| | runs (s) | median |
|---|---|---|
| loco-orm blog (c2) | 11.56 11.08 11.08 11.85 11.39 | **11.39** |
| SeaORM blog (old Loco + SeaORM) | 6.32 5.81 5.47 5.83 5.55 | **5.81** |

Ratio 1.96x (gap 5.6 s). Run to run spread is about ±0.7 s.

Commit: `a971d09b9` (branch `claude/orm-unit-apps`), tree clean, i.e. without GEN's pending macro cuts.

Caveats: c2 and sea are scratch copies of the same blog app (the SeaORM one has a separate `migration`
crate, which it also recompiles: ~0.7 s of its time); they are not in the repo. Toolchain 1.98.
