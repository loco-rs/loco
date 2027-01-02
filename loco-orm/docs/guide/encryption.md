# Encryption: key providers, contexts, MessagePack, uniqueness, fixtures

Rails `ActiveRecord::Encryption`, typed. `Encrypted<S>` columns and the primitives are in
`loco_orm::encryption` / `loco_orm::crypto`; this page covers what surrounds them.

## 1. Key providers

A `KeyProvider` hands out the key that encrypts and the keys that may decrypt a message.

| Rails | Loco ORM |
|---|---|
| `KeyProvider` | `StaticKeyProvider::new(keys)` |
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
it deserialises from the config file), and `Encryptor::new` returns a `Result`. To build one from providers, use
`Encryptor::with_providers` (section 6):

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

`primary_key` may be a list, oldest first: the last key encrypts, and every key decrypts (Rails
`KeyProvider#encryption_key`). To rotate, append the new key, call `encrypt()` on every row (§225),
then remove the old key. `deterministic_key` cannot be rotated: more than one is an error.

```rust
use loco_orm::encryption::{EncryptionConfig, Encryptor};

let keys = |primary: serde_json::Value| {
    let config: EncryptionConfig = serde_json::from_value(serde_json::json!({
        "primary_key": primary, "deterministic_key": "same", "key_derivation_salt": "salt"
    })).unwrap();
    Encryptor::new(&config).unwrap()
};
let before = keys("old".into()).encrypt("text", false).unwrap();
let rotating = keys(serde_json::json!(["old", "new"]));
assert_eq!(rotating.decrypt(&before, false).unwrap(), "text");

let after = rotating.encrypt("text", false).unwrap();
assert_eq!(keys("new".into()).decrypt(&after, false).unwrap(), "text");
assert!(keys("old".into()).decrypt(&after, false).is_err());
```

`.store_key_references(true)` writes the key id (the first four hex digits of the key's SHA-1, as
Rails) in the message headers; decryption then tries only the keys with that id.

Per attribute, a scheme names its provider (`encrypts :x, key_provider: ..`):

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

**What the encryption does not protect.** A stored value cannot be read or changed without the key,
but it says nothing about where it belongs. As in Rails, the row and the column are not part of
what is authenticated, so a value copied to another row, or to another column with the same keys and
the same `deterministic` setting, still opens there. Someone who can write to the database but does
not have the key can use this:

- They can put one user's encrypted value in another user's row, and the app will show or act on it
  as that user's: a bank account number, or a second-factor secret they know for their own account.
- They can copy a hidden value into a column the app shows them, and read it through the app.
- They can put back an older value of the same column.

Encryption protects the data in a stolen database or backup. It does not protect against someone who
can write to the live database. When that matters, encrypt the owner's id together with the value
and compare it after reading, or give a column its own key with `key_provider`, which stops copies
between columns.

The headers beside the ciphertext, such as `c` (compressed), are not authenticated either, also as
in Rails. Adding or removing `c` makes reading a text column an error. In an `EncryptedBytes` column
removing it gives the compressed bytes instead of the original ones, so check the format of such
bytes if somebody else can write to the table. Loco keeps Rails' format in both cases, so that each
can read what the other wrote.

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

`#[validate(uniqueness)]` compares the *deterministic ciphertext*, so uniqueness holds on an
encrypted column. `const DOWNCASE: bool = true` folds case before encrypting, so `"Al"` and
`"al"` collide (and equality queries are case-insensitive). `SUPPORT_UNENCRYPTED:
Option<bool>` overrides the config per attribute (`Some(false)` rejects plaintext rows).

Every other rule of an `#[encrypts]` field (`presence`, `length`, `format`, `inclusion`, `custom` ..) reads its clear
text, as in Rails.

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

A deterministic attribute with previous schemes is checked the way Rails' `ExtendedDeterministicUniquenessValidator`
checks it: one query per key (the current ciphertext, each previous scheme's, then the clear text when unencrypted data
is supported), and one `taken` for each query that finds a row. A previous scheme that serializes to the current
ciphertext (Rails ignores `key:` for a deterministic attribute) reports the same row twice, as Rails' `errors.details`
does; on a `DOWNCASE` scheme the previous queries lowercase the ciphertext text, as Rails does under `without_encryption`,
and find nothing.

## 5. Fixtures

