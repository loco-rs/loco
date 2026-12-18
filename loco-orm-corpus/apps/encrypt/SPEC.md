# Corpus app: encrypt (XF, D1863)

Cov: Active Record Encryption where vault and secrets stop: the stored message shape, uniqueness VALIDATIONS on encrypted attributes (also against previous-scheme and clear-text rows), dirty tracking on encrypted attributes, nil / empty / unicode / long (compressed) values, `without_encryption` and `protecting_encrypted_data`. Random-IV ciphertext is never compared; deterministic ciphertext differs until D1838 (HKDF vs PBKDF2) and is tracked by `EXPECTED_DIFF` (`EN15`, `table:people`). Steps print decrypted values, booleans, and structure (key names, decoded payload length, compression flag).

Keys: primary `encrypt-primary`, deterministic `encrypt-det`, salt `encrypt-salt`, `support_unencrypted_data`; rotation key `encrypt-old`. Seed (clear text): people 100 and 101.

| id | what |
|---|---|
| EN01 | create through the model; reads decrypt |
| EN02 | stored message shape: top-level keys, header keys, compression flag Cov: S.json.structure, S.blob.edge |
| EN03 | decoded payload length of a short, a unicode and a long value Cov: S.uni.astral, S.str.large_1mb |
| EN04 | where / find_by on deterministic columns, downcase, clear-text rows, misses Cov: S.str.case |
| EN05 | uniqueness validations: ssn, downcased email, nick, nil, the record itself Cov: S.str.case, S.null.heavy, E.violation.unique |
| EN06 | uniqueness against a previous-scheme row and a clear-text row Cov: E.violation.unique |
| EN07 | key rotation: old rows read, found, re-encrypted under the new key |
| EN08 | dirty tracking: same value is no change, a new value is |
| EN09 | nil, empty and blank values Cov: S.str.empty_ws, S.null.heavy |
| EN10 | `without_encryption` and `protecting_encrypted_data` |
| EN11 | `encrypted?` predicates and `ciphertext_for` |
| EN12 | equal plaintext: deterministic ciphertext equal, random different Cov: S.dup.values |
| EN13 | the people as the application sees them |
| EN14 | counts |
| EN15 | stored deterministic ciphertext of one person (EXPECTED_DIFF until D1838) |
