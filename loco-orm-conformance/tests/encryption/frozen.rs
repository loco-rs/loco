//! `encryptable_record_test.rb`, the `frozen_encryption` rows (unit XB, D2139): the encryption
//! context's `frozen_encryption: true` makes a record that changes an encrypted attribute invalid.
use loco_orm::encryption_context::{
    with_encryption_context, with_encryption_context_sync, EncryptionContext,
};
use loco_orm::Encrypted;
use loco_orm_conformance::prelude::*;

use super::models::*;

fn frozen() -> EncryptionContext {
    EncryptionContext::new().frozen_encryption(true)
}

#[tokio::test]
async fn encryption__encryptable_record__test_can_t_modify_encrypted_attributes_when_frozen_encryption_is_true(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let post = EncPost::new()
        .title(Encrypted::new("Welcome"))
        .body(Encrypted::new("Such a lovely day"))
        .create(&tx)
        .await
        .unwrap();
    let change = post.change().title(Encrypted::new("Some new title"));
    check("L191", &change.validate().is_ok());
    let valid = with_encryption_context_sync(frozen(), || change.validate().is_ok());
    check("L194", &valid);
}

/// `encrypted_books` with `updated_at` written by hand.
#[model(table = "encrypted_books")]
pub struct FrozenBook {
    pub id: Id<FrozenBook, i32>,
    pub name: Option<Encrypted<Det>>,
    #[timestamp(none)]
    pub updated_at: Option<chrono::NaiveDateTime>,
}

#[tokio::test]
async fn encryption__encryptable_record__test_can_only_save_unencrypted_attributes_when_frozen_encryption_is_true(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = FrozenBook::new()
        .name(Some(Encrypted::new("Agile Web Development with Rails")))
        .create(&tx)
        .await
        .unwrap();
    // `book.update! updated_at: Time.now` in a frozen context: not an encrypted attribute.
    let touched = with_encryption_context(
        frozen(),
        book.change()
            .updated_at(Some(chrono::Utc::now().naive_utc()))
            .update(&tx),
    )
    .await;
    touched.unwrap();
    let renamed = with_encryption_context(
        frozen(),
        book.change()
            .name(Some(Encrypted::new("Some new title")))
            .update(&tx),
    )
    .await;
    check_err("L206", &renamed);
}
