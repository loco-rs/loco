# marketplace — decimal precision, scale and rounding (D1843)

Fixed NOW 2026-03-01 12:00Z. Tables: sellers (`fee_rate decimal(6,4)`), listings (`price decimal(12,2)`,
`weight decimal(8,3)`, `tax_rate decimal(5,4)`, `stock`, `price >= 0` CHECK), orders (`qty > 0` CHECK,
`unit_price`, `discount`, `total decimal(14,2)`). Seed: 3 sellers, 9 listings, 8 orders (gen.rs).
Steps run in id order against one database; every decimal prints at the scale the step names, half
away from zero. SQLite stores these as `NUMERIC` affinity: it neither rounds on write nor
enforces the range [sqlite-decimal]; PostgreSQL does both. Each side is compared with ActiveRecord on the
same dialect.

| step | covers |
|---|---|
| M01 | per-seller count, sum, min, max (2) and avg (4) of price |
| M02-M05 | decimal comparisons in `where`: `>`, `=` (10.10, 0.1, 0.99), closed range, three-digit weight |
| M06-M07 | sums and averages of order totals per listing and per seller (join) |
| M08 | rounding on write: prices and weights with extra digits, read back at scale 4 |
| M09 | rounding on update through a record |
| M10 | `update_all price = price * 1.1` (database arithmetic, stored at the column's scale) |
| M11 | totals recomputed in the application and written back; app sum equals SQL sum |
| M12 | integer column `sum` and decimal `avg` |
| M13 | aggregates over no rows |
| M14 | payout fee rounded half away vs half even |
| M15, M19 | numeric (not text) ordering of decimals |
| M16 | out-of-range value: `out_of_range` on PostgreSQL, stored on SQLite |
| M17 | CHECK `price >= 0` |
| M18 | `round(price * tax_rate, 2)` in SQL, avg and sum of rates |
| M20 | delete by decimal comparison, then sum |
| M21 | product of two decimal columns compared with a third, rounded in SQL (binary double on SQLite) |
| M22 | an average that does not terminate |

Result: 22 steps, 0 differences on SQLite and PostgreSQL. No Loco defect found; the one label difference
(`value_out_of_range` vs `out_of_range`) is the known mapping other apps apply (commerce `writes.rs`).
