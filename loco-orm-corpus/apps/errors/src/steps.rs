//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::error::{ErrorKind, ValidationErrors};
use loco_orm::exec::TxOptions;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;
use serde_json::{json, Map, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("E01", |db| Box::pin(e01(db))),
    ("E02", |db| Box::pin(e02(db))),
    ("E03", |db| Box::pin(e03(db))),
    ("E04", |db| Box::pin(e04(db))),
    ("E05", |db| Box::pin(e05(db))),
    ("E06", |db| Box::pin(e06(db))),
    ("E07", |db| Box::pin(e07(db))),
    ("E08", |db| Box::pin(e08(db))),
    ("E09", |db| Box::pin(e09(db))),
];

/// The errors the first steps work on: Rails `errors.add(:title, :blank)` and the rest.
fn sample() -> ValidationErrors {
    let mut e = ValidationErrors::new();
    e.add_kind(Post::title, ErrorKind::Blank);
    e.add_kind(Post::title, ErrorKind::TooLong { count: 5 });
    e.add_kind(Post::title, ErrorKind::Invalid);
    e.add(Post::title, "custom text");
    e.add_base("base", "base message");
    e.add_kind(Post::code, ErrorKind::Taken);
    e
}

/// Rails `errors.details`: attribute => [{error: type, ..options}].
fn details(e: &ValidationErrors) -> Value {
    let mut out: Map<String, Value> = Map::new();
    for (name, kind, message) in e.details() {
        let mut item = Map::new();
        // Rails keeps a message string as the error "type".
        let error = if matches!(kind, ErrorKind::Custom) {
            message.to_owned()
        } else {
            kind.code().to_owned()
        };
        item.insert("error".into(), json!(error));
        if let Some(count) = kind.count() {
            item.insert("count".into(), json!(count.parse::<i64>().unwrap_or(0)));
        }
        out.entry(name.to_owned())
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .unwrap()
            .push(Value::Object(item));
    }
    Value::Object(out)
}

fn messages(e: &ValidationErrors) -> Vec<Value> {
    e.details().map(|(n, _, m)| json!([n, m])).collect()
}

/// E01 `add` with types and options, messages, full messages, details.
async fn e01(_db: &Db) -> Value {
    let e = sample();
    json!({"messages": messages(&e), "full_messages": e.full_messages(), "details": details(&e),
           "count": e.len()})
}

/// E02 `where`, `of_kind?`, `added?`.
async fn e02(_db: &Db) -> Value {
    let e = sample();
    json!({
        "where_title": e.kinds_on(Post::title).count(),
        "where_title_blank": e.kinds_on(Post::title).filter(|k| k.code() == "blank").count(),
        "of_kind_too_long": e.of_kind(Post::title, "too_long"),
        "of_kind_taken_title": e.of_kind(Post::title, "taken"),
        "added_too_long_5": e.has_kind(Post::title, &ErrorKind::TooLong { count: 5 }),
        "added_too_long_6": e.has_kind(Post::title, &ErrorKind::TooLong { count: 6 }),
        "added_custom": e.added_message(Post::title, "custom text"),
        "added_blank": e.has_kind(Post::title, &ErrorKind::Blank),
    })
}

/// E03 `delete`.
async fn e03(_db: &Db) -> Value {
    let mut e = sample();
    let blank = e.delete_kind(Post::title, &ErrorKind::Blank);
    let after_blank = messages(&e);
    let all_title = e.delete(Post::title);
    let none = e.delete(Post::qty);
    json!({"deleted_blank": blank, "after_blank": after_blank, "deleted_title": all_title,
           "deleted_missing": none, "left": messages(&e)})
}

/// E04 `full_messages_for`.
async fn e04(_db: &Db) -> Value {
    let e = sample();
    json!({"title": e.full_messages_for(Post::title), "code": e.full_messages_for(Post::code),
           "qty": e.full_messages_for(Post::qty),
           "on_title": e.on(Post::title).to_vec()})
}

/// E05 `import` with an attribute override, `merge!`.
async fn e05(_db: &Db) -> Value {
    let mut other = ValidationErrors::new();
    other.add_kind(Post::title, ErrorKind::Blank);
    other.add(Post::code, "other text");
    let mut e = ValidationErrors::new();
    e.add_kind(Post::qty, ErrorKind::Invalid);
    e.import(&other, 0, Some("tag"));
    let after_import = messages(&e);
    e.merge(&other);
    json!({"after_import": after_import, "after_merge": messages(&e), "details": details(&e)})
}

