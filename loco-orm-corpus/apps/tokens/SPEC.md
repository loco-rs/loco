# Tokens corpus app (D1868)
One `users` table (email, `token`, `auth_token`, `password_digest`, `recovery_password_digest`). Steps T01..T18 follow CONVENTIONS. Both sides use the cost-4 bcrypt, one fixed secret and the corpus clock; steps travel in time (`travel_to(NOW + n)`) to expire tokens. Tokens and digests are random, so the table dump masks them (`corpus_diff.py` RACY) and the steps compare behaviour: validity, expiry, purpose, what a changed attribute does.

| step | covers |
|---|---|
| T01 | `has_secure_password`: bcrypt digest and cost, `authenticate` (right, wrong, empty, nil) |
| T02 to T04 | validations: `password_confirmation`, presence, the 72-byte limit (bytes, not characters) |
| T05 | `authenticate_by` (found, wrong, missing user, nil and empty password) Cov: S.null.heavy, S.str.empty_ws |
| T06 | a second `has_secure_password :recovery_password, validations: false` |
| T07 | `password_challenge` |
| T08, T09 | `has_secure_token`: length (24, 36), base58, kept when set, `regenerate_*` |
| T10 to T13 | `signed_id` / `find_signed` / `find_signed!`: tampering, purposes, `expires_in` (at the edge), a deleted row |
| T14 to T18 | `generates_token_for` / `find_by_token_for` (`!`): purposes, `expires_in`, data that ends a token when it changes (email, password salt), bang errors |

Not byte-compared: the token strings themselves (Loco's envelope carries the message as JSON, Rails as base64 JSON); the validity of a token is.
