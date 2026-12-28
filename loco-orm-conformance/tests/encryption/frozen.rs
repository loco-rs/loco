//! `encryptable_record_test.rb`, the `frozen_encryption` rows (unit XB, D2139): the encryption
//! context's `frozen_encryption: true` makes a record that changes an encrypted attribute invalid.
use loco_orm::encryption_context::{
    with_encryption_context, with_encryption_context_sync, EncryptionContext,
};
use loco_orm::Encrypted;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

use super::models::*;

fn frozen() -> EncryptionContext {
    EncryptionContext::new().frozen_encryption(true)
}

#[db_enum]
pub enum WelcomeKind {
    #[stored("Post")]
    Post,
    #[stored("EncryptedPost")]
    EncryptedPost,
}

/// `Post`, a single-table family.
#[model(table_name = "posts", sti(column = type_))]
pub struct WelcomePost {
    pub id: Id<WelcomePost>,
    #[column(name = "type")]
    pub type_: Option<WelcomeKind>,
    pub title: String,
    pub body: String,
}

/// `EncryptedPost < Post`.
#[model(
    table_name = "posts",
    sti(column = type_, kinds = [WelcomeKind::EncryptedPost], within = [WelcomePost])
)]
pub struct EncryptedWelcome {
    pub id: Id<EncryptedWelcome>,
    #[column(name = "type")]
    pub type_: Option<WelcomeKind>,
    pub title: Encrypted<Plain>,
    pub body: Encrypted<BodyOwn>,
}

#[tokio::test]
async fn encryption__encryptable_record__test_can_t_modify_encrypted_attributes_when_frozen_encryption_is_true(
) {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    // `posts(:welcome).becomes(EncryptedPost)`: the clear texts are read by a scheme that supports them.
    let welcome = WelcomePost::find(1).on(&tx).await.unwrap();
    let post: EncryptedWelcome = welcome.becomes().unwrap();
    let change = post
        .change()
        .set(EncryptedWelcome::title, Encrypted::new("Some new title"));
    check("L191", &change.validate().is_ok());
    let valid = with_encryption_context_sync(frozen(), || change.validate().is_ok());
    check("L194", &valid);
}

/// `encrypted_books` with `updated_at` written by hand.
#[model(table_name = "encrypted_books")]
pub struct FrozenBook {
    pub id: Id<FrozenBook, i32>,
    pub name: Option<Encrypted<Det>>,
    #[timestamp(none)]
    pub updated_at: Option<chrono::NaiveDateTime>,
}

#[tokio::test]
async fn encryption__encryptable_record__test_can_only_save_unencrypted_attributes_when_frozen_encryption_is_true(
) {
    let cx = Cx::new(&["encrypted_books"]).await;
    let tx = cx.tx().await;
    // `encrypted_books(:awdr)`.
    let awdr = i32::try_from(loco_orm_conformance::fixtures::encrypted_books::AWDR).unwrap();
    let book = FrozenBook::find(awdr).on(&tx).await.unwrap();
    // `book.update! updated_at: Time.now` in a frozen context: not an encrypted attribute.
    let touched = with_encryption_context(
        frozen(),
        book.change()
            .set(FrozenBook::updated_at, Some(chrono::Utc::now().naive_utc()))
            .update()
            .on(&tx),
    )
    .await;
    touched.unwrap();
    let renamed = with_encryption_context(
        frozen(),
        book.change()
            .set(FrozenBook::name, Some(Encrypted::new("Some new title")))
            .update()
            .on(&tx),
    )
    .await;
    check_err("L206", &renamed);
}

// ---- the rest of the encryptable_record rows that were na(R17) (D2148) ---------------------------

#[tokio::test]
async fn encryption__encryptable_record__test_forced_encoding_for_deterministic_attributes_will_replace_invalid_characters(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `EncryptedBook.create!(name: "Hello \x93\xfa".b)`: bytes that are not UTF-8 become U+FFFD.
    let book = EncBook::new()
        .set(
            EncBook::name,
            Some(Encrypted::from_utf8_lossy(b"Hello \x93\xfa")),
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    let reloaded = book.reload().on(&tx).await.unwrap();
    check("L336", &reloaded.name.map(|n| n.0));
}

#[tokio::test]
async fn encryption__encryptable_record__test_type_method_returns_cast_type() {
    use loco_orm_conformance::ar::assoc::s2::rails_type;
    use loco_orm_conformance::mig::Sym;
    let cx = Cx::new(&[]).await;
    // `type_for_attribute(:name).type`: the cast type of an encrypted column is the column's own. A model declares
    // `Encrypted<S>` for a string and for a text alike, so which of the two it is only the schema says.
    let name = cx
        .db()
        .schema()
        .column("encrypted_books", "name")
        .await
        .unwrap()
        .unwrap();
    check("L429", &Sym::new(rails_type(name.ty)));
    let body = cx
        .db()
        .schema()
        .column("posts", "body")
        .await
        .unwrap()
        .unwrap();
    check("L430", &Sym::new(rails_type(body.ty)));
}

/// `Marshal.load(Marshal.dump(book))`: a record whose model derives serde's traits goes out and comes back equal. The
/// encrypted attribute is ciphertext in the dump.
#[tokio::test]
async fn encryption__encryptable_record__test_can_dump_and_load_records_that_use_encryption() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = DumpedBook::new().create().on(&tx).await.unwrap();
    let dump = serde_json::to_string(&book).unwrap();
    let loaded: DumpedBook = serde_json::from_str(&dump).unwrap();
    let name = loaded.name.as_ref().map(|n| n.0.clone());
    check_held(
        "L361",
        &["assert_equal"],
        loaded == book && name.as_deref() == Some("<untitled>") && !dump.contains("untitled"),
    );
}
