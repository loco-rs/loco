# verify 163

- Tested tree: integration 8976a67a6, merged into this branch as 910e7d4a9 (code identical to 8976a67a6 outside research/orm-eval/state). HEAD holds `git rev-parse HEAD` of the tested tree.
- Every tier, strict clippy and the full kpi12 apps axis ran on this one tree. This is the F8 claim run.
- V0–V4: `verify.sh 163 --through V4` (verify-v0-v4.log). A first attempt started without ORM_PG_URL (lost in a container restart) and failed V4 on that setup alone. It was set aside uncommitted and the run was repeated in full with ORM_PG_URL set.
- V5 and the post-steps ran as tracked parts, each under the 2h task limit (v5-parts.log).
- Results: V0–V5 pass; bench rc 0; kpi12_apps test 54/54 with the pg tier on; strict clippy rc 0 on all five runs (clippy-strict/summary.txt). No code changed on this branch after the tested tree.
- Full corpus (every app with SPEC.md, both dialects): 172 of 181 apps agree. The 9 that do not are outside the kpi12_apps list. See kpi12-corpus/README.md.
- summary.json: the mutation and repeat keys were added from mutants.json and repeat-1..3.txt after the parts ran, as on 162; kpi.py then ran once on that file.
- KPI 17 label in KPI.md set by hand after kpi.py (time ratio, lower = faster; sqlite runs on loco's direct driver).
- round: not applicable (round.sh not written; M1 calibration pending; last coverage report 12-09)
- F8 claimed on this tree. Note on "no reruns": the V0–V4 rerun above repeated the whole run after a setup failure (env var missing) before any test ran on pg. No test was rerun.
