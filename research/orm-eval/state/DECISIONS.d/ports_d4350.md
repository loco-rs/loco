# Decisions, group ports_d4350

| # | Decision | Reason | File |
|---|---|---|---|
| D4350 | belongs_to_associations | five compile-fail rows run in another spelling and are ported | decisions/D4350.md |
| D4351 | arel update_manager | `group` and `having` of an update are ported through a grouped `update_all`; replaces D3056 for these three rows | decisions/D4351.md |
| D4352 | view | the update and the insert through an updatable view are ported on PostgreSQL | decisions/D4352.md |
| D4353 | command_recorder | four rows with a spelling that is irreversible at run time are ported | decisions/D4353.md |
| D4354 | schema_loading, multi_db_migrator, statement_invalid | one row each of the first two is ported; the rest of schema_loading stays exempt | decisions/D4354.md |
| D4355 | encryptable_record | dumping a record is ported; the row about a kept encoding is `na(R17)` | decisions/D4355.md |
| D4356 | update_manager, json_shared_test_cases | the reasons of four rows are brought up to date | decisions/D4356.md |
| D4357 | tasks/database_tasks | the ports compare each database, table and warning; what differs is a gap | decisions/D4357.md |
| D4358 | merge_and_resolve_default_url_config, join_model | two rows about the URL of an adapter that does not exist are `na(R17)`; deleting by key through a join is a gap | decisions/D4358.md |
