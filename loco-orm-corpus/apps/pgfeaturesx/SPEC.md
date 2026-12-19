# pgfeaturesx (D2615)

Index and constraint features Rails supports beyond plain columns. `accounts` has a partial unique index
(`email` where not deleted) and `people` an expression unique index (`lower(email)`); both run on SQLite and PostgreSQL. PostgreSQL only
(`{"n_a":"sqlite"}` on SQLite): `children` has a deferrable initially deferred foreign key to `parents`, `labels.name` is `citext`
unique, `nodes.path` is `ltree`. Generated columns are `defaults` (D1904), enums and the exclusion constraint are `pgtypes`
(D1881). Rails wins.

| Step | Does | Out |
|---|---|---|
| F01 | partial unique index: a duplicate of an active email is refused, of a deleted one allowed Cov: E.violation.unique, S.soft.deleted_mix | labels, rows |
| F02 | expression unique index `lower(email)`: `A@x` then `a@x` Cov: E.violation.unique, S.str.case | label |
| F03 | the indexes the reflection reports: name, unique, columns or expression, where | list |
| F04 | deferrable FK: child before parent in one transaction commits; a missing parent fails at commit Cov: E.violation.fk, C.tx | labels |
| F05 | citext: equality ignores case, a unique citext column refuses `ABC` after `abc`, case is kept Cov: S.str.case, E.violation.unique | rows, label |
| F06 | ltree: descendants and ancestors of a path | ids |