`Fixtures::encrypted::<S>(Book::name)` encrypts that column's YAML value on load (mappings
and sequences are stored as JSON text), so `Col.eq(Encrypted::<S>::new(..))` finds the row.

```rust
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
# #[model(table_name = "books")]
# pub struct Book { pub id: Id<Book>, pub name: Option<Encrypted<Name>> }
# async fn load(db: &Db) -> Result<()> {
let fx = Fixtures::new()
    .table::<Book>("rfr:\n  name: Ruby for Rails\n")?
    .encrypted::<Name>(Book::name);
fx.load().on(db).await?;
// The row holds ciphertext on disk; a deterministic column answers an equality filter.
let hit = Book::filter(Book::name.eq(Encrypted::<Name>::new("Ruby for Rails"))).all().on(db).await?;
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
assert!(Reverse.encrypted("cba"));
```

## 7. Not covered

Rails tests that pass a value of the wrong type (`TypeError`) cannot be written against typed columns, and
Rust strings carry no encoding, so nothing keeps or forces one (section 522).

## 225. Encrypted attributes: the model-level API

An `Option<Encrypted<S>>` field is an encrypted column (Rails `encrypts`). The model knows which:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
# fn keys() -> &'static Encryptor {
#     static KEYS: std::sync::OnceLock<Encryptor> = std::sync::OnceLock::new();
#     KEYS.get_or_init(|| {
#         let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
#             "primary_key": "p", "deterministic_key": "d", "key_derivation_salt": "s", "support_unencrypted_data": true,
#         })).unwrap();
#         Encryptor::new(&cfg).unwrap()
#     })
# }
# pub struct Det;
# impl Scheme for Det { const DETERMINISTIC: bool = true; fn encryptor() -> &'static Encryptor { keys() } }
# pub struct Rand;
# impl Scheme for Rand { const DETERMINISTIC: bool = false; fn encryptor() -> &'static Encryptor { keys() } }
# #[model(table_name = "qc_enc_people")]
# pub struct Person {
#     pub id: Id<Person>,
#     pub name: String,
#     pub email: Option<Encrypted<Det>>,
#     pub note: Option<Encrypted<Rand>>,
# }
# async fn run(db: &Db) -> Result<()> {
# let person: Person = any();
Person::encrypted_attributes();                 // ["email", "note"]
Person::deterministic_encrypted_attributes();   // ["email"]
person.ciphertext_for("email");                 // Some(stored text) for the current value
person.encrypted_attribute("email");            // whether the row holds it as ciphertext, not clear text
person.encrypt().on(db).await?;                     // Rails `encrypt`: rewrite the row's encrypted columns as ciphertext
person.decrypt().on(db).await?;                     // Rails `decrypt`: rewrite them as plaintext
# Ok(()) }
```

`encrypt` and `decrypt` write by key with no callbacks, validation or timestamps (Rails
`update_columns`), and can be repeated. `decrypt` leaves plaintext in the column, so reading the row
back needs `support_unencrypted_data: true`, as in Rails. `ciphertext_for` is the
ciphertext the row holds while the value is as it was read, and that of the value now once it changed.
A record not yet stored has it too: `Person::new().set(Person::email, ..).ciphertext_for(Person::email)` is what `create()` will write.
`EncryptedRecord` is in the prelude.

**Binary columns.** `Option<EncryptedBytes<S>>` on a `bytea`/`blob` column encrypts raw bytes (the
stored value is the JSON message as bytes, as in Rails). `Option<EncryptedJson<T, S>>` encrypts a
serialized value (`serialize :logo, coder: JSON` + `encrypts :logo`): `T` is written as JSON and the
JSON is encrypted. Both honour `previous` schemes and `support_unencrypted_data`; neither appears in
`encrypted_attributes()` or `encrypt`/`decrypt` (those read text columns). An `EncryptedBytes` column takes
`#[column(normalize = f)]`, and with a deterministic scheme `eq` finds a value by its current ciphertext.

**Defaults.** `#[column(default)]` is the database's default, so it is stored as plain text. Name it in the
scheme, `const COLUMN_DEFAULT: Option<&'static str> = Some("<untitled>");`, and a stored value equal to it is
read as it is, as Rails does with the default it finds in the schema; any other plain text needs
`support_unencrypted_data`. For Rails' app-side default (the default is encrypted on
insert) use `#[column(generate = untitled)]` with `fn untitled() -> Encrypted<Det>`.

