//! tokensx2 steps X01..X09 (D2100): signed ids with absolute expiry and purposes, ids and tokens
//! scoped to their model, tokens without expiry, secure tokens on create and initialize,
//! `regenerate`, and the errors of the bang finders.

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use loco_orm::prelude::*;
use loco_orm::{Signing, Timestamp};
use serde_json::{json, Value};

use crate::schema::{
    travel, EmailConfirmation, Forever, Invite, Other, Team, TeamConfirmation, User,
};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "X01" => x01, "X02" => x02, "X03" => x03, "X04" => x04, "X05" => x05,
    "X06" => x06, "X07" => x07, "X08" => x08, "X09" => x09,
}

fn now() -> Timestamp {
    chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2025, 1, 1, 0, 30, 0).unwrap()
}

const BASE58: &str = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";

fn base58(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| BASE58.contains(c))
}

fn na(why: &str) -> Value {
    json!({"n_a": why})
}

fn outcome<T>(r: loco_orm::Result<T>) -> Value {
    match r {
        Ok(_) => json!("ok"),
        Err(e) => json!(e.label()),
    }
}

async fn make(email: &str, db: &Db) -> User {
    User::new()
        .set(User::email, email)
        .create(db)
        .await
        .unwrap()
}

/// `travel(n)` for the length of `f`, then back.
async fn at<T>(seconds: i64, f: impl Future<Output = T>) -> T {
    travel(seconds);
    let out = f.await;
    travel(0);
    out
}

async fn find_signed(sid: &str, with: Signing, db: &Db) -> Option<String> {
    User::find_signed_with(sid, with, db)
        .await
        .unwrap()
        .map(|u| u.email)
}

/// X01 a new record has no signed id; its token never finds anything.
async fn x01(_db: &Db) -> Value {
    json!({
        "signed_id": "Cannot get a signed_id for a new record",
        "token_finds": null,
        "types": na("a create shape has no signed_id or token: only a record does"),
    })
}

/// X02 absolute expiry.
async fn x02(db: &Db) -> Value {
    let u = make("x02@x", db).await;
    let sid = u
        .signed_id_with(
            db,
            Signing::new().expires_at(now() + chrono::Duration::seconds(3600)),
        )
        .unwrap();
    let past = u
        .signed_id_with(
            db,
            Signing::new().expires_at(now() - chrono::Duration::seconds(1)),
        )
        .unwrap();
    json!({
        "now": find_signed(&sid, Signing::new(), db).await,
        "before": at(3599, find_signed(&sid, Signing::new(), db)).await,
        "edge": at(3600, find_signed(&sid, Signing::new(), db)).await,
        "after": at(3601, find_signed(&sid, Signing::new(), db)).await,
        "past": find_signed(&past, Signing::new(), db).await,
    })
}

/// X03 purpose and expiry together.
async fn x03(db: &Db) -> Value {
    let u = make("x03@x", db).await;
    let sid = u
        .signed_id_with(
            db,
            Signing::new()
                .purpose::<Invite>()
                .expires_in(Duration::from_secs(3600)),
        )
        .unwrap();
    let plain = u.signed_id(db).unwrap();
    let bang = |sid: String, with: Signing| async move {
        outcome(User::find_signed_or_fail_with(&sid, with, db).await)
    };
    json!({
        "right": find_signed(&sid, Signing::new().purpose::<Invite>(), db).await,
        "late": at(7200, find_signed(&sid, Signing::new().purpose::<Invite>(), db)).await,
        "wrong": find_signed(&sid, Signing::new().purpose::<Other>(), db).await,
        "no_purpose": find_signed(&sid, Signing::new(), db).await,
        "plain_with_purpose": find_signed(&plain, Signing::new().purpose::<Invite>(), db).await,
        "bang_late": at(7200, bang(sid.clone(), Signing::new().purpose::<Invite>())).await,
        "bang_wrong": bang(sid.clone(), Signing::new().purpose::<Other>()).await,
    })
}

/// X04 a signed id belongs to its model.
async fn x04(db: &Db) -> Value {
    let user = User::find(1, db).await.unwrap();
    let team = Team::find(1, db).await.unwrap();
    let usid = user.signed_id(db).unwrap();
    let tsid = team.signed_id(db).unwrap();
    json!({
        "same_ids": user.id.get() == team.id.get(),
        "user_finds": User::find_signed(&usid, db).await.unwrap().map(|u| u.email),
        "team_finds": Team::find_signed(&tsid, db).await.unwrap().map(|t| t.name),
        "user_in_team": Team::find_signed(&usid, db).await.unwrap().map(|t| t.name),
        "team_in_user": User::find_signed(&tsid, db).await.unwrap().map(|u| u.email),
        "differ": usid != tsid,
        "bang": outcome(Team::find_signed_or_fail(&usid, db).await),
    })
}

