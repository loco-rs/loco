# Corpus app: ordersx (XF, D2509)

Cov: `nulls_first` / `nulls_last`; order by hash with direction; order by an association column; `in_order_of` with nil and `filter: false`; `reverse_order` (terms, NULL placement, no order, keyless table: `IrreversibleOrderError`); order by a function.

| id | what |
|---|---|
| OR01 | NULLS FIRST / LAST on a nullable column, with a tie-break Cov: S.sort.nulls, S.sort.ties |
| OR02 | several columns, each with a direction Cov: S.sort.ties |
| OR03 | order by a column of the joined table Cov: S.sort.ties |
| OR04 | `in_order_of` with a nil, with and without the filter Cov: S.null.in_predicate |
| OR05 | `reverse_order`: over terms, NULL placement, no order (primary key), a keyless table (error) Cov: S.sort.nulls, S.key.none |
| OR06 | order by `lower(title)`, `length(title)` Cov: S.str.case |
| OR07 | the table |