**Changes.** Dirty tracking compares encrypted columns by plaintext: writing the value a column
already holds is no change (`saved_change_to_attribute` is false), though a fresh seal of it differs.

## 229. Encrypted attributes that ignore case

Rails' `encrypts :name, deterministic: true, ignore_case: true` keeps a downcased, queryable column
and an `original_name` column that keeps the case. Here that is two typed fields tied by
`IgnoreCase<Folded, Original>`: `Folded` is a deterministic scheme with `DOWNCASE = true`
(checked at compile time), `Original` a plain scheme.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::{Encrypted, EncryptionConfig, Encryptor, IgnoreCase, Scheme};
# fn keys() -> &'static Encryptor {
#     static KEYS: std::sync::OnceLock<Encryptor> = std::sync::OnceLock::new();
#     KEYS.get_or_init(|| {
#         let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
#             "primary_key": "p", "deterministic_key": "d", "key_derivation_salt": "salt", "support_unencrypted_data": true,
#         })).unwrap();
#         Encryptor::new(&cfg).unwrap()
#     })
# }
# pub struct NameFolded;
# impl Scheme for NameFolded { const DETERMINISTIC: bool = true; const DOWNCASE: bool = true; fn encryptor() -> &'static Encryptor { keys() } }
# pub struct NameOriginal;
# impl Scheme for NameOriginal { fn encryptor() -> &'static Encryptor { keys() } }
# #[model(table_name = "qc_ic_people")]
# pub struct Person {
#     pub id: Id<Person>,
#     pub name: Option<Encrypted<NameFolded>>,
#     pub original_name: Option<Encrypted<NameOriginal>>,
# }
# async fn run(db: &Db) -> Result<()> {
# let p: Person = any();
type Name = IgnoreCase<NameFolded, NameOriginal>;
let (name, original) = Name::pair("Alice Smith");
Person::new().set(Person::name, Some(name)).set(Person::original_name, Some(original)).create().on(db).await?;
Person::filter(Person::name.eq(Name::query("ALICE SMITH"))).all().on(db).await?; // finds it
Name::read(p.name.as_ref(), p.original_name.as_ref()); // Some("Alice Smith")
# Ok(()) }
```

`read` falls back to the folded value for a row that has no `original_name`. `Name::queries(..)`
gives the `in_list` candidates over previous schemes and unencrypted data.

## 230. Encryption row tests: messages, properties, serializer, unencrypted data

In the `crypto` wire format `Message` headers are add-only, `Properties` behave like a
typed map with reserved keys, and `JsonSerializer::load` refuses malformed JSON or a non-base64 payload with
`ErrorKind::Encoding` and a second level of nesting with `ErrorKind::Decryption`; reading an attribute reports each of
them as `ErrorKind::Decryption`. With `EncryptionConfig::support_unencrypted_data`
off, a plain stored value is refused; on, it is read as is and encrypted on the next write.

## 231. The `crypto` and `encryption` modules, name by name

**Encryption** (`loco_orm::crypto`, `loco_orm::encryption`). `Cipher` is AES-256-GCM, whose `iv_length()`
is its nonce size. A `Compressor` turns a payload into bytes with `deflate` and back with `inflate`;
`Zlib` is the default. `Digest` names the hash of a key derivation (PBKDF2, 2^16 rounds, as Rails), `Key::derive_from(password, salt)`
derives a `Key` with SHA-256, and a `KeyGenerator` makes keys: `random_key(len)` bytes, `random_hex_key(len)` as hex,
`derive_key_from(password, len)` from a password. A `ContentEncryptor` encrypts with `encrypt_message`
and reads with `decrypt_message`; `NullEncryptor` passes data through, `EncryptingOnly` encrypts and
returns data to decrypt as it is, and `ReadOnlyNull` returns data as it is and refuses to encrypt. A
`TextEncryptor` is what `encrypts` calls, with `encrypted(stored)`. A `Message` takes headers with
`add_header` and `add_headers`; `Header` is one header value, and `Properties` reads them back (`iv`,
`auth_tag`, `encrypted_data_key`, `encrypted_data_key_id`, `compressed`, any other with `get(name)`) and merges with `add_all`.
`EncryptionError` is the error and `Res<T>` the result of the module. In `loco_orm::encryption`, an
`Encryptor` is a built key set, a `Scheme` says which keys a column uses (`Scheme::encryptor` builds
its `Encryptor`), `OneOrMany` is one key or several, `Previous` is a scheme data may still be stored
under, `Encrypted::encrypted` and `Encrypted::decrypt_text` read a stored value, and
`Encryptor::supports_unencrypted` says whether plain stored values are accepted. `EncryptedColumn`
describes how a column is encrypted (deterministic, downcased).

**Connections and queries.** `ConnectOptions::schema_search_path(&["a", "b"])` sets `search_path` on
every new connection, `Db::prepared_statements_enabled()` reads whether the pool prepares statements,
`Connection::advisory_lock(key)` and `release_advisory_lock(key)` take and release a session advisory
lock (PostgreSQL). `avg_interval(expr)` averages an interval column. `Query::with_owner(Inverse::rel,
&owner)` hands the rows the record they were read through, so the inverse needs no statement.
`IntoBind` is what `raw::query(..).bind(..)` accepts: any `SqlType`, and `&str` as text.
`Fixtures::with_template(hook)` expands `<%= expr %>` tags in a fixture file before it is read.

**Migrations.** `t.oid(name)` (`TableBuilder::oid`, `ColumnBuilder::oid`) is a PostgreSQL `oid` column.
Schemas: `schema.create_schema_if_not_exists(name)`, `create_schema_force(name)` (drop then create),
`create_schema_with(name, force, if_not_exists)`, `drop_schema_if_exists(name)` and
`set_schema_search_path(&[..])`, which holds until the end of the migration. The migrator keeps
`schema_migrations` in the first schema of the connection's path. PostgreSQL's default path starts with a
schema named as the user, so a migration that makes that schema hides the ledger from the next run: name the
path in the URL (`?options=-c%20search_path%3Dpublic`). `SchemaReader::schema_names()` lists schemas,
`pk_and_sequence_for(table)` returns a `PkSequence` (the key column and its sequence, `None` for a UUID key), and
`set_pk_sequence(table, value)` sets that sequence so the next key is `value + 1`.

## 311. Encryption rows, protected mode and custom codecs

Protected mode refuses to save a
record that changes an encrypted column (`update_all`, which runs no validation, is not stopped, as in Rails):

```rust
# use loco_orm::prelude::*;
# use loco_orm::guide::bookstore::worlds::any;
# use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
# fn keys() -> &'static Encryptor {
#     static KEYS: std::sync::OnceLock<Encryptor> = std::sync::OnceLock::new();
#     KEYS.get_or_init(|| {
#         let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
#             "primary_key": "p", "deterministic_key": "d", "key_derivation_salt": "s", "support_unencrypted_data": true,
#         })).unwrap();
#         Encryptor::new(&cfg).unwrap()
#     })
# }
# pub struct Det;
# impl Scheme for Det { const DETERMINISTIC: bool = true; fn encryptor() -> &'static Encryptor { keys() } }
# use loco_orm::encryption_context::protecting_encrypted_data;
# #[model(table_name = "posts")]
# pub struct Post { pub id: Id<Post>, pub secret: Option<Encrypted<Det>> }
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; run(&db).await }
# async fn run(db: &Db) -> Result<()> {
# loco_orm::guide::bookstore::worlds::create_table::<Post>(db).await?;
let post = Post::new().set(Post::secret, Some(Encrypted::new("a"))).create().on(db).await?;
let refused = protecting_encrypted_data(async {
    post.change().set(Post::secret, Some(Encrypted::new("x"))).update().on(db).await
}).await;
assert!(matches!(refused, Err(Error::Validation(_)))); // "can't be modified because it is encrypted"
# Ok(()) }
```

## 312. Encrypted attributes by name, listeners and dump/load

```rust
# use loco_orm::prelude::*;
# use loco_orm::guide::bookstore::worlds::any;
# use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
# fn keys() -> &'static Encryptor {
#     static KEYS: std::sync::OnceLock<Encryptor> = std::sync::OnceLock::new();
#     KEYS.get_or_init(|| {
#         let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
#             "primary_key": "p", "deterministic_key": "d", "key_derivation_salt": "s", "support_unencrypted_data": true,
#         })).unwrap();
#         Encryptor::new(&cfg).unwrap()
#     })
# }
# pub struct Det;
# impl Scheme for Det { const DETERMINISTIC: bool = true; fn encryptor() -> &'static Encryptor { keys() } }
# #[model(table_name = "books")]
# pub struct Book { pub id: Id<Book>, pub name: Option<Encrypted<Det>> }
# #[derive(serde::Serialize, serde::Deserialize)]
# pub struct Record { pub id: i64, pub name: Encrypted<Det> }
# fn main() {}
# async fn run(record: Record) -> std::result::Result<(), Box<dyn std::error::Error>> {
# let db: Db = any();
// look an encrypted column up by name; deterministic encryption is applied to the comparison
let col = Book::column_named("name").expect("column");
let rows = Book::query().filter(col.eq_text("Dune")).all().on(&db).await?;

