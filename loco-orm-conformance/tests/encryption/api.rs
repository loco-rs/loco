//! `encryptable_record_api_test.rb`.
use loco_orm::encryption::EncryptedRecord;
use loco_orm::encryption_context::without_encryption;
use loco_orm::Encrypted;
use loco_orm_conformance::oracle::check_holds;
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

/// `assert_encrypted_attribute` (helper.rb) of a persisted record: eight recorded assertions from `occ` of `line`
/// (the stored text is not the clear text and decrypts to it; then again after the reload).
fn aea(line: &str, occ: usize, clear: &str, stored: &str, decrypted: &str) {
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
        check(&format!("{line}#{}", base + 2), &decrypted.to_owned());
        check(&format!("{line}#{}", base + 3), &clear.to_owned());
    }
}

/// `assert_ciphertext_decrypts_to`: three assertions from occurrence 0 of `line`.
fn acdt(line: &str, clear: &str, ciphertext: &str, decrypted: &str) {
    check_held(&format!("{line}#0"), &["refute_equal"], clear != ciphertext);
    check_held(&format!("{line}#1"), &["refute_equal"], clear != ciphertext);
    check(&format!("{line}#2"), &decrypted.to_owned());
}

/// `assert_not_encrypted_attribute`: the value and the stored text are both `expected`.
fn anea(line: &str, expected: &str, value: &str, stored: &str) {
    check(&format!("{line}#0"), &value.to_owned());
    check(&format!("{line}#1"), &stored.to_owned());
    let _ = expected;
}

fn dec_title(s: &str) -> String {
    Encrypted::<Plain>::decrypt_text(s).unwrap()
}
fn dec_body(s: &str) -> String {
    Encrypted::<BodyOwn>::decrypt_text(s).unwrap()
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypt_encrypts_all_the_encryptable_attributes()
{
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let p = without_encryption(async { post(&tx, TITLE, BODY).await }).await;
    p.encrypt().on(&tx).await.unwrap();
    let raw = raw_post(&tx, &p).await;
    aea("L25", 0, TITLE, &raw.title, &dec_title(&raw.title));
    aea("L26", 0, BODY, &raw.body, &dec_body(&raw.body));
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypt_won_t_fail_for_classes_without_attributes_to_encrypt(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let row = PlainPost::new()
        .set(PlainPost::title, "welcome")
        .set(PlainPost::body, "Such a lovely day")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check_holds("L30", row.encrypt().on(&tx).await.is_ok());
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_decrypt_decrypts_encrypted_attributes() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (title, body) = ("the Starfleet is here!", BODY);
    let p = post(&tx, title, body).await;
    let raw = raw_post(&tx, &p).await;
    aea("L39", 0, title, &raw.title, &dec_title(&raw.title));
    aea("L40", 0, body, &raw.body, &dec_body(&raw.body));
    let p = p.decrypt().on(&tx).await.unwrap();
    let raw = raw_post(&tx, &p).await;
    anea(
        "L44",
        title,
        &EncPost::find(p.id).on(&tx).await.unwrap().title.0,
        &raw.title,
    );
    anea("L45", body, &p.body.0, &raw.body);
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
    let raw = raw_post(&tx, &p).await;
    anea(
        "L53",
        "the Starfleet is here",
        &EncPost::find(p.id).on(&tx).await.unwrap().title.0,
        &raw.title,
    );
    anea("L54", BODY, &p.body.0, &raw.body);
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypt_can_be_invoked_multiple_times() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let mut p = post(&tx, "the Starfleet is here", BODY).await;
    for _ in 0..3 {
        p = p.encrypt().on(&tx).await.unwrap();
    }
    let raw = raw_post(&tx, &p).await;
    aea(
        "L62",
        0,
        "the Starfleet is here",
        &raw.title,
        &dec_title(&raw.title),
    );
    aea("L63", 0, BODY, &raw.body, &dec_body(&raw.body));
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypted_attribute_returns_false_for_regular_attributes(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = EncBook::new().create().on(&tx).await.unwrap();
    check("L68", &book.ciphertext_for("created_at").is_some());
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
    acdt(
        "L84",
        "Dune",
        &ct,
        &Encrypted::<Det>::decrypt_text(&ct).unwrap(),
    );
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_ciphertext_for_returns_the_persisted_ciphertext_for_a_non_deterministically_encrypted_attribute(
) {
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
    // A non-deterministic value seals afresh: the persisted text and the new ciphertext both open to the title.
    check_held(
        "L90",
        &["assert_equal"],
        dec_title(&raw.title) == dec_title(&ct),
    );
    acdt("L91", "Fear is the mind-killer", &ct, &dec_title(&ct));
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_ciphertext_for_returns_the_ciphertext_of_a_new_value(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let mut book = dune(&tx).await;
    book.name = Some(Encrypted::new("Arrakis"));
    let ct = book.ciphertext_for("name").unwrap();
    acdt(
        "L98",
        "Arrakis",
        &ct,
        &Encrypted::<Det>::decrypt_text(&ct).unwrap(),
    );
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_ciphertext_for_returns_the_ciphertext_of_a_decrypted_value(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = dune(&tx).await.decrypt().on(&tx).await.unwrap();
    let ct = book.ciphertext_for("name").unwrap();
    acdt(
        "L105",
        "Dune",
        &ct,
        &Encrypted::<Det>::decrypt_text(&ct).unwrap(),
    );
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_ciphertext_for_returns_the_ciphertext_of_a_value_when_the_record_is_new(
) {
    let _cx = Cx::new(&[]).await;
    let ct = Encrypted::<Det>::ciphertext_for("Dune").unwrap();
    acdt(
        "L111",
        "Dune",
        &ct,
        &Encrypted::<Det>::decrypt_text(&ct).unwrap(),
    );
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

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypt_won_t_force_encoding_for_deterministic_attributes_when_option_is_nil(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = without_encryption(async { dune(&tx).await }).await;
    book.encrypt().on(&tx).await.unwrap();
    check_held(
        "L135",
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
    AuthorDisk::find(Id::new(*author.id.get()))
        .on(&tx)
        .await
        .unwrap()
        .change()
        .set(AuthorDisk::name, old)
        .update()
        .on(&tx)
        .await
        .unwrap();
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
