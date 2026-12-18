# verify 163

- Tested tree: integration 8976a67a6, merged into this branch as 910e7d4a9 (code identical to 8976a67a6 outside research/orm-eval/state). HEAD holds `git rev-parse HEAD` of the tested tree.
- Every tier, strict clippy and the full kpi12 apps axis ran on this one tree. This is the F8 claim run.
- V0–V4: `verify.sh 163 --through V4` (verify-v0-v4.log). A first attempt started without ORM_PG_URL (lost in a container restart) and failed V4 on that setup alone. It was set aside uncommitted and the run was repeated in full with ORM_PG_URL set.
- V5 and the post-steps ran as tracked parts, each under the 2h task limit (v5-parts.log).