// be told when a model's encrypted attributes are first declared
loco_orm::encryption::on_encrypted_attribute_declared(|table, column| println!("{table}.{column}"));

// a record round-trips through serde with encrypted attributes still encrypted
let dump = serde_json::to_string(&record)?;
let loaded: Record = serde_json::from_str(&dump)?;
# Ok(()) }
```

## 313. Looking up legacy plaintext on a downcasing scheme

`Encrypted::<S>::candidates(plain)` lists every stored form a lookup should match. On a `DOWNCASE` scheme the
clean-text (not yet encrypted) candidate is downcased as well, exactly like Rails' clean-text "previous type":
a legacy row stored as `dune` is found by `"DUNE"`, a legacy row stored as `Arrakis` is not.

```rust
# use loco_orm::prelude::*;
# use loco_orm::guide::bookstore::worlds::any;
# use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
# fn keys() -> &'static Encryptor {
#     static KEYS: std::sync::OnceLock<Encryptor> = std::sync::OnceLock::new();
#     KEYS.get_or_init(|| {
#         let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
#             "primary_key": "p", "deterministic_key": "d", "key_derivation_salt": "s", "support_unencrypted_data": true,
#         })).unwrap();
#         Encryptor::new(&cfg).unwrap()
#     })
# }
# pub struct Det;
# impl Scheme for Det { const DETERMINISTIC: bool = true; fn encryptor() -> &'static Encryptor { keys() } }
# pub struct EmailFolded;
# impl Scheme for EmailFolded { const DETERMINISTIC: bool = true; const DOWNCASE: bool = true; fn encryptor() -> &'static Encryptor { keys() } }
# #[model(table_name = "members")]
# pub struct Member { pub id: Id<Member>, pub email: Option<Encrypted<EmailFolded>> }
# fn main() {}
# async fn run() -> Result<()> {
# let db: Db = any();
let rows = Member::filter(Member::email.in_list(Encrypted::<EmailFolded>::candidates("DUNE"))).all().on(&db).await?;
# Ok(()) }
```

With `extend_queries: true` in the `EncryptionConfig` (or `Encryptor::extend_queries(true)`) a plain `eq` and
`in_list` on a deterministic column look for those forms by themselves, as Rails' `config.active_record.encryption.extend_queries`
does: `Member::email.eq("DUNE")` is `email IN (..)`. `find_or_create_by` and `first_or_create` still take the value from the
condition. `ne` and `not_in_list` compare with the current ciphertext only, as `where.not` does. It is off by default.

## 314. The encryption plumbing: byte codecs, scopes in sync code, key providers

Most code meets encryption through `Encrypted<S>` and never touches the pieces below. They are public
because an application with its own storage format, a KMS-backed key or a blocking caller needs them.

**Stored forms.** `Encrypted::<S>::stored_forms(plain)` is the list of texts a lookup of `plain` could
match in the table: the ciphertext of each key and, when the scheme supports unencrypted data, the clean text.
`candidates` ([section 313](#313-looking-up-legacy-plaintext-on-a-downcasing-scheme)) is the same list for a typed filter.

**Text and serialized columns.** `TextCodec` is the trait a scheme names to store text some other way than
Rails' JSON message (`Scheme::codec`, and `Scheme::previous_codecs` for the formats a table still holds).
`EncryptedSerialized<T, S>` is the column type of a `serialize`d value: `T` is written as JSON and the JSON is
encrypted. `declare_encrypted_attributes::<M>()` announces the encrypted columns of `M` to the listeners of
[section 312](#312-encrypted-attributes-by-name-listeners-and-dumpload); every query on `M` calls it.

**Byte and JSON-byte columns.** `Encryptor::encrypt_bytes` / `decrypt_bytes` write a MessagePack message
(a `bytea` or blob column); `encrypt_json_bytes` / `decrypt_json_bytes` write Rails' JSON message as bytes.
`encrypt_via` / `decrypt_via` take the attribute's own key provider, and `decrypt_scheme` adds the attribute's
own `support_unencrypted_data`.

**Building an encryptor.** `Encryptor::with_providers(primary, deterministic, support_unencrypted, compress)`
takes key providers instead of configured secrets, and `with_compressor::<C>(compress)` swaps the zlib
compressor (Rails `compressor:`).

**Scopes without `async`.** `with_encryption_context_sync`, `without_encryption_sync` and
`protecting_encrypted_data_sync` are the blocking twins of the scope functions of [section 2](#2-contexts). Inside a scope
`EncryptionContext::current_mode()` answers the `Mode`: `Normal` encrypts and decrypts, `Null` passes values
through both ways, `Protected` encrypts on write, returns stored text unread and refuses writes to encrypted
attributes. `ensure_writable()` is the check a write makes; it returns an error in `Protected` mode.

**Key providers.** A `KeyProvider` answers two questions: `encryption_key()` for a write and
`decryption_keys(message)` for the keys a stored message may have been written with.
`EnvelopeEncryptionKeyProvider::active_primary_key()` is the key an envelope provider wraps
new data keys with. `key_id(&key)` is the stable id a message header carries for a key.
`ContentCodec` is what a provider's key is used with (build a message, open one, tell whether a text is
one), and `encrypt_with(codec, provider, clear, deterministic)` / `decrypt_with(codec, provider, stored)` are
the two functions that join a codec to a provider.

```rust
# use loco_orm::key_provider::KeyProvider;
# fn main() {}
# fn run<P: KeyProvider + 'static, D: KeyProvider + 'static>(primary: P, deterministic: D) -> Result<(), Box<dyn std::error::Error>> {
use loco_orm::encryption::Encryptor;
use loco_orm::encryption_context::{self, ensure_writable, protecting_encrypted_data_sync, Mode};

