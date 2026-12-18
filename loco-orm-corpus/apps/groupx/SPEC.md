# Corpus app: groupx (XF, D2510)

Cov: group/having with aggregates on joined tables; count over a group; sum/average/minimum/maximum grouped by several columns; having with bind params; group by an expression; `pluck` over a grouped relation. Group results are ordered explicitly (Rails' hash order is the database's).

| id | what |
|---|---|
| GX01 | join + group by author, having `SUM(pages)` Cov: S.dup.values |
| GX02 | `count` per group: `count(:all)`, `count(col)`, a joined column Cov: S.null.heavy |
| GX03 | sum / average / minimum / maximum, group by (genre, year) |
| GX04 | having with bind parameters Cov: S.dup.values |
| GX05 | group by an expression: `year / 10`, `lower(genre)` Cov: S.str.case |
| GX06 | `pluck` of columns and aggregates over a group |
| GX07 | the table |
