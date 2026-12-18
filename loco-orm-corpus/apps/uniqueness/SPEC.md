# uniqueness — `validates uniqueness`, `errors.details`, the unique-index race (D1918)

`people` with a unique index on `race_key` only; six models over it each validate one rule (Rails: six classes over
the same table). Each step prints `{valid, details, messages}` as `errors.details` and `errors.messages` print them
(`{"email": [{"error": "taken", "value": "ann@example.com"}]}`). Fixed NOW 2026-03-01 12:00Z.

| step | covers |
|---|---|
| U01 | `uniqueness: true`: a duplicate, a fresh value, the record itself, a change to a taken value, ASCII case |
| U02 | `scope: :org`: same org, other org, a value taken elsewhere, an existing row |
| U03 | `case_sensitive: false` Cov: S.str.case |
| U04 | `allow_nil` (and two nil codes) Cov: S.null.heavy |
| U05 | `conditions: -> { where(active: true) }` |
| U06 | `on: :create`: runs on a new record, not on an update |
| U07 | the race: no rule, the unique index refuses; `RecordNotUnique` / `unique_violation` naming the column Cov: E.race.unique, E.violation.unique |