let enc = Encryptor::with_providers(primary, deterministic, false, true);
let stored = enc.encrypt_bytes(b"pdf bytes", false, None)?;
assert_eq!(enc.decrypt_bytes(&stored, false, None)?, b"pdf bytes");

protecting_encrypted_data_sync(|| {
    assert_eq!(encryption_context::current().current_mode(), Mode::Protected);
    assert!(ensure_writable().is_err());
});
# Ok(()) }
```

## 454. STI, encrypted columns, counters and callbacks together

What it uses, all from this guide: `#[model(table_name = "people", sti(column = kind, kinds = [..]))]` with `#[sti_enum]` and `AnyPerson::all`; `Encrypted<Scheme>` with `DETERMINISTIC = true`, so `where(ssn: ..)` is a lookup and `#[validate(uniqueness)]` works on the plaintext; `counter_cache` on `belongs_to` and `morph_to(.., counter_cache = notes_count)`, with `counters(..).add` and `.reset`; `has_many(.., as = ..)`; a `through` with `scope_on` (on the join) and `scope` (on the target); `#[lock_version]` and the `stale` outcome; `Callbacks` with every hook in Rails' order, a halt from `before_save`; `find_in_batches` and `find_each`.

Three things to know when the column text must equal Rails':

- `#[db_enum(text)]` stores the `snake_case` variant name. An STI column that holds `Patient` needs `#[stored("Patient")]` on the variant.
- `after_validation` runs whether or not the rules passed, as in Rails; the validation error is still what the write returns.
- Table names and `through` source names use a port of Active Support's inflector: `Diagnosis` reads `diagnoses`, `courses` reads `course`, `person` is `people`, `equipment` and `series` stay as they are. The rules are Rails' own, in Rails' order, tested against its `inflector_test_cases`; a name Rails would inflect differently is a bug.

