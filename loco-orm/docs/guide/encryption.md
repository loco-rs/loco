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
# use loco_orm::crypto::Key;
# use loco_orm::key_provider::*;
# use loco_orm::encryption_context::*;
# use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
# use std::sync::OnceLock;
# static KEYS: OnceLock<Encryptor> = OnceLock::new();
# fn keys() -> &'static Encryptor {
#     KEYS.get_or_init(|| Encryptor::new(&serde_json::from_value::<EncryptionConfig>(serde_json::json!({
#         "primary_key": "primary-secret", "deterministic_key": "det-secret", "key_derivation_salt": "salt"
#     })).unwrap()).unwrap())
# }
# static OTHER: OnceLock<StaticKeyProvider> = OnceLock::new();
# fn provider() -> &'static StaticKeyProvider {
#     OTHER.get_or_init(|| StaticKeyProvider::new(vec![Key::derive_from("class-key", "salt")]))
# }
struct Card;
impl Scheme for Card {
    fn key_provider() -> Option<&'static dyn KeyProvider> { Some(provider()) }
    fn encryptor() -> &'static Encryptor { keys() }
}

// The class key encrypts; the config's primary key cannot read it.
let stored = Encrypted::<Card>::ciphertext_for("4242 4242").unwrap();
assert_eq!(Encrypted::<Card>::decrypt_text(&stored).unwrap(), "4242 4242");

