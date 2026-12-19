# dependentx (D1940)

`dependent:` of every kind and what it runs. Tables: `companies`, `employees` (destroy), `logos` (has_one
destroy), `notes` (delete_all), `memos` (nullify), `locks` (restrict_with_exception), `guards`
(restrict_with_error), `projects` > `tasks` > `subtasks` (destroy tree), `skills` + `assignments` (through),
`badges` (belongs_to dependent destroy). Callbacks log `<phase>:<Model>:<id>:<destroyed_by_association?>`. Rails wins.

| Step | Does | Out |
|---|---|---|
| D01 | destroy a company with employees, logo, projects tree, notes, memos Cov: S.rel.fanout | `{log, left}` |
| D02 | destroy a company with a `restrict_with_exception` child Cov: E.violation.fk | error text, nothing deleted |
| D03 | destroy a company with a `restrict_with_error` child Cov: E.violation.fk | `false`, base error, nothing deleted |
| D04 | `has_many through` with dependent destroy: the join rows go, the skills stay Cov: S.rel.fanout | `{assignments, skills}` |
| D05 | destroy a badge whose `belongs_to :holder, dependent: :destroy` Cov: S.rel.poly_unknown | log, companies left |
| D06 | destroy a task directly vs through its project (flag) | `{log}` |
