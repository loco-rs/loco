# verify 163

- Tested tree: integration 8976a67a6, merged into this branch as 910e7d4a9 (code identical to 8976a67a6 outside research/orm-eval/state). HEAD holds `git rev-parse HEAD` of the tested tree.
- Every tier, strict clippy and the full kpi12 apps axis ran on this one tree. This is the F8 claim run.
- V0–V4: `verify.sh 163 --through V4` (verify-v0-v4.log). A first attempt started without ORM_PG_URL (lost in a container restart) and failed V4 on that setup alone. It was set aside uncommitted and the run was repeated in full on the same tree with ORM_PG_URL set, starting 01:21Z (fmt.log mtime), before any pg test of the first attempt ran.
- V5 and the post-steps ran as tracked parts, each under the 2h task limit (v5-parts.log).
- Results: V0–V5 pass; bench rc 0; kpi12_apps test 54/54 with the pg tier on; strict clippy rc 0 on all five runs (clippy-strict/summary.txt). No code changed on this branch after the tested tree.
- Full corpus (every app with SPEC.md, both dialects): 172 of 181 apps agree. The 9 that do not are outside the kpi12_apps list. See kpi12-corpus/README.md.
- summary.json: the mutation and repeat keys were added from mutants.json and repeat-1..3.txt after the parts ran, as on 162; kpi.py then ran once on that file.
- KPI 17 label in KPI.md set by hand after kpi.py (time ratio, lower = faster; sqlite runs on loco's direct driver).
- round: not applicable (round.sh not written; M1 calibration pending; last coverage report 12-09)
- F8 claimed on this tree. Note on "no reruns": the V0–V4 rerun above repeated the whole run after a setup failure (env var missing) before any test ran on pg. No test was rerun.

## KPI 2 and KPI 3: what "met" means and the misses

- KPI 2 is met when triage is 100% and every scored dialect passes at least 98% of its applicable
  in-scope rows (kpi.py `conformance_kpi`, targets 98.0). For 163: sqlite 7875/7875, postgres 8601/8608 (99.9%).
- KPI 3 is met when the settled n/a-audit disagreement is at most 5% (`na-audit.json`, from
  `review/G2-audit.md`). The figure is 7/167 (4.2%).
- The 7 postgres misses are all oracle skips with `pg18_missing`. The test binary reports them ok, but the
  server is PostgreSQL 16 and the oracle needs 18, so none counts as a pass. None maps to a corpus difference.
  - adapters__postgresql__optimizer_hints__test_optimizer_hints
  - adapters__postgresql__optimizer_hints__test_optimizer_hints_with_count_subquery
  - adapters__postgresql__optimizer_hints__test_optimizer_hints_is_sanitized
  - adapters__postgresql__optimizer_hints__test_optimizer_hints_with_unscope
  - adapters__postgresql__optimizer_hints__test_optimizer_hints_with_or
  - adapters__postgresql__virtual_column__test_change_table_as_stored_false
  - adapters__postgresql__virtual_column__test_change_table_without_stored_option
- The 7 KPI 3 rows are manifest status labels the G2 audit corrected (tag `g2a:was:`). They are about
  classification, not behaviour, so none maps to a corpus difference.
  - arel: arel__select_manager__test_where_sql_handles_database_specific_statements (na(R12) -> port)
  - arel: arel__visitors__to_sql__test_the_to_sql_visitor_nodes_isnotdistinctfrom_should_construct_a_valid_generic_sql_statement (deferred -> port)
  - arel: arel__visitors__to_sql__test_the_to_sql_visitor_nodes_isnotdistinctfrom_should_handle_nil (deferred -> port)
  - migrations: active_record_schema__test_timestamps_with_implicit_default_on_change_table_with_bulk (deferred -> port)
  - migrations: migration__command_recorder__test_send_delegates_to_record
  - migrations: migration__compatibility__test_create_table_with_polymorphic_reference_uses_all_column_names_in_index
  - migrations: view__test_update_record (port -> compile-fail)
- The full-corpus failures (kpi12-corpus/) come from 9 apps: arrayjson, geodata, guild, scopesx2 (pg only),
  wherex, callbackscope, errorsapi, shards (both dialects), migrationsx (pg, stale expected-diff entry).
  None of them maps to any of the 14 rows above.
