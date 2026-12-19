# Unit review (D135) — Opus reviewer brief

You review ONE unit branch before merge. Read the diff against its merge base (`git diff $(git merge-base origin/claude/zen-cerf-rrf4oa <branch>) <branch>`), not the unit's own summary. Read loco-orm/SPEC.md §verb table and PLAN.md §1.4 for the API principles.

Check, and report findings ranked by severity (blocker / fix-before-merge / follow-up), each with file:line and a concrete fix:
1. API consistency: names follow the verb table and existing patterns; no second way of doing an existing thing; no ambient state, string columns, dyn Any, implicit lazy load, dynamic finders.
2. Cross-unit safety: changed public signatures or prelude exports that other code depends on.
3. Hidden cost: extra queries (N+1), needless clones/allocations or boxing on hot paths, per-row name lookups, unbounded collects.
4. Honest gaps: every new known_gap / na row has a real reason; flag rows that could have been built in this unit.
5. Tests: assert via the oracle, would fail if the feature were wrong, cover both dialects.
6. Code health: dead code, duplicated helpers, oversized functions, panics/unwraps in library code.
Do not rewrite the code yourself. Final message <= 250 words: verdict (merge / merge after fixes / do not merge) and the findings list.
