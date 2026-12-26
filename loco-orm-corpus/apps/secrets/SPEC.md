# Corpus app: secrets (XF, D1837)

Cov: encrypted attributes queried and updated (deterministic, random, `ignore_case`, previous scheme), `filter_attributes`, a serialized Hash column and a store-style JSON column. Distinct from vault: group/pluck/distinct/count over encrypted columns, `update`/`update_all` of a deterministic column, `where.not`, `exists`, serialized NULL default, store accessors, `attribute_for_inspect`.

`NOW` = 2026-12-10T00:00:00Z (no timestamp is written). Seed (clear text, `support_unencrypted_data`): accounts 100 and 101. Random-IV ciphertext (`pin`, `recovery`, `original_email`) and the deterministic ciphertext (HKDF vs PBKDF2, D1118) differ by design, so `corpus_diff.py` masks the encrypted columns of `accounts` in the table dump (RACY entry): the random ones permanently, the deterministic ones until D1838 merges; SC15 compares the deterministic ciphertext in the open.

| id | what |
|---|---|
| SC01 | create five accounts through the model; reads decrypt |
| SC02 | deterministic lookups: one, list, miss, a clear-text row |
| SC03 | `ignore_case` email lookups |
| SC04 | group by a deterministic column: decrypted keys, counts |
| SC05 | pluck decrypted columns; distinct; count distinct |
| SC06 | `where.not`, `exists` on a deterministic column |
| SC07 | update a deterministic column; old value misses, new value finds; `update_all` |
| SC08 | duplicate deterministic unique value is `unique_violation` |
| SC09 | previous scheme: rows written under the old key |
| SC10 | serialized Hash: NULL reads `{}`, set, replace, stored text |
| SC11 | store accessors (`theme`, `lang`) round trip |
| SC12 | `filter_attributes`: `attribute_for_inspect` |
| SC13 | random column: equal plaintexts, distinct ciphertexts |
| SC14 | final view |
| SC15 | stored deterministic ciphertext of `token`, `tier`, `email` (EXPECTED_DIFF until D1838) |
