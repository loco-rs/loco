//! The rules of an `#[encrypts]` field read its clear text, and so do their messages.

use super::common::{pg, sqlite};
use loco_orm::prelude::*;
use loco_orm::{raw, EncryptionConfig, Encryptor};

fn starts_with_u(text: &str) -> bool {
    text.starts_with('u')
}

fn of_two_letters(text: &str) -> std::result::Result<(), String> {
    (text.len() == 2).then_some(()).ok_or("two letters".into())
}

#[model(table_name = "er_books")]
pub struct Book {
    pub id: Id<Book>,
    #[encrypts]
    #[validate(presence, length(minimum = 2, maximum = 5), format(with = starts_with_u, message = "bad %{value}"))]
    pub title: String,
    #[encrypts(deterministic)]
    #[validate(uniqueness, length(is = 3), inclusion = ["abc", "abd"], exclusion = ["ab"], numericality, allow_nil)]
    pub code: Option<String>,
    #[encrypts]
    #[validate(confirmation)]
    pub pin: Option<String>,
    #[transient]
    pub pin_confirmation: Option<String>,
    #[encrypts]
    #[validate(absence)]
    pub nope: Option<String>,
    #[encrypts]
    #[validate(email)]
    pub mail: Option<String>,
    #[encrypts]
    #[validate(custom = of_two_letters)]
    pub land: Option<String>,
}

#[tokio::test]
async fn rules_read_the_clear_text() {
    let config: EncryptionConfig = serde_json::from_value(serde_json::json!({
        "primary_key": ["primary-secret"],
        "deterministic_key": ["deterministic-secret"],
        "key_derivation_salt": "salt",
    }))
    .unwrap();
    Encryptor::new(&config).unwrap().install();

    // Rails' own messages, but for the last two.
    let refused = Book::new()
        .set(Book::title, "")
        .set(Book::code, "ab")
        .set(Book::pin, "1")
        .set(Book::pin_confirmation, "2")
        .set(Book::nope, "q")
        .set(Book::mail, "z")
        .set(Book::land, "z")
        .validate()
        .unwrap_err();
    assert_eq!(
        refused.full_messages(),
        [
            "Title can't be blank",
            "Title is too short (minimum is 2 characters)",
            "Title bad ",
            "Code is the wrong length (should be 3 characters)",
            "Code is not included in the list",
            "Code is reserved",
            "Code is not a number",
            "Pin confirmation doesn't match Pin",
            "Nope must be blank",
            "Mail is invalid",
            "Land two letters",
        ]
    );
    let refused = Book::new()
        .set(Book::title, "abc")
        .set(Book::code, "zzz")
        .validate()
        .unwrap_err();
    assert_eq!(
        refused.full_messages(),
        [
            "Title bad abc",
            "Code is not included in the list",
            "Code is not a number"
        ]
    );
    let mut all = vec![sqlite().await];
    all.extend(pg("encrypted_rules").await);
    for db in &all {
        raw::execute(
            "CREATE TABLE er_books (id bigint PRIMARY KEY, title text NOT NULL, code text, pin text, nope text, \
             mail text, land text)",
        )
        .run()
        .on(db)
        .await
        .unwrap();
        let book = Book::new()
            .set(Book::id, Id::from(1))
            .set(Book::title, "ulm")
            .set(Book::land, "de")
            .create()
            .on(db)
            .await
            .unwrap();
        let refused = book.change().set(Book::title, "ulm-am-see").update();
        let refused = refused.on(db).await.unwrap_err().to_string();
        assert!(refused.contains("maximum is 5 characters"), "{refused}");
    }
}
