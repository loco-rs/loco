# Batch 2: every remaining optimization, in one go (2026-12-13)

The owner asked for all optimizations at once and one check at the end. Base: origin/claude/zen-cerf-rrf4oa
at the commit that adds this file. Batch 1 (PERF-BATCH.md) is merged; its bench results are in
QUALITY-2026-12-12.md after the coordinator's run.

Rules (same as batch 1): each unit changes only the files it owns; compile and clippy only, no test runs;
the coordinator runs one full verify, the bench and the mutation sample at the end. Every Rails row that
passes now must still pass, which includes the SQL each Rails test observes: any change to rendered SQL
must keep `oracle` SQL checks passing (identical, or an equivalence entry you add with a decision).
Protected files only in their own commit with a decision file and a DECISIONS.md row. Batch 1's
"Every unit" list still applies to every line you touch. Push to `claude/orm-unit-<x>`, reply
`FIX DONE <sha>`.

| Unit | Owns | Work |
|---|---|---|
| XF | `loco-orm/src/driver/**` | (a) Typed pool slots: remove the per-call `Box<dyn Any>` round trip and as many of the 89 `Box::pin` per-call futures as possible (generics or enum dispatch). (b) SQLite find-by-key ≤1.10× raw sqlx (two runs gave 1.07× and 1.27×). (c) SQLite connection defaults as Rails 8: WAL, `synchronous=NORMAL`, `mmap_size`, `journal_size_limit`, busy timeout — only where the Rails rows agree; decision file. |
| XC | `render/**`, `query.rs`, `query/**`, `ast*`, `expr.rs`, `filter.rs`, `scope*`, `statement_cache.rs` | (a) Postgres IN lists of binds: one statement text per shape (`= ANY($1)`) instead of one per list length, wherever no Rails row observes the text, or with an equivalence entry; decision file. (b) Fewer allocations while building the AST. (c) Complexity: every function in your files with cyclomatic complexity >15 (lizard) split, starting with `render/expr.rs::expr` (143). |
| XI | `loco-orm-macros/**`, `loco-orm/src/model.rs`, `loco-orm/src/write.rs` | (a) Compile-time SQL: `#[model]` emits the find-by-key, insert-all-columns and update-by-key statement text per dialect as `&'static str`; the runtime uses it when the shape matches (no AST, no render). (b) D3790 leftovers: `SqlType::into_bind(self)`, generated `Model::__bind_at`, callers in model.rs/write.rs stop building all binds to read one; `Joined::__remove/__retarget` helpers as `fn -> impl Future + Send`. (c) Decode by column position in generated code where the select list is the model's own. (d) Last: split `loco-orm-macros/src/lib.rs` (13,060 lines) into modules, no file >1,500 lines; trim `syn` features to what is used. |
| XD | `loco-orm/Cargo.toml`, `loco-orm/src/lib.rs` (mod lines and cfgs only), `types.rs`, `types/**`, `pg_value.rs`, `load.rs`, `present.rs`, `serialized.rs`, `serializable.rs` | (a) Feature flags for rarely used parts: encryption (+ key_provider, crypto), msgpack, structure dump, schema cache, YAML fixtures (makes serde_yaml_ng/unsafe-libyaml optional), default features keep today's behaviour; the conformance crate enables what it needs. (b) Eager load bytes are 1.29× raw sqlx: cut the grouping overhead in load.rs. |
| XG | `write/**`, `validate.rs`, `constraints.rs`, `integrity.rs` | complexity >15 split in your files; allocations on the save path in your files |
| XB | `migrate/**`, `structure.rs`, `fixtures.rs`, `raw*`, `unprepared.rs`, `insert_select.rs`, `upsert.rs` | (a) `insert_all`/`upsert_all`: one multi-row statement per batch (check it already is), and on Postgres a `COPY` path for large batches where Rails semantics allow; decision. (b) complexity >15 split in your files. |
| XA | `exec.rs`, `exec/**`, `connection_pool.rs`, `pool_settings.rs` | complexity >15 split; check the find path under concurrency (locks held across awaits, shared counters that contend) |
| XH | every other file in `loco-orm/src` | complexity >15 split; files over 2,000 lines split |
| XJ | `loco-orm-bench/**`, root `Cargo.toml`, other crates' `Cargo.toml` (not loco-orm's), `scripts/orm/cargo.sh` | (a) Concurrent benchmark: 8/32/128 tasks on one pool, ops b1-b4, throughput and p50/p99, loco vs raw sqlx. (b) Bulk insert op (1,000 rows via `insert_all`) vs raw sqlx. (c) The PG `--allocs` run reseeds its database ("seed is wrong: 101 users, 2000 posts"). (d) Remove duplicate crate versions where a bump does it (9 today). (e) sccache as `RUSTC_WRAPPER` in cargo.sh when installed (protected: decision). |
| XK | `loco-orm/tests/**` | (a) Every test that makes a temp dir or file removes it (tempfile guards): `loco_cp_*`, `loco_reaper*`, `loco_orm_schema_cache*`, `loco_qc*`, `loco_orm_pool*`, `loco_orm_dp*`, `mi-features*`, `d970*`, `bef*` and the like left 27 GB in /tmp. (b) Merge the integration-test binaries into one binary per area (`tests/<area>/main.rs`), fewer and smaller links. |
| XL | `loco-orm-conformance/src/**`, `loco-orm-corpus/**`, `scripts/orm/verify.sh` | (a) Same temp-dir cleanup for the conformance harness and the corpus (`corpus-messaging-*`, 417 MB each). (b) verify.sh runs tests with cargo-nextest when installed (fallback to cargo test), keeping the same report files (protected: decision). |
| XP | `scripts/orm/mutants.sh` (new) and `eval.sh` (V5 reports both missing) | mutation-score sample for KPI 5: cargo-mutants over `render/` and `write.rs`, timeout per mutant, writes `mutants.json` into the verify dir; protected: decision. Do not run it. |
