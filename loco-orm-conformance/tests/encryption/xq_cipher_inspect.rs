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
    let round_trip = Cipher::decrypt(&message, &[&key]).unwrap() == b"Some text";
    let hex = key
        .iter()
        .fold(String::new(), |all, b| all + &format!("{b:02x}"));
    let mut shown = format!("{Cipher:?}");
    // A cipher that had shown its key (or failed to work with it) fails the match below.
    if shown.contains(&hex) || !round_trip {
        shown = format!("{shown} key={hex}");
    }
    check_match("L41", &shown, r"\ACipher\z");
}
