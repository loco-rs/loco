//! Key providers, encryption contexts and `MessagePack` binary columns (D1300–D1302).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::crypto::{
    ErrorKind, Header, Key, Message, ENCRYPTED_DATA_KEY, ENCRYPTED_DATA_KEY_ID,
};
use loco_orm::encryption_context::{
    ensure_writable, protecting_encrypted_data, with_encryption_context, without_encryption,
    EncryptionContext, Mode,
};
use loco_orm::key_provider::{
    decrypt_with, encrypt_with, key_id, DerivedSecretKeyProvider, DeterministicKeyProvider,
    EnvelopeEncryptionKeyProvider, KeyProvider, StaticKeyProvider,
};
use loco_orm::msgpack::{BinaryScheme, EncryptedBinary, MessagePackSerializer};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
use std::sync::OnceLock;

fn config(plain_ok: bool) -> EncryptionConfig {
    serde_json::from_value(serde_json::json!({
        "primary_key": "primary-secret",
        "deterministic_key": "det-secret",
        "key_derivation_salt": "salt",
        "support_unencrypted_data": plain_ok,
    }))
    .unwrap()
}

static KEYS: OnceLock<Encryptor> = OnceLock::new();
fn keys() -> &'static Encryptor {
    KEYS.get_or_init(|| Encryptor::new(&config(false)).unwrap())
}

static OTHER: OnceLock<StaticKeyProvider> = OnceLock::new();
fn other() -> &'static StaticKeyProvider {
    OTHER.get_or_init(|| StaticKeyProvider::new(vec![Key::derive_from("class-key", "salt")]))
}

pub struct Plain;
impl Scheme for Plain {
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}
/// `encrypts :note, key_provider: ...` (per-class provider).
pub struct OwnProvider;
impl Scheme for OwnProvider {
    fn encryptor() -> &'static Encryptor {
        keys()
    }
    fn key_provider() -> Option<&'static dyn KeyProvider> {
        Some(other())
    }
}
pub struct Blob;
impl BinaryScheme for Blob {
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}

#[model(table_name = "prov_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub body: Option<Encrypted<Plain>>,
    pub own: Option<Encrypted<OwnProvider>>,
    pub logo: Option<EncryptedBinary<Blob>>,
}

pub struct DetScheme;
impl Scheme for DetScheme {
    const DETERMINISTIC: bool = true;
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}

#[model(table_name = "prov_dets")]
pub struct Det {
    pub id: Id<Det>,
    pub name: Option<Encrypted<DetScheme>>,
}

#[model(table_name = "prov_notes")]
pub struct NoteOnDisk {
    pub id: Id<NoteOnDisk>,
    pub body: Option<String>,
    pub own: Option<String>,
    pub logo: Option<Vec<u8>>,
}

async fn db() -> Db {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute(
        "CREATE TABLE prov_notes (id INTEGER PRIMARY KEY, body TEXT, own TEXT, logo BLOB)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    raw::execute("CREATE TABLE prov_dets (id INTEGER PRIMARY KEY, name TEXT)")
        .run()
        .on(&db)
        .await
        .unwrap();
    db
}

fn key(secret: &str) -> Key {
    Key::derive_from(secret, "salt")
}

fn msg() -> Message {
    Message::new(Some(b"payload".to_vec()))
}

// ---- KeyProvider -----------------------------------------------------------------------------

#[test]
fn single_key_encrypts_and_decrypts() {
    let p = StaticKeyProvider::new(vec![key("a")]);
    assert_eq!(p.encryption_key().unwrap().secret, key("a").secret);
    assert_eq!(p.decryption_keys(&msg()).unwrap().len(), 1);
}

#[test]
fn last_key_encrypts_all_keys_decrypt() {
    let p = StaticKeyProvider::new(vec![key("a"), key("b")]);
    assert_eq!(p.encryption_key().unwrap().secret, key("b").secret);
    assert_eq!(p.decryption_keys(&msg()).unwrap().len(), 2);
}

#[test]
fn key_references_are_stored_only_when_asked_and_select_the_decryption_key() {
    let plain = StaticKeyProvider::new(vec![key("a")]);
    assert!(plain.encryption_key().unwrap().public_tags.is_empty());

    let p = StaticKeyProvider::new(vec![key("a"), key("b")]).store_key_references(true);
    let k = p.encryption_key().unwrap();
    assert_eq!(
        k.public_tags.encrypted_data_key_id(),
        Some(key_id(&key("b")).as_str())
    );
    let mut m = msg();
    m.add_headers(&k.public_tags).unwrap();
    let found = p.decryption_keys(&m).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].secret, key("b").secret);

    // An id nobody knows selects nothing.
    let mut m = msg();
    m.add_header(ENCRYPTED_DATA_KEY_ID, "ffff").unwrap();
    assert!(p.decryption_keys(&m).unwrap().is_empty());
}

