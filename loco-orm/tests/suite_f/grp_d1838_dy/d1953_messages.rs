//! D2609: the catalog's `full_messages` uses its attribute names, `%{value}` is filled by
//! `translate_with_values`, and `record_invalid_message_of` fills `%{errors}`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::error::ErrorKind;
use loco_orm::messages::Messages;
use loco_orm::prelude::*;

#[model(table_name = "d1953_posts")]
pub struct Post {
    pub id: Id<Post>,
    #[validate(presence)]
    pub title: String,
    #[validate(numericality(greater_than = 0))]
    pub views: i32,
}

#[allow(
    clippy::literal_string_with_formatting_args,
    reason = "the `%{..}` and `{port}` placeholders are literal templates, not format arguments"
)]
#[test]
fn catalog_names_values_and_record_invalid() {
    let errors = Post::new()
        .set(Post::title, "")
        .set(Post::views, -4)
        .validate()
        .unwrap_err();
    let messages = Messages::new()
        .attribute_name(Post::title, "Headline")
        .attribute_message(
            Post::views,
            &ErrorKind::GreaterThan {
                count: String::new(),
            },
            "%{attribute} (%{value}) must exceed %{count}",
        )
        .record_invalid("Oops: %{errors}");
    let translated = messages
        .translate_with_values::<Post>(&errors, |c| (c == "views").then(|| "-4".to_owned()));
    assert_eq!(
        messages.full_messages::<Post>(&translated),
        ["Headline can't be blank", "Views Views (-4) must exceed 0"]
    );
    assert_eq!(
        messages.record_invalid_message_of::<Post>(&translated),
        "Oops: Headline can't be blank, Views Views (-4) must exceed 0"
    );
    let plain = Messages::new();
    assert_eq!(
        plain.record_invalid_message_of::<Post>(&errors),
        "Validation failed: Title can't be blank, Views must be greater than 0"
    );
}
