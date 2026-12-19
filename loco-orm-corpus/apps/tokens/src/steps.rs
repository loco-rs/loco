//! Tokens steps T01..T18 (D1868): `has_secure_password` (validations, confirmation, challenge, the
//! 72-byte limit, `authenticate`, `authenticate_by`), `has_secure_token`, signed ids and generated
//! tokens with purposes, expiry and data that ends a token when it changes.

use std::future::Future;
use std::pin::Pin;

use loco_orm::password::{password, validate_password, PasswordInput};
use loco_orm::prelude::*;
use loco_orm::{Signing, Timestamp};
use serde_json::{json, Value};

use crate::schema::{travel, EmailConfirmation, Invite, Other, PasswordReset, User};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "T01" => t01, "T02" => t02, "T03" => t03, "T04" => t04, "T05" => t05, "T06" => t06,
    "T07" => t07, "T08" => t08, "T09" => t09, "T10" => t10, "T11" => t11, "T12" => t12,
    "T13" => t13, "T14" => t14, "T15" => t15, "T16" => t16, "T17" => t17, "T18" => t18,
}

fn now() -> Timestamp {
    chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2025, 1, 1, 0, 30, 0).unwrap()
}

const BASE58: &str = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";

fn base58(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| BASE58.contains(c))
}

fn digest_of(plain: &str) -> String {
    User::password_digest.digest(plain).unwrap()
}

async fn make(email: &str, plain: &str, db: &Db) -> User {
    User::new()
        .set(User::email, email)
        .set(User::password_digest, Some(digest_of(plain)))
        .set(User::created_at, now())
        .set(User::updated_at, now())
        .create(db)
        .await
        .unwrap()
}

fn errors_json(errors: Vec<(&'static str, &'static str)>) -> Value {
    let mut map = serde_json::Map::new();
    for (attr, message) in errors {
        map.entry(attr.to_owned())
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .unwrap()
            .push(json!(message));
    }
    Value::Object(map)
}

/// Validate a new record that is given `password` (and optionally a confirmation).
fn check_new(password: Option<&str>, confirmation: Option<&str>) -> (bool, Value) {
    let digest = password
        .filter(|p| !p.is_empty() && p.len() <= 72)
        .map(digest_of);
    let errors = validate_password(
        digest.as_deref(),
        None,
        PasswordInput {
            password,
            confirmation,
            challenge: None,
        },
    );
    (errors.is_empty(), errors_json(errors))
}

/// T01 has_secure_password: digest, cost, authenticate.
async fn t01(db: &Db) -> Value {
    let u = make("t01@x", "abc123", db).await;
    let digest = u.password_digest.clone().unwrap();
    json!({
        "cost": &digest[4..6],
        "bcrypt": digest.starts_with("$2"),
        "ok": User::password_digest.authenticate(&u, "abc123").is_some(),
        "bad": User::password_digest.authenticate(&u, "nope").is_some(),
        "empty": User::password_digest.authenticate(&u, "").is_some(),
        "nil": false,
    })
}

/// T02 password confirmation.
async fn t02(_db: &Db) -> Value {
    let bad = check_new(Some("abc"), Some("xyz"));
    json!({"bad": [bad.0, bad.1], "good": check_new(Some("abc"), Some("abc")).0, "none": check_new(Some("abc"), None).0})
}

/// T03 presence of a password.
async fn t03(db: &Db) -> Value {
    let blank = check_new(None, None);
    let u = make("t03c@x", "abc123", db).await;
    let still = validate_password(
        u.password_digest.as_deref(),
        u.password_digest.as_deref(),
        PasswordInput::default(),
    );
    json!({"blank": [blank.0, blank.1], "empty": check_new(Some(""), None).0, "updated_without": still.is_empty()})
}

/// T04 the 72-byte limit.
async fn t04(_db: &Db) -> Value {
    let long = |p: &str| {
        let errors = validate_password(
            Some("$2b$04$x"),
            None,
            PasswordInput {
                password: Some(p),
                ..PasswordInput::default()
            },
        );
        (errors.is_empty(), errors_json(errors))
    };
    let at73 = long(&"a".repeat(73));
    json!({
        "at72": long(&"a".repeat(72)).0,
        "at73": [at73.0, at73.1],
        "multi72": long(&"é".repeat(36)).0,
        "multi74": long(&"é".repeat(37)).0,
    })
}

/// T05 authenticate_by.
async fn t05(db: &Db) -> Value {
    let u = make("t05@x", "abc123", db).await;
    let by = |email: &'static str, pw: Option<&'static str>| async move {
        User::query()
            .authenticate_by(
                User::email.eq(email),
                password(User::password_digest, pw),
                db,
            )
            .await
            .unwrap()
            .map(|u| u.email)
    };
    json!({
        "found": by("t05@x", Some("abc123")).await,
        "wrong": by("t05@x", Some("no")).await,
        "missing": by("nobody@x", Some("abc123")).await,
        "nil_password": by("t05@x", None).await,
        "empty_password": by("t05@x", Some("")).await,
        "id": u.id.into_inner() > 0,
    })
}

