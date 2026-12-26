# Full-corpus diff, verify 163

The kpi12_apps test covers 54 named apps. This run covers every corpus app that has a SPEC.md
(181), on SQLite and on PostgreSQL, with the same pass rule as `kpi12_apps.rs`: exit code 0 and
" 0 differences" in the output.

- Binaries: built by the kpi12 part on the tested tree (`cargo build -p loco-orm-corpus --bins`).
- PostgreSQL: `--pg postgres://orm:orm@localhost/postgres` (corpus_diff.py creates its own databases).
- Two diffs at a time. No cargo ran during this step.

Result: 349 of 362 runs pass. 172 of 181 apps pass on both dialects. callbacksx3 and sqllog pass
on both. Per-run lines are in `results.txt` and per-run output in `logs/`.

## Failures (9 apps, 13 runs)

| App | Dialect | Step | What differs |
|---|---|---|---|
| arrayjson | pg | setup | JSON path on a `json` column is emitted with `jsonb_extract_path`: error 42883 |
| geodata | pg | GD05–GD08 | same as arrayjson (`jsonb_extract_path(json, unknown) does not exist`) |
| guild | pg | G05 onward | `SELECT DISTINCT` with an ORDER BY column that is not selected: error 42P10 |
| scopesx2 | pg | X05–X06 | same as guild (42P10) |
| wherex | both | WH06 | `associated_both` returns `[3,3,6]` where AR returns `[3,6]` (duplicate row from the join) |
| callbackscope | both | C11 | `new_record?` read inside a callback: loco `false`, AR `true` |
| errorsapi | both | E05 | a different set of validations runs (loco reports `email` blank; AR reports handle, name, role) |
| shards | both | H08 | error message has a `configuration: ` prefix that AR does not have |
| migrationsx | pg | M14, M16 | XPASS: the step now matches AR but is still listed in EXPECTED_DIFF (D1861). A stale list entry, not a behaviour difference |
