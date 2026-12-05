You work in your own git worktree (cwd), branch cut from claude/zen-cerf-rrf4oa. Small commits; do not push; the coordinator merges. Commit trailers:
Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>
Claude-Session: https://claude.ai/code/session_01GMTETfbX3DV4sLLRahSWXw

Checks: follow research/orm-eval/state/UNIT-CHECKS.md exactly (read it first). rustfmt/clippy are NOT required: spend no tokens on lint cleanups. Before handing back, `scripts/orm/verify.sh unit --through V4` must be green with KPI 4 at "0 of N still pass"; quote both lines in your report.

Hard rules: sea-query only under loco-orm/src/render/, sqlx only under loco-orm/src/driver/ (scripts/orm/layers.py; rank any new module there); no sea-orm; no string column names, dyn Any, ambient connection, implicit lazy loading, dynamic finders (owner-excluded). Typed, Rust-safe, ActiveRecord/Laravel-like ergonomics. No backwards compatibility. Rulings to follow: DECISIONS.md D61, D66, D87, D93, D94.
Shared files: DECISIONS.md and GAPS-PP.md append-only (write via a temp file, never truncate). New loco-orm features: SQL snapshot + behaviour tests on both dialects (pattern loco-orm/tests/q5_features.rs), a SPEC.md line, a guide example (loco-orm/docs guide; grep how q5 added section 39 and pick the next free number; if it collides at merge the coordinator renumbers).
Rails source: /home/user/orm-ext/rails-8.1.4.1/activerecord (test/cases, test/models, test/fixtures, test/schema, lib/).
Be economical with tokens: grep, read only what you need, run filtered tests while working. Stop after a complete batch rather than half of one.
Report <=150 words: what was built, rows ported per Rails file, unit-verify summary + KPI 4 line, gaps recorded, rulings you made (you decide API questions yourself per D93; list them in your D-entry, do not ask the owner).
