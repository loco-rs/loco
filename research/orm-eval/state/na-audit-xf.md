# na audit, XF share (queue 205): R17, R09, R12, R15 (XH: the rest)

Method: `research/orm-eval/state/na-audit/sample.py <R..> <n> <seed>` samples rows of a reason with the Rails test body; a row is wrongly na when loco-orm has the feature or a sensible typed equivalent (D205: a missing feature is never na) and a recorded trace exists to port against (`oracle/traces/{sqlite,postgres}`; adapter rows of `adapters/<db>/*_test.rb` that Rails was not run on have none).

Trace coverage of AR na rows (rows with a recorded sqlite/postgres trace / rows): R17 607/621, R09 491/519, R15 27/403 (MySQL/Trilogy: legit R15), R12 66/67.

## First pass (sampled, not yet fixed)
| reason | sampled | wrongly na (candidates) |
|---|---|---|
| R17 | 32 | ~6: `persistence__test_becomes_includes_changed_attributes`, `has_one_through ...test_building_works_with_has_one_through_belongs_to`, `habtm ...partial_inserts_false`, `primary_keys__test_primary_key_update_with_custom_key_name`, an encryption forced-encoding row, PG money `update_all` |
| R09 | 18 | ~3: DatabaseTasks `create_all` remote-host / drop_all local-host rows (D129 built them), record hash/equality across classes |
| R12 | 16 | ~1-2: `arel__visitors__to_sql__test_the_to_sql_visitor_nodes_union_squashes_parenthesis_on_multiple_unions` (observable SQL) |
| R15 | 14 | ~0-1 (MySQL/Trilogy visitor and adapter rows are outside the supported set) |

R10 (moved to XH, one batch done by XF): see D2514.

## Done
- D2514: 17 sqlite3_adapter R10 rows flipped to port.
- D2515: 10 DatabaseTasks create_all/drop_all rows (R09) -> port; `create_all` skips a configuration without a database.
- D2516: 4 PG quoting rows (R15) -> port. R15 verdict: 374 of 403 rows are MySQL/Trilogy with no recording (legit); of the 29 recorded, 4 wrong.

## Remaining DatabaseTasks R09 rows (~39) judged legit
`create_current` / `drop_current` / `truncate_all` / `purge` rows stub the per-environment selection (`ENV["RAILS_ENV"]`, dev+test pairing, `skip_test_database`); loco-orm's `DatabaseTasks` takes configs explicitly (D61), and the recorded value is only "the stub was called" (`assert true`).
