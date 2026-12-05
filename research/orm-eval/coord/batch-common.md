
Batch-4 coordination (4 units run in parallel: H1 habtm + join-model ports, D1 default scope + unscope, I1 inverse_of, W1 association writers):
- New Rails models go in your OWN file loco-orm-conformance/src/ar/assoc/<unit>.rs (e.g. h1.rs), declared by one line `pub mod <unit>;` inside the `pub mod assoc { .. }` block of src/ar.rs. Do not edit other models; define your own struct for a table if you need a different relation set. Reuse existing models in src/ar/assoc/{f1,f2,f3,s1,n1,v1,p1}.rs where they fit.
- Guide: add your section at the end of loco-orm/docs/guide/querying.md as `## NN.` with the next free number; the coordinator renumbers at merge.
- Your DECISIONS entry number is given below; do not use another. If you change any file under scripts/orm/, also add a table row `| D<n> | ... <filename> ... |` to DECISIONS.md (the ratchet requires it) — better: don't touch scripts/orm/.
- Postgres is up at postgres://orm:orm@localhost/orm_test: run verify as `ORM_PG_URL=postgres://orm:orm@localhost/orm_test scripts/orm/verify.sh unit --through V4`. Four units share one cargo build lock, so a verify can take 30+ min: run it with a long timeout, and run it ONCE at the end, using filtered `cargo test` while working.
- Every ported test must assert only via the oracle (no bare assert!/assert_eq!; scripts/orm/oracle_lint.py must pass) and fail under ORACLE_PERTURB=1.
