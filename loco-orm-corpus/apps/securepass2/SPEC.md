# securepass2: the password reset token and custom password attributes (D2107)

`users` with three password attributes: `password` (default reset token: 15 minutes), `recovery_password` (`reset_token: { expires_in: 1.hour }`) and `pin` (`reset_token: false`). Movable clock, one fixed secret, cost 4. Complements `tokens` (D1868: digests, confirmation, challenge, `authenticate_by`, a hand-written reset token). Bcrypt salts are masked in the table dump.
Rails 8 `has_secure_password` defines `password_reset_token`, `find_by_password_reset_token` and `find_by_password_reset_token!`: a `generates_token_for :password_reset` whose data is the last ten characters of the digest's salt, so a new password ends the token. Loco: `#[column(secure_password(cost = 4, reset_token(expires_in = secs)))]` (default 900; `reset_token = false` for none), `ResetsPassword` (`column.reset_token(&record, db)`, `column.find_by_reset_token(token, db)`, `..._or_fail`) and `ResetToken<column>` as a token purpose.

| step | covers |
|---|---|
| P01 | the default token: found, garbage, tampered, valid until 900 s, not after; stable for a clock |
| P02 | an email change keeps it, a new password (even the same text, a new salt) ends it |
| P03 | a custom attribute: its own token and one hour, and the two purposes do not cross |
| P04 | `reset_token: false` has no token methods (n_a: no `ResetsPassword`, does not compile) |
| P05 | the bang finders: bad, expired, password changed (invalid signature), deleted (not found) |
| P06 | each user's token finds that user; usable as a `find_by_token_for` purpose |
| P07 | the expiry constants |

Built: the whole feature (Loco had only the hand-written `token_for!` of `tokens`). `bcrypt` joins the AR Gemfile (the `tokens` Ruby side needed it and the Gemfile lacked it).
Result: 7 steps, 0 differences on SQLite and PostgreSQL; `tokens` still 18 steps, 0 differences on both.