#[test]
fn provider_round_trips_and_a_foreign_key_cannot_decrypt() {
    let enc = keys();
    let c = enc.content();
    let a = StaticKeyProvider::new(vec![key("a")]);
    let b = StaticKeyProvider::new(vec![key("b")]);
    let stored = encrypt_with(c, &a, b"secret", false).unwrap();
    assert_eq!(decrypt_with(c, &a, &stored).unwrap(), b"secret");
    assert_eq!(
        decrypt_with(c, &b, &stored).unwrap_err().kind(),
        ErrorKind::Decryption
    );
}

// ---- Derived / deterministic -------------------------------------------------------------------

#[test]
fn derived_provider_derives_every_password_and_uses_the_last() {
    let p = DerivedSecretKeyProvider::new(&["one", "two"], "salt");
    assert_eq!(p.encryption_key().unwrap().secret, key("two").secret);
    let ks = p.decryption_keys(&msg()).unwrap();
    assert_eq!(ks.len(), 2);
    assert_eq!(ks[0].secret, key("one").secret);
    // Derived from the password, so a second instance agrees.
    let q = DerivedSecretKeyProvider::new(&["one", "two"], "salt");
    assert_eq!(
        q.encryption_key().unwrap().secret,
        p.encryption_key().unwrap().secret
    );
}

#[test]
fn derived_provider_can_store_key_references() {
    let p = DerivedSecretKeyProvider::new(&["one"], "salt").store_key_references(true);
    assert!(p
        .encryption_key()
        .unwrap()
        .public_tags
        .encrypted_data_key_id()
        .is_some());
}

#[test]
fn deterministic_provider_takes_exactly_one_key() {
    let p = DeterministicKeyProvider::new(&["only"], "salt").unwrap();
    assert_eq!(p.encryption_key().unwrap().secret, key("only").secret);
    let err = DeterministicKeyProvider::new(&["a", "b"], "salt")
        .err()
        .unwrap();
    assert_eq!(err.kind(), ErrorKind::Configuration);
}

// ---- Envelope -----------------------------------------------------------------------------------

#[test]
fn envelope_encrypts_each_message_with_a_fresh_wrapped_key() {
    let enc = keys();
    let c = enc.content();
    let p = EnvelopeEncryptionKeyProvider::new(&["primary"], "salt");
    let k1 = p.encryption_key().unwrap();
    let k2 = p.encryption_key().unwrap();
    assert_ne!(k1.secret, k2.secret);
    assert!(matches!(
        k1.public_tags.get(ENCRYPTED_DATA_KEY),
        Some(Header::Message(_))
    ));

    let stored = encrypt_with(c, &p, b"hello", false).unwrap();
    assert_eq!(decrypt_with(c, &p, &stored).unwrap(), b"hello");
    // The wrapped data key travels in the message, so the stored form differs every time.
    assert_ne!(stored, encrypt_with(c, &p, b"hello", false).unwrap());
}

#[test]
fn envelope_fails_with_the_wrong_primary_key_or_a_missing_wrapped_key() {
    let enc = keys();
    let c = enc.content();
    let p = EnvelopeEncryptionKeyProvider::new(&["primary"], "salt");
    let stored = encrypt_with(c, &p, b"hello", false).unwrap();
    let wrong = EnvelopeEncryptionKeyProvider::new(&["intruder"], "salt");
    assert!(decrypt_with(c, &wrong, &stored).is_err());
    // A message with no wrapped key offers no keys.
    assert!(p.decryption_keys(&msg()).unwrap().is_empty());
}

#[test]
fn envelope_can_store_key_references_and_exposes_the_active_primary_key() {
    let p = EnvelopeEncryptionKeyProvider::new(&["old", "new"], "salt").store_key_references(true);
    assert_eq!(p.active_primary_key().unwrap().secret, key("new").secret);
    let k = p.encryption_key().unwrap();
    assert!(k.public_tags.encrypted_data_key_id().is_some());
    assert!(k.public_tags.contains(ENCRYPTED_DATA_KEY));
}

// ---- Contexts -----------------------------------------------------------------------------------

