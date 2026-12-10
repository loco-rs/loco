//! `hash_digest_class` on `EncryptionConfig` (unit XE, D2400): keys derive with SHA-256 unless the
//! configuration says `sha1` (Rails' bare default). The SHA-1 ciphertext of `Dune` under Rails' test keys
//! is the one `encryptable_record_test#test_deterministic_ciphertexts_remain_constant` recorded.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};

fn encryptor(digest: Option<&str>) -> Encryptor {
    let mut value = serde_json::json!({
        "primary_key": "test master key",
        "deterministic_key": "test deterministic key",
        "key_derivation_salt": "testing key derivation salt",
    });
    if let Some(d) = digest {
        value["hash_digest_class"] = d.into();
    }
    let config: EncryptionConfig = serde_json::from_value(value).unwrap();
    Encryptor::new(&config).unwrap()
}

macro_rules! det {
    ($name:ident, $digest:expr) => {
        struct $name;
        impl Scheme for $name {
            const DETERMINISTIC: bool = true;
            fn encryptor() -> &'static Encryptor {
                static E: std::sync::OnceLock<Encryptor> = std::sync::OnceLock::new();
                E.get_or_init(|| encryptor($digest))
            }
        }
    };
}
det!(Sha1, Some("sha1"));
det!(Default, None);
det!(Sha256, Some("sha256"));

#[test]
fn sha1_matches_rails_and_the_default_is_sha256() {
    let rails = r#"{"p":"DIohhw==","h":{"iv":"wEPaDcJP3VNIxaiz","at":"X7+2xvvcu1k1if6Dy28Esw=="}}"#;
    assert_eq!(Encrypted::<Sha1>::ciphertext_for("Dune").unwrap(), rails);
    assert_eq!(Encrypted::<Sha1>::decrypt_text(rails).unwrap(), "Dune");
    let sha256 = Encrypted::<Sha256>::ciphertext_for("Dune").unwrap();
    assert_ne!(sha256, rails);
    assert_eq!(
        Encrypted::<Default>::ciphertext_for("Dune").unwrap(),
        sha256
    );
    assert!(Encrypted::<Default>::decrypt_text(rails).is_err());
}