// The four providers, built from passwords or keys.
let _ = StaticKeyProvider::new(vec![Key::derive_from("a", "salt")]).store_key_references(true);
let _ = DerivedSecretKeyProvider::new(&["a", "b"], "salt");
let _ = DeterministicKeyProvider::new(&["only-one"], "salt").unwrap();
let _ = EnvelopeEncryptionKeyProvider::new(&["a"], "salt");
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
# use loco_orm::crypto::Key;
# use loco_orm::key_provider::*;
# use loco_orm::encryption_context::*;
# use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
# use std::sync::OnceLock;
# static KEYS: OnceLock<Encryptor> = OnceLock::new();
# fn keys() -> &'static Encryptor {
#     KEYS.get_or_init(|| Encryptor::new(&serde_json::from_value::<EncryptionConfig>(serde_json::json!({
#         "primary_key": "primary-secret", "deterministic_key": "det-secret", "key_derivation_salt": "salt"
#     })).unwrap()).unwrap())
# }
struct Plain;
impl Scheme for Plain { fn encryptor() -> &'static Encryptor { keys() } }
#[tokio::main]
async fn main() {
    let stored = Encrypted::<Plain>::ciphertext_for("secret").unwrap();

    let other = StaticKeyProvider::new(vec![Key::derive_from("other", "salt")]);
    with_encryption_context(EncryptionContext::new().key_provider(other), async {
        // The scope's provider encrypts, so the config key's message no longer decrypts.
        assert!(Encrypted::<Plain>::decrypt_text(&stored).is_err());
    })
    .await;

    // Null mode reads and writes the stored ciphertext as is.
    without_encryption(async {
        assert_eq!(Encrypted::<Plain>::decrypt_text(&stored).unwrap(), stored);
    })
    .await;

    // Protected mode returns ciphertext too, and refuses writes.
    protecting_encrypted_data(async {
        assert_eq!(Encrypted::<Plain>::decrypt_text(&stored).unwrap(), stored);
        assert!(ensure_writable().is_err());
    })
    .await;

    // The `_sync` variant, for code that never awaits.
    assert_eq!(without_encryption_sync(|| Encrypted::<Plain>::decrypt_text(&stored).unwrap()), stored);
}
```

`protecting_encrypted_data` still lets a deterministic query encrypt its bind value, as Rails.
`_sync` variants exist for non-async code. The context is restored when the closure panics.

## 3. MessagePack

`MessagePackSerializer::{dump, load}` writes `{"p": bin, "h": {..}}`; the nested message is
msgpack ext 119, one level deep. `EncryptedBinary<S: BinaryScheme>` is the binary-column
attribute (all 256 byte values round-trip). The JSON serializer stays the default for text
columns.

```rust
# use loco_orm::crypto::Message;
# use loco_orm::msgpack::{BinaryScheme, EncryptedBinary, MessagePackSerializer};
# use loco_orm::{EncryptionConfig, Encryptor};
# use std::sync::OnceLock;
# static KEYS: OnceLock<Encryptor> = OnceLock::new();
# fn keys() -> &'static Encryptor {
#     KEYS.get_or_init(|| Encryptor::new(&serde_json::from_value::<EncryptionConfig>(serde_json::json!({
#         "primary_key": "primary-secret", "deterministic_key": "det-secret", "key_derivation_salt": "salt"
#     })).unwrap()).unwrap())
# }
struct Logo;
impl BinaryScheme for Logo { fn encryptor() -> &'static Encryptor { keys() } }

// The wire format round-trips.
let message = Message::new(Some(b"payload".to_vec()));
let bytes = MessagePackSerializer::dump(&message);
assert_eq!(MessagePackSerializer::load(&bytes).unwrap().payload, message.payload);

// All 256 byte values survive the binary attribute.
let every_byte: Vec<u8> = (0..=255).collect();
let stored = keys().encrypt_bytes(&every_byte, false, None).unwrap();
assert_eq!(keys().decrypt_bytes(&stored, false, None).unwrap(), every_byte);
let attribute = EncryptedBinary::<Logo>::new(every_byte.clone());
assert_eq!(attribute.0, every_byte);
```

## 4. Uniqueness and `DOWNCASE`

`#[validate(unique)]` compares the *deterministic ciphertext*, so uniqueness holds on an
encrypted column. `const DOWNCASE: bool = true` folds case before encrypting, so `"Al"` and
`"al"` collide (and equality queries are case-insensitive). `SUPPORT_UNENCRYPTED:
Option<bool>` overrides the config per attribute (`Some(false)` rejects plaintext rows).

```rust
# use loco_orm::crypto::Key;
# use loco_orm::key_provider::*;
# use loco_orm::encryption_context::*;
# use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
# use std::sync::OnceLock;
# static KEYS: OnceLock<Encryptor> = OnceLock::new();
# fn keys() -> &'static Encryptor {
#     KEYS.get_or_init(|| Encryptor::new(&serde_json::from_value::<EncryptionConfig>(serde_json::json!({
#         "primary_key": "primary-secret", "deterministic_key": "det-secret", "key_derivation_salt": "salt"
#     })).unwrap()).unwrap())
# }
struct Email;
impl Scheme for Email {
    const DETERMINISTIC: bool = true;
    const DOWNCASE: bool = true;
    fn encryptor() -> &'static Encryptor { keys() }
}
// Uniqueness and equality queries compare this deterministic ciphertext.
assert_eq!(
    Encrypted::<Email>::ciphertext_for("Al").unwrap(),
    Encrypted::<Email>::ciphertext_for("al").unwrap()
);

struct Strict;
impl Scheme for Strict {
    const SUPPORT_UNENCRYPTED: Option<bool> = Some(false);
    fn encryptor() -> &'static Encryptor { keys() }
}
// A plaintext row is rejected rather than read.
assert!(Encrypted::<Strict>::decrypt_text("plain text").is_err());
```

## 5. Fixtures

`Fixtures::encrypted::<S>(Book::name)` encrypts that column's YAML value on load (mappings
and sequences are stored as JSON text), so `Col.eq(Encrypted::<S>::new(..))` finds the row.

```rust,no_run
# fn main() {}
# use loco_orm::prelude::*;
# use loco_orm::fixtures::Fixtures;
# use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
# use std::sync::OnceLock;
# static KEYS: OnceLock<Encryptor> = OnceLock::new();
# fn keys() -> &'static Encryptor { KEYS.get().expect("installed at boot") }
# pub struct Name;
# impl Scheme for Name {
#     const DETERMINISTIC: bool = true;
#     fn encryptor() -> &'static Encryptor { keys() }
# }
# #[model(table = "books")]
# pub struct Book { pub id: Id<Book>, pub name: Option<Encrypted<Name>> }
# async fn load(db: &Db) -> Result<()> {
let fx = Fixtures::new()
    .table::<Book>("rfr:\n  name: Ruby for Rails\n")?
    .encrypted::<Name>("books", "name");
fx.load(db).await?;
// The row holds ciphertext on disk; a deterministic column answers an equality filter.
let hit = Book::filter(Book::name.eq(Encrypted::<Name>::new("Ruby for Rails"))).all(db).await?;
# let _ = hit; Ok(()) }
```

## 6. Lower-level pieces

Most apps never touch these; they are the seams behind `Encrypted<S>`.

**Extended deterministic queries.** `Encrypted::<S>::stored_forms(plain)` lists every value
`plain` may be stored as: the current scheme's ciphertext, each previous deterministic scheme's,
and the plain text when unencrypted data is supported. Feed it to `in_list`
(Rails `ExtendedDeterministicQueries`).

**Custom text transform.** `TextCodec` replaces the key-based cipher (Rails `encryptor: ..`),
returned from `Scheme::codec()` or listed in `previous_codecs()`.

**Providers and compression on the `Encryptor`.** `Encryptor::with_providers(primary,
deterministic, support_unencrypted, compress)` builds one from any `KeyProvider`s;
`.with_compressor::<C>(compress)` swaps zlib for your `Compressor`. `encrypt_via` /
`decrypt_via` take the attribute's own provider; the `_json_bytes` pair is the same for a
`bytea`/`blob` column.

**A custom `KeyProvider`.** `encryption_key` returns the key that encrypts (plus its public
tags); `decryption_keys` returns those that may open a given message. `key_id(&key)` is the id
stored when `store_key_references` is on, and
`EnvelopeEncryptionKeyProvider::active_primary_key()` is the key that wraps new data keys.

**Modes.** `EncryptionContext::current_mode()` reports `Mode::{Normal, Null, Protected}`;
`with_encryption_context_sync` and `protecting_encrypted_data_sync` are the non-async scopes.

**Serialized text.** `EncryptedSerialized<T, S>` is a `text` column holding `T` as encrypted
JSON (Rails `serialize :state` with `encrypts :state`); the model field is
`Option<EncryptedSerialized<T, S>>` and the value is `.0`.

```rust
# use loco_orm::crypto::{Compressor, Key, Message, Res};
# use loco_orm::encryption_context::*;
# use loco_orm::key_provider::*;
# use loco_orm::encryption::EncryptedSerialized;
# use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
# use std::sync::OnceLock;
// A compressor that stores bytes as they are.
struct Identity;
impl Compressor for Identity {
    fn deflate(data: &[u8]) -> Vec<u8> { data.to_vec() }
    fn inflate(data: &[u8]) -> Res<Vec<u8>> { Ok(data.to_vec()) }
}

// A provider with one fixed key.
struct Fixed(Key);
impl KeyProvider for Fixed {
    fn encryption_key(&self) -> Res<Key> { Ok(self.0.clone()) }
    fn decryption_keys(&self, _message: &Message) -> Res<Vec<Key>> { Ok(vec![self.0.clone()]) }
}

static ENC: OnceLock<Encryptor> = OnceLock::new();
fn enc() -> &'static Encryptor {
    ENC.get_or_init(|| {
        Encryptor::with_providers(
            Fixed(Key::derive_from("primary", "salt")),
            DeterministicKeyProvider::new(&["det"], "salt").unwrap(),
            true,
            false,
        )
        .with_compressor::<Identity>(true)
    })
}
struct Name;
impl Scheme for Name {
    const DETERMINISTIC: bool = true;
    fn encryptor() -> &'static Encryptor { enc() }
}

// The current scheme's ciphertext, plus the plain text (unencrypted data is supported).
let forms = Encrypted::<Name>::stored_forms("Dune");
assert!(forms.contains(&"Dune".to_owned()));
assert!(forms.contains(&Encrypted::<Name>::ciphertext_for("Dune").unwrap()));

// An attribute's own provider, and the byte-column pair.
let own = Fixed(Key::derive_from("own", "salt"));
let stored = enc().encrypt_via("hi", false, Some(&own)).unwrap();
assert_eq!(enc().decrypt_via(&stored, false, Some(&own)).unwrap(), "hi");
let bytes = enc().encrypt_json_bytes(&[0, 255, 7], false, None).unwrap();
assert_eq!(enc().decrypt_json_bytes(&bytes, false, None, None).unwrap(), vec![0, 255, 7]);

// key ids and the envelope provider's wrapping key.
let envelope = EnvelopeEncryptionKeyProvider::new(&["a"], "salt");
assert_eq!(key_id(&envelope.active_primary_key().unwrap()).len(), 4);

// The mode in force, in sync code.
assert_eq!(EncryptionContext::new().current_mode(), Mode::Normal);
protecting_encrypted_data_sync(|| assert!(ensure_writable().is_err()));
let mode = with_encryption_context_sync(EncryptionContext::new().mode(Mode::Null), || {
    current().current_mode()
});
assert_eq!(mode, Mode::Null);

// Serialized text: the value is `.0`.
let state = EncryptedSerialized::<Vec<String>, Name>::new(vec!["a".to_owned()]);
assert_eq!(state.0, vec!["a".to_owned()]);
```

```rust
# use loco_orm::{Encryptor, Scheme};
# use loco_orm::crypto::Res;
# use loco_orm::TextCodec;
// Reverse the text: a toy `TextCodec`.
struct Reverse;
impl TextCodec for Reverse {
    fn encrypt(&self, clear: &str) -> Res<String> { Ok(clear.chars().rev().collect()) }
    fn decrypt(&self, stored: &str) -> Res<String> { Ok(stored.chars().rev().collect()) }
}
assert_eq!(Reverse.encrypt("abc").unwrap(), "cba");
assert_eq!(Reverse.decrypt("cba").unwrap(), "abc");
assert!(Reverse.is_encrypted("cba"));
```

## 7. Not covered

(deferred: encryption) Default / opted-in uniqueness "mixing" with unencrypted data, which
needs extended queries (RF); old-scheme uniqueness (RF previous schemes); fixture
`ignore_case`; Rails `TypeError` rows, impossible to write against typed
columns; MessagePack on a text column (the type system routes it to `EncryptedBinary`).
