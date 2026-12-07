Cloud unit coordination (D117). You run in your OWN cloud session/machine; other units run in parallel on other machines (research/orm-eval/state/STATE.json `units`). A coordinator merges all of them into claude/zen-cerf-rrf4oa.
Setup: you start on claude/zen-cerf-rrf4oa. Run `bash scripts/orm/bootstrap.sh` (toolchain, PostgreSQL, Rails oracle at /home/user/orm-ext/rails-8.1.4.1). If PostgreSQL is down: `pg_ctlcluster 16 main start`. Work and commit on the branch your session was given (your outcome branch); push it with `git push -u origin HEAD:<that branch>` after each meaningful commit and at the end. Never push to claude/zen-cerf-rrf4oa or any other branch. No PRs, no issues, never publish crates.
- New Rails models go in your OWN file loco-orm-conformance/src/ar/assoc/<unit>.rs (e.g. r1.rs), declared by one line `pub mod <unit>;` inside the `pub mod assoc { .. }` block of src/ar.rs. Do not edit other units' models; reuse existing models in src/ar/assoc/*.rs where they fit.
- Guide: add your section at the end of loco-orm/docs/guide/querying.md as `## NN.` with the number given in your brief.
- Your DECISIONS number is given below; use no other. Add a `## D<n>` section and a `| D<n> | ... |` row to the table at the top of research/orm-eval/state/DECISIONS.md. DECISIONS.md and GAPS-PP.md are append-only. Do not touch scripts/orm/.
- Verify once at the end: `ORM_PG_URL=postgres://orm:orm@localhost/orm_test scripts/orm/verify.sh unit --through V4` (long timeout); use filtered `cargo test` while working.
- Every ported test asserts only via the oracle (scripts/orm/oracle_lint.py passes) and fails under ORACLE_PERTURB=1.
- The owner overrides SPEC §1.1's "out of scope, permanently" list (D61): only implicit lazy loading, dynamic finders, ambient connection, dyn Any and string column names stay excluded.
Commit trailers:
Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>
Claude-Session: <your own session URL>

Checks: follow research/orm-eval/state/UNIT-CHECKS.md exactly (read it first). rustfmt/clippy are NOT required: spend no tokens on lint cleanups. Before finishing, the unit verify must be green with KPI 4 at "0 of N still pass". If you cannot get it green, still push your branch and say so plainly.
Hard rules: sea-query only under loco-orm/src/render/, sqlx only under loco-orm/src/driver/ (scripts/orm/layers.py); no sea-orm; no string column names, dyn Any, ambient connection, implicit lazy loading, dynamic finders. Typed, Rust-safe, ActiveRecord/Laravel-like ergonomics. No backwards compatibility. Rulings: DECISIONS.md D61, D66, D87, D93, D94. You decide API questions yourself (D93); do not ask anyone.
New loco-orm features: SQL snapshot + behaviour tests on both dialects (pattern loco-orm/tests/q5_features.rs), a SPEC.md line, a guide example.
Rails source: /home/user/orm-ext/rails-8.1.4.1/activerecord (test/cases, test/models, test/fixtures, test/schema, lib/).
Be economical: grep, read only what you need. Stop after a complete batch rather than half of one.
Final message (<=150 words): branch name and last commit, what was built, rows ported per Rails file, unit-verify summary + KPI 4 line, gaps recorded, rulings made.

Process rules from batch 7 (D133-D138, owner-approved 5 Dec):
- Own your area: your brief names the loco-orm/src modules, guide page (loco-orm/docs/guide/<page>.md) and decision file (research/orm-eval/state/decisions/D<n>.md) you own. Touch shared files (lib.rs prelude, SPEC.md, the DECISIONS.md table) only by appending one line or row.
- Implement against the architect's signatures in your brief. If you need to change a shared public signature, stop and report it instead.
- Every new known_gap needs a one-line reason it cannot be built now (in GAPS-PP.md); otherwise build it. Call known_gap BEFORE Cx::new.
- Re-merge the base (`git fetch origin claude/zen-cerf-rrf4oa && git merge --no-edit FETCH_HEAD`) at each checkpoint and before the final check.
- Scoped check (D133): `scripts/orm/verify.sh unit --through V4` runs only the test binaries you touched when given `--only <bins>`; the coordinator runs the full verify. Run `cargo fmt` on the files you touched (D138).
- An Opus reviewer reads your diff before merge (coord/review.md); fix what it returns.
- Upstream ledger: if you hit a bug or silent mis-behaviour in a dependency (sqlx, sea-query, tokio, serde, ...), add a row to research/orm-eval/state/UPSTREAM.md (status `suspected`) with file:line and your workaround. Never file upstream yourself.
- Long commands (builds, `cargo test` of the conformance crate, verify): run them with the Bash tool's `run_in_background: true` and `timeout: 7200000`, writing output to a file. A foreground command that passes its timeout becomes a background task with a 30-minute limit and is killed before a build or verify finishes, so no completion notice ever arrives. Never end a turn waiting on a command with the default limit. To wait, use the Monitor tool with an until-loop on a done marker in the log. Do the build-free work (decision file, GAPS-PP, DECISIONS row) while it runs.
- Keep the coordinator informed: send a one-line send_message (@parent) each time you push, and your full report at the end. A unit that goes quiet for over 30 minutes is treated as stalled.
