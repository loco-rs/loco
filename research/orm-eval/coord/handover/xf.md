# XF handover

Branch `claude/orm-unit-xf`, tip = the sha in the reply (base merged at write time).

## Done since the last report
D2522-D2526 (decisions in `research/orm-eval/state/decisions/D2522.md`): eager_load SQL aliased `tN_rM` with no marker column; 8 `eager_loading?` rows (relations_eager.rs); merging_test order rows; `merged_joins_as_strings` (relation.rs); 4 `merge(hash)` compile-fail rows (D2526). Also fixed xf_time_column (test was stale; SQLite time text has no fraction when usec = 0).

## In progress (park state)
4 mutation probes are recorded and flipped (D2527). Left: `relation__test_create_with_value` (relation_test.rb:113, `create_with(Post::hello)` E0599 probe, record + flip to compile-fail, decision D2527). Reconsider whether `extending` should be built as a trait-based extension and ported.

## Rows left (my list; XC owns relations_test 1894-1981 and unscope_with_unknown_column)
- 12.8: `locking__test_lock_raises_when_the_record_is_dirty` (locking_test.rb:740), `dirty__test_changed_attributes_should_be_preserved_if_save_failure` (dirty_test.rb:397), `dirty__test_attribute_changed_doesn_t_compute_in_place_changes_for_unrelated_attributes` (dirty_test.rb:751).
- 12.24: `active_record_schema__test_schema_without_version_is_the_current_version_schema`, `..._schema_version_accessor`, `..._schema_define_with_table_name_prefix` (tests/migrations/active_record_schema.rs); `tasks__database_tasks__test_k_structure_dump` / `_load` (tests/migrations/tasks__database_tasks.rs).
- `quoting__test_quote_string`, `quoting__test_quote_string_no_column` (spec-gap:12.35).
- `associations__extension__test_proxy_association_after_scoped`.
- The R17/R09/R12/R15 plain na rows from `research/orm-eval/state/na-audit-xf.md` (becomes on new record, has_one_through build through belongs_to, habtm partial_inserts, pk update with custom key name, encryption forced_encoding, PG money update_all, union squashes parenthesis, record hash).

## Know before you start
- Helpers: `research/orm-eval/state/na-audit/flip.py DECISION DIALECTS ids...` flips manifest rows to port. A port must pass on SQLite+PG and fail under `ORACLE_PERTURB=1`.
- Never run two cargo jobs; CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0; when the disk fills: `find target/debug/deps -maxdepth 1 -type f ! -name "*.*" -size +15M -delete; rm -rf target/debug/incremental`.
- PG: `pg_ctlcluster 16 main start` if tests report pool timeouts.
- Open failures once attributed to others (XG): kpi12 analytics A22/workflow W05, py_sqlite_isolation, d1838_routing_messages.
- No rulings pending.