#[tokio::test]
async fn without_encryption_stores_and_reads_plaintext() {
    let db = db().await;
    without_encryption(async {
        Note::new()
            .set(Note::body, Some(Encrypted::new("clear")))
            .create()
            .on(&db)
            .await
            .unwrap();
    })
    .await;
    let disk: NoteOnDisk = NoteOnDisk::all().on(&db).await.unwrap().remove(0);
    assert_eq!(disk.body.as_deref(), Some("clear"));
}

#[tokio::test]
async fn protected_mode_returns_ciphertext_and_refuses_writes() {
    let db = db().await;
    Note::new()
        .set(Note::body, Some(Encrypted::new("clear")))
        .create()
        .on(&db)
        .await
        .unwrap();
    let seen =
        protecting_encrypted_data(async { Note::all().on(&db).await.unwrap().remove(0) }).await;
    assert_ne!(seen.body.unwrap().0, "clear");
    protecting_encrypted_data(async {
        assert_eq!(
            ensure_writable().unwrap_err().kind(),
            ErrorKind::Configuration
        );
    })
    .await;
    assert!(ensure_writable().is_ok());
}

#[tokio::test]
async fn contexts_nest_and_the_inner_scope_wins() {
    with_encryption_context(EncryptionContext::new().mode(Mode::Null), async {
        assert_eq!(
            loco_orm::encryption_context::current().current_mode(),
            Mode::Null
        );
        with_encryption_context(EncryptionContext::new().mode(Mode::Protected), async {
            assert_eq!(
                loco_orm::encryption_context::current().current_mode(),
                Mode::Protected
            );
        })
        .await;
        assert_eq!(
            loco_orm::encryption_context::current().current_mode(),
            Mode::Null
        );
    })
    .await;
    assert_eq!(
        loco_orm::encryption_context::current().current_mode(),
        Mode::Normal
    );
}

#[tokio::test]
async fn without_encryption_passes_binary_data_through() {
    let db = db().await;
    without_encryption(async {
        Note::new()
            .set(
                Note::logo,
                Some(EncryptedBinary::new(vec![0xff, 0x00, 0xfe])),
            )
            .create()
            .on(&db)
            .await
            .unwrap();
    })
    .await;
    let disk = NoteOnDisk::all().on(&db).await.unwrap().remove(0);
    assert_eq!(disk.logo.unwrap(), vec![0xff, 0x00, 0xfe]);
    let seen = without_encryption(async { Note::all().on(&db).await.unwrap().remove(0) }).await;
    assert_eq!(seen.logo.unwrap().0, vec![0xff, 0x00, 0xfe]);
}

#[tokio::test]
async fn protected_mode_still_queries_deterministic_columns() {
    let db = db().await;
    Det::new()
        .set(Det::name, Some(Encrypted::new("ann")))
        .create()
        .on(&db)
        .await
        .unwrap();
    let found = Box::pin(protecting_encrypted_data(async {
        Det::filter(Det::name.eq(Encrypted::<DetScheme>::new("ann")))
            .all()
            .on(&db)
            .await
            .unwrap()
    }))
    .await;
    assert_eq!(found.len(), 1);
}

#[test]
fn a_panic_inside_a_context_restores_the_previous_one() {
    use loco_orm::encryption_context::{current, without_encryption_sync};
    let r = std::panic::catch_unwind(|| without_encryption_sync(|| panic!("boom")));
    assert!(r.is_err());
    assert_eq!(current().current_mode(), Mode::Normal);
}

#[tokio::test]
async fn swapping_key_providers_via_a_context() {
    let db = db().await;
    let swap = || EncryptionContext::new().key_provider(StaticKeyProvider::new(vec![key("ctx")]));
    with_encryption_context(swap(), async {
        Note::new()
            .set(Note::body, Some(Encrypted::new("clear")))
            .create()
            .on(&db)
            .await
            .unwrap();
    })
    .await;
    // Outside the scope the default provider cannot read it; inside, it can.
    assert!(Note::all().on(&db).await.is_err());
    let seen = with_encryption_context(swap(), async {
        Note::all().on(&db).await.unwrap().remove(0)
    })
    .await;
    assert_eq!(seen.body.unwrap().0, "clear");
}

