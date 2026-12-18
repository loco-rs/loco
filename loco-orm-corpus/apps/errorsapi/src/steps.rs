//! Workload steps for the `errorsapi` app: what a validation writes into `errors`, read back as
//! `details`, `messages`, `full_messages`, `of_kind?`, under custom names and message catalogs.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::error::{ErrorKind, ValidationErrors};
use loco_orm::messages::Messages;
use loco_orm::prelude::*;
use serde_json::{json, Map, Value};

use crate::schema::*;

pub static PG: AtomicBool = AtomicBool::new(false);
pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("E01", |db| Box::pin(e01(db))),
    ("E02", |db| Box::pin(e02(db))),
    ("E03", |db| Box::pin(e03(db))),
    ("E04", |db| Box::pin(e04(db))),
    ("E05", |db| Box::pin(e05(db))),
    ("E06", |db| Box::pin(e06(db))),
    ("E07", |db| Box::pin(e07(db))),
];

fn number_or_text(s: String) -> Value {
    s.parse::<i64>().map_or_else(|_| json!(s), |n| json!(n))
}

/// `errors.details` as Rails prints it: `{"name": [{"error": "too_short", "count": 3}]}`; a message the
/// caller wrote (`add(:base, "text")`) is its own `error`.
fn details_of(errors: &ValidationErrors) -> Value {
    let mut out: Map<String, Value> = Map::new();
    for (name, kind, message, value) in errors.details_valued() {
        let mut entry = Map::new();
        entry.insert(
            "error".into(),
            if matches!(kind, ErrorKind::Custom) {
                json!(message)
            } else {
                json!(kind.code())
            },
        );
        if let Some(count) = kind.count() {
            entry.insert("count".into(), number_or_text(count));
        }
        if let Some(v) = value {
            entry.insert("value".into(), v.clone());
        }
        out.entry(name.to_string())
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .unwrap()
            .push(Value::Object(entry));
    }
    Value::Object(out)
}

fn messages_of(errors: &ValidationErrors) -> Value {
    let mut out: Map<String, Value> = Map::new();
    for (name, _, message) in errors.details() {
        out.entry(name.to_string())
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .unwrap()
            .push(json!(message));
    }
    Value::Object(out)
}

fn errors_of(result: Result<()>) -> Option<ValidationErrors> {
    match result {
        Err(Error::Validation(errors)) => Some(errors),
        _ => None,
    }
}

/// `{valid, details}` for a record.
macro_rules! details {
    ($m:expr, $db:expr) => {
        match errors_of($m.validate_with($db).await) {
            None => json!({"valid": true, "details": {}}),
            Some(e) => json!({"valid": false, "details": details_of(&e)}),
        }
    };
}

macro_rules! good {
    () => {
        Member::new()
            .set(Member::name, "carol")
            .set(Member::email, "carol@example.com")
            .set(Member::age, Some(30))
            .set(Member::role, "user")
            .set(Member::handle, "carrie")
    };
}

macro_rules! all_bad {
    () => {
        Member::new()
            .set(Member::name, "ab")
            .set(Member::email, "nope")
            .set(Member::age, Some(5))
            .set(Member::role, "boss")
            .set(Member::handle, "root")
    };
}

/// E01 `errors.details` per rule.
async fn e01(db: &Db) -> Value {
    json!({
        "valid": details!(good!(), db),
        "blank_name": details!(good!().set(Member::name, ""), db),
        "short_name": details!(good!().set(Member::name, "ab"), db),
        "long_name": details!(good!().set(Member::name, "abcdefghi"), db),
        "bad_email": details!(good!().set(Member::email, "nope"), db),
        "young": details!(good!().set(Member::age, Some(5)), db),
        "old": details!(good!().set(Member::age, Some(200)), db),
        "no_age": details!(good!().set(Member::age, None), db),
        "bad_role": details!(good!().set(Member::role, "boss"), db),
        "reserved": details!(good!().set(Member::handle, "root"), db),
        "all_bad": details!(all_bad!(), db),
    })
}

