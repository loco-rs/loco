# Size plan: top 20 places to cut (APPS, 16 Dec)

Baseline counted by `wc -l` on `*.rs`: loco-orm/src 130,127, loco-orm-macros 13,942, sqlite-ffi 871, bench 2,659 (about 148k together); loco-orm/tests 144,806, conformance 259,850, corpus 136,013 are not in that figure. Target 116k means about 29k out of the 148k.
Savings are estimates from file size, duplication counts (8-line window matches) and external-use greps. None is verified yet; each batch re-measures. Nothing is edited until the rename is merged.

| # | Where | Lines now | Est. saving | Basis / how |
|---|---|---|---|---|
| 1 | Inline `#[cfg(test)]` blocks in src (ddl 1484, exec 1381, sqlite 617, sql 506, pg_value 464, write 428, database_url 324 ...) | 7,278 | 7,278 if the metric is src only; 0 otherwise | Move to `tests/`. Only counts if the 116k is a src figure: needs your answer |
| 2 | `pg_value.rs` + `pg_func.rs` (ranges, hstore, geometric, money, inet): 0 uses in tests, corpus, app | 4,857 | 3,000-3,800 | Keep the types an app uses (range, inet), drop or feature-gate the rest |
| 3 | `migrate/schema.rs` column DSL methods (one near-identical method per type/option) | 5,532 | 1,500-2,000 | `macro_rules!` per type family, as Rails' `column_types` |
| 4 | `load.rs` tuple/marker trait families (Load/LoadSet/MarkHead/AdoptHead/Adopt/CountedAs impls) | 7,458 | 1,200-1,600 | one `macro_rules!` per tuple arity; 104 duplicate windows |
| 5 | `write/graph.rs` + `assoc.rs` + `nested.rs` | 8,619 | 1,200-1,800 | 182 + 77 duplicate windows in graph/assoc: has_one/has_many/habtm branches share a body |
| 6 | Macros `gen_*` token builders (GEN) | 13,942 | 1,200-1,800 | repeated per-field/per-relation quote blocks into helpers |
| 7 | Reflection: `migrate/reflect.rs`, `render/reflect.rs`, `catalog.rs`, `dump.rs`, `structure.rs`, `drift.rs` (PG and SQLite branches) | about 8,900 | 900-1,300 | one shared row-to-description path with a dialect query table |
| 8 | Doc/comment restating code (17.4k comment lines) | 17,398 | 1,000-1,700 | trim comments that repeat the next line; keep Rails-parity notes and decision ids |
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

Sum of the verified-by-structure rows (2-20, without #1): roughly 14,000-21,000. Reaching 29k therefore needs #1 to count (a move, not a cut), or conformance/tests/corpus to be inside the 116k figure. Outside the figure but large: corpus (136k, much of it `gen.rs`/`steps.rs` generated apps: commit the generator, not the output) and the conformance crate (260k).

Method per batch: pick 3-5 rows, edit, `cargo test -p loco-orm -- --skip app_` once, conformance once, record the line delta (`git diff --shortstat`) and a bench run for any hot-path row.