#[tokio::test]
async fn a_scheme_with_its_own_key_provider_ignores_the_default_keys() {
    let db = db().await;
    Note::new()
        .set(Note::own, Some(Encrypted::new("mine")))
        .create()
        .on(&db)
        .await
        .unwrap();
    let n = Note::all().on(&db).await.unwrap().remove(0);
    assert_eq!(n.own.unwrap().0.as_str(), "mine");
    let disk = NoteOnDisk::all().on(&db).await.unwrap().remove(0);
    let stored = disk.own.unwrap();
    let c = keys().content();
    assert_eq!(decrypt_with(c, other(), &stored).unwrap(), b"mine");
    let default = StaticKeyProvider::new(vec![key("primary-secret")]);
    assert!(decrypt_with(c, &default, &stored).is_err());
}

// ---- MessagePack ----------------------------------------------------------------------------------

#[test]
fn msgpack_round_trips_every_header_type() {
    let mut m = Message::new(Some(vec![0, 1, 2, 255]));
    m.add_header("s", "text").unwrap();
    m.add_header("b", true).unwrap();
    m.add_header("n", -7_i64).unwrap();
    m.add_header("raw", Header::Bytes(vec![9, 8, 7])).unwrap();
    let mut inner = Message::new(Some(b"in".to_vec()));
    inner.add_header("x", 1_i64).unwrap();
    m.add_header("m", Header::Message(Box::new(inner))).unwrap();
    let back = MessagePackSerializer::load(&MessagePackSerializer::dump(&m)).unwrap();
    assert_eq!(back, m);
}

#[test]
fn msgpack_rejects_garbage_json_and_trailing_bytes() {
    for bad in [&b"not msgpack"[..], br#"{"p":"a","h":{}}"#, &[]] {
        assert_eq!(
            MessagePackSerializer::load(bad).unwrap_err().kind(),
            ErrorKind::Decryption
        );
    }
    let mut ok = MessagePackSerializer::dump(&msg());
    ok.push(0);
    assert!(MessagePackSerializer::load(&ok).is_err());
}

#[tokio::test]
async fn binary_column_round_trips_all_byte_values() {
    let db = db().await;
    let all: Vec<u8> = (0..=255).collect();
    for data in [
        all.clone(),
        all[..128].to_vec(),
        all[128..].to_vec(),
        vec![],
    ] {
        raw::execute("DELETE FROM prov_notes")
            .run()
            .on(&db)
            .await
            .unwrap();
        Note::new()
            .set(Note::logo, Some(EncryptedBinary::new(data.clone())))
            .create()
            .on(&db)
            .await
            .unwrap();
        let n = Note::all().on(&db).await.unwrap().remove(0);
        assert_eq!(n.logo.unwrap().0, data);
        let disk = NoteOnDisk::all().on(&db).await.unwrap().remove(0);
        assert_ne!(disk.logo.unwrap(), data.clone());
    }
}

#[tokio::test]
async fn binary_column_is_a_msgpack_message_on_disk() {
    let db = db().await;
    Note::new()
        .set(Note::logo, Some(EncryptedBinary::new(b"png".to_vec())))
        .create()
        .on(&db)
        .await
        .unwrap();
    let disk = NoteOnDisk::all().on(&db).await.unwrap().remove(0);
    let m = MessagePackSerializer::load(&disk.logo.unwrap()).unwrap();
    assert!(m.headers.iv().is_some());
}

#[tokio::test]
async fn postgres() {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("encryption_providers: ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    raw::execute("DROP TABLE IF EXISTS prov_notes")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute(
        "CREATE TABLE prov_notes (id BIGSERIAL PRIMARY KEY, body TEXT, own TEXT, logo BYTEA)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    let all: Vec<u8> = (0..=255).collect();
    Note::new()
        .set(Note::body, Some(Encrypted::new("clear")))
        .set(Note::own, Some(Encrypted::new("mine")))
        .set(Note::logo, Some(EncryptedBinary::new(all.clone())))
        .create()
        .on(&db)
        .await
        .unwrap();
    let n = Note::all().on(&db).await.unwrap().remove(0);
    assert_eq!(n.body.unwrap().0, "clear");
    assert_eq!(n.own.unwrap().0, "mine");
    assert_eq!(n.logo.unwrap().0, all);
    let swap = EncryptionContext::new().key_provider(StaticKeyProvider::new(vec![key("ctx")]));
    assert!(
        with_encryption_context(swap, async { Note::all().on(&db).await })
            .await
            .is_err()
    );
    let seen =
        protecting_encrypted_data(async { Note::all().on(&db).await.unwrap().remove(0) }).await;
    assert_ne!(seen.body.unwrap().0, "clear");
    raw::execute("DROP TABLE prov_notes")
        .run()
        .on(&db)
        .await
        .unwrap();
}
