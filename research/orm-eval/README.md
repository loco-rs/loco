# ORM evaluation evidence (Loco 2.0)

Evidence gathered to decide Loco's ORM strategy. Nothing here is built by the Loco workspace.

## Open question (maintainer, 2026-12-02)
The decision comes down to three options, and the final judgement is to be made only among these:
1. Build on low-level ORM infrastructure such as sea-query (the SQL AST/builder under Sea-ORM).
2. Build from scratch on sqlx, the way Laravel for Rust did.
3. Build on top of sqlx directly.

Criteria: developer experience, the high-level API, a robust and correct implementation, and
features; reliable, solid, no bugs. **Out of scope:** compile times and performance. Diesel is not a candidate.

## Contents
- `BRIEF.md`: the shared scenario, safety probes p1-p7 and bench b1-b5 every ORM implemented.
- `CRITERIA.md`: the feature matrix (section 13) and reliability evidence (section 14) definitions.
- `ANALYSIS.md`: Fable's first-pass analysis (it predates the latest Toasty/Sea-ORM results and
  still argues from compile time and Diesel; it is superseded by the open question above).
- `BENCH-RESULTS.md`: the clean serial benchmark rerun (raw JSON in `rerun/`), kept for reference.
- `<orm>/REPORT.md`: per-ORM report with citations. `sea-orm/`, `laravel/` (Laravel for Rust),
  `toasty/`, `sqlx-raw/`, `activerecord/` (Rails reference), `diesel/` (reference only).
  Each directory also has the scenario code, `out.json`, the probes and their compiler/runtime output.

Clones the reports cite (`ext/...`) are not committed. Report paths that start with
`/tmp/claude-0/.../scratchpad/orm-bench` now refer to this directory.

Excluded from the commit: build output, vendored gems, Toasty's CLI build and the SQLite databases.
