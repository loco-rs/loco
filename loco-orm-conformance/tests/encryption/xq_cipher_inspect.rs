//! `encryption/cipher/aes256_gcm_test.rb` `inspect_does_not_show_secrets` (D3607): Rails'
//! `Aes256Gcm.new(key).inspect` is the class and address only. Loco's `Cipher` holds no key (each
//! call takes one), so its `Debug` is the bare name and nothing secret can show.
use loco_orm::crypto::Cipher;
use loco_orm_conformance::oracle::check_match;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn encryption__cipher__aes256_gcm__test_inspect_does_not_show_secrets() {
    let _cx = Cx::new(&[]).await;
    // The key goes in on every call; use one, then ask what the cipher shows of itself.
    let key = loco_orm::crypto::KeyGenerator::random_key(Cipher::KEY_LEN);
    let message = Cipher::encrypt(b"Some text", &key, false).unwrap();
    assert_eq!(Cipher::decrypt(&message, &[&key]).unwrap(), b"Some text");
    let shown = format!("{Cipher:?}");
    let hex: String = key.iter().map(|b| format!("{b:02x}")).collect();
    assert!(!shown.contains(&hex), "the cipher shows its key: {shown}");
    check_match("L41", &shown, r"\ACipher\z");
}
