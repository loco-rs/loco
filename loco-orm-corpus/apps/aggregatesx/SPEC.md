# Corpus app: aggregatesx (XF, D2506)

Cov: `average`, `minimum`, `maximum`, `sum` over integers, decimals, floats, dates and strings; `calculate` with `distinct`; `count(:all)` against `count(col)` (NULLs) with group and having; `sum` of an expression; every aggregate on an empty set; group by two columns. Numbers are compared at fixed digits (`%.6f` for averages, `%.2f` for money), dates and strings as text.

| id | what |
|---|---|
| AG01 | average of an integer, a decimal and a float column Cov: S.dec.precision, S.float.special |
| AG02 | minimum and maximum of integer, decimal, date and string columns Cov: S.str.case, S.time.precision |
| AG03 | sum of columns and of an expression (`qty * price`) Cov: S.dec.precision |
| AG04 | `count(:all)` and `count(col)` over NULLs; distinct counts and sums Cov: S.null.heavy, S.dup.values |
| AG05 | group with count, having; group by two columns Cov: S.null.heavy |
| AG06 | every aggregate over an empty set Cov: S.rows.empty, S.null.all |
| AG07 | averages, minima and sums per group Cov: S.null.heavy |
| AG08 | the table |
