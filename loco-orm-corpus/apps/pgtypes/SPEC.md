# pgtypes — PostgreSQL value types (queue 43, D1881)

Arrays (`text[]`, `integer[]`, a native-enum array), a native enum evolved by migration (`add_enum_value`,
`rename_enum_value`), `daterange`/`int4range` under a GiST exclusion constraint, `interval`, `money`, `inet`/`cidr`.
Ranges over timestamps, hstore, jsonb and geometry are covered by `observatory`, `listings` and `fleet`.
Everything but `devices` is PostgreSQL only; on SQLite the steps print `{"n_a":"sqlite"}`. Fixed NOW 2026-03-01 12:00Z.

| step | covers |
|---|---|
| T01 | enum: values after both migrations (`sad, fine, happy, ecstatic`), round trip, order by enum position, filter Cov: S.enum.values |
| T02 | arrays: `= ANY`, `= ALL`, `@>`, `&&` Cov: S.array.edge |
| T03 | arrays: `array_append`/`array_prepend`/`array_remove`/`array_cat`/`cardinality` through `update_all` Cov: S.array.edge |
| T04 | array of enums: round trip, `@>`, empty array Cov: S.array.edge, S.enum.values |
| T05 | `daterange` / `int4range`: `&&`, `@>`, bounds, exclusion constraint violation and its name Cov: E.violation.exclusion, S.time.range |
| T06 | `interval` write/read (ActiveSupport::Duration parity), ordering, comparison Cov: S.time.precision |
| T07 | `money` write/read, order, `sum` through `::numeric` |
| T08 | `inet` / `cidr`: containment (`<<=`, `>>=`, `<<`), family, masklen, order |
| T09 | the value round trip of each type as database text |

## Gaps

None expected; features this app needed and built: `Array::all` (`= ALL`), `ArrayFuncs`.
