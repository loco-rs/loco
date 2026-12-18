# Normalizesx corpus app (D2001)
Table `users(id, email, phone, nickname, code, ssn)`; four normalizers and an encrypted one: `email` (strip, downcase), `phone` (digits only, blank becomes nil), `nickname` (`apply_to_nil`: nil becomes "anon"), `code` (upcase), `ssn` (encrypted deterministically, dashes removed). Steps N01..N14 follow CONVENTIONS.

| step | covers |
|---|---|
| N01, N02 | create and assignment normalize at once |
| N03 | `normalize_value_for` (`User::normalize_<field>`), also for nil |
| N04, N05 | a value that normalizes to nothing is NULL; without `apply_to_nil` a nil is left alone |
| N06 | `apply_to_nil`: an assigned nil is normalized, an omitted column stays NULL Cov: S.null.heavy |
| N07..N10 | `where` / `find_by` / `exists?` normalize their argument; lists and `not`; a blank argument is `IS NULL`; a nil argument is `IS NULL` even with `apply_to_nil` |
| N11, N12 | update normalizes; an assignment that normalizes to the stored value is no change |
| N13 | `normalizes` on an encrypted attribute: stored encrypted, found by the dashed or the plain value Cov: S.str.case |
| N14 | `update_all` normalizes through the type |

The stored `ssn` ciphertext differs by design (HKDF vs PBKDF2 key derivation, D1118): the table dump is `EXPECTED_DIFF` (`table:users`), the steps compare plain values.
