//! securepass2 steps P01..P07 (D2107): the Rails 8 password reset token (`password_reset_token`,
//! `find_by_password_reset_token`), a custom attribute's token and expiry, `reset_token: false`, the
//! bang finders, and what changes a token.

use std::future::Future;
use std::pin::Pin;

use loco_orm::password::{ResetToken, ResetsPassword, SecurePassword};
use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{travel, user, User};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "P01" => p01, "P02" => p02, "P03" => p03, "P04" => p04, "P05" => p05, "P06" => p06, "P07" => p07,
}

fn now() -> Timestamp {
    chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2025, 1, 1, 0, 30, 0).unwrap()
}

fn na(why: &str) -> Value {
    json!({"n_a": why})
}

async fn make(email: &str, db: &Db) -> User {
    User::new()
        .set(User::email, email)
        .set(
            User::password_digest,
            Some(User::password_digest.digest("abc123").unwrap()),
        )
        .set(
            User::recovery_password_digest,
            Some(User::recovery_password_digest.digest("recover").unwrap()),
        )
        .set(User::created_at, now())
        .set(User::updated_at, now())
        .create(db)
        .await
        .unwrap()
}

async fn at<T>(seconds: i64, f: impl Future<Output = T>) -> T {
    travel(seconds);
    let out = f.await;
    travel(0);
    out
}

fn outcome<T>(r: loco_orm::Result<T>) -> Value {
    match r {
        Ok(_) => json!("ok"),
        Err(e) => json!(e.label()),
    }
}

async fn found(token: &str, db: &Db) -> Option<String> {
    User::password_digest
        .find_by_reset_token(token, db)
        .await
        .unwrap()
        .map(|u| u.email)
}

async fn found_recovery(token: &str, db: &Db) -> Option<String> {
    User::recovery_password_digest
        .find_by_reset_token(token, db)
        .await
        .unwrap()
        .map(|u| u.email)
}

/// P01 the default reset token: found, bad token, expiry at fifteen minutes.
async fn p01(db: &Db) -> Value {
    let u = make("p01@x", db).await;
    let token = User::password_digest.reset_token(&u, db).unwrap();
    json!({
        "found": found(&token, db).await,
        "garbage": found("nope", db).await,
        "tampered": found(&format!("{token}x"), db).await,
        "at_899": at(899, found(&token, db)).await,
        "at_900": at(900, found(&token, db)).await,
        "at_901": at(901, found(&token, db)).await,
        "stable": token == User::password_digest.reset_token(&u, db).unwrap(),
    })
}

/// P02 what ends a token: a new password (a new salt), not another column.
async fn p02(db: &Db) -> Value {
    let u = make("p02@x", db).await;
    let token = User::password_digest.reset_token(&u, db).unwrap();
    let u = u
        .change()
        .set(User::email, "p02-new@x")
        .update(db)
        .await
        .unwrap();
    let after_email = found(&token, db).await;
    let same_pw = User::password_digest.digest("abc123").unwrap();
    let u = u
        .change()
        .set(User::password_digest, Some(same_pw))
        .update(db)
        .await
        .unwrap();
    let after_same_password = found(&token, db).await;
    let fresh = User::password_digest.reset_token(&u, db).unwrap();
    json!({"after_email": after_email, "after_same_password": after_same_password, "fresh": found(&fresh, db).await})
}

/// P03 a custom attribute: its own token, expiry (an hour) and purpose.
async fn p03(db: &Db) -> Value {
    let u = make("p03@x", db).await;
    let password = User::password_digest.reset_token(&u, db).unwrap();
    let recovery = User::recovery_password_digest.reset_token(&u, db).unwrap();
    json!({
        "recovery_found": found_recovery(&recovery, db).await,
        "recovery_at_3599": at(3599, found_recovery(&recovery, db)).await,
        "recovery_at_3601": at(3601, found_recovery(&recovery, db)).await,
        "password_token_as_recovery": found_recovery(&password, db).await,
        "recovery_token_as_password": found(&recovery, db).await,
        "names": [<user::password_digest as ResetsPassword>::RESET_NAME, <user::recovery_password_digest as ResetsPassword>::RESET_NAME],
        "differ": password != recovery,
    })
}

/// P04 `reset_token: false`: no token methods exist.
async fn p04(db: &Db) -> Value {
    make("p04@x", db).await;
    // `User::pin_digest.reset_token(..)` does not compile: `pin_digest` is not `ResetsPassword`.
    na("a column with `reset_token = false` has no `ResetsPassword`: calling it does not compile (Rails: NoMethodError)")
}

/// P05 the bang finders' errors.
async fn p05(db: &Db) -> Value {
    let u = make("p05@x", db).await;
    let token = User::password_digest.reset_token(&u, db).unwrap();
    let bang = |t: String| async move {
        outcome(
            User::password_digest
                .find_by_reset_token_or_fail(&t, db)
                .await,
        )
    };
    let ok = bang(token.clone()).await;
    let bad = bang("nope".to_owned()).await;
    let expired = at(901, bang(token.clone())).await;
    let u = u
        .change()
        .set(
            User::password_digest,
            Some(User::password_digest.digest("other").unwrap()),
        )
        .update(db)
        .await
        .unwrap();
    let changed = bang(token.clone()).await;
    let fresh = User::password_digest.reset_token(&u, db).unwrap();
    u.destroy(db).await.unwrap();
    json!({"ok": ok, "bad": bad, "expired": expired, "changed": changed, "deleted": bang(fresh).await})
}

/// P06 the token is the purpose's, signed, with the user's id: another user's token finds that user.
async fn p06(db: &Db) -> Value {
    let a = make("p06a@x", db).await;
    let b = make("p06b@x", db).await;
    let ta = User::password_digest.reset_token(&a, db).unwrap();
    let tb = User::password_digest.reset_token(&b, db).unwrap();
    json!({"a": found(&ta, db).await, "b": found(&tb, db).await, "differ": ta != tb,
           "as_purpose": User::find_by_token_for::<ResetToken<user::password_digest>, _>(&ta, db).await.unwrap().map(|u| u.email)})
}

/// P07 the defaults: fifteen minutes, an hour for the custom attribute.
async fn p07(db: &Db) -> Value {
    make("p07@x", db).await;
    json!({
        "password_expires_in": <user::password_digest as ResetsPassword>::RESET_EXPIRES_IN,
        "recovery_expires_in": <user::recovery_password_digest as ResetsPassword>::RESET_EXPIRES_IN,
    })
}
