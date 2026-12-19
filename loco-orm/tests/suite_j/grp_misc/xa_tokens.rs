//! Unit XA (D1868): a signed id or generated token is expired at its expiry instant (Rails reads
//! it as fresh only while `now < expires_at`), and `has_secure_password`'s validations of the
//! virtual `password`, `password_confirmation` and `password_challenge` (`validate_password`).

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

use loco_orm::password::{validate_password, PasswordInput};
use loco_orm::prelude::*;
use loco_orm::{raw, Clock, ConnectOptions, MessageVerifiers, Signing, Timestamp};

#[model(table_name = "xa_people")]
pub struct Person {
    pub id: Id<Person>,
    pub name: String,
}

struct Moving(Arc<AtomicI64>);

impl Clock for Moving {
    fn now(&self) -> Timestamp {
        chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2025, 1, 1, 0, 30, 0).unwrap()
            + chrono::Duration::seconds(self.0.load(Ordering::SeqCst))
    }
}

#[tokio::test]
async fn a_signed_id_is_expired_at_its_expiry_instant() {
    let offset = Arc::new(AtomicI64::new(0));
    MessageVerifiers::new("xa secret").unwrap().install();
    let db =
        Db::connect_with(ConnectOptions::new("sqlite::memory:").clock(Moving(Arc::clone(&offset))))
            .await
            .unwrap();
    raw::execute(
        "CREATE TABLE xa_people (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    let person = Person::new()
        .set(Person::name, "a")
        .create()
        .on(&db)
        .await
        .unwrap();
    // no scope: the signer has only the system clock, so the expiry is an absolute instant on
    // `Moving`'s timeline (its base plus one hour)
    let base: Timestamp =
        chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2025, 1, 1, 0, 30, 0).unwrap();
    let sid = person
        .signed_id_with(Signing::new().expires_at(base + chrono::Duration::hours(1)))
        .unwrap();
    for (seconds, found) in [(0, true), (3599, true), (3600, false), (7200, false)] {
        offset.store(seconds, Ordering::SeqCst);
        let got = Person::find_signed(&sid).on(&db).await.unwrap().is_some();
        assert_eq!(got, found, "{seconds}s after signing");
    }
}

#[test]
fn password_validations_follow_has_secure_password() {
    let input = |password, confirmation, challenge| PasswordInput {
        password,
        confirmation,
        challenge,
    };
    // no digest: "can't be blank"
    assert_eq!(
        validate_password(None, None, input(None, None, None)),
        vec![("password", "can't be blank")]
    );
    // a mismatching confirmation; a missing one is not checked
    assert_eq!(
        validate_password(Some("d"), None, input(Some("abc"), Some("xyz"), None)),
        vec![("password_confirmation", "doesn't match Password")]
    );
    assert!(validate_password(Some("d"), None, input(Some("abc"), None, None)).is_empty());
    // the 72-byte limit counts bytes, not characters
    let (at72, at74) = ("é".repeat(36), "é".repeat(37));
    assert!(validate_password(Some("d"), None, input(Some(&at72), None, None)).is_empty());
    assert_eq!(
        validate_password(Some("d"), None, input(Some(&at74), None, None)),
        vec![("password", "is too long")]
    );
    // a challenge must match the stored digest
    let stored = loco_orm::password::digest_for_tests("current", 4);
    assert!(validate_password(
        Some("d"),
        Some(&stored),
        input(Some("new"), None, Some("current"))
    )
    .is_empty());
    assert_eq!(
        validate_password(
            Some("d"),
            Some(&stored),
            input(Some("new"), None, Some("wrong"))
        ),
        vec![("password_challenge", "is invalid")]
    );
    assert_eq!(
        validate_password(Some("d"), None, input(Some("new"), None, Some("current"))),
        vec![("password_challenge", "is invalid")]
    );
}
