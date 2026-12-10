# Corpus app: nullrel (XF, D1926)

Cov: the null relation (`none`): no query is sent, chaining keeps it empty, calculations answer their empty values, writes through it touch nothing, `or` with it is the other side; and the empty `IN` list (`where(id: [])`, `where.not(id: [])`, `[1, nil]`): the SQL each adapter writes and the query that runs. Each step reports the results and the statements the pool received.

| id | what |
|---|---|
| NR01 | reads through `none`: all, count, sum, average, minimum, maximum, pluck, ids, exists, first, last, take |
| NR02 | chaining on `none`: where, order, limit, offset, distinct, select |
| NR03 | `or` with `none` on either side |
| NR04 | writes through `none`: update_all, delete_all, destroy_all, touch_all |
| NR05 | `where(id: [])` and `where.not(id: [])`: SQL and result |
| NR06 | `IN` lists with NULL, one value, many |
| NR07 | grouped and plucked pairs through `none` |
| NR08 | the table |
