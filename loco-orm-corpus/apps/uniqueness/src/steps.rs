//! Workload steps for the `uniqueness` app: `validates uniqueness` with scope, case sensitivity,
//! conditions, contexts and `allow_nil`, the `errors.details` shape, and the unique-index race.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use serde_json::{json, Map, Value};

use crate::schema::*;

pub static PG: AtomicBool = AtomicBool::new(false);
pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("U01", |db| Box::pin(u01(db))),
    ("U02", |db| Box::pin(u02(db))),
    ("U03", |db| Box::pin(u03(db))),
    ("U04", |db| Box::pin(u04(db))),
    ("U05", |db| Box::pin(u05(db))),
    ("U06", |db| Box::pin(u06(db))),
    ("U07", |db| Box::pin(u07(db))),
];

/// `{valid, details, messages}` as Rails' `errors.details` / `errors.messages` print them.
fn check(result: Result<()>) -> Value {
    match result {
        Ok(()) => json!({"valid": true, "details": {}, "messages": {}}),
        Err(Error::Validation(errors)) => {
            let mut details: Map<String, Value> = Map::new();
            let mut messages: Map<String, Value> = Map::new();
            for (name, kind, message, value) in errors.details_valued() {
                details
                    .entry(name.to_string())
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .unwrap()
                    .push(match value {
                        Some(v) => json!({"error": kind.code(), "value": v}),
                        None => json!({"error": kind.code()}),
                    });
                messages
                    .entry(name.to_string())
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .unwrap()
                    .push(json!(message));
            }
            json!({"valid": false, "details": details, "messages": messages})
        }
        Err(other) => json!({"error": other.label()}),
    }
}

struct P {
    email: &'static str,
    org: i64,
    handle: &'static str,
    nick: &'static str,
    code: Option<&'static str>,
    race_key: Option<&'static str>,
}

impl P {
    const fn new() -> Self {
        Self {
            email: "new@example.com",
            org: 9,
            handle: "new",
            nick: "New",
            code: None,
            race_key: None,
        }
    }
}

macro_rules! fresh {
    ($model:ident, $p:expr) => {{
        let p = $p;
        $model::new()
            .set($model::email, p.email)
            .set($model::org, p.org)
            .set($model::handle, p.handle)
            .set($model::nick, p.nick)
            .set($model::code, p.code.map(str::to_string))
            .set($model::race_key, p.race_key.map(str::to_string))
    }};
}

/// U01 plain `uniqueness: true`: a duplicate, a fresh value, the record itself, a change to a taken value, case.
async fn u01(db: &Db) -> Value {
    let bob = ByEmail::find(Id::new(2), db).await.unwrap();
    json!({
        "duplicate": check(fresh!(ByEmail, P { email: "ann@example.com", ..P::new() }).validate_with(db).await),
        "fresh": check(fresh!(ByEmail, P::new()).validate_with(db).await),
        "self_update": check(ByEmail::find(Id::new(1), db).await.unwrap().change().validate_with(db).await),
        "changed_to_taken": check(bob.change().set(ByEmail::email, "ann@example.com").validate_with(db).await),
        "case_differs": check(fresh!(ByEmail, P { email: "ANN@example.com", ..P::new() }).validate_with(db).await),
    })
}

/// U02 `scope: :org`.
async fn u02(db: &Db) -> Value {
    json!({
        "same_org": check(fresh!(ByHandle, P { handle: "ann", org: 1, ..P::new() }).validate_with(db).await),
        "other_org": check(fresh!(ByHandle, P { handle: "ann", org: 3, ..P::new() }).validate_with(db).await),
        "taken_elsewhere": check(fresh!(ByHandle, P { handle: "bob", org: 2, ..P::new() }).validate_with(db).await),
        "existing": check(ByHandle::find(Id::new(3), db).await.unwrap().change().validate_with(db).await),
    })
}

/// U03 `case_sensitive: false`.
async fn u03(db: &Db) -> Value {
    json!({
        "same_case": check(fresh!(ByNick, P { nick: "Annie", ..P::new() }).validate_with(db).await),
        "other_case": check(fresh!(ByNick, P { nick: "annie", ..P::new() }).validate_with(db).await),
        "upper": check(fresh!(ByNick, P { nick: "ANNIE", ..P::new() }).validate_with(db).await),
        "fresh": check(fresh!(ByNick, P { nick: "Zed", ..P::new() }).validate_with(db).await),
        "unicode": check(fresh!(ByNick, P { nick: "annIE", ..P::new() }).validate_with(db).await),
    })
}

/// U04 `allow_nil`.
async fn u04(db: &Db) -> Value {
    json!({
        "taken": check(fresh!(ByCode, P { code: Some("c1"), ..P::new() }).validate_with(db).await),
        "nil_code": check(fresh!(ByCode, P::new()).validate_with(db).await),
        "two_nils": check(fresh!(ByCode, P { email: "x@example.com", ..P::new() }).validate_with(db).await),
        "fresh": check(fresh!(ByCode, P { code: Some("c9"), ..P::new() }).validate_with(db).await),
    })
}

/// U05 `conditions:`: only rows that match count.
async fn u05(db: &Db) -> Value {
    json!({
        "among_active": check(fresh!(ByActive, P { handle: "ann", ..P::new() }).validate_with(db).await),
        "only_inactive": check(fresh!(ByActive, P { handle: "bob", ..P::new() }).validate_with(db).await),
        "inactive_dup": check(ByActive::find(Id::new(3), db).await.unwrap().change().set(ByActive::handle, "ann").validate_with(db).await),
    })
}

/// U06 `on: :create`: runs on a new record, not on an update.
async fn u06(db: &Db) -> Value {
    let existing = OnCreate::find(Id::new(2), db).await.unwrap();
    json!({
        "on_create_new": check(fresh!(OnCreate, P { email: "ann@example.com", ..P::new() }).validate_with(db).await),
        "on_create_update": check(existing.change().set(OnCreate::email, "ann@example.com").validate_with(db).await),
    })
}

/// U07 the race: no validation rule, the unique index refuses the second insert.
async fn u07(db: &Db) -> Value {
    let first = fresh!(
        Raced,
        P {
            email: "r1@example.com",
            race_key: Some("k1"),
            ..P::new()
        }
    )
    .create(db)
    .await;
    let second = fresh!(
        Raced,
        P {
            email: "r2@example.com",
            race_key: Some("k1"),
            ..P::new()
        }
    )
    .create(db)
    .await;
    json!({
        "first": first.is_ok(),
        "error": match &second { Ok(_) => json!("ok"), Err(e) => json!(e.label()) },
        "message_has_column": second.as_ref().err().is_some_and(|e| e.to_string().contains("race_key")),
    })
}