/// E02 `errors.messages` and `full_messages`.
async fn e02(db: &Db) -> Value {
    let e = errors_of(all_bad!().validate_with(db).await).unwrap();
    json!({"messages": messages_of(&e), "full_messages": e.full_messages(), "count": e.len(),
           "attributes": e.details().map(|(n, _, _)| n.to_string()).collect::<Vec<_>>()})
}

/// E03 custom attribute names.
async fn e03(db: &Db) -> Value {
    let e = errors_of(all_bad!().validate_with(db).await).unwrap();
    let names = Messages::new()
        .attribute_name(Member::name, "Full name")
        .attribute_name(Member::email, "E-mail address")
        .attribute_name(Member::age, "Years");
    let translated = names.translate::<Member>(&e);
    json!({"messages": messages_of(&translated), "full_messages": names.full_messages::<Member>(&translated)})
}

/// E04 catalog messages with `%{count}`, `%{value}`, `%{attribute}`.
async fn e04(db: &Db) -> Value {
    let e = errors_of(all_bad!().validate_with(db).await).unwrap();
    let catalog = Messages::new()
        .message(
            &ErrorKind::TooShort { count: 0 },
            "needs %{count}+ characters, got '%{value}' (%{attribute})",
        )
        .message(&ErrorKind::Inclusion, "%{value} is not a %{attribute}")
        .message(&ErrorKind::Invalid, "'%{value}' looks wrong")
        .message(
            &ErrorKind::GreaterThan {
                count: String::new(),
            },
            "%{attribute} must top %{count}, not %{value}",
        )
        .message(&ErrorKind::Exclusion, "%{value} is taken by the system")
        .attribute_name(Member::name, "Name given");
    let translated = catalog.translate::<Member>(&e);
    json!({"messages": messages_of(&translated), "full_messages": catalog.full_messages::<Member>(&translated)})
}

/// E05 the rule's own message, with `%{value}` / `%{count}`.
async fn e05(db: &Db) -> Value {
    let bad = Custom::new()
        .set(Custom::name, "ab")
        .set(Custom::role, "boss")
        .set(Custom::handle, "x");
    let e = errors_of(bad.validate_with(db).await).unwrap();
    let ok = Custom::new()
        .set(Custom::name, "carol")
        .set(Custom::role, "user")
        .set(Custom::handle, "xyz");
    json!({"details": details_of(&e), "messages": messages_of(&e), "full_messages": e.full_messages(),
           "valid": errors_of(ok.validate_with(db).await).is_none()})
}

/// E06 `of_kind?` / `where` / `added?` on errors a validation wrote.
async fn e06(db: &Db) -> Value {
    let e = errors_of(all_bad!().validate_with(db).await).unwrap();
    json!({
        "of_kind_too_short": e.of_kind(Member::name, "too_short"),
        "of_kind_blank": e.of_kind(Member::name, "blank"),
        "of_kind_invalid": e.of_kind(Member::email, "invalid"),
        "added_with_count": e.has_kind(Member::name, &ErrorKind::TooShort { count: 3 }),
        "added_wrong_count": e.has_kind(Member::name, &ErrorKind::TooShort { count: 4 }),
        "added_message": e.added_message(Member::email, "is invalid"),
        "where_name": e.kinds_on(Member::name).map(|k| k.code()).collect::<Vec<_>>(),
        "where_role": e.kinds_on(Member::role).map(|k| k.code()).collect::<Vec<_>>(),
        "where_age": e.kinds_on(Member::age).map(|k| k.code()).collect::<Vec<_>>(),
    })
}

/// E07 an error on `base` from a model-level validator.
async fn e07(db: &Db) -> Value {
    let spam = good!().set(Member::name, "spam");
    let e = errors_of(spam.validate_with(db).await).unwrap();
    let both = errors_of(
        good!()
            .set(Member::name, "spam")
            .set(Member::age, Some(5))
            .validate_with(db)
            .await,
    )
    .unwrap();
    json!({"details": details_of(&e), "messages": messages_of(&e), "full_messages": e.full_messages(),
           "both_full": both.full_messages(), "both_details": details_of(&both)})
}
