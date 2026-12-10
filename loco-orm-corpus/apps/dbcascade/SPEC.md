# dbcascade: foreign key actions, deferral and referential integrity (queue 53, D1888)

Table `parents` and one child table per rule: `kids_cascade` (ON DELETE CASCADE, ON UPDATE CASCADE), `kids_nullify`
(ON DELETE SET NULL), `kids_restrict` (RESTRICT), `kids_noaction` (NO ACTION), `kids_both` (CASCADE in the database and
`dependent: :destroy` / `delete` in the model), `kids_deferred` (DEFERRABLE INITIALLY DEFERRED). Six parents.
Class names are compared normalised (Rails `InvalidForeignKey` is Loco's `foreign_key_violation`).

| step | covers |
|---|---|
| D01 | ON DELETE CASCADE |
| D02 | ON UPDATE CASCADE |
| D03 | ON DELETE SET NULL |
| D04 | RESTRICT: error class, rows stay |
| D05 | NO ACTION: error class, rows stay |
| D06 | model `dependent` and a database cascade on the same relation |
| D07 | deferred FK: error at COMMIT, and fixed inside the transaction |
| D08 | `disable_referential_integrity`, then `check_all_foreign_keys_valid!` |
| D09 | violation classes of an orphan insert and a parent key change per action |
