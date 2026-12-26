You are taking over the Loco ORM build (crate `loco-orm`, a port of Rails ActiveRecord) in loco-rs/loco. The unit of progress is Rails tests ported and passing. Sea-ORM is gone from loco-orm and stays gone.

1. Check out and pull `claude/zen-cerf-rrf4oa` (the integration branch, at ea36e1515 or later).
2. Read `research/orm-eval/HANDOFF-NEXT-DEV.md` start to finish. It has the state, machine setup (PostgreSQL 16 and 18, the pg_dump pin, tools), how to run and score checks, the rules, and the ranked open items.
3. Do its "First thing to do" section:
   - Run full verify 148 with `ORM_PG18_URL` set (more than 15 GB free disk; one cargo job at a time; `RUSTUP_TOOLCHAIN=1.98`).
   - Score it with `research/orm-eval/coord/kit/coordinator/real2.py`. Expect all 9,494 Rails rows passing and loco-orm's own tests green with about 2,713 tests. If about 400 are missing, `RUST_MIN_STACK` is not reaching grp_aw_correlate and grp_in_m.
   - Then run `scripts/orm/mutants.sh`, the bench (`--allocs`, `--extra`) and `loco-orm-bench/compile_time.py`.
   - Fill in the bench and mutation rows of `research/orm-eval/state/QUALITY-2026-12-12.md`.
4. Fix anything red forward. Never force-push or rebase, and never excuse a missing feature as n/a; build it. Protected files change only in their own commit with a DECISIONS.md row. No crate publishing, pull requests or issues unless the owner asks.

Report to the owner in plain words, end results only.

The text below this line is the previous prompt (batch b160, verify 118). It is kept for history and is out of date.

---

You are taking over the Loco ORM build (crate `loco-orm`) in the loco-rs/loco repository. The previous coordinator stopped all work and handed it to you.

Start here:
1. Check out the branch `claude/zen-cerf-rrf4oa`, the integration branch, and pull it.
2. Run the `orm-resume` skill (`.claude/skills/orm-resume`). It runs `bash scripts/orm/bootstrap.sh`, which sets up the toolchain, PostgreSQL and the Rails oracle checkout, and then reads the state files in order.
3. Read `research/orm-eval/HANDOFF.md`, starting with the section "Handoff to the next developer" and the "Final unit states" table at the end. They list what is merged, what is not, and where each piece of unfinished work lives.

Where things stand:
- Batch b159 is merged into `claude/zen-cerf-rrf4oa`.
- Batch b160 is partly merged on `claude/orm-unit-sr` at f7015c447 (WIP). Start from that commit. Still to merge into it: AR 1418bdaff and CM 29d721813; CO waits for its duplicate-code check. Then run cargo check, `cargo test --no-run`, doctests, corpus, PG tests and ui on 1.98, and resolve the duplicate decision ids in DECISIONS.md (D721, D722, D789, D790, D792, D1954). Then merge the result into `claude/zen-cerf-rrf4oa`. Full list of b160 tips:
  - AR 1418bdaff
  - BE eb68e4066
  - AH 46b97ba60
  - AG fd09ac885
  - BK e3196a2f2
  - CW 34aa62404
  - CM 29d721813
  - CO only after its duplicate-code check
- After b160 lands, run verify:
  `RUSTUP_TOOLCHAIN=1.98 ORM_PG_URL=postgres://orm:orm@localhost/orm_test CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 bash scripts/orm/verify.sh <N>`
  Use the next unused number under `research/orm-eval/state/verify/`. Verify 118 stopped partway through; tiers V0-V2 passed.
- Unfinished unit work is on the `claude/orm-unit-<x>` branches. A "WIP" commit message marks work that isn't finished. The "Final unit states" table says what is left for each one.

Rules to keep:
- b160 merge rulings:
  - BE's `render/ddl.rs` and its index ui probes win over other versions.
  - Keep `adapters.get(other)` in `DatabaseUrl::parse_with`.
  - Run the in_quoting tests on SQLite and PostgreSQL.
- Re-record ui (trybuild) stderr files only on rustc 1.98. They are blessed for 1.98, and the default 1.97 prints different wording, so mismatches on 1.97 are false alarms.
- Never run two cargo jobs at once on one machine; it runs out of memory.
- `sqlx` only in `loco-orm/src/driver/`; `sea-query` only in `render/`. Check with `python3 scripts/orm/layers.py`.
- Quick gates before every merge:
  - `python3 scripts/orm/manifest.py lint`
  - `python3 scripts/orm/layers.py`
  - `bash scripts/orm/banned.sh`
  - `python3 scripts/orm/oracle_lint.py`
  - `cargo fmt --check`
- Protected files change only in their own commit, with their own decision row in `research/orm-eval/state/DECISIONS.md`:
  - `oracle/TRACES.sha256`, `oracle/schema`, `oracle/traces`
  - `mappings.toml`, `reasons.toml`
  - `scripts/orm/*`
  - `state/api-index.txt`
- A missing feature is never "n/a": build it (D205). Build features that lack a trace anyway and leave their manifest status unchanged (D960).
- New decisions take the number in `research/orm-eval/state/STATE.json` `next_decision`. Bump it when you use one.
- Re-recording the oracle and recording new traces are parked until the owner gives permission.
- Fix forward. No force-push, no rebase.
- Don't publish crates, and don't open pull requests or issues unless the owner asks.

Known stale doc: `research/orm-eval/state/deferred-audit.md`. Prevent-writes and native PostgreSQL enums are already built.
