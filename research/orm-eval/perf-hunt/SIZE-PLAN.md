# Size plan: top 20 places to cut (APPS, 16 Dec)

**Baseline (production code, `wc -l`, 16 Dec, on 6aaf3030f):** loco-orm/src 130,127 minus inline `#[cfg(test)]` blocks and test-only files (`tests.rs`, `mut_tests.rs`: 10,130) = 119,997; loco-orm-macros 13,942; loco-orm-sqlite-ffi/src 612. **Total 134,551.** Target -20% = **107,641**, i.e. cut about 26.9k. Bench, tests, conformance and corpus are outside the figure; moving tests is not a cut.
Savings are estimates from file size, duplication counts (8-line window matches) and external-use greps. None is verified yet; each batch re-measures. Nothing is edited until the rename is merged.

| # | Where | Lines now | Est. saving | Basis / how |
|---|---|---|---|---|
| 1 | (dropped: inline tests are outside the metric) | - | 0 | - |
| 2 | `pg_value.rs` + `pg_func.rs`, shrink only. Every part maps to Rails' PostgreSQL OID types and has conformance cases (files mentioning it: hstore 12, ranges 2+, inet/cidr/macaddr 5/8/3, money 20, point 76, polygon 2, infinity 31), so nothing is deleted | about 4,400 (production part) | 1,000-1,500 | shared `macro_rules!` for the per-type parse/format/Operand impls; delete only helpers with no caller |
| 3 | `migrate/schema.rs` column DSL methods (one near-identical method per type/option) | 5,532 | 1,500-2,000 | `macro_rules!` per type family, as Rails' `column_types` |
| 4 | `load.rs` tuple/marker trait families (Load/LoadSet/MarkHead/AdoptHead/Adopt/CountedAs impls) | 7,458 | 1,200-1,600 | one `macro_rules!` per tuple arity; 104 duplicate windows |
| 5 | `write/graph.rs` + `assoc.rs` + `nested.rs` | 8,619 | 1,200-1,800 | 182 + 77 duplicate windows in graph/assoc: has_one/has_many/habtm branches share a body |
| 6 | Macros `gen_*` token builders (GEN) | 13,942 | 1,200-1,800 | repeated per-field/per-relation quote blocks into helpers |
| 7 | Reflection: `migrate/reflect.rs`, `render/reflect.rs`, `catalog.rs`, `dump.rs`, `structure.rs`, `drift.rs` (PG and SQLite branches) | about 8,900 | 900-1,300 | one shared row-to-description path with a dialect query table |
| 8 | (withdrawn: no comment trimming for the count) | - | 0 | - |
| 9 | `fixtures.rs` | 3,247 | 700-1,000 | 99 external users, so only dedup; no API change |
| 10 | `exec/guard.rs`, `exec/cache.rs`, `exec.rs` (156 + 42 + 65 duplicate windows) | about 8,000 | 700-1,000 | guards repeat the Executor forwarding; one forwarding macro. CORE owns exec |
| 11 | `driver/postgres.rs` + `driver/sqlite.rs` shared glue (68 duplicate windows each) | 2,668 | 400-600 | shared helpers in driver/mod.rs. BENCH/CORE own these files |
| 12 | `raw.rs` | 2,934 | 400-700 | 814 external files use it; dedup of the typed row accessors only |
| 13 | `msgpack.rs` + `msgpack/` | 1,031 | 300-500 | only the subset the serializers use |
| 14 | `serializable.rs`, `serialized.rs`, `inspect.rs`, `integration.rs`, `upsert.rs` | 2,700 | 400-700 | overlapping helpers; `serialized` and `insert_select`/`present`/`unprepared` have 0 external uses, check for dead code first |
| 15 | `error.rs` + `error/text.rs` message tables | about 1,900 | 250-400 | table-driven text |
| 16 | `exec/instrument.rs`, `query_logs.rs`, `exec/explain.rs` | about 2,900 | 300-500 | |
| 17 | `migrate/tasks.rs` + `runner.rs` + `recorded.rs` | 4,021 | 400-700 | |
| 18 | `encryption*.rs`, `crypto.rs`, `key_provider.rs` | about 2,350 | 200-400 | |
| 19 | `loco-orm-bench` (2,659) and `sqlite-ffi` (871) | 3,530 | 300-600 | BENCH/CORE own these |
| 20 | `#[doc(hidden)]` + `#[allow(..)]` shims, wrappers kept for old call sites (841 hidden items) | n/a | 500-1,000 | find callers; delete the ones with none |

Sum of rows 2-20 is roughly 11,000-17,000 against 26.9k needed. The plan does not reach -20% by dedup alone; the rest needs a feature-level decision (a Rails feature with no conformance case and no app use) or a different design for a large module. Candidates for that discussion, each needing a list of what maps to Rails before any delete: `fixtures.rs` (3.2k), `raw.rs` (2.9k), `msgpack` (1.0k), `zone.rs` (0.7k), `integration.rs` (0.5k), `upsert.rs` (0.7k). Comments are not trimmed for the count; public doc comments stay (row 8 is withdrawn).

Method per batch: pick 3-5 rows, edit, `cargo test -p loco-orm -- --skip app_` once, conformance once, record the line delta (`git diff --shortstat`) and a bench run for any hot-path row.

## Measured duplication (after rename merge)

Normalized 6-line windows, comments and blanks removed, whole file. "Covered" is lines in a
repeated window; the realistic saving is about half.

| File | Covered | Realistic saving |
|---|---|---|
| migrate/schema.rs | 538 / 4438 | ~250 (the column DSL is already `macro_rules!`) |
| load.rs | 705 / 5943 | ~350 |
| write/graph.rs | 632 / 2595 | ~300 |
| write/assoc.rs | 615 / 3377 | ~300 |
| write/nested.rs | 30 / 1041 | none |
| query.rs / expr.rs / exec.rs | 526 / 370 / 356 | ~250 / ~180 / ~180 |

Dedup across the crate is about 4-6k lines, not the 11-17k estimated above.

## Public fns with no caller anywhere

58 `pub` fns in production code are named once in the whole repo (no use in src, macros,
conformance, corpus, bench): 286 lines in all. Largest: `migrate/drift.rs::check_schema` (22),
`migrate/dump.rs::sqlite_type_name` (18), `exec/instrument.rs::open_savepoint` (18),
`fixtures.rs::table_dir` (17), `types/cast.rs::integer_serialize` (16),
`database_url.rs::rename_databases` (16). Several are Rails-named API (`check_schema`,
`rename_databases`), so they need a Rails mapping check before any delete. Unused fns are
not where the big numbers are.

## Outcome: size hunt closed

The helper batch was tried on write/graph.rs (shared `detach` and `push_target` for the
Has, HabtmKid, Through and Belongs kids): 30 lines added, 36 removed, net -6, because the
helpers cost almost as much as the copies they replace. Reverted. The remaining repeats are
trait impl boilerplate that cannot be shared without a macro, and a macro does not shorten
the output once doc comments stay. Rows 2-20 above are withdrawn as dedup targets; no
feature is removed.
