# Corpus app: ordersx (XF, D2509)

Cov: `nulls_first` / `nulls_last`; order by hash with direction; order by an association column; `in_order_of` with nil and `filter: false`; `reverse_order` (terms, NULL placement, no order, keyless table: `IrreversibleOrderError`); order by a function.

| id | what |
|---|---|
| OR01 | NULLS FIRST / LAST on a nullable column, with a tie-break |
| OR02 | several columns, each with a direction |
| OR03 | order by a column of the joined table |
| OR04 | `in_order_of` with a nil, with and without the filter |
| OR05 | `reverse_order`: over terms, NULL placement, no order (primary key), a keyless table (error) |
| OR06 | order by `lower(title)`, `length(title)` |
| OR07 | the table |
