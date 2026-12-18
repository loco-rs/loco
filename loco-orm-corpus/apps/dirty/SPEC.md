# Corpus app: dirty (XF, D1865)

Cov: change tracking and partial writes. `changed`, `changes`, `attribute_was`, `will_save_change_to`, assigning a value back, `saved_changes`, `saved_change_to`, `attribute_before_last_save`, a save with nothing changed, `restore_attributes`, `reload`, a rolled-back transaction, decimal and JSON in-place changes, and the SQL column lists of INSERT and UPDATE (partial updates: only the changed columns plus the managed timestamp). `NOW` = 2026-12-10T12:00:00Z.

| id | what |
|---|---|
| DY01 | assign: changed columns, was, change, will_save_change_to; a same-value assignment is not a change |
| DY02 | assign a value and then the original back |
| DY03 | the UPDATE column list of a partial update |
| DY04 | saved_changes, saved_change_to, before_last_save; a second save with no change |
| DY05 | restore one attribute and all of them |
| DY06 | reload |
| DY07 | decimal: 1.5 and 1.50 are the same value Cov: S.dec.precision |
| DY08 | JSON changed in place Cov: S.json.structure |
| DY09 | touch: the column list |
| DY10 | update_columns: the column list and no timestamp |
| DY11 | update_all: the column list |
| DY12 | create: the INSERT column list and the saved changes |
| DY13 | a rolled-back transaction leaves the row Cov: C.tx, C.tx.failed |
| DY14 | dates and booleans: equal values are no change Cov: S.bool.repr, S.time.range |
| DY15 | the table |
