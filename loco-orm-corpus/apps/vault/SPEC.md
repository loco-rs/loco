# vault — encrypted attributes end to end (KPI 17)

Active Record Encryption as an application uses it: deterministic lookups, uniqueness on encrypted
columns, `ignore_case`, key rotation with previous schemes and a table that still holds clear text.
Raw sqlx cannot encrypt, so the seed is the "before encryption" data: four `legacy-*` members in
clear text (ids 100-103, no `original_email`); everything else is written through the model.

Table `members`: `handle` unique, `email` (deterministic, downcased, unique), `original_email`
(random, keeps the case), `ssn` (deterministic, unique), `notes` (random, nullable), `plan`,
`created_at`. Keys: `vault-primary` / `vault-det` / salt `vault-salt`, `support_unencrypted_data`;
the rotation key is `vault-old` (random and deterministic), listed as a previous scheme of `ssn`,
`email` and `notes`. Fixed NOW 2026-03-01 12:00Z.

`notes` and `original_email` are random ciphertext, so `corpus_diff.py` masks those two columns in the
table dump; the deterministic columns (`ssn`, `email`) are compared byte for byte, which is the
interop check between the two implementations.

| step | covers |
|---|---|
| V01 | create through the model; reads decrypt, `email` keeps the case written |
| V02 | deterministic `eq`, `in_list` over candidates, a miss, a clear-text legacy row found by its clear value Cov: S.str.case |
| V03 | `ignore_case` lookups in any casing; legacy rows (no `original_email`) Cov: S.str.case, S.null.heavy |
| V04 | duplicate `ssn` / differently cased `email` / `handle` are `unique_violation`; nothing is created Cov: E.violation.unique, S.str.case |
| V05 | stored forms: deterministic ciphertext (raw, compared), random ciphertext differs for equal values |
| V06 | rewriting a random column changes its ciphertext; NULL and empty values Cov: S.null.heavy, S.str.empty_ws |
| V07 | reading and querying clear-text rows (`support_unencrypted_data`) Cov: S.schema.drift |
| V08 | `encrypt` converts rows in place; they stay findable Cov: S.ddl.populated |
| V09 | key rotation: rows under the old keys read and found through previous schemes, `encrypt` re-keys them Cov: S.ddl.populated |
| V10 | `without_encryption`: raw read, clear-text write read back under `support_unencrypted_data` |
| V11 | the table as the application sees it |
