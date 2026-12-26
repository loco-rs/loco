# Corpus app: joinsx2 (XJ, D2906)

Cov: a self-join through the manager: each employee with their manager's name; the left self-join finds the employees with no manager; employees whose manager is in another department; a through join: employees with a project, where the project is named, and 4 more steps (table below).

Steps run in id order on one database per side; the Loco binary is compared with the recorded ActiveRecord side (Rails wins).

| id | what |
|---|---|
| K01 | a self-join through the manager: each employee with their manager's name Cov: S.tree.self_ref_50 |
| K02 | the left self-join finds the employees with no manager Cov: S.tree.self_ref_50, S.null.heavy |
| K03 | employees whose manager is in another department Cov: S.tree.self_ref_50 |
| K04 | a through join: employees with a project, where the project is named |
| K05 | a condition on the join table of a through: employees who lead a project |
| K06 | `joins + select + distinct`: the names of employees on any project, once each Cov: S.dup.values |
| K07 | the scope of the joined model merged in: employees on an active project |
| K08 | a count grouped by a column of the joined table Cov: S.dup.values |
