# ENCRYPTION-MAP — `deferred(encryption)` rows by feature (CM)

Source: `loco-orm-conformance/manifest/ar/encryption/*.toml`, counted by `status = "deferred(encryption)"` (206 rows today; D683 said 211, the other 5 have since changed status). Owner: **CM** builds, **AR** builds. Core already on the branch: `loco-orm/src/encryption.rs` (D908: `Encrypted<S>`, `Scheme`, `Encryptor`, `EncryptionConfig`).

## AR — key providers, contexts, MessagePack, uniqueness, fixtures (46)
| File | Rows | Feature |
|---|---|---|
| key_provider_test | 8 | `KeyProvider` trait: single/last key, `store_key_references`, reference lookup |
| derived_secret_key_provider_test | 3 | derived provider |
| deterministic_key_provider_test | 1 | deterministic provider (rejects several keys) |
| envelope_encryption_key_provider_test | 6 | envelope provider |
| contexts_test | 9 | `with_encryption_context`, `without_encryption`, `protecting_encrypted_data` |
| message_pack_message_serializer_test | 7 | MessagePack serializer |
| encryptable_record_message_pack_serialized_test | 3 | binary columns via MessagePack |
| uniqueness_validations_test | 6 | uniqueness on encrypted columns |
| encrypted_fixtures_test | 3 | fixtures encrypt on load |
Also from `encryptable_record_test`: `swapping_key_providers_via_with_encryption_context`, custom `key_provider`/`key` per class (3).

## CM — primitives (63)
| File | Rows | Feature |
|---|---|---|
| cipher_test | 10 | AES-256-GCM cipher: IV length, wrong key length, multiple keys, encoding, `Decryption` error |
| key_test | 2 | `Key` (secret + public tags), `derive_from` |
| key_generator_test | 7 | `KeyGenerator`: random/hex/derived keys, digest class |
| message_test | 4 | `Message` headers, payload type |
| properties_test | 6 | `Properties` (header map, allowed types) |
| message_serializer_test | 9 | JSON serializer, malformed-input errors |
| encryptor_test | 12 | `Encryptor` with compression, metadata headers, `encrypted?` |
| null_encryptor_test / encrypting_only_encryptor_test / read_only_null_encryptor_test | 3 / 2 / 2 | the three degenerate encryptors |
| scheme_test | 3 | scheme option validation, compressor |
| configurable_test | 3 | config properties, declare-time listeners |

## CM — attributes (97)
| File | Rows | Feature |
|---|---|---|
| encryptable_record_test | 49 | seamless read/write, nil/empty, deterministic, `downcase`, `ignore_case` (original counterpart), forced encoding, unencrypted-data errors, defaults, previous-changes, compressors, listing encrypted attributes, `type` |
| encryptable_record_api_test | 19 | `encrypt`/`decrypt` on a record, `encrypted_attribute?`, `ciphertext_for`, case preservation |
| encryption_schemes_test | 13 | previous schemes (global and per attribute), deterministic oldest/newest scheme, custom encryptor |
| extended_deterministic_queries_test | 14 | `where`/`find_or_create_by`/`exists?` over deterministic columns, with unencrypted-data options |
| unencrypted_attributes_test | 2 | `support_unencrypted_data` on/off |

## Build order (CM)
1. Primitives: `Cipher`, `Key`, `KeyGenerator`, `Message`/`Properties`, JSON serializer, `Compressor`, encryptor variants (63).
2. Attributes: compression, `downcase`/`ignore_case`, previous schemes, `encrypt`/`decrypt`/`ciphertext_for`/`encrypted_attribute?` (97).
3. Extended queries over deterministic columns with unencrypted-data and previous schemes.
The AR parts plug into `Scheme`/`Encryptor`; the `KeyProvider` seam AR owns replaces `Encryptor`'s inline key lists, so CM keeps `Encryptor::new(&EncryptionConfig)` stable.

Rows stay `deferred(encryption)` until ported (D960).
