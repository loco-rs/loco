# tokensx2: signed ids, generated tokens and secure tokens, second round (D2100)

`users` (email, `token` secure on create, `init_token` secure on initialize) and `teams` (name), seeded with user 1 and team 1 (same id). Movable clock (`travel_to` / `MovableClock`), one fixed secret. Complements `tokens` (D1868). Random tokens are masked in the table dump (`corpus_diff.py` RACY); the steps compare behaviour.

| step | covers |
|---|---|
| X01 | a new record has no signed id (Rails raises), its token finds nothing |
| X02 | `signed_id(expires_at:)`: before, at and after the edge, already past Cov: S.time.range |
| X03 | purpose together with `expires_in`; wrong purpose; plain id with a purpose; bang finders |
| X04 | a signed id belongs to its model: user 1 and team 1 do not find each other's |
| X05 | a token belongs to its model (same purpose name on two models) |
| X06 | `generates_token_for` without expiry (valid ten years on, ended by a data change) |
| X07 | `has_secure_token` on create (blank counts as none, kept when given) and `on: :initialize` (a blank value assigned after `new` stays) |
| X08 | `regenerate_token` writes the row and moves `updated_at` |
| X09 | the bang finders' errors: expired, tampered, other purpose, data changed, deleted row Cov: S.rows.empty |

Unrepresentable (both sides `{"n_a": ..}`, Rails checking its claim first): a signed id or token of a new record (a create shape has none), `token: nil` (a `String` column), dirty state around `regenerate`, a blank `init_token` given to `new` itself (Rails replaces it: X07 claims it; Rust's `new` takes no values, and `set` is an assignment after it, D6461).
Built (X07): a blank string (empty or whitespace) given for a `secure_token` column without `initialize` is replaced by a token on create (Rails `new_record? && !query_attribute(attribute)`, `secure_token.rb`).
Result: 9 steps, 0 differences on SQLite and PostgreSQL.
