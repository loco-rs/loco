//! `contexts_test.rb`.
use loco_orm::crypto::*;
use loco_orm::encryption::EncryptedRecord;
use loco_orm::encryption_context::{
    current, protecting_encrypted_data, with_encryption_context, with_encryption_context_sync,
    without_encryption, EncryptionContext, Mode,
};
use loco_orm::Encrypted;
use loco_orm_conformance::oracle::check_holds;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::e::EncryptedBook;

use super::common::*;
use super::models::*;

const CLEAR: &str = "Some encrypted post title";

/// The `setup` of `contexts_test.rb`: one encrypted post and its stored title.
async fn setup(tx: &Transaction<'_>) -> (EncPost, String) {
    let post = EncPost::new()
        .set(EncPost::title, Encrypted::new(CLEAR))
        .set(EncPost::body, Encrypted::new("Some body"))
        .create()
        .on(tx)
        .await
        .unwrap();
    let cipher = PostDisk::find(Id::new(*post.id.get()))
        .on(tx)
        .await
        .unwrap()
        .title;
    (post, cipher)
}

async fn stored_title(tx: &Transaction<'_>, post: &EncPost) -> String {
    PostDisk::find(Id::new(*post.id.get()))
        .on(tx)
        .await
        .unwrap()
        .title
}

/// `assert_encrypted_attribute` (helper.rb:18) for a persisted post, from occurrence `occ` of `line`:
/// the stored text is not the clear text and decrypts to it, then the same after a reload.
fn assert_encrypted_attribute(line: &str, occ: usize, clear: &str, stored: &str) {
    let decrypted = Encrypted::<Plain>::decrypt_text(stored).unwrap();
    for round in 0..2 {
        let base = occ + 4 * round;
        check_held(
            &format!("{line}#{base}"),
            &["refute_equal"],
            clear != stored,
        );
        check_held(
            &format!("{line}#{}", base + 1),
            &["refute_equal"],
            clear != stored,
        );
        check(&format!("{line}#{}", base + 2), &decrypted);
        check(&format!("{line}#{}", base + 3), &clear.to_owned());
    }
}

#[tokio::test]
async fn encryption__contexts__test_with_encryption_context_lets_you_override_properties() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (post, cipher) = setup(&tx).await;
    Box::pin(with_encryption_context(
        EncryptionContext::new().mode(Mode::Null),
        async {
            let read = EncPost::find(post.id).on(&tx).await.unwrap();
            check_held("L20", &["assert_equal"], read.title.0 == cipher);
            read.change()
                .set(EncPost::title, Encrypted::new("Some new title"))
                .update()
                .on(&tx)
                .await
                .unwrap();
        },
    ))
    .await;
    check("L25", &stored_title(&tx, &post).await);
}

#[tokio::test]
async fn encryption__contexts__test_with_encryption_context_will_restore_previous_context_properties_when_there_is_an_error(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (post, _) = setup(&tx).await;
    let r = std::panic::catch_unwind(|| {
        with_encryption_context_sync(EncryptionContext::new().mode(Mode::Null), || {
            panic!("Some error")
        })
    });
    // Rails `rescue`s the raise: the panic is the raise, and the assertions below are the test.
    drop(r);
    let stored = stored_title(&tx, &post).await;
    assert_encrypted_attribute("L33", 0, CLEAR, &stored);
}

#[tokio::test]
async fn encryption__contexts__test_with_encryption_context_can_be_nested_multiple_times() {
    let _cx = Cx::new(&[]).await;
    let mode = || current().current_mode();
    with_encryption_context_sync(EncryptionContext::new().mode(Mode::Null), || {
        check_held("L38", &["assert_equal"], mode() == Mode::Null);
        with_encryption_context_sync(EncryptionContext::new().mode(Mode::Protected), || {
            check_held("L41", &["assert_equal"], mode() == Mode::Protected);
            with_encryption_context_sync(EncryptionContext::new().mode(Mode::Normal), || {
                check_held("L44", &["assert_equal"], mode() == Mode::Normal);
            });
            check_held("L47", &["assert_equal"], mode() == Mode::Protected);
        });
        check_held("L50", &["assert_equal"], mode() == Mode::Null);
    });
}

#[tokio::test]
async fn encryption__contexts__test_without_encryption_won_t_decrypt_or_encrypt_data_automatically()
{
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (post, cipher) = setup(&tx).await;
    let updated = Box::pin(without_encryption(async {
        let read = EncPost::find(post.id).on(&tx).await.unwrap();
        check_held("L56", &["assert_equal"], read.title.0 == cipher);
        read.change()
            .set(EncPost::title, Encrypted::new("Some new title"))
            .update()
            .on(&tx)
            .await
            .unwrap()
    }))
    .await;
    check("L61#0", &updated.title.0);
    check("L61#1", &stored_title(&tx, &post).await);
}

#[tokio::test]
async fn encryption__contexts__test_without_encryption_doesn_t_raise_on_binary_encoded_data() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let made = without_encryption(async {
        EncBook::new()
            .set(EncBook::name, Some(Encrypted::new("Dune")))
            .create()
            .on(&tx)
            .await
    })
    .await;
    check_holds("L65", made.is_ok());
}

#[tokio::test]
async fn encryption__contexts__test_protecting_encrypted_data_don_t_decrypt_attributes_automatically(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (post, cipher) = setup(&tx).await;
    protecting_encrypted_data(async {
        let read = EncPost::find(post.id).on(&tx).await.unwrap();
        check_held("L74", &["assert_equal"], read.title.0 == cipher);
    })
    .await;
}

#[tokio::test]
async fn encryption__contexts__test_protecting_encrypted_data_allows_db_queries_on_deterministic_attributes(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = EncBook::new()
        .set(EncBook::name, Some(Encrypted::new("Dune")))
        .create()
        .on(&tx)
        .await
        .unwrap();
    Box::pin(protecting_encrypted_data(async {
        let found = EncBook::filter(EncBook::name.eq(Encrypted::<Det>::new("Dune")))
            .first()
            .on(&tx)
            .await
            .unwrap();
        let found = found.unwrap();
        // The context reads the ciphertext as it is stored.
        let mut row = EncryptedBook::find(book.id.into_inner())
            .on(&tx)
            .await
            .unwrap();
        let same =
            found.id == book.id && row.name == found.name.as_ref().map(|name| name.0.clone());
        row.name = found.name.map(|name| name.0);
        check(
            "L82",
            &same.then(|| loco_orm_conformance::ser::record(&row)),
        );
    }))
    .await;
}

#[tokio::test]
async fn encryption__contexts__test_can_t_encrypt_or_decrypt_in_protected_mode() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (post, _) = setup(&tx).await;
    protecting_encrypted_data(async {
        check_err("L88", &post.encrypt().on(&tx).await);
        check_err("L92", &post.decrypt().on(&tx).await);
    })
    .await;
}

#[tokio::test]
async fn encryption__contexts__test_protecting_encrypted_data_will_raise_a_validation_error_when_modifying_encrypting_attributes(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (post, _) = setup(&tx).await;
    Box::pin(protecting_encrypted_data(async {
        let r = post
            .change()
            .set(EncPost::title, Encrypted::new("Some new title"))
            .update()
            .on(&tx)
            .await;
        check_err("L100", &r);
    }))
    .await;
}
