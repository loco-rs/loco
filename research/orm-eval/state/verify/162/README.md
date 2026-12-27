# verify 162

- Tested tree: integration 421c712c3, merged into this branch as 2f070bae2 (same code).
- Not an F8 claim (f8_claim=false). Every tier was run on this one SHA.
- kpi12 apps: n/a. The corpus doesn't compile on this SHA, because the per-column setters were removed and the corpus `.set` migration only landed in e7f64b1da. The rc 101 in kpi12-apps.txt (run committed in 5f8403d5c) is recorded as n/a, not as a fail.
- Strict clippy (-D warnings, --all-targets) was run anyway: rc 0 for loco-orm --all-features, loco-orm-conformance, loco-rs, loco-gen, and loco-gen --all-features (clippy-strict/summary.txt).
- round: not applicable (round.sh not written; M1 calibration pending; last coverage report 12-09).
- V5 was split into tracked parts, each under the 2h task limit (v5-parts.log).