/// T06 a second password attribute without validations.
async fn t06(db: &Db) -> Value {
    let u = User::new()
        .set(User::email, "t06@x")
        .set(User::password_digest, Some(digest_of("abc123")))
        .set(
            User::recovery_password_digest,
            Some(User::recovery_password_digest.digest("recover").unwrap()),
        )
        .set(User::created_at, now())
        .set(User::updated_at, now())
        .create(db)
        .await
        .unwrap();
    json!({
        "digest": u.recovery_password_digest.is_some(),
        "ok": User::recovery_password_digest.authenticate(&u, "recover").is_some(),
        "bad": User::recovery_password_digest.authenticate(&u, "abc123").is_some(),
        "other": User::password_digest.authenticate(&u, "recover").is_some(),
    })
}

/// T07 password_challenge.
async fn t07(db: &Db) -> Value {
    let u = make("t07@x", "abc123", db).await;
    let check = |challenge: &str| {
        let digest = digest_of("newpass");
        let errors = validate_password(
            Some(&digest),
            u.password_digest.as_deref(),
            PasswordInput {
                password: Some("newpass"),
                challenge: Some(challenge),
                ..PasswordInput::default()
            },
        );
        (errors.is_empty(), errors_json(errors), digest)
    };
    let wrong = check("wrong");
    let right = check("abc123");
    let saved = right.0;
    if saved {
        u.change()
            .set(User::password_digest, Some(right.2.clone()))
            .update(db)
            .await
            .unwrap();
    }
    let now_user = User::find(u.id, db).await.unwrap();
    json!({
        "wrong": [wrong.0, wrong.1],
        "right": right.0,
        "saved": saved,
        "now": User::password_digest.authenticate(&now_user, "newpass").is_some(),
    })
}

/// T08 has_secure_token on create.
async fn t08(db: &Db) -> Value {
    let u = make("t08@x", "abc123", db).await;
    let kept = User::new()
        .set(User::email, "t08b@x")
        .set(User::token, "t".repeat(24))
        .set(User::password_digest, Some(digest_of("abc123")))
        .set(User::created_at, now())
        .set(User::updated_at, now())
        .create(db)
        .await
        .unwrap();
    json!({
        "token": [u.token.len(), base58(&u.token)],
        "auth": [u.auth_token.len(), base58(&u.auth_token)],
        "distinct": u.token != u.auth_token,
        "kept": kept.token == "t".repeat(24),
    })
}

/// T09 regenerate.
async fn t09(db: &Db) -> Value {
    let u = make("t09@x", "abc123", db).await;
    let before = (u.token.clone(), u.auth_token.clone());
    let u = u.regenerate(User::token, db).await.unwrap();
    let u = u.regenerate(User::auth_token, db).await.unwrap();
    let stored = User::find(u.id, db).await.unwrap();
    json!({
        "changed": [u.token != before.0, u.auth_token != before.1],
        "sizes": [u.token.len(), u.auth_token.len()],
        "persisted": [stored.token == u.token, stored.auth_token == u.auth_token],
    })
}

async fn signed(sid: &str, db: &Db) -> Option<String> {
    User::find_signed(sid, db).await.unwrap().map(|u| u.email)
}

/// T10 signed ids.
async fn t10(db: &Db) -> Value {
    let u = make("t10@x", "abc123", db).await;
    let sid = u.signed_id(db).unwrap();
    let bang = User::find_signed_or_fail(&sid, db).await.unwrap().email;
    let bad = match User::find_signed_or_fail("nope", db).await {
        Ok(_) => Value::Null,
        Err(_) => json!("invalid_signature"),
    };
    json!({
        "found": signed(&sid, db).await,
        "same": User::find_signed(&sid, db).await.unwrap().map(|x| x.id) == Some(u.id),
        "bang": bang,
        "tampered": signed(&format!("{sid}x"), db).await,
        "garbage": signed("nope", db).await,
        "bang_bad": bad,
        "stable": u.signed_id(db).unwrap() == sid,
    })
}

/// T11 signed id purposes.
async fn t11(db: &Db) -> Value {
    let u = make("t11@x", "abc123", db).await;
    let sid = u
        .signed_id_with(db, Signing::new().purpose::<Invite>())
        .unwrap();
    let with = |s: Signing| {
        let sid = sid.clone();
        async move {
            User::find_signed_with(&sid, s, db)
                .await
                .unwrap()
                .map(|u| u.email)
        }
    };
    json!({
        "plain": signed(&sid, db).await,
        "invite": with(Signing::new().purpose::<Invite>()).await,
        "other": with(Signing::new().purpose::<Other>()).await,
        "differs": u.signed_id(db).unwrap() != sid,
    })
}

