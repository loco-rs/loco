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

`.store_key_references(true)` writes the key id (SHA-256, not Rails' SHA-1) in the message
headers; decryption then picks the key by id before trying the others.

Per attribute, a scheme names its provider (`encrypts :x, key_provider: ..`):

```rust
impl Scheme for Card {
    fn key_provider() -> Option<&'static dyn KeyProvider> { Some(provider()) }
    fn encryptor() -> &'static Encryptor { keys() }
}
```

## 2. Contexts

A task-local, so it follows `.await` points and never leaks between requests.

```rust
with_encryption_context(EncryptionContext::new().key_provider(other), async { .. }).await;
without_encryption(async { .. }).await;          // reads and writes the stored ciphertext
protecting_encrypted_data(async { .. }).await;   // reads ciphertext, writes are refused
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
`ignore_case`; Rails `TypeError` / `ForbiddenClass` rows, impossible to write against typed
columns; MessagePack on a text column (the type system routes it to `EncryptedBinary`).
