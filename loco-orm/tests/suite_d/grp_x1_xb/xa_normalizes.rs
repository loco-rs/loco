//! Unit XA (D2001): `#[column(normalize = f, apply_to_nil)]` (Rails `normalizes .., apply_to_nil: true`).

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[allow(
    clippy::unnecessary_wraps,
    reason = "the return type matches the signature its caller expects"
)]
fn nick(value: Option<String>) -> Option<String> {
    Some(value.map_or_else(|| "anon".to_owned(), |n| n.trim().to_owned()))
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "the signature matches its callers, which pass owned values"
)]
fn phone(value: String) -> Option<String> {
    let digits: String = value.chars().filter(char::is_ascii_digit).collect();
    (!digits.is_empty()).then_some(digits)
}

#[model(table_name = "xa_norm_users")]
pub struct User {
    pub id: Id<User>,
    #[column(normalize = nick, apply_to_nil)]
    pub nickname: Option<String>,
    #[column(normalize = phone)]
    pub phone: Option<String>,
}

#[tokio::test]
async fn apply_to_nil_normalizes_an_assigned_nil_only() {
    for db in common::dbs("xa_normalizes").await {
        raw::execute("DROP TABLE IF EXISTS xa_norm_users")
            .run()
            .on(&db)
            .await
            .unwrap();
        let id = if db.dialect() == Dialect::Postgres {
            "id bigserial PRIMARY KEY"
        } else {
            "id INTEGER PRIMARY KEY AUTOINCREMENT"
        };
        raw::execute(&format!(
            "CREATE TABLE xa_norm_users ({id}, nickname varchar(20), phone varchar(20))"
        ))
        .run()
        .on(&db)
        .await
        .unwrap();

        assert_eq!(
            User::normalize_nickname(None::<String>),
            Some("anon".to_owned())
        );
        assert_eq!(
            User::normalize_nickname(Some(" z ".to_owned())),
            Some("z".to_owned())
        );

        let assigned = User::new()
            .set(User::nickname, None::<String>)
            .set(User::phone, None::<String>)
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(assigned.nickname.as_deref(), Some("anon"));
        assert_eq!(
            assigned.phone, None,
            "no apply_to_nil: a nil is not normalized"
        );
        let omitted = User::new().create().on(&db).await.unwrap();
        assert_eq!(omitted.nickname, None, "never assigned: stays NULL");

        // A finder asked for NULL looks for NULL; a value is normalized.
        let nulls = User::filter(User::nickname.is_null())
            .ids()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(nulls, vec![omitted.id]);
        let anon = User::filter(User::nickname.eq("  anon "))
            .ids()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(anon, vec![assigned.id]);
        // A value that normalizes to nothing is NULL.
        let blank = User::new()
            .set(User::phone, Some("---".to_owned()))
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(blank.phone, None);
    }
}
