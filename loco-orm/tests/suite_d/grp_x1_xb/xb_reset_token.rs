//! The Rails 8 password-reset token of a `#[column(secure_password)]` column (D2107): found by its
//! column, ended by a new password, 15 minutes by default, `reset_token(expires_in = ..)`, and none
//! with `reset_token = false`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use loco_orm::password::{ResetToken, ResetsPassword};
use loco_orm::prelude::*;
use loco_orm::MessageVerifiers;

#[model(table_name = "xb_reset_users")]
pub struct Member {
    pub id: Id<Member>,
    pub email: String,
    #[column(secure_password(cost = 4))]
    pub password_digest: Option<String>,
    #[column(secure_password(cost = 4, reset_token(expires_in = 60)))]
    pub backup_digest: Option<String>,
    #[column(secure_password(cost = 4, reset_token = false))]
    pub pin_digest: Option<String>,
}

#[tokio::test]
async fn reset_token_is_per_column_and_ends_with_the_password() {
    let db = Db::connect_with(
        loco_orm::ConnectOptions::new("sqlite::memory:")
            .message_verifiers(MessageVerifiers::new("secret").unwrap()),
    )
    .await
    .unwrap();
    loco_orm::raw::execute("create table xb_reset_users (id integer primary key, email text not null, password_digest text, backup_digest text, pin_digest text)")
        .run().on(&db)
        .await
        .unwrap();
    assert_eq!(
        <member::password_digest as ResetsPassword>::RESET_NAME,
        "password_reset"
    );
    assert_eq!(
        <member::password_digest as ResetsPassword>::RESET_EXPIRES_IN,
        900
    );
    assert_eq!(
        <member::backup_digest as ResetsPassword>::RESET_NAME,
        "backup_reset"
    );
    assert_eq!(
        <member::backup_digest as ResetsPassword>::RESET_EXPIRES_IN,
        60
    );
    let m = Member::new()
        .set(Member::email, "a@x")
        .set(
            Member::password_digest,
            Some(Member::password_digest.digest("one").unwrap()),
        )
        .create()
        .on(&db)
        .await
        .unwrap();
    let token = db
        .scope(async { Member::password_digest.reset_token(&m) })
        .await
        .unwrap();
    assert_eq!(
        Member::password_digest
            .find_by_reset_token(&token)
            .on(&db)
            .await
            .unwrap()
            .map(|u| u.id),
        Some(m.id)
    );
    assert!(Member::backup_digest
        .find_by_reset_token(&token)
        .on(&db)
        .await
        .unwrap()
        .is_none());
    let m = m
        .change()
        .set(
            Member::password_digest,
            Some(Member::password_digest.digest("one").unwrap()),
        )
        .update()
        .on(&db)
        .await
        .unwrap();
    assert!(Member::password_digest
        .find_by_reset_token(&token)
        .on(&db)
        .await
        .unwrap()
        .is_none());
    let fresh = db
        .scope(async { Member::password_digest.reset_token(&m) })
        .await
        .unwrap();
    assert!(
        Member::find_by_token_for::<ResetToken<member::password_digest>>(&fresh)
            .on(&db)
            .await
            .unwrap()
            .is_some()
    );
}
