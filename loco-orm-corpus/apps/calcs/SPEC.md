# calcs: calculations and their result types (D1883)

No clock. `products` (integer, decimal(10,2), double, bigint, date, timestamp, nullable), `orders`, `line_items`; eight products, four orders, seven line items.
Every result prints as `[Rails class, value]` (`Integer`, `BigDecimal` to 4 places, `Float` to 6, `Date`, `Time`, `String`, `NilClass`); on the Loco side the class
comes from the Rust type the call returns (`i64`, `Decimal`, `f64`, `Date`, `Timestamp`, `Option::None`).

| step | covers |
|---|---|
| C01 | `count`, `count(:all)`, `count(col)`, `distinct.count`, `select(col).count`, `limit(n).count`, empty Cov: S.rows.empty, S.null.heavy, S.dup.values |
| C02 | `sum` per column type, bigint, an expression, a filter Cov: S.dec.precision, S.int.bounds |
| C03 | `average` of integer / decimal / float / bigint columns (`BigDecimal`, `Float`) Cov: S.dec.precision, S.float.special |
| C04 | `minimum` / `maximum` of integer, decimal, float, bigint, date, timestamp, string Cov: S.time.range, S.str.case |
| C05 | one group key: count, `count(:all)`, `count(col)`, distinct, sum, average, min, max Cov: S.null.heavy, S.dup.values |
| C06 | two group keys (string+boolean, date+boolean), NULL keys Cov: S.null.heavy |
| C07 | grouped calculations over joins, two joins, `left_joins`, distinct count Cov: S.rel.fanout |
| C08 | `having` with aggregates, one and two group keys Cov: S.dup.values |
| C09 | `pluck` of expressions, aggregates, distinct |
| C10 | every aggregate over an empty set and over all-NULL values: sum is 0 (`0`, `0.0`, `BigDecimal 0`), the rest nil Cov: S.rows.empty, S.null.all |
| C11 | `distinct.sum`, `distinct.average`, `distinct.count` Cov: S.dup.values |
| C12 | sums past 32 bits Cov: S.int.bounds, S.int.overflow |

Result: 12 steps, 0 differences on SQLite and PostgreSQL. `Query::sum` returns `Option` (`None` over no rows); `.unwrap_or_default()` is Rails' 0.
Built for this app: `expr::avg_distinct_decimal` (`distinct.average` of an integer or decimal column is a `BigDecimal`), and SQLite's `REAL` to `Decimal`
read now keeps 16 significant digits, truncated, as Ruby's `Float#to_d` does (`AVG` of big integers).
