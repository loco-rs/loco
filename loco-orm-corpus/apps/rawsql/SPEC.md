# rawsql (D2602)

Raw SQL entry points: `find_by_sql` with binds, `select_all` / `select_rows` / `select_value(s)`,
`exec_query` (columns of an empty result), `sanitize_sql_array` / `sanitize_sql_like`, `connection.quote`
per adapter, `exec_update` / `exec_delete` / `insert` counts. Table `items`. Rails wins.

| Step | Does | Out |
|---|---|---|
| R01 | `find_by_sql` with binds and a LIKE bind | `[[id, name]]` |
| R02 | `select_all`: columns and rows | `{columns, rows}` |
| R03 | `select_value`, `select_values`, `select_rows` | values |
| R04 | `exec_query` on an empty result keeps its columns | `{columns, rows}` |
| R05 | `sanitize_sql_array`, `sanitize_sql_like` Cov: S.str.like_meta, S.str.quoting | text |
| R06 | `quote` of a string, integers, floats (incl. NaN), nil, booleans, a decimal, a date, a time Cov: S.str.quoting, S.float.special, S.time.precision, S.bool.repr | literals |
| R07 | `exec_update`, `exec_delete`, `insert` Cov: S.rows.single | counts, new id |
