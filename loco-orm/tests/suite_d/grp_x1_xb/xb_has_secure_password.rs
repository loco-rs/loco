//! `#[has_secure_password]`: the digest column and the virtual `password` it stands for, its
//! rules, `authenticate`, and the reset token. `#[encrypts]`: a column under the application's keys.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::{EncryptionConfig, Encryptor, MessageVerifiers};

#[model(table_name = "xb_secure_users", timestamps)]
#[has_secure_password(cost = 4)]
#[has_secure_password(recovery_password, cost = 4, validations = false, reset_token = false)]
pub struct Account {
    pub id: Id<Account>,
    #[validate(presence)]
    pub email: String,
    pub recovery_password_digest: Option<String>,
    #[encrypts]
    pub ssn: Option<String>,
    #[encrypts(deterministic, downcase)]
    pub phone: Option<String>,
}

/// SQLite in memory, and PostgreSQL when it is configured, each with an empty `table`.
async fn databases(table: &str) -> Vec<Db> {
    MessageVerifiers::new("secret").unwrap().install();
    let config: EncryptionConfig = serde_json::from_value(serde_json::json!({
        "primary_key": "primary", "deterministic_key": "deterministic", "key_derivation_salt": "salt",
    }))
    .unwrap();
    Encryptor::new(&config).unwrap().install();
    let dbs = crate::common::dbs(table).await;
    for db in &dbs {
        let (key, stamp) = if db.dialect() == loco_orm::Dialect::Postgres {
            ("bigserial primary key", "timestamptz")
        } else {
            ("integer primary key", "timestamp")
        };
        loco_orm::raw::execute(&format!(
            "create table {table} (id {key}, email text not null, password_digest text not null, \
             recovery_password_digest text, ssn text, phone text, \
             created_at {stamp} not null, updated_at {stamp} not null)"
        ))
        .run()
        .on(db)
        .await
        .unwrap();
    }
    dbs
}

fn messages(error: loco_orm::Error) -> Vec<String> {
    match error {
        loco_orm::Error::Validation(errors) => errors.full_messages(),
        other => panic!("expected a validation error, got {other:?}"),
    }
}

#[tokio::test]
async fn a_password_is_stored_as_its_digest_and_authenticates() {
    for db in databases("xb_secure_users").await {
        let user = Account::new()
            .set(Account::email, "ann@example.com")
            .set(Account::password, "correct horse")
            .set(Account::ssn, "123-45")
            .set(Account::phone, "555-ABC")
            .create()
            .on(&db)
            .await
            .unwrap();
        assert!(user.password_digest.starts_with("$2b$04$"));
        assert!(user.authenticate("correct horse"));
        assert!(!user.authenticate("wrong"));
        assert!(!user.authenticate_recovery_password("anything"));

        let by = |password: &'static str| {
            Account::authenticate_by(Account::email.eq("ann@example.com"), password).on(&db)
        };
        assert_eq!(
            by("correct horse").await.unwrap().map(|u| u.id),
            Some(user.id)
        );
        assert!(by("wrong").await.unwrap().is_none());
        assert!(by("").await.unwrap().is_none());

        // The row holds ciphertext; the record reads the text, and a deterministic column is found.
        let raw: Vec<(String, String)> =
            loco_orm::raw::query("select ssn, phone from xb_secure_users")
                .all()
                .on(&db)
                .await
                .unwrap();
        assert!(!raw[0].0.contains("123-45") && !raw[0].1.contains("555"));
        let found = Account::find_by(Account::phone.eq("555-abc"))
            .on(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.ssn.as_deref(), Some("123-45"));
        assert!(!format!("{found:?}").contains("123-45"));

        // An empty password changes nothing; a new one ends the reset token.
        let token = user.password_reset_token().unwrap();
        let user = user
            .change()
            .set(Account::password, "")
            .update()
            .on(&db)
            .await
            .unwrap();
        assert!(user.authenticate("correct horse"));
        assert!(Account::find_by_password_reset_token(&token)
            .on(&db)
            .await
            .unwrap()
            .is_some());
        let user = user
            .change()
            .set(Account::password, "battery staple")
            .set(Account::password_confirmation, "battery staple")
            .set(Account::password_challenge, "correct horse")
            .set(Account::recovery_password, "spare")
            .update()
            .on(&db)
            .await
            .unwrap();
        assert!(user.authenticate("battery staple") && !user.authenticate("correct horse"));
        assert!(user.authenticate_recovery_password("spare"));
        assert!(Account::find_by_password_reset_token(&token)
            .on(&db)
            .await
            .unwrap()
            .is_none());
    }
}

#[tokio::test]
async fn the_password_rules_are_rails() {
    let db = databases("xb_secure_rules").await.remove(0);
    let new = || Account::new().set(Account::email, "a@example.com");

    let blank = new().create().on(&db).await.unwrap_err();
    assert_eq!(messages(blank), ["Password can't be blank"]);
    let blank = new().set(Account::password, "").create().on(&db).await;
    assert_eq!(messages(blank.unwrap_err()), ["Password can't be blank"]);
    let long = "x".repeat(73);
    let long = new().set(Account::password, long).create().on(&db).await;
    assert_eq!(
        messages(long.unwrap_err()),
        ["Password is too long (maximum is 72 characters)"]
    );
    let differs = new()
        .set(Account::password, "one")
        .set(Account::password_confirmation, "two")
        .create()
        .on(&db)
        .await;
    assert_eq!(
        messages(differs.unwrap_err()),
        ["Password confirmation doesn't match Password"]
    );
    // Every failure is reported at once, the model's own rules included.
    let both = Account::new()
        .set(Account::email, "")
        .create()
        .on(&db)
        .await;
    assert_eq!(
        messages(both.unwrap_err()),
        ["Email can't be blank", "Password can't be blank"]
    );
}

#[model(table_name = "xb_contacts", timestamps)]
pub struct Contact {
    pub id: Id<Contact>,
    pub email: String,
    pub password_digest: String,
    #[encrypts]
    pub ssn: Option<String>,
    #[encrypts(deterministic, downcase)]
    pub phone: Option<String>,
}

/// A nullable encrypted column is set from what the field is declared as, `Option<String>`, from
/// `None`, and from another record's value.
#[tokio::test]
async fn an_encrypted_column_is_set_from_an_option_of_text() {
    for db in databases("xb_contacts").await {
        let given: Option<String> = Some("555-OPT".to_string());
        let user = Contact::new()
            .set(Contact::email, "o@b.c")
            .set(Contact::password_digest, "none")
            .set(Contact::ssn, given.clone())
            .set(Contact::phone, given)
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(user.ssn.as_deref(), Some("555-OPT"));
        let stored: Vec<(Option<String>, Option<String>)> =
            loco_orm::raw::query("select ssn, phone from xb_contacts")
                .all()
                .on(&db)
                .await
                .unwrap();
        assert!(!format!("{stored:?}").to_lowercase().contains("555-opt"));

        let before = user.ssn.clone();
        let user = user
            .change()
            .set(Contact::ssn, None)
            .set(Contact::phone, Some("555-NEW".to_string()))
            .update()
            .on(&db)
            .await
            .unwrap();
        assert!(user.ssn.is_none());
        let user = user
            .change()
            .set(Contact::ssn, &before)
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(user.ssn.as_deref(), Some("555-OPT"));
        let absent: Option<String> = None;
        let user = user
            .change()
            .set(Contact::phone, absent)
            .update()
            .on(&db)
            .await
            .unwrap();
        assert!(user.phone.is_none());
    }
}
