# Corpus app: nullrel (XF, D1926)

Cov: the null relation (`none`): no query is sent, chaining keeps it empty, calculations answer their empty values, writes through it touch nothing, `or` with it is the other side; and the empty `IN` list (`where(id: [])`, `where.not(id: [])`, `[1, nil]`): the SQL each adapter writes and the query that runs. Each step reports the results and the statements the pool received.

| id | what |
|---|---|
| NR01 | reads through `none`: all, count, sum, average, minimum, maximum, pluck, ids, exists, first, last, take Cov: S.rows.empty, S.in.empty |
| NR02 | chaining on `none`: where, order, limit, offset, distinct, select Cov: S.in.empty |
| NR03 | `or` with `none` on either side Cov: S.in.empty |
| NR04 | writes through `none`: update_all, delete_all, destroy_all, touch_all Cov: S.in.empty |
| NR05 | `where(id: [])` and `where.not(id: [])`: SQL and result Cov: S.in.empty |
| NR06 | `IN` lists with NULL, one value, many Cov: S.in.empty, S.in.null_member, S.in.single |
| NR07 | grouped and plucked pairs through `none` Cov: S.in.empty |
| NR08 | the table |
