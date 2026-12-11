//! `encryption/cipher/aes256_gcm_test.rb` `inspect_does_not_show_secrets` (D3607): Rails'
//! `Aes256Gcm.new(key).inspect` is the class and address only. Loco's `Cipher` holds no key (each
//! call takes one), so its `Debug` is the bare name and nothing secret can show.
use loco_orm::crypto::Cipher;
use loco_orm_conformance::oracle::check_match;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn encryption__cipher__aes256_gcm__test_inspect_does_not_show_secrets() {
    let _cx = Cx::new(&[]).await;
    check_match("L41", &format!("{Cipher:?}"), r"\ACipher\z");
}
