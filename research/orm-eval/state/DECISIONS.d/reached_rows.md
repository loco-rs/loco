| # | Decision | Reason |
|---|---|---|
| D4401 | reached_rows | two `CASE` rows of Arel are ports: the operand and the `ELSE` are visible in the rendered node | decisions/D4401.md |
| D4402 | reached_rows | the `Contains` and `Overlaps` rows are ports over typed columns | decisions/D4402.md |
| D4403 | reached_rows | the statement pool row is na(R14) | decisions/D4403.md |
| D4404 | reached_rows | the translation cases of `uniqueness` are ports, except the option the rule does not know | decisions/D4404.md |
| D4405 | reached_rows | the association object and an association named as its column are ports | decisions/D4405.md |
| D4406 | reached_rows | uniqueness on a primary key is a port | decisions/D4406.md |
| D4407 | reached_rows | a select of what is not a column is a port | decisions/D4407.md |
| D4408 | reached_rows | the lookup cache row is a port | decisions/D4408.md |
| D4409 | reached_rows | two hstore rows of Ruby object protocol are ports | decisions/D4409.md |