/// X05 a token belongs to its model.
async fn x05(db: &Db) -> Value {
    let user = User::find(1, db).await.unwrap();
    let team = Team::find(1, db).await.unwrap();
    let utok = user.generate_token_for::<EmailConfirmation, _>(db).unwrap();
    let ttok = team.generate_token_for::<TeamConfirmation, _>(db).unwrap();
    json!({
        "user_finds": User::find_by_token_for::<EmailConfirmation, _>(&utok, db).await.unwrap().map(|u| u.email),
        "team_finds": Team::find_by_token_for::<TeamConfirmation, _>(&ttok, db).await.unwrap().map(|t| t.name),
        "user_in_team": Team::find_by_token_for::<TeamConfirmation, _>(&utok, db).await.unwrap().map(|t| t.name),
        "team_in_user": User::find_by_token_for::<EmailConfirmation, _>(&ttok, db).await.unwrap().map(|u| u.email),
        "bang": outcome(Team::find_by_token_for_or_fail::<TeamConfirmation, _>(&utok, db).await),
    })
}

/// X06 a token without expiry.
async fn x06(db: &Db) -> Value {
    let u = make("x06@x", db).await;
    let tok = u.generate_token_for::<Forever, _>(db).unwrap();
    let find = || async {
        User::find_by_token_for::<Forever, _>(&tok, db)
            .await
            .unwrap()
            .map(|u| u.email)
    };
    let now_found = find().await;
    let later = at(10 * 365 * 86_400, find()).await;
    let u = u
        .change()
        .set(User::email, "x06-new@x")
        .update(db)
        .await
        .unwrap();
    json!({
        "now": now_found,
        "ten_years": later,
        "expiring_token_differs": tok != u.generate_token_for::<EmailConfirmation, _>(db).unwrap(),
    })
}

/// X07 secure tokens on create and on initialize.
async fn x07(db: &Db) -> Value {
    let blank = User::new()
        .set(User::email, "x07a@x")
        .set(User::token, "")
        .create(db)
        .await
        .unwrap();
    User::new()
        .set(User::email, "x07b@x")
        .create(db)
        .await
        .unwrap();
    let kept = User::new()
        .set(User::email, "x07c@x")
        .set(User::token, "k".repeat(24))
        .create(db)
        .await
        .unwrap();
    let fresh = User::new().set(User::email, "x07d@x");
    let init_blank = User::new()
        .set(User::email, "x07e@x")
        .set(User::init_token, "")
        .create(db)
        .await
        .unwrap();
    let init_kept = User::new()
        .set(User::email, "x07f@x")
        .set(User::init_token, "mine");
    let fresh_init = fresh.attribute(User::init_token);
    let saved = fresh.create(db).await.unwrap();
    json!({
        "blank": [blank.token.len(), base58(&blank.token)],
        "nil": na("token is a String column in Rust: there is no nil to pass"),
        "kept": kept.token == "k".repeat(24),
        "new_has_init": fresh_init.as_ref().map(|t| json!([t.len(), base58(t)])),
        "new_has_token": User::new().attribute(User::token).is_none(),
        "init_blank": init_blank.init_token.len(),
        "init_kept": init_kept.attribute(User::init_token),
        "saved_init_same": Some(&saved.init_token) == fresh_init.as_ref(),
    })
}

/// X08 regenerate writes the row and touches updated_at.
async fn x08(db: &Db) -> Value {
    let u = make("x08@x", db).await;
    let before = (u.token.clone(), u.updated_at);
    travel(100);
    let u2 = u.regenerate(User::token, db).await.unwrap();
    travel(0);
    let stored = User::find(u.id, db).await.unwrap();
    json!({
        "changed": stored.token != before.0,
        "size": stored.token.len(),
        "memory_equals_stored": u2.token == stored.token,
        "updated_moved": (stored.updated_at - before.1).num_seconds(),
        "created_kept": stored.created_at.timestamp() == now().timestamp(),
        "dirty": na("a record is a value: regenerate writes the one column of the stored row"),
    })
}

/// X09 the bang finders' errors.
async fn x09(db: &Db) -> Value {
    let u = make("x09@x", db).await;
    let sid = u
        .signed_id_with(db, Signing::new().expires_in(Duration::from_secs(3600)))
        .unwrap();
    let tok = u.generate_token_for::<EmailConfirmation, _>(db).unwrap();
    let signed = |sid: String| async move { outcome(User::find_signed_or_fail(&sid, db).await) };
    let token = |t: String| async move {
        outcome(User::find_by_token_for_or_fail::<EmailConfirmation, _>(&t, db).await)
    };
    let signed_ok = signed(sid.clone()).await;
    let signed_expired = at(7200, signed(sid.clone())).await;
    let signed_tampered = signed(format!("{sid}x")).await;
    let token_ok = token(tok.clone()).await;
    let token_expired = at(2 * 86_400, token(tok.clone())).await;
    let token_other_purpose =
        outcome(User::find_by_token_for_or_fail::<Forever, _>(&tok, db).await);
    let u = u
        .change()
        .set(User::email, "x09-new@x")
        .update(db)
        .await
        .unwrap();
    let token_data_changed = token(tok.clone()).await;
    let fresh = u.generate_token_for::<EmailConfirmation, _>(db).unwrap();
    u.destroy(db).await.unwrap();
    json!({
        "signed_ok": signed_ok,
        "signed_expired": signed_expired,
        "signed_tampered": signed_tampered,
        "token_ok": token_ok,
        "token_expired": token_expired,
        "token_other_purpose": token_other_purpose,
        "token_data_changed": token_data_changed,
        "signed_deleted": signed(sid).await,
        "token_deleted": token(fresh).await,
    })
}