The keys are derived as Rails derives them, so with the same `active_record_encryption` settings and digest
(`hash_digest_class`) a deterministic value has the same stored text in both, and each reads what the other wrote.

## 522. Lossy plaintext, SQLite pragma values

`Encrypted::<S>::from_utf8_lossy(bytes)` builds an encrypted value from bytes that may not be UTF-8:
invalid sequences become `U+FFFD` before the value is encrypted, which is Rails'
`forced_encoding_for_deterministic_encryption` (`"Hello \x93\xfa".b` reads back as `"Hello ��"`).
Rust strings carry no encoding tag, so keeping or forcing a tag has no counterpart.

```rust
# use loco_orm::prelude::*;
# use loco_orm::guide::bookstore::worlds::any;
# use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
# fn keys() -> &'static Encryptor {
#     static KEYS: std::sync::OnceLock<Encryptor> = std::sync::OnceLock::new();
#     KEYS.get_or_init(|| {
#         let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
#             "primary_key": "p", "deterministic_key": "d", "key_derivation_salt": "s", "support_unencrypted_data": true,
#         })).unwrap();
#         Encryptor::new(&cfg).unwrap()
#     })
# }
# pub struct Det;
# impl Scheme for Det { const DETERMINISTIC: bool = true; fn encryptor() -> &'static Encryptor { keys() } }
# #[model(table_name = "books")]
# pub struct Book { pub id: Id<Book>, pub name: Option<Encrypted<Det>> }
# fn main() {}
# async fn run() -> Result<()> {
# let db: Db = any();
let book = Book::new()
    .set(Book::name, Some(Encrypted::<Det>::from_utf8_lossy(b"Hello \x93\xfa")))
    .create().on(&db)
    .await?;
# Ok(()) }
```

