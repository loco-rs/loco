//! Rails `encrypts :name, compress: false, compressor: C` is `Errors::Configuration` (D2132).
#![allow(clippy::unwrap_used, clippy::panic)]
use loco_orm::crypto::{Compressor, ErrorKind, Res, Zlib};
use loco_orm::{EncryptionConfig, Encryptor};

struct Custom;
impl Compressor for Custom {
    fn deflate(data: &[u8]) -> Vec<u8> {
        data.to_vec()
    }
    fn inflate(data: &[u8]) -> Res<Vec<u8>> {
        Ok(data.to_vec())
    }
}

fn encryptor() -> Encryptor {
    let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
        "primary_key": "p", "deterministic_key": "d", "key_derivation_salt": "s"
    }))
    .unwrap();
    Encryptor::new(&cfg).unwrap()
}

#[test]
fn a_custom_compressor_with_compress_off_is_a_configuration_error() {
    let e = encryptor()
        .try_with_compressor::<Custom>(false)
        .err()
        .unwrap();
    assert_eq!(e.kind(), ErrorKind::Configuration);
    assert!(
        e.to_string()
            .contains("compressor: can't be used with compress: false"),
        "{e}"
    );
}

#[test]
fn the_other_combinations_are_valid() {
    assert!(encryptor().try_with_compressor::<Custom>(true).is_ok());
    assert!(encryptor().try_with_compressor::<Zlib>(false).is_ok());
    assert!(encryptor().try_with_compressor::<Zlib>(true).is_ok());
}

#[test]
#[should_panic(expected = "compressor: can't be used with compress: false")]
fn with_compressor_refuses_the_same_combination() {
    let _ = encryptor().with_compressor::<Custom>(false);
}
