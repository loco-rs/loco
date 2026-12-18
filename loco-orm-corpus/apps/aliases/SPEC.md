# Corpus app: aliases (D1897)

Cov: create and update through the alias names: the columns are written; conditions, order, pluck, group and select with the alias; aggregates, exists and find_by with the alias; bulk write through the alias, and 4 more steps (table below).

Steps run in id order on one database per side; the Loco binary is compared with the recorded ActiveRecord side (Rails wins).

| id | what |
|---|---|
| A01 | create and update through the alias names: the columns are written |
| A02 | conditions, order, pluck, group and select with the alias |
| A03 | aggregates, exists and find_by with the alias |
| A04 | bulk write through the alias |
| A05 | `has_attribute?`, the alias list |
| A06 | errors are keyed by the column the rule is on (Rails keys by the name the rule was written Cov: S.str.empty_ws |
| A07 | dirty tracking through the alias: the same column, so the same answers |
| A08 | serialization carries the columns, not the alias names |