`ConnectOptions::pragma` checks the values Rails' `SQLite3::Pragmas` setters refuse: `journal_mode` must be
one of `delete`, `truncate`, `persist`, `memory`, `wal`, `off` (else `unrecognized journal_mode false`),
`synchronous` one of `off`, `normal`, `full`, `extra`, `0`..`3`, and `journal_size_limit`, `mmap_size`
and `cache_size` an integer. Anything else is `Error::Configuration` when the pool opens.

Every `#[db_enum]` also names its variants by label (Rails' enum keys): `EnumLabels::LABELS`, `State::Archived.label()` is
`"archived"`, `State::from_label("archived")`. A text or native enum's label is its stored text; an integer or float enum's is the
`snake_case` variant name. `validate::enum_label::<Review>(Some("bogus"))` is `validate: true`: `Err(ErrorKind::Inclusion)` for text that
names no variant, where Rails' plain assignment raises `ArgumentError` (`from_label` returning `None`).

`expr::avg_distinct_decimal(col)` is `distinct.average(:col)` of an integer or decimal column as a `Decimal` (`avg_decimal` without
`distinct`). A SQLite `REAL` read as a `Decimal` keeps 16 significant digits, truncated, like Ruby's `Float#to_d`.

`ExplainOptions` is Rails' `relation.explain(:analyze, :buffers)` / `explain("FORMAT JSON")`: `ExplainOptions::new().analyze().buffers()`, `.json()` or `.word("COSTS OFF")`. A word PostgreSQL does not know as an `EXPLAIN` option is
`Error::Configuration`.
`Post::query().explain_with(&options).on(db)` sends `EXPLAIN (ANALYZE, BUFFERS) <sql>` on PostgreSQL and ignores the options on SQLite (Rails' SQLite adapter does too: `EXPLAIN for:`). For a read that
sends several statements (`includes(..)`, `count`, `first`), collect them on a registry and `explain_collected_with(&registry, &options).on(db)` writes one `EXPLAIN` entry per statement.

A `#[column(generated)]` field keeps the value the record was loaded with when it is updated (Rails shows the new generated value only after `reload`), and after an insert a nullable one reads NULL on SQLite
(Rails' SQLite adapter does not read it back); PostgreSQL returns it. `Model::find` reads the current value.

On SQLite a `Time` column is stored as Rails writes it, `2000-01-01 12:34:56.789000` (no fraction when the microseconds are zero), so a database both ORMs share reads the same; a bare `12:34:56` written earlier still reads.

`Model::new_from(&record).title("Copy")` changes a required column of the copy (a later setter replaces the copied value). A model with a `#[lock_version]` column starts a new record at version 0, as Rails'
`column_defaults` does. `becomes_as_changes` also works from a base row whose discriminator is NULL (`kind_change` reads `(None, Some(kind))`).

An aggregate over a limited relation follows Rails: `limit(n)` for n above zero still aggregates every row, but `limit(0)` or any `offset` leaves no row, so `sum` is zero and `maximum`, `minimum` and `average` are `None`. `count` is different: it counts the limited relation (a subquery). Keyset pages are an ordinary `filter(id.gt(last)).order(id).limit(n)`; `in_batches(of)` takes `.start`, `.finish` and `.order(BatchOrder::Desc)`, and a limit on the query bounds the total.

## 584. `frozen_encryption` as a context property

`EncryptionContext::new().frozen_encryption(true)` (Rails `with_encryption_context frozen_encryption: true`) makes a write that changes an encrypted attribute invalid ("can't be modified because it is encrypted"); other attributes save as usual. `protecting_encrypted_data` is this plus the encrypting-only mode, so it is frozen too unless a nested scope says `frozen_encryption(false)`.

```rust
# use loco_orm::prelude::*;
# use loco_orm::guide::bookstore::worlds::any;
# use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
# fn keys() -> &'static Encryptor {
#     static KEYS: std::sync::OnceLock<Encryptor> = std::sync::OnceLock::new();
#     KEYS.get_or_init(|| {
#         let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
#             "primary_key": "p", "deterministic_key": "d", "key_derivation_salt": "s", "support_unencrypted_data": true,
#         })).unwrap();
#         Encryptor::new(&cfg).unwrap()
#     })
# }
# pub struct Det;
# impl Scheme for Det { const DETERMINISTIC: bool = true; fn encryptor() -> &'static Encryptor { keys() } }
# #[model(table_name = "books")]
# pub struct Book { pub id: Id<Book>, pub name: Option<Encrypted<Det>> }
# use loco_orm::encryption_context::{with_encryption_context, EncryptionContext};
# fn main() {}
# async fn run(book: Book) -> Result<()> {
# let db: Db = any();
let r = with_encryption_context(EncryptionContext::new().frozen_encryption(true),
    book.change().set(Book::name, Some(Encrypted::new("New"))).update().on(&db)).await; // Err(Validation)
# Ok(()) }
```

## 592. Reference: the remaining public names

Public names the topics of this page use that no earlier section names. Each is part of the Rails-shaped surface; the rustdoc has the signature.

**Crypto items**

| Name | What it is |
|---|---|
| `decrypting` | Rails `Encryptor#decrypt` rescues `Errors::Encoding` and raises `Errors::Decryption`. |
| `derive_from_with` | `Key::derive_from` with the configured digest (Rails `Key.derive_from` goes through `ActiveRecord::Encryption.key_generator`, which uses `config.hash_digest_class`). |

**Encryption items**

| Name | What it is |
|---|---|
| `EncryptedDocument` | A `json` column holding an encrypted document (Rails `encrypts :metadata` on a json column): `T` is written as JSON, the JSON text is encrypted, and the encrypted message (itself a JSON object) is stored as the column's value, so PostgreSQL accepts it for a `json` column where `Encrypted` (a text bind) would be refused. |
| `auto_filtered_parameters` | The parameter names an application should filter from its logs for the encrypted columns of `M` (Rails `ActiveRecord::Encryption::AutoFilteredParameters`): `model.column` in the dot notation, the model's underscored name. |
| `compressor_id` | The compressor of this key set (Rails `encryptor.compressor`), as its type: crate::crypto::Zlib unless Encryptor::with_compressor set another. |
| `try_with_compressor` | `Encryptor::with_compressor` that reports the refused combination: a custom compressor with `compress` off is `Errors::Configuration` ("compressor: can't be used with compress: false", Rails `encryption/scheme.rb`). |
| `unique_forms` | The forms of `plaintext` one per key, the order Rails' uniqueness validator queries them in: the current ciphertext, each previous deterministic scheme's, then the clear text when supported. |

**Key providers**

| Name | What it is |
|---|---|
| `with_digest` | new with the derivation digest (`config.hash_digest_class`). |

**Passwords**

| Name | What it is |
|---|---|
| `PasswordInput` | What an assignment of the virtual `password`, `password_confirmation` and `password_challenge` attributes of Rails' `has_secure_password` carries (`None`: not assigned). |
| `validate_password` | Rails' `has_secure_password` validations, as `(attribute, message)` pairs in Rails' order. |
