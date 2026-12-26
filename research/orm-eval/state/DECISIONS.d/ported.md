# Decisions, group ported

Ports and exemptions compared again with their Rails tests.

| id | decision | text |
|---|---|---|
| D4235 | nested-through default-scope joins and through joins checked; `boolean_without_questionmark` is a port; two probes give the Rails input | decisions/D4235.md |
| D4225 | an infinite float end of a range is a gap in 14 rows, on both databases; corrects D3528 | decisions/D4225.md |
| D4226 | twelve to_sql_test rows are ports; revises D2159 | decisions/D4226.md |
| D4227 | the "should not eat input" rows and `visit_BigDecimal` stay exempt | decisions/D4227.md |
| D4215 | two `has_many :through` exemptions (new-record relations, circular autosave) are ports | decisions/D4215.md |
