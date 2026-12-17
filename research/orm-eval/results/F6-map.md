# F6: where the lines are (loco-orm/src and loco-orm-macros/src)

Measured at the branch tip after `4afa4334b`. 146,029 lines of Rust in `loco-orm/src` and `loco-orm-macros/src`, of which 8,210 are `#[cfg(test)]` modules inside src and 17,895 are `//` comment lines (doc comments included).

Method for the "repeat" column: every 6-line window in the non-test part of a file, whitespace-normalised, blank/brace-only starts skipped, windows under 150 characters skipped. A window that occurs again later in the same file counts its later copies. That finds copy-paste only; code that is repeated with different types or names does not show. Across the whole tree only 969 lines are exact repeats (0.7%), so the cuts below are structural, not copy-paste, and the estimates are guesses from reading, not measurements. Moving tests out of src does not reduce the total and is not counted.

| # | file | lines | tests in file | comment lines | exact repeats | reducible (guess) | method | owner |
|---|---|---:|---:|---:|---:|---:|---|---|
| 1 | load.rs | 7,459 | 224 | 1,022 | 151 | 300-500 | the include families (belongs/has/habtm/through/poly) loaded by one generic pass; the repeated `Include` cutting | GEN |
| 2 | migrate/schema.rs | 5,419 | 0 | 688 | 51 | 100-150 (about 50 done) | `toggled` helper done; column-type families by macro; the DSL builder methods | BENCH (done), then open |
| 3 | exec.rs | 5,419 | 1,348 | 813 | 6 | 150-250 | executor wrappers done (-158, -132); `Skipping` and the instrument hooks are the rest | CORE |
| 4 | write.rs | 5,373 | 428 | 666 | 50 | 150-250 | insert / insert_all / upsert / update_all builders share the same column-binding walk | CORE |
| 5 | query.rs | 4,976 | 0 | 786 | 58 | 50-100 | join and filter builder families; a helper for derived/lateral joins cost more than it saved, reverted | BENCH tried; APPS is editing `all` |
| 6 | write/assoc.rs | 4,118 | 0 | 513 | 131 | 100-200 (10 done) | `set_ids_in` and `build_added`-style blocks are repeated per proxy with different types; needs a trait with associated types, not a helper | APPS |
| 7 | expr.rs | 3,609 | 0 | 510 | 20 | 50-100 (56 done) | operator impls via macro; the typed-column traits | BENCH (done) |
| 8 | model.rs | 3,510 | 0 | 718 | 57 | 100-200 | `Model` default methods repeated for finder/scope families | GEN / APPS |
| 9 | render/ddl.rs | 3,401 | 1,484 | 139 | 0 | 0-50 | 44% is tests; the rest has no copy-paste | CORE |
| 10 | pg_value.rs | 3,378 | 464 | 275 | 17 | 100-200 | per-type encode/decode pairs by macro | CORE |
| 11 | fixtures.rs | 3,248 | 26 | 441 | 39 | 50-150 | per-type fixture generators | VERIFY / GEN |
| 12 | write/graph.rs | 3,087 | 0 | 376 | 26 | 30-80 (about 90 done) | `attachment_defaults!` and helpers done; the remaining kid impls differ in logic | BENCH (done) |
| 13 | migrate/reflect.rs | 3,034 | 232 | 391 | 0 | 0-100 | per-dialect catalog queries differ in SQL, not in shape | CORE |
| 14 | driver/slots.rs | 2,621 | 170 | 229 | 12 | 0-100 | pool slot state machine; no obvious repeat | CORE |
| 15 | raw.rs | 2,566 | 141 | 338 | 12 | 50-150 | raw-SQL entry points per row shape | CORE |

Totals: the 15 rows hold 59,000 of the 146,000 lines. If every guess came true the cut would be about 1,300-2,500 lines (1-2% of the tree); about 400 have been cut so far this build (executor wrappers -158, kid traits and executors -132, schema/graph -99, IN lists -56, assoc -10).

What would move the number more: comments are 17,895 lines (12%) and test modules in src are 8,210 (6%), neither of which is code to remove; the large single files (load.rs, schema.rs, exec.rs, write.rs, query.rs) hold the logic itself. A 10% cut of the tree is not reachable by deduplication alone.
