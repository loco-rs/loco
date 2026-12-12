---
name: orm-resume
description: Resume the Loco ORM build (loco-orm) exactly where the previous coordinator left off. Use when asked to resume, continue or pick up the ORM work.
---
1. Run `bash scripts/orm/bootstrap.sh` (idempotent: toolchain, PostgreSQL, Rails oracle checkout). If PostgreSQL is down: `pg_ctlcluster 16 main start`.
2. Read, in order: `research/orm-eval/HANDOFF.md`, `research/orm-eval/state/STATE.json`, `research/orm-eval/PLAN.md`, `research/orm-eval/KPIS.md`, the table at the top of `research/orm-eval/state/DECISIONS.md`.
3. Continue the loop in HANDOFF.md §"The loop" from the first unchecked step in §"Next actions". Make decisions yourself (D93); do not ask the owner unless a goal itself is ambiguous.
4. Before stopping: update HANDOFF.md §"Next actions" and STATE.json `step`, commit with your session trailer, push to your branch.
