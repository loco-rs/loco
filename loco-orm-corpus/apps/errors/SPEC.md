# errors: the Errors API and database constraint classes (queue 37, D1875)

ActiveModel::Errors: `add` with a type and options, `where`, `import`, `merge!`, `delete`, `full_messages_for`, `details`,
`of_kind?`, `added?`, `generate_message` with the default messages; and the class every database constraint maps to,
on SQLite and PostgreSQL. Table `posts(id, title NOT NULL, code UNIQUE, qty CHECK >= 0, owner_id FK, tag varchar(5),
small integer)`. Class names are compared normalised (Rails class -> the label Loco gives the same failure).

| step | covers |
|---|---|
| E01 | `add` with types and options, message, full_messages, details |
| E02 | `where`, `of_kind?`, `added?` with and without options |
| E03 | `delete` with and without a type |
| E04 | `full_messages_for`, per-attribute messages |
| E05 | `import` with an attribute override, `merge!` |
| E06 | `generate_message` for the default keys |
| E07 | a custom message and a message with the value interpolated |
| E08 | NOT NULL, unique, foreign key, check, too long, out of range: the class Cov: E.violation.not_null, E.violation.unique, E.violation.fk, E.violation.check, S.int.bounds, S.str.limit |
