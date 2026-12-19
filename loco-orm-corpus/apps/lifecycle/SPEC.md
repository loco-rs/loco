# Corpus app: lifecycle (XF, D1885)

Cov: `increment!` / `decrement!` (atomic `COALESCE` update, no callbacks, no `updated_at` unless `touch:`), `toggle!` and `update_attribute` (callbacks and `updated_at`, no validation), `update_column(s)` (nothing), `destroy` (callbacks, `dependent: :destroy` children) against `delete` (nothing, no children), `destroy_by` / `delete_by`, a failed save, a destroy and a create inside a rolled-back transaction. Each step reports the INSERT/UPDATE/DELETE statements (table, column list) and the callback log. Persistence-state predicates (`destroyed?`, `frozen?`, `persisted?`, `new_record?`, `previously_new_record?`, `previously_persisted?`) are pending a design ruling (see D1885.md).

| id | what |
|---|---|
| LC01 | increment! / decrement! incl. a NULL column Cov: S.null.heavy |
| LC02 | increment!(touch: true) |
| LC03 | toggle! |
| LC04 | update_attribute with an invalid value, then update with it |
| LC05 | update_column / update_columns |
| LC06 | destroy (dependent children) |
| LC07 | delete (no hooks, no children) |
| LC08 | destroy_by / delete_by |
| LC09 | a failed create Cov: E.violation.not_null |
| LC10 | destroy inside a rolled-back transaction Cov: C.tx.failed |
| LC11 | create inside a rolled-back transaction Cov: C.tx.failed |
| LC12 | the tables |
