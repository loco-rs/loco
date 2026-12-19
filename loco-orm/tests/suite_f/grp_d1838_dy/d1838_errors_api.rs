//! D1838: the `ActiveModel::Errors` surface that was missing: `delete`, `full_messages_for`,
//! `of_kind?`, `added?` with a message, `import`, `merge!` (the corpus app `errors` compares them
//! with Rails on both dialects).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::error::{ErrorKind, ValidationErrors};
use loco_orm::prelude::*;

#[model(table_name = "d1838_ea")]
pub struct Item {
    pub id: Id<Item>,
    pub title: String,
    pub code: String,
}

fn sample() -> ValidationErrors {
    let mut e = ValidationErrors::new();
    e.add_kind(Item::title, ErrorKind::Blank);
    e.add_kind(Item::title, ErrorKind::TooLong { count: 5 });
    e.add(Item::title, "custom text");
    e.add_kind(Item::code, ErrorKind::Taken);
    e
}

#[test]
fn delete_and_queries() {
    let mut e = sample();
    assert!(e.of_kind(Item::title, "too_long"));
    assert!(!e.of_kind(Item::title, "taken"));
    assert!(e.added_message(Item::title, "custom text"));
    assert_eq!(
        e.full_messages_for(Item::title),
        [
            "Title can't be blank",
            "Title is too long (maximum is 5 characters)",
            "Title custom text"
        ]
    );
    assert_eq!(
        e.delete_kind(Item::title, &ErrorKind::Blank),
        ["can't be blank"]
    );
    assert_eq!(e.len(), 3);
    assert_eq!(e.delete(Item::title).len(), 2);
    assert!(e.delete(Item::title).is_empty());
    assert_eq!(e.full_messages(), ["Code has already been taken"]);
}

#[test]
fn import_and_merge() {
    let other = sample();
    let mut e = ValidationErrors::new();
    assert!(e.import(&other, 0, Some("code")));
    assert!(!e.import(&other, 9, None));
    assert_eq!(e.full_messages(), ["Code can't be blank"]);
    e.merge(&other);
    assert_eq!(e.len(), 5);
    // a message the caller wrote stays the caller's
    assert!(e.added_message(Item::title, "custom text"));
}
