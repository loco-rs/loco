# Workflow corpus app (D1836, unit XE)
Projects (enum status, optimistic lock_version) with tasks (enum state) accepted as nested attributes
(`allow_destroy`, `reject_if` blank title, `limit` 4). Callbacks record their own order. Steps W01..W18 stress enum
scopes and predicates, stale-object conflicts on update and destroy, what `update_all` / `touch` / `update_columns` do to
`lock_version`, nested attributes (create, update by id, `_destroy`, rejection, limit, validation failure), the order of
every callback on create / update / destroy, `after_commit` / `after_rollback` across a transaction, a rolled-back
savepoint, a raised error and named savepoints.