/// E06 `generate_message` for the default keys.
async fn e06(_db: &Db) -> Value {
    let kinds: [(&str, ErrorKind); 15] = [
        ("blank", ErrorKind::Blank),
        ("present", ErrorKind::Present),
        ("accepted", ErrorKind::Accepted),
        ("too_short", ErrorKind::TooShort { count: 3 }),
        ("too_short_1", ErrorKind::TooShort { count: 1 }),
        ("too_long", ErrorKind::TooLong { count: 3 }),
        ("wrong_length", ErrorKind::WrongLength { count: 3 }),
        (
            "greater_than_or_equal_to",
            ErrorKind::GreaterThanOrEqualTo { count: "2".into() },
        ),
        (
            "less_than_or_equal_to",
            ErrorKind::LessThanOrEqualTo { count: "9".into() },
        ),
        ("inclusion", ErrorKind::Inclusion),
        ("exclusion", ErrorKind::Exclusion),
        ("invalid", ErrorKind::Invalid),
        ("taken", ErrorKind::Taken),
        ("required", ErrorKind::Required),
        ("not_a_number", ErrorKind::NotANumber { value: None }),
    ];
    let mut out = Map::new();
    for (key, kind) in kinds {
        out.insert(key.to_owned(), json!(kind.message()));
    }
    Value::Object(out)
}

/// E07 a custom message with `%{attribute}` and `%{count}` filled in.
async fn e07(_db: &Db) -> Value {
    let mut e = ValidationErrors::new();
    e.add_kind_with(
        Post::title,
        ErrorKind::TooLong { count: 4 },
        "needs %{attribute} of at most %{count}",
    );
    e.add_kind_with(Post::code, ErrorKind::Blank, "%{attribute} is required");
    json!({"messages": messages(&e), "full_messages": e.full_messages(), "details": details(&e)})
}

/// The label of what a statement raised.
fn label<T>(out: Result<T>) -> String {
    out.map(|_| "ok".to_owned())
        .unwrap_or_else(|e| e.label().to_owned())
}

/// E08 the class every database constraint maps to.
async fn e08(_db: &Db) -> Value {
    let not_null = raw::execute(
        "INSERT INTO posts (title, code, qty, owner_id, tag, small) VALUES (NULL, 'n1', 1, 1, 'tag', 1)",
    )
    .run()
    .await;
    let unique = Post::new()
        .set(Post::title, "t")
        .set(Post::code, "c1")
        .set(Post::owner_id, Id::new(1))
        .set(Post::tag, "tag")
        .create()
        .await;
    let foreign = Post::new()
        .set(Post::title, "t")
        .set(Post::code, "c2")
        .set(Post::owner_id, Id::new(999))
        .set(Post::tag, "tag")
        .create()
        .await;
    let check = Post::new()
        .set(Post::title, "t")
        .set(Post::code, "c3")
        .set(Post::qty, -1)
        .set(Post::owner_id, Id::new(1))
        .set(Post::tag, "tag")
        .create()
        .await;
    let too_long = Post::new()
        .set(Post::title, "t")
        .set(Post::code, "c4")
        .set(Post::owner_id, Id::new(1))
        .set(Post::tag, "toolong")
        .create()
        .await;
    let range = raw::execute(
        "INSERT INTO posts (title, code, owner_id, tag, small) VALUES ('t', 'c5', 1, 'tag', 4294967296)",
    )
    .run()
    .await;
    json!({"not_null": label(not_null), "unique": label(unique), "foreign_key": label(foreign),
           "check": label(check), "too_long": label(too_long), "out_of_range": label(range)})
}

/// E09 a lock wait that runs out (PostgreSQL; SQLite has no row locks).
async fn e09(db: &Db) -> Value {
    if db.dialect() == Dialect::Sqlite {
        return json!("n/a");
    }
    let held = db
        .transaction::<_, _, Error>(async |holder| {
            Post::filter(Post::id.eq(Id::new(1)))
                .lock()
                .one()
                .on(holder)
                .await?;
            let other = db.clone();
            let waiter = tokio::spawn(async move {
                other
                    .transaction_with::<_, (), Error>(
                        TxOptions::new().lock_timeout(std::time::Duration::from_millis(200)),
                        async |tx| {
                            Post::filter(Post::id.eq(Id::new(1)))
                                .lock()
                                .one()
                                .on(tx)
                                .await?;
                            Ok(())
                        },
                    )
                    .await
            });
            Ok(waiter.await.unwrap())
        })
        .await
        .unwrap();
    json!({"waiter": label(held)})
}
