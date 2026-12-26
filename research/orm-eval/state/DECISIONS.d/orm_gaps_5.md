# Decisions, association names, reads and callbacks

| # | Decision | Reason |
|---|---|---|
| D4700 | association names | an association, attachment or polymorphic reference named like a method of the record (`destroy`, `valid`) is a compile error, Rails' `ArgumentError`; names only the model type has stay allowed | decisions/D4700.md |
| D4701 | collection reads, `eager_load` | `nth`, `last_entry` and `take` of an unloaded collection read with LIMIT; callbacks of a loaded row run once per joined record | decisions/D4701.md |
| D4702 | `delete_all(how)` of an association | only `DeleteAll` and `Nullify`, as Rails; another strategy is `Error::Configuration` and sends nothing | decisions/D4702.md |
| D4703 | unknown association option | the compile error lists the options that kind of association takes | decisions/D4703.md |
| D4704 | CHECK text on PostgreSQL | read with `pg_get_constraintdef(oid, true)`; number casts are kept and only a trailing ` NOT VALID` is removed | decisions/D4704.md |
