# Decisions, group ports_d4350

| # | Decision | Reason | File |
|---|---|---|---|
| D4350 | belongs_to_associations | five compile-fail rows run in another spelling and are ported | decisions/D4350.md |
| D4351 | arel update_manager | `group` and `having` of an update are ported through a grouped `update_all`; replaces D3056 for these three rows | decisions/D4351.md |
| D4352 | view | the update and the insert through an updatable view are ported on PostgreSQL | decisions/D4352.md |
| D4353 | command_recorder | four rows with a spelling that is irreversible at run time are ported | decisions/D4353.md |
