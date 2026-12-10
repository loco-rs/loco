# sanitize: bound conditions, sanitizing helpers and quoting (queue 44, D1882)

`where` with `?` and named binds, lists (`IN (?)`) and ranges in binds, `sanitize_sql_like` with escape characters,
`sanitize_sql_array`, `sanitize_sql_for_order`, the refusal of a raw string `order`, quoting per adapter, `LIKE` and `ILIKE`.
Each step prints the SQL (`to_sql`: values written in place, no select list compared apart from `"items".*`) and the ids it
finds. Table `items(id, name, qty, born, flag, at, note)`, rows 1..5.

| step | covers |
|---|---|
| S01 | `?` binds with quotes in the value |
| S02 | named binds, a `::` cast left alone, a name used twice |
| S03 | a list in an `IN (?)` bind, an empty list |
| S04 | hash ranges: `BETWEEN`, endless, beginless, exclusive |
| S05 | `sanitize_sql_like` with `\` and `!`, matched against names containing `%`, `_` and `\` |
| S06 | `sanitize_sql_array` texts |
| S07 | `sanitize_sql_for_order` |
| S08 | a raw string `order` is refused (`UnknownAttributeReference`; no typed form) |
| S09 | quoting of strings, backslashes, dates, times, booleans, nil, numbers |
| S10 | `LIKE`, `ILIKE`, case sensitive |
