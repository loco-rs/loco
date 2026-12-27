# Decisions, group ported

Ports and exemptions compared again with their Rails tests.

| id | decision | text |
|---|---|---|
| D4235 | nested-through default-scope joins and through joins checked; `boolean_without_questionmark` is a port; two probes give the Rails input | decisions/D4235.md |
| D4225 | an infinite float end of a range is a gap in 14 rows, on both databases; corrects D3528 | decisions/D4225.md |
| D4226 | twelve to_sql_test rows are ports; revises D2159 | decisions/D4226.md |
| D4227 | the "should not eat input" rows and `visit_BigDecimal` stay exempt | decisions/D4227.md |
| D4215 | two `has_many :through` exemptions (new-record relations, circular autosave) are ports | decisions/D4215.md |
| D4200 | three range exemptions are ports, one of them a known gap, one literal is unchecked; revises D1820, D3631 and D1809 for these rows | decisions/D4200.md |
| D4201 | array, range, untyped and connection-free attributes are ports; what the attribute types do not carry; revises D3611, D3539 and D2405 for these rows | decisions/D4201.md |
| D4202 | `immutable_strings_by_default` has no counterpart (R17); corrects D3611 and D254 for these rows | decisions/D4202.md |
| D4203 | `includes` with a condition is `eager_load`; three rows are known gaps, asking a query twice for its key is two queries (R17); corrects D255 for these rows | decisions/D4203.md |
| D4204 | a composed value is a copy of its own; the converter probe has the Rails input; corrects D2406 for these rows | decisions/D4204.md |
| D4205 | a probe that calls a name that does not exist proves nothing: one row is a port, four are exempt, five probes ask the ORM | decisions/D4205.md |
