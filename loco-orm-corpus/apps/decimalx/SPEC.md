# decimalx (D2804)

Decimal columns on one table `lines` (`price` decimal(8,2), `rate` decimal(14,6), `qty`, `ratio` double). Five seeded rows (`price` 1.50, 19.99, 0.10, 0.20, NULL). Values print as `[Rails class, value]`
(`BigDecimal` to six places as `to_s("F")`, `Float` to six, `Integer`); steps run in order on one database.

| step | covers |
|---|---|
| C01 | rounding half up to the scale on write: text, integer, float, `1e2`, a long decimal, a six-place column |
| C02 | saved and read back; the stored value; `0.1 + 0.2` in a float column |
| C03 | float against decimal: sums, equality, addition |
| C04 | `sum`, average, minimum, maximum, counts and the class they return; empty sets; a sum of an expression |
| C05 | `where` with text, decimal, float, integer, range, list, nil |
| C06 | `numericality(greater_than: 0)` on a decimal: bounds, the rounding before the check, nil |
| C07 | trailing zeros, leading zeros, exponents, half cases |
| C08 | `update_all` with an expression; arithmetic; the stored value |
| C09 | ordering, grouping, distinct and pluck of decimals |
| C10 | `as_json`, `to_s` |

Intentional differences: `sum("price * qty")` is printed as a Float on both sides (Rails answers a Float on SQLite, a BigDecimal on PostgreSQL; here a `Decimal`). `"abc"` is never a `Decimal`: no step assigns it.
