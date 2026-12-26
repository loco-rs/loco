//! `encryptable_record_api_test.rb`.
use loco_orm::encryption::EncryptedRecord;
use loco_orm::encryption_context::without_encryption;
use loco_orm::Encrypted;
use loco_orm_conformance::oracle::{check_holds, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;

use super::common::*;
use super::models::*;

const TITLE: &str = "The Starfleet is here!";
const BODY: &str = "<p>the Starfleet is here, we are safe now!</p>";

async fn post(tx: &Transaction<'_>, title: &str, body: &str) -> EncPost {
    EncPost::new()
        .set(EncPost::title, Encrypted::new(title))
        .set(EncPost::body, Encrypted::new(body))
        .create()
        .on(tx)
        .await
        .unwrap()
}

async fn raw_post(tx: &Transaction<'_>, post: &EncPost) -> PostDisk {
    PostDisk::find(Id::new(*post.id.get()))
        .on(tx)
        .await
        .unwrap()
}

/// `assert_encrypted_attribute(post, :title, _)` and `(post, :body, _)`.
async fn assert_encrypted(tx: &Transaction<'_>, title: &str, body: &str, post: &EncPost) {
    assert_encrypted_attribute!(
        title,
        tx,
        *post,
        PostDisk,
        |p: &EncPost| p.title.0.clone(),
        |d: &PostDisk| d.title.clone(),
        |s: &String| dec_title(s)
    );
    assert_encrypted_attribute!(
        body,
        tx,
        *post,
        PostDisk,
        |p: &EncPost| p.body.0.clone(),
        |d: &PostDisk| d.body.clone(),
        |s: &String| dec_body(s)
    );
}

/// `assert_not_encrypted_attribute`: the attribute's value, then the stored text.
fn assert_not_encrypted(line: &str, value: &str, stored: &str) {
    check(&format!("{line}#0"), &value.to_owned());
    check(&format!("{line}#1"), &stored.to_owned());
}

fn dec_title(s: &str) -> String {
    Encrypted::<Plain>::decrypt_text(s).unwrap()
}
fn dec_body(s: &str) -> String {
    Encrypted::<BodyOwn>::decrypt_text(s).unwrap()
}
fn dec_name(s: &str) -> String {
    Encrypted::<Det>::decrypt_text(s).unwrap()
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypt_encrypts_all_the_encryptable_attributes()
{
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let p = without_encryption(async { post(&tx, TITLE, BODY).await }).await;
    let p = p.encrypt().on(&tx).await.unwrap();
    assert_encrypted(&tx, "L25", "L26", &p).await;
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypt_won_t_fail_for_classes_without_attributes_to_encrypt(
) {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    // `posts(:welcome)`.
    let welcome = PlainPost::find(1).on(&tx).await.unwrap();
    check_holds("L30", welcome.encrypt().on(&tx).await.is_ok());
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_decrypt_decrypts_encrypted_attributes() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (title, body) = ("the Starfleet is here!", BODY);
    let p = post(&tx, title, body).await;
    assert_encrypted(&tx, "L39", "L40", &p).await;
    p.decrypt().on(&tx).await.unwrap();
    let p = p.reload().on(&tx).await.unwrap();
    let raw = raw_post(&tx, &p).await;
    assert_not_encrypted("L44", &p.title.0, &raw.title);
    assert_not_encrypted("L45", &p.body.0, &raw.body);
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_decrypt_can_be_invoked_multiple_times() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let p = post(&tx, "the Starfleet is here", BODY).await;
    let mut p = p;
    for _ in 0..3 {
        p = p.decrypt().on(&tx).await.unwrap();
    }
    let p = p.reload().on(&tx).await.unwrap();
    let raw = raw_post(&tx, &p).await;
    assert_not_encrypted("L53", &p.title.0, &raw.title);
    assert_not_encrypted("L54", &p.body.0, &raw.body);
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypt_can_be_invoked_multiple_times() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let mut p = post(&tx, "the Starfleet is here", BODY).await;
    for _ in 0..3 {
        p = p.encrypt().on(&tx).await.unwrap();
    }
    let p = p.reload().on(&tx).await.unwrap();
    assert_encrypted(&tx, "L62", "L63", &p).await;
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypted_attribute_returns_false_for_regular_attributes(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = TimedBook::new()
        .set(TimedBook::name, Some(Encrypted::new("Dune")))
        .set(
            TimedBook::created_at,
            Some(chrono::Utc::now().naive_utc() - chrono::Duration::days(1)),
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    // Only an encrypted attribute has a ciphertext: `name` does, `created_at` does not.
    let encrypted = |attribute: &str| book.ciphertext_for(attribute).is_some();
    check("L68", &(encrypted("created_at") || !encrypted("name")));
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypted_attribute_returns_true_for_encrypted_attributes_which_content_is_encrypted(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = EncBook::new()
        .set(EncBook::name, Some(Encrypted::new("Dune")))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let raw = BookDisk::find(Id::new(*book.id.get()))
        .on(&tx)
        .await
        .unwrap();
    check(
        "L73",
        &Encrypted::<Det>::encrypted(raw.name.as_deref().unwrap()),
    );
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypted_attribute_returns_false_for_encrypted_attributes_which_content_is_not_encrypted(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = without_encryption(async {
        EncBook::new()
            .set(EncBook::name, Some(Encrypted::new("Dune")))
            .create()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    let raw = BookDisk::find(Id::new(*book.id.get()))
        .on(&tx)
        .await
        .unwrap();
    check(
        "L78",
        &Encrypted::<Det>::encrypted(raw.name.as_deref().unwrap()),
    );
}

async fn dune(tx: &Transaction<'_>) -> EncBook {
    EncBook::new()
        .set(EncBook::name, Some(Encrypted::new("Dune")))
        .create()
        .on(tx)
        .await
        .unwrap()
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_ciphertext_for_returns_the_ciphertext_for_a_given_attribute(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = dune(&tx).await;
    let ct = book.ciphertext_for("name").unwrap();
    ciphertext_decrypts_to("L84", &book.name.unwrap().0, &ct, &dec_name(&ct));
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_ciphertext_for_returns_the_persisted_ciphertext_for_a_non_deterministically_encrypted_attribute(
) {
    if known_gap(OracleDialect::Sqlite, "ciphertext-for-persisted")
        || known_gap(OracleDialect::Postgres, "ciphertext-for-persisted")
    {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let p = post(
        &tx,
        "Fear is the mind-killer",
        "Fear is the little-death...",
    )
    .await;
    let raw = raw_post(&tx, &p).await;
    let ct = p.ciphertext_for("title").unwrap();
    check_held("L90", &["assert_equal"], raw.title == ct);
    ciphertext_decrypts_to("L91", &p.title.0, &ct, &dec_title(&ct));
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_ciphertext_for_returns_the_ciphertext_of_a_new_value(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let mut book = dune(&tx).await;
    book.name = Some(Encrypted::new("Arrakis"));
    let ct = book.ciphertext_for("name").unwrap();
    ciphertext_decrypts_to("L98", &book.name.unwrap().0, &ct, &dec_name(&ct));
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_ciphertext_for_returns_the_ciphertext_of_a_decrypted_value(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = dune(&tx).await.decrypt().on(&tx).await.unwrap();
    let ct = book.ciphertext_for("name").unwrap();
    ciphertext_decrypts_to("L105", &book.name.unwrap().0, &ct, &dec_name(&ct));
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_ciphertext_for_returns_the_ciphertext_of_a_value_when_the_record_is_new(
) {
    let _cx = Cx::new(&[]).await;
    // `EncryptedBook.new(name: "Dune")`: the draft holds the ciphertext it would write.
    let book = EncBook::new().set(EncBook::name, Some(Encrypted::new("Dune")));
    let value = book.attribute(EncBook::name).unwrap().0;
    let at = EncBook::COLUMNS
        .iter()
        .position(|c| c.name == "name")
        .unwrap();
    let ct = match book.attribute_binds().swap_remove(at) {
        loco_orm::__private::Bind::Text(text) => text,
        other => panic!("name is not text: {other:?}"),
    };
    ciphertext_decrypts_to("L111", &value, &ct, &dec_name(&ct));
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypt_won_t_change_the_encoding_of_strings_even_when_compression_is_used(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // A Rust string is UTF-8 throughout: the title comes back unchanged after it is compressed and encrypted.
    let title = format!("The Starfleet is here  {}!", "OMG\u{1f44c}".repeat(50));
    let p = without_encryption(async { post(&tx, &title, "some body").await }).await;
    p.encrypt().on(&tx).await.unwrap();
    check_held(
        "L119",
        &["assert_equal"],
        EncPost::find(p.id).on(&tx).await.unwrap().title.0 == title,
    );
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypt_will_honor_forced_encoding_for_deterministic_attributes(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = without_encryption(async { dune(&tx).await }).await;
    book.encrypt().on(&tx).await.unwrap();
    check_held(
        "L127",
        &["assert_equal"],
        EncBook::find(book.id)
            .on(&tx)
            .await
            .unwrap()
            .name
            .unwrap()
            .0
            == "Dune",
    );
}

async fn unencrypted_ic_book(tx: &Transaction<'_>) -> IcBook {
    without_encryption(async {
        IcBook::new()
            .set(IcBook::name, Some(Encrypted::new("Dune")))
            .set(IcBook::original_name, Some(Encrypted::new("Dune")))
            .create()
            .on(tx)
            .await
            .unwrap()
    })
    .await
}

async fn ic_read(tx: &Transaction<'_>, id: Id<IcBook, i32>) -> String {
    let book = IcBook::find(id).on(tx).await.unwrap();
    IcName::read(book.name.as_ref(), book.original_name.as_ref()).unwrap()
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypt_will_preserve_case_when_ignore_case_option_is_used(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = unencrypted_ic_book(&tx).await;
    check(
        "L143",
        &without_encryption(async { ic_read(&tx, book.id).await }).await,
    );
    check("L144", &ic_read(&tx, book.id).await);
    IcBook::find(book.id)
        .on(&tx)
        .await
        .unwrap()
        .encrypt()
        .on(&tx)
        .await
        .unwrap();
    check("L148", &ic_read(&tx, book.id).await);
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_re_encrypting_will_preserve_case_when_ignore_case_option_is_used(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = unencrypted_ic_book(&tx).await;
    check(
        "L156",
        &without_encryption(async { ic_read(&tx, book.id).await }).await,
    );
    check("L157", &ic_read(&tx, book.id).await);
    for _ in 0..2 {
        IcBook::find(book.id)
            .on(&tx)
            .await
            .unwrap()
            .encrypt()
            .on(&tx)
            .await
            .unwrap();
    }
    check("L161", &ic_read(&tx, book.id).await);
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypt_attributes_encrypted_with_a_previous_encryption_scheme(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let author = EncAuthor::new()
        .set(EncAuthor::name, Encrypted::new("david"))
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `old_type.serialize("dhh")`: the value as the previous (deterministic) scheme stores it.
    let old = lenient().encrypt("dhh", true).unwrap();
    without_encryption(async {
        author
            .change()
            .set(EncAuthor::name, Encrypted::new(old))
            .update()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    EncAuthor::find(author.id)
        .on(&tx)
        .await
        .unwrap()
        .encrypt()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L173",
        &EncAuthor::find(author.id).on(&tx).await.unwrap().name.0,
    );
}
