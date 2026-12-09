# Unit pre-submit checklist (process change 2026-12-08 13:50)

The review loop now runs BEFORE your full verify:

1. Build, then run your targeted tests (sqlite and pg) and the vi_/xx_ conformance binaries you touched.
2. Go through this checklist and fix what it finds.
3. Push and send the coordinator "REVIEW <sha>". The review takes a few minutes.
4. Apply the FIX list (if any), push again.
5. Run `ORM_PG_URL=... scripts/orm/precheck.sh` and get PRECHECK PASS (minutes; it catches base-merge compile breaks, reversed-select order dependence, stale equivalences and a stale PostgreSQL).
6. Recreate orm_test: `su postgres -c "dropdb --if-exists orm_test && createdb -O orm orm_test"` (stale orm_test state, such as leftover tables or an extension like pgcrypto, caused false failures).
7. Only then run the ONE targeted verify (D412): `scripts/orm/verify.sh unit --through V4 --only <bins>`, where <bins> = every conformance binary your diff touches, plus `loco-orm/lib,loco-orm/ui,loco-orm-macros/lib` if you touched `loco-orm/src` or `loco-orm-macros/src`, plus the binaries of the area your new API serves. Send "GREEN <sha> targeted: <bins>" with the pass lines. The full suite runs at base.
   A green that follows an ACCEPT goes straight into the next base verify. A green on a SHA that never got a review is reviewed first, so it costs you a round.

Every item below is a reason a submission came back FIX at least twice.

## Tests that cannot fail
- [ ] Every new check compares loco-orm output with an oracle value: `check`, `check_match` or `check_sql` on a recorded key. Never compare against a constant you wrote (`integer_class()`, a literal JSON value, `true`).
- [ ] Nothing overwrites a value loco-orm returned before the check (`held[..] = input.ser()`). If loco-orm diverges, use `known_gap(dialect, slug)` with a GAPS-PP row.
- [ ] No tautologies: asserting a value against itself, a loop over an empty list, or an early `return` that reads as a pass.
- [ ] Ask "if I deleted the feature, would this test fail?" for every row. If the answer is no, it is not a port.
- [ ] A negative unit test must put its input where the code under test actually acts. A keyword "not folded" test needs the keyword in a fold position.

## Classification
- [ ] `na(Rxx)` only when the Rails test asserts something with no loco-orm meaning. Check the reason text in reasons.toml. A row that asserts result rows, SQL or counts is observable behaviour: port it or gap it.
- [ ] Never reclassify a row that already has a passing port.
- [ ] Every closed gap updates GAPS-PP and the manifest status in the same commit. Every open gap has a one-line reason of its own, not "see above".

## Numbering (no more collisions)
- [ ] Use only the D numbers and SPEC §12 rows in your block (UNITS.md "Number blocks"). Need more? Ask the coordinator.
- [ ] Every decision you cite has a DECISIONS.md row and a `state/decisions/Dnnn.md` file, in its own commit.

## Safety of new behaviour
- [ ] Destructive writes (`delete_all`, `update_all`, `touch_all`, force variants) on a relation that matches nothing: 0 statements, 0 rows, through every combinator (`invert_where`, `unscope`, `merge`, `or`, `distinct`, CTE, set operations).
- [ ] A new model attribute or macro option is opt-in. Default behaviour for every other model is unchanged. It has a trybuild misuse probe (`tests/ui/*.rs` + `.stderr`).
- [ ] Driver changes stay inside `loco-orm/src/driver/` (sqlx), and render changes stay in `render/` (sea-query). No test-only `pub` items, recorders or counted variants: use `#[cfg(test)]` inside loco-orm.

## Merges
- [ ] After merging the base: check `loco-orm/docs/guide/querying.md` for duplicate or misplaced `## NNN.` sections, GAPS-PP for duplicated rows, and DECISIONS.md for duplicated rows.
- [ ] Do not push fmt or clippy churn that only rustc 1.98 asks for. The base runs 1.97.

## Shared files
- New SQL equivalences go in `loco-orm-conformance/manifest/sql-equivalences.d/<unit>.toml`, never in `sql-equivalences.toml`.
- UI probes need no list edit: `loco-orm/tests/ui.rs` discovers `tests/ui/<prefix>_*.rs` itself.
- GAPS-PP.md, DECISIONS.md, SPEC.md and COORD-LOG.md merge by union: append your rows, never reorder or rewrite another unit's rows, and after a merge check for stale duplicate rows.
