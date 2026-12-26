# F7: rebuild after adding one column

**Command** (from a clean checkout; `F7/setup.sh` builds both apps from the sources in `F7/apps/`):

```
research/orm-eval/results/F7/setup.sh /tmp/f7-work   # copies c2 + sea, scripts; dir defaults to ${TMPDIR:-/tmp}/f7-work
/tmp/f7-work/f7.sh                                   # warms both, then 5 interleaved pairs, prints both medians
```

One run = add one migration plus one field on `posts` (`edit.sh <app> addcol N`), then
`cargo +1.98 build --lib --bins -j4`, incremental on, `CARGO_PROFILE_DEV_DEBUG=0`
(the template default for the app crate is `line-tables-only`), wall seconds. Both apps are warmed
first, then 5 pairs run interleaved (loco, sea, loco, sea, ...) on the same 4-core box. Median of 5.
`c2` is the blog starter on loco-orm (builds against this checkout); `sea` is the same blog on loco-rs 1.4 + sea-orm 2.0.

## Result (reproducible apps, tree 339d4376c, run end to end from `setup.sh`)

| | runs (s) | median |
|---|---|---|
| loco-orm blog (c2) | 8.80 8.77 8.90 8.63 8.79 | **8.79** |
| SeaORM blog | 5.19 5.00 4.77 4.89 4.93 | **4.93** |

Ratio 1.78x (gap 3.9 s).

## Earlier run (scratch apps, tree a971d09b9)

My scratch c2 carried ~100 extra `viewsN` columns and migrations from earlier add-column runs, so it was heavier.
Same command: loco 11.56 11.08 11.08 11.85 11.39 (median 11.39), sea 6.32 5.81 5.47 5.83 5.55 (median 5.81). Ratio 1.96x.
The reproducible set above supersedes it (clean starter, no accumulated columns).

Caveats: the SeaORM app has a separate `migration` crate, which it also recompiles (~0.7 s of its time).
c2 has no `Cargo.lock` committed (it follows this checkout); sea's lock is committed. Toolchain 1.98 (`F7_TOOLCHAIN` overrides).
