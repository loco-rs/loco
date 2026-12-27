# Encryption primitives: row coverage (CM, D912)

No oracle traces or conformance area exist for `encryption` (manifest `scope = "out"`, status
`deferred(encryption)`, untouched per D960), so a row is "covered" by a same-named test in
`loco-orm/tests/crypto_rows.rs`, `crypto.rs` or `encryption.rs`; none is oracle-checked.

| Rails file (rows) | Covered by | Notes |
|---|---|---|
| cipher (10) | crypto_rows `cipher__*` | 10/10. Encoding rows: Rust text is UTF-8 end to end. |
| key (2) | crypto_rows `key__*` | 2/2 |
| key_generator (7) | crypto_rows `key_generator__*` | 7/7 (HKDF, not PBKDF2) |
| encryptor (12) | crypto_rows `encryptor__*` | 10 tests. Type-decided, no test: decrypting a non-string, encrypting a custom class (`ForbiddenClass`). |
| null / encrypting_only / read_only_null (3+2+2) | crypto_rows | 7/7 in 3 tests |
| scheme (3) | crypto_rows `scheme__*` | 3/3 in 2 tests (compress option, config validation) |
| message (4), properties (6), message_serializer (9) | tests/crypto.rs | offered to RF for per-row tests; payload-type rows are type-decided |
| configurable (6) | not built | context properties, listeners and filter parameters belong to AR's contexts work |