/// T12 signed id expiry.
async fn t12(db: &Db) -> Value {
    let u = make("t12@x", "abc123", db).await;
    let sid = u
        .signed_id_with(
            db,
            Signing::new().expires_in(std::time::Duration::from_secs(3600)),
        )
        .unwrap();
    let now_found = signed(&sid, db).await;
    travel(1800);
    let half = signed(&sid, db).await;
    travel(7200);
    let late = signed(&sid, db).await;
    travel(3600);
    let at_edge = signed(&sid, db).await;
    travel(0);
    json!({"now": now_found, "half": half, "late": late, "at_edge": at_edge})
}

/// T13 a signed id of a deleted row.
async fn t13(db: &Db) -> Value {
    let u = make("t13@x", "abc123", db).await;
    let sid = u.signed_id(db).unwrap();
    u.destroy(db).await.unwrap();
    let bang = match User::find_signed_or_fail(&sid, db).await {
        Ok(_) => Value::Null,
        Err(e) => json!(e.label()),
    };
    json!({"find": signed(&sid, db).await, "bang": bang})
}

/// T14 generated tokens.
async fn t14(db: &Db) -> Value {
    let u = make("t14@x", "abc123", db).await;
    let tok = u.generate_token_for::<EmailConfirmation, _>(db).unwrap();
    json!({
        "found": User::find_by_token_for::<EmailConfirmation, _>(&tok, db).await.unwrap().map(|u| u.email),
        "other_purpose": User::find_by_token_for::<PasswordReset, _>(&tok, db).await.unwrap().map(|u| u.email),
        "garbage": User::find_by_token_for::<EmailConfirmation, _>("nope", db).await.unwrap().map(|u| u.email),
        "bang": User::find_by_token_for_or_fail::<EmailConfirmation, _>(&tok, db).await.unwrap().email,
    })
}

/// T15 token expiry.
async fn t15(db: &Db) -> Value {
    let u = make("t15@x", "abc123", db).await;
    let tok = u.generate_token_for::<PasswordReset, _>(db).unwrap();
    let find = || async {
        User::find_by_token_for::<PasswordReset, _>(&tok, db)
            .await
            .unwrap()
            .map(|u| u.email)
    };
    let now_found = find().await;
    travel(600);
    let ten = find().await;
    travel(1200);
    let twenty = find().await;
    travel(0);
    json!({"now": now_found, "ten": ten, "twenty": twenty})
}

/// T16 a token ends when the data its block reads changes.
async fn t16(db: &Db) -> Value {
    let u = make("t16@x", "abc123", db).await;
    let tok = u.generate_token_for::<EmailConfirmation, _>(db).unwrap();
    let u = u
        .change()
        .set(User::email, "t16-new@x")
        .update(db)
        .await
        .unwrap();
    let changed = User::find_by_token_for::<EmailConfirmation, _>(&tok, db)
        .await
        .unwrap()
        .map(|u| u.email);
    u.change()
        .set(User::email, "t16@x")
        .update(db)
        .await
        .unwrap();
    let restored = User::find_by_token_for::<EmailConfirmation, _>(&tok, db)
        .await
        .unwrap()
        .map(|u| u.email);
    json!({"changed": changed, "restored": restored})
}

/// T17 a password change ends a password reset token.
async fn t17(db: &Db) -> Value {
    let u = make("t17@x", "abc123", db).await;
    let tok = u.generate_token_for::<PasswordReset, _>(db).unwrap();
    let before = User::find_by_token_for::<PasswordReset, _>(&tok, db)
        .await
        .unwrap()
        .map(|u| u.email);
    let u = u
        .change()
        .set(User::password_digest, Some(digest_of("another")))
        .update(db)
        .await
        .unwrap();
    let fresh_token = u.generate_token_for::<PasswordReset, _>(db).unwrap();
    json!({
        "before": before,
        "after": User::find_by_token_for::<PasswordReset, _>(&tok, db).await.unwrap().map(|u| u.email),
        "fresh": User::find_by_token_for::<PasswordReset, _>(&fresh_token, db).await.unwrap().map(|u| u.email),
    })
}

/// T18 the bang finders.
async fn t18(db: &Db) -> Value {
    let u = make("t18@x", "abc123", db).await;
    let tok = u.generate_token_for::<EmailConfirmation, _>(db).unwrap();
    let bad = match User::find_by_token_for_or_fail::<EmailConfirmation, _>("nope", db).await {
        Ok(_) => Value::Null,
        Err(_) => json!("invalid_signature"),
    };
    u.destroy(db).await.unwrap();
    let gone = match User::find_by_token_for_or_fail::<EmailConfirmation, _>(&tok, db).await {
        Ok(_) => Value::Null,
        Err(e) => json!(e.label()),
    };
    json!({"bad": bad, "gone": gone})
}
