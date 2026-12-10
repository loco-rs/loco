# Encryption: key providers, contexts, MessagePack, uniqueness, fixtures

Rails `ActiveRecord::Encryption`, typed. `Encrypted<S>` columns and the primitives are in
`loco_orm::encryption` / `loco_orm::crypto`; this page covers what surrounds them.

## 1. Key providers

A `KeyProvider` hands out the key that encrypts and the keys that may decrypt a message.

| Rails | Loco ORM |
|---|---|
| `StoreKey` / `KeyProvider` | `StaticKeyProvider::new(keys)` |
| `DerivedSecretKeyProvider` | `DerivedSecretKeyProvider::new(&passwords, salt)` |
| `DeterministicKeyProvider` | `DeterministicKeyProvider::new(&passwords, salt)?` (exactly one password) |
| `EnvelopeEncryptionKeyProvider` | `EnvelopeEncryptionKeyProvider::new(&passwords, salt)` (a random data key per message, wrapped by the primary key) |

The providers live in `loco_orm::key_provider` (not in `loco_orm::encryption`), and
`StaticKeyProvider::new` takes `Key`s, not strings:

```rust
use loco_orm::crypto::Key;
use loco_orm::key_provider::{KeyProvider, StaticKeyProvider};

let provider = StaticKeyProvider::new(vec![Key::new(b"0123456789abcdef0123456789abcdef".to_vec())]);
assert!(provider.encryption_key().is_ok());
```

An `Encryptor` is built from the `EncryptionConfig` (the `active_record_encryption:` settings;
it deserialises from the config file), not from a provider; `Encryptor::new` returns a `Result`:

```rust
use loco_orm::encryption::{EncryptionConfig, Encryptor};

let config: EncryptionConfig = serde_json::from_str(
    r#"{"primary_key": "0123456789abcdef0123456789abcdef",
        "deterministic_key": "fedcba9876543210fedcba9876543210",
        "key_derivation_salt": "salt"}"#,
).unwrap();
let encryptor = Encryptor::new(&config).unwrap();
# let _ = encryptor;
```

`.store_key_references(true)` writes the key id (SHA-256, not Rails' SHA-1) in the message
headers; decryption then picks the key by id before trying the others.

Per attribute, a scheme names its provider (`encrypts :x, key_provider: ..`):

```rust
# use std::sync::OnceLock;
# use loco_orm::{Encryptor, Scheme, EncryptionConfig};
# use loco_orm::key_provider::{KeyProvider, StaticKeyProvider};
# struct Card;
# static KEYS: OnceLock<Encryptor> = OnceLock::new();
# fn keys() -> &'static Encryptor {
#     KEYS.get_or_init(|| {
#         let config: EncryptionConfig = serde_json::from_value(serde_json::json!({
#             "primary_key": "primary-secret", "deterministic_key": "det-secret",
#             "key_derivation_salt": "salt",
#         })).unwrap();
#         Encryptor::new(&config).unwrap()
#     })
# }
# static PROVIDER: OnceLock<StaticKeyProvider> = OnceLock::new();
# fn provider() -> &'static StaticKeyProvider {
#     PROVIDER.get_or_init(|| StaticKeyProvider::new(vec![]))
# }
impl Scheme for Card {
    fn key_provider() -> Option<&'static dyn KeyProvider> { Some(provider()) }
    fn encryptor() -> &'static Encryptor { keys() }
}
```

## 2. Contexts

A task-local, so it follows `.await` points and never leaks between requests.

```rust
# use loco_orm::encryption_context::{
#     protecting_encrypted_data, with_encryption_context, without_encryption, EncryptionContext,
# };
# use loco_orm::key_provider::StaticKeyProvider;
# async fn demo(other: StaticKeyProvider) {
with_encryption_context(EncryptionContext::new().key_provider(other), async { }).await;
without_encryption(async { }).await;          // reads and writes the stored ciphertext
protecting_encrypted_data(async { }).await;   // reads ciphertext, writes are refused
# }
```

`protecting_encrypted_data` still lets a deterministic query encrypt its bind value, as Rails.
`_sync` variants exist for non-async code. The context is restored when the closure panics.

## 3. MessagePack

`MessagePackSerializer::{dump, load}` writes `{"p": bin, "h": {..}}`; the nested message is
msgpack ext 119, one level deep. `EncryptedBinary<S: BinaryScheme>` is the binary-column
attribute (all 256 byte values round-trip). The JSON serializer stays the default for text
columns.

## 4. Uniqueness and `DOWNCASE`

`#[validate(unique)]` compares the *deterministic ciphertext*, so uniqueness holds on an
encrypted column. `const DOWNCASE: bool = true` folds case before encrypting, so `"Al"` and
`"al"` collide (and equality queries are case-insensitive). `SUPPORT_UNENCRYPTED:
Option<bool>` overrides the config per attribute (`Some(false)` rejects plaintext rows).

## 5. Fixtures

`Fixtures::encrypted::<S>(table, column)` encrypts that column's YAML value on load (mappings
and sequences are stored as JSON text), so `Col.eq(Encrypted::<S>::new(..))` finds the row.

## 6. Not covered

(deferred: encryption) Default / opted-in uniqueness "mixing" with unencrypted data, which
needs extended queries (RF); old-scheme uniqueness (RF previous schemes); fixture
`ignore_case`; Rails `TypeError` rows, impossible to write against typed
columns; MessagePack on a text column (the type system routes it to `EncryptedBinary`).
