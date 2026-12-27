//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::error::{ErrorKind, ValidationErrors};
use loco_orm::messages::Messages;
use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("E01", |db| Box::pin(e01(db))),
    ("E02", |db| Box::pin(e02(db))),
    ("E03", |db| Box::pin(e03(db))),
    ("E04", |db| Box::pin(e04(db))),
    ("E05", |db| Box::pin(e05(db))),
];

fn broken(title: &str, views: i32) -> ValidationErrors {
    Post::new()
        .set(Post::title, title)
        .set(Post::views, views)
        .validate()
        .unwrap_err()
}

fn on<C: loco_orm::error::ErrorKey>(errors: &ValidationErrors, column: C) -> Vec<String> {
    errors.on(column).map(|m| m.to_owned()).collect()
}

/// E01 human names.
async fn e01(_db: &Db) -> Value {
    let none = Messages::new();
    let custom = Messages::new()
        .attribute_name(Post::title, "Headline")
        .model_name::<Post>("Article");
    json!({
        "default": [none.human_attribute_name(Post::title), none.human_attribute_name(Post::views), none.human_model_name::<Post>()],
        "custom": [custom.human_attribute_name(Post::title), custom.human_attribute_name(Post::views), custom.human_model_name::<Post>()],
    })
}

/// E02 the lookup order.
async fn e02(_db: &Db) -> Value {
    let messages = Messages::new()
        .attribute_message(Post::title, &ErrorKind::Blank, "needs a headline")
        .model_message::<Post>(&ErrorKind::TooShort { count: 0 }, "short at %{count}")
        .message(
            &ErrorKind::GreaterThan {
                count: String::new(),
            },
            "needs more than %{count}",
        )
        .default_message(&ErrorKind::NotANumber { value: None }, "is not numeric");
    let p = messages.translate::<Post>(&broken("", -1));
    let q = messages.translate::<Post>(&broken("ab", 0));
    let short_nil = [on(&q, Post::title), on(&q, Post::views)].concat();
    json!({"blank_and_short": on(&p, Post::title), "views": on(&p, Post::views), "short_nil": short_nil})
}

/// E03 full messages with attribute names.
async fn e03(_db: &Db) -> Value {
    let messages = Messages::new()
        .attribute_name(Post::title, "Headline")
        .attribute_name(Post::views, "Hits");
    let errors = messages.translate::<Post>(&broken("", -1));
    json!({"full": messages.full_messages::<Post>(&errors)})
}

/// E04 `errors.messages.record_invalid`.
async fn e04(_db: &Db) -> Value {
    let messages = Messages::new().record_invalid("Oops: %{errors}");
    json!({"text": messages.record_invalid_message_of::<Post>(&broken("", 1))})
}

/// E05 interpolation.
async fn e05(_db: &Db) -> Value {
    let messages = Messages::new()
        .attribute_name(Post::title, "Headline")
        .attribute_message(
            Post::title,
            &ErrorKind::TooShort { count: 0 },
            "%{attribute} has under %{count} letters",
        )
        .attribute_message(
            Post::views,
            &ErrorKind::GreaterThan {
                count: String::new(),
            },
            "%{attribute} (%{value}) must exceed %{count}",
        );
    let p = messages.translate_with_values::<Post>(&broken("abc", -4), |column| {
        (column == "views").then(|| "-4".to_owned())
    });
    json!({"title": on(&p, Post::title), "views": on(&p, Post::views)})
}
