# payments — multi-currency payments workload (KPI 16 maturity round)

Domain not in the corpus before: money as `Decimal` with per-currency precision (JPY 0, KWD 3,
the rest 2), rounding modes beyond half-away, FX conversion tables with weekend gaps, and
idempotent captures settled against a CHECK. Fixed NOW 2026-03-01 12:00Z.

Tables: currencies (`code` PK, `exponent`), fx_rates (`unique(currency, as_of)`, `usd_per_unit > 0`),
payments (`reference` unique, `amount > 0`, `0 <= captured <= amount`), captures (`idem_key`
unique, `amount > 0`). Rates exist for 02-26 and 02-27 only and are exact in binary, so SQLite's
doubles see the same ties as exact decimals (the caveat on `round_mode`). The CHF payment
(P11) has a currency but no rate.

| step | covers |
|---|---|
| P01 | per-currency `count`, `sum`, `min`, `max`, `avg_decimal` over `Decimal(18,4)` Cov: S.dec.precision |
| P02 | the rate that applies on a weekend: newest on or before the day, `row_number() = 1` in a derived table; a day before any rate gives nothing Cov: S.time.range |
| P03 | USD value of each payment: `Payment::amount * FxRate::usd_per_unit` over a join, rounded in SQL by `round`, `round_mode(HalfEven)`, `round_mode(Floor)` Cov: S.dec.precision |
| P04 | per-currency digits (exponent − 1, so `.x5` amounts tie): half away vs half even vs toward zero Cov: S.dec.precision |
| P05 | rounding drift: `sum(round(x))` vs `round(sum(x))` vs the half-even sum Cov: S.dec.precision |
| P06 | idempotent capture: a replayed key returns the first row, nothing is captured twice, `captured` rebuilt from `sum(captures)` Cov: E.violation.unique |
| P07 | an over-capture trips the CHECK inside a transaction and rolls back whole (`check_violation`) Cov: C.tx, C.tx.failed, E.violation.check |
| P08 | split 45.50 into three cent-exact captures (floor share, remainder to the first) Cov: S.dec.precision |
| P09 | bulk status transitions with `update_all` over column-to-column comparisons |
| P10 | running captured total per payment: `sum(..).over(partition by payment order by id)` |
| P11 | a currency with no rate converts to NULL through a LEFT JOIN, never zero Cov: S.null.heavy |
| P12 | database refusals by label: foreign key, zero capture, duplicate rate, negative rate, `captured > amount` Cov: E.violation.fk, E.violation.check, E.violation.unique |

## Gaps

- **G1** (closed, D1551): only half-away `round` existed in SQL. `loco_orm::expr::round_mode(expr,
  digits, RoundMode::{HalfDown, HalfEven, TowardZero, Floor, Ceiling})` now renders on both dialects
  (the SQL is built in `render/`), and is checked against `rust_decimal`'s strategies on SQLite and
  PostgreSQL (`tests/d1551_round_mode.rs`). No step uses `raw::query`.
- **G2** (SQLite precision): decimals are doubles there, so `round_mode` rounds the scaled absolute value to nine places before truncating (`19.99 * 100` is `1998.9999999999998`, which still floors to 1999); ties that are exact in decimal but not in binary are seen as ties. PostgreSQL's `numeric` is exact. The seed keeps binary-exact rates and amounts, plus inexact ones checked by P04.
