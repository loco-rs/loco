# Proposed script changes for round-1 step 6 and step 5 (protected files; not applied)

## 1. scripts/orm/verify.sh: write state/verify/<K>/HEAD

round.sh step 6 looks for `state/verify/<K>/HEAD` (round.sh lines 174-178) and fails with
"no verify run at HEAD" when no run has one. Nothing writes it. Proposed diff (verify.sh line 89):

```diff
 mkdir -p "$D"
+# round.sh step 6 joins a round to the verify run at its HEAD: record the commit this run tests.
+git -C "$L" rev-parse HEAD >"$D/HEAD"
```

`$D` is moved to `$FINAL` on exit, so `verify/<K>/HEAD` exists once the run ends. Existing runs
(e.g. 168) can be given the file by hand, or round.sh can be passed `--verify-run 168`
(only valid if the checkout's HEAD matches the file, as round.sh checks).

## 2. step 5: no script change needed

round.sh already takes `--novelty new-app|review|none`; the default is `none`, which records step 5
as `missing`. Round 1 was run by hand without the flag. Per round.toml `[novelty]` the sequence is
app, review, app, review, so round 1 is `--novelty new-app` (first app holdout1) and the item itself
must exist before the round is run. Run `scripts/orm/round.sh 1 --novelty new-app` (or run the
hand-run steps with that value passed to J8).
