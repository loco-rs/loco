//! `unencrypted_attributes_test.rb`, `uniqueness_validations_test.rb`, `encryptable_record_message_pack_serialized_test.rb`.
use loco_orm::encryption_context::without_encryption;
use loco_orm::msgpack::EncryptedBinary;
use loco_orm::Encrypted;
use loco_orm_conformance::oracle::check_holds;
use loco_orm_conformance::prelude::*;

use super::models::*;

fn dec_title(s: &str) -> String {
    Encrypted::<Plain>::decrypt_text(s).unwrap()
}

#[tokio::test]
async fn encryption__unencrypted_attributes__test_when_support_unencrypted_data_is_off_it_works_with_unencrypted_attributes_normally() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let post = without_encryption(async {
        EncPost::new().title(Encrypted::new("The Starfleet is here!")).body(Encrypted::new("take cover!")).create(&tx).await.unwrap()
    })
    .await;
    let raw = PostDisk::find(Id::new(*post.id.get()), &tx).await.unwrap();
    check("L11#0", &post.title.0);
    check("L11#1", &raw.title);
    // It will encrypt on saving.
    let post = post.change().title(Encrypted::new("Other title")).update(&tx).await.unwrap();
    let raw = PostDisk::find(Id::new(*post.id.get()), &tx).await.unwrap();
    for round in 0..2 {
        let base = 4 * round;
        check_held(&format!("L15#{base}"), &["refute_equal"], raw.title != "Other title");
        check_held(&format!("L15#{}", base + 1), &["refute_equal"], raw.title != "Other title");
        check(&format!("L15#{}", base + 2), &dec_title(&raw.title));
        check(&format!("L15#{}", base + 3), &EncPost::find(post.id, &tx).await.unwrap().title.0);
    }
}

#[tokio::test]
async fn encryption__unencrypted_attributes__test_when_support_unencrypted_data_is_on_it_won_t_work_with_unencrypted_attributes() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let post = without_encryption(async {
        EncPost::new().title(Encrypted::new("The Starfleet is here!")).body(Encrypted::new("take cover!")).create(&tx).await.unwrap()
    })
    .await;
    // Reading the attribute of a strict model over the same row decrypts it: the clear text is refused.
    let read = StrictPost::find(Id::new(*post.id.get()), &tx).await;
    let got = matches!(read, Err(loco_orm::error::Error::Decode { .. })).then_some("decryption");
    check_raised("L23", "ActiveRecord::Encryption::Errors::Decryption", got);
}

#[tokio::test]
async fn encryption__uniqueness_validations__test_uniqueness_validations_work() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    UqDowncase::new().name(Some(Encrypted::new("dune"))).create(&tx).await.unwrap();
    check_err("L10", &UqDowncase::new().name(Some(Encrypted::new("dune"))).create(&tx).await);
}

#[tokio::test]
async fn encryption__uniqueness_validations__test_uniqueness_validations_work_when_mixing_encrypted_an_unencrypted_data() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    BookDisk::new().name(Some("dune".to_owned())).create(&tx).await.unwrap();
    check_err("L19", &UqDowncase::new().name(Some(Encrypted::new("DUNE"))).create(&tx).await);
}

#[tokio::test]
async fn encryption__uniqueness_validations__test_uniqueness_validations_do_not_work_when_mixing_encrypted_an_unencrypted_data_and_unencrypted_data_is_opted_out_per_attribute() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    BookDisk::new().name(Some("dune".to_owned())).create(&tx).await.unwrap();
    let made = UqOptOut::new().name(Some(Encrypted::new("dune"))).create(&tx).await;
    check_holds("L28", made.is_ok());
}

#[tokio::test]
async fn encryption__uniqueness_validations__test_uniqueness_validations_work_when_mixing_encrypted_an_unencrypted_data_and_unencrypted_data_is_opted_in_per_attribute() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    BookDisk::new().name(Some("dune".to_owned())).create(&tx).await.unwrap();
    check_err("L37", &UqOptIn::new().name(Some(Encrypted::new("dune"))).create(&tx).await);
}

#[tokio::test]
async fn encryption__uniqueness_validations__test_uniqueness_validations_work_when_using_old_encryption_schemes() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    UqOld::new().name(Some(Encrypted::new("dune"))).create(&tx).await.unwrap();
    check_err("L54", &UqOld::new().name(Some(Encrypted::new("DUNE"))).create(&tx).await);
}

#[tokio::test]
async fn encryption__uniqueness_validations__test_uniqueness_validation_does_not_revalidate_the_attribute_with_current_encryption_type() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    UqBook::new().name(Some(Encrypted::new("dune"))).create(&tx).await.unwrap();
    let e = UqBook::new().name(Some(Encrypted::new("dune"))).create(&tx).await.unwrap_err();
    check("L63", &(e.validation().unwrap().details().count() as i64));
}

/// `assert_encrypted_attribute` for a binary column: eight assertions from `occ` of `line`.
fn aeb(line: &str, occ: usize, clear: &[u8], stored: &[u8], read: &[u8]) {
    for round in 0..2 {
        let base = occ + 4 * round;
        check_held(&format!("{line}#{base}"), &["refute_equal"], clear != stored);
        check_held(&format!("{line}#{}", base + 1), &["refute_equal"], clear != stored);
        check(&format!("{line}#{}", base + 2), &read.to_vec());
        check(&format!("{line}#{}", base + 3), &clear.to_vec());
    }
}

async fn binary_book(tx: &Transaction<'_>, clear: Vec<u8>) -> (Vec<u8>, Vec<u8>) {
    let book = LogoBook::new().logo(Some(EncryptedBinary::new(clear))).create(tx).await.unwrap();
    let stored = LogoDisk::find(Id::new(*book.id.get()), tx).await.unwrap().logo.unwrap();
    let read = LogoBook::find(book.id, tx).await.unwrap().logo.unwrap().0;
    (stored, read)
}

#[tokio::test]
async fn encryption__encryptable_record_message_pack_serialized__test_binary_data_can_be_serialized_with_message_pack() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let all: Vec<u8> = (0..=255u8).collect();
    let (stored, read) = binary_book(&tx, all.clone()).await;
    aeb("L14", 0, &all, &stored, &read);
}

#[tokio::test]
async fn encryption__encryptable_record_message_pack_serialized__test_binary_data_can_be_encrypted_uncompressed_and_serialized_with_message_pack() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let low: Vec<u8> = (0..=127u8).collect();
    let high: Vec<u8> = (128..=255u8).collect();
    let (stored, read) = binary_book(&tx, low.clone()).await;
    aeb("L22", 0, &low, &stored, &read);
    let (stored, read) = binary_book(&tx, high.clone()).await;
    aeb("L23", 0, &high, &stored, &read);
}
