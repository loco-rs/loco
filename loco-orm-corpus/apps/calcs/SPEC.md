# calcs: calculations and their result types (D1883)

No clock. `products` (integer, decimal(10,2), double, bigint, date, timestamp, nullable), `orders`, `line_items`; eight products, four orders, seven line items.
Every result prints as `[Rails class, value]` (`Integer`, `BigDecimal` to 4 places, `Float` to 6, `Date`, `Time`, `String`, `NilClass`); on the Loco side the class
comes from the Rust type the call returns (`i64`, `Decimal`, `f64`, `Date`, `Timestamp`, `Option::None`).

| step | covers |
|---|---|
| C01 | `count`, `count(:all)`, `count(col)`, `distinct.count`, `select(col).count`, `limit(n).count`, empty |
| C02 | `sum` per column type, bigint, an expression, a filter |
| C03 | `average` of integer / decimal / float / bigint columns (`BigDecimal`, `Float`) |
| C04 | `minimum` / `maximum` of integer, decimal, float, bigint, date, timestamp, string |
| C05 | one group key: count, `count(:all)`, `count(col)`, distinct, sum, average, min, max |
| C06 | two group keys (string+boolean, date+boolean), NULL keys |
| C07 | grouped calculations over joins, two joins, `left_joins`, distinct count |
| C08 | `having` with aggregates, one and two group keys |
| C09 | `pluck` of expressions, aggregates, distinct |
| C10 | every aggregate over an empty set and over all-NULL values: sum is 0 (`0`, `0.0`, `BigDecimal 0`), the rest nil |
| C11 | `distinct.sum`, `distinct.average`, `distinct.count` |
| C12 | sums past 32 bits |

Result: 12 steps, 0 differences on SQLite and PostgreSQL. `Query::sum` returns `Option` (`None` over no rows); `.unwrap_or_default()` is Rails' 0.
Built for this app: `expr::avg_distinct_decimal` (`distinct.average` of an integer or decimal column is a `BigDecimal`), and SQLite's `REAL` to `Decimal`
read now keeps 16 significant digits, truncated, as Ruby's `Float#to_d` does (`AVG` of big integers).
