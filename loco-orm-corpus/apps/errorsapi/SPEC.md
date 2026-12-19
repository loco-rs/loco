# errorsapi — the errors a validation produces and how they print (D2700, queue 96)

The `errors` app drives `ActiveModel::Errors` by hand (`add`, `where`, `import`, ...). This one lets the rules
write the errors and reads them the way an application does: `errors.details` (with the `value:` and `count:` Rails
records), `errors.messages`, `full_messages`, custom attribute names, the `%{count}` / `%{value}` / `%{attribute}`
interpolation of a message catalog, a message the rule writes itself, and an error on `base`. One table,
`members(id, name, email, age, role, handle)`, one model with a rule on each column. Fixed NOW 2026-03-01 12:00Z.

| step | covers |
|---|---|
| E01 | `errors.details` per rule: blank, too_short, too_long, invalid (value), not_a_number, greater_than (count), inclusion (value), exclusion (value) Cov: S.str.limit, S.str.empty_ws |
| E02 | `errors.messages` and `full_messages`, the default English texts, in declaration order |
| E03 | custom attribute names (`activerecord.attributes.member.name`): `full_messages`, messages unchanged |
| E04 | catalog messages with `%{count}`, `%{value}`, `%{attribute}` |
| E05 | a message the rule writes (`message: "..."`), and a rule's message with `%{value}` / `%{count}` |
| E06 | `errors.of_kind?` / `where` / `added?` on errors a validation wrote |
| E07 | an error on `base` from a model-level validator: details, messages, full_messages |
