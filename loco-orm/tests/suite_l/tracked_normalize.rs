//! `Tracked` and `normalize` (Rails `ActiveModel::Attributes::Normalization`), and attribute
//! methods by name, without a database.
#![allow(
    clippy::unnecessary_wraps,
    reason = "the callback or column type gives the signature"
)]

use loco_orm::prelude::*;
use loco_orm::write::tracked::{AttributeMethods, Tracked};

/// A function that shows how often it ran.
fn exclaim(value: String) -> Option<String> {
    Some(value + "!")
}

#[model(
    primary_key = none,
    alias_attribute(heading = "title", heading = "title")
)]
pub struct Notice {
    #[column(normalize = exclaim)]
    #[validate(length(maximum = 4))]
    pub title: Option<String>,
    pub size: Option<i32>,
}

fn notice() -> Tracked<Notice> {
    Tracked::new(Notice {
        title: Some("a".to_owned()),
        size: Some(2),
    })
}

fn title(notice: &Tracked<Notice>) -> &str {
    notice.title.as_deref().unwrap()
}

#[test]
fn an_assigned_value_is_normalized_once() {
    let mut n = notice();
    n.validate().unwrap();
    assert_eq!(title(&n), "a", "a loaded value is left alone");
    n.set(Notice::title, "b");
    n.validate().unwrap();
    n.validate().unwrap();
    assert_eq!(title(&n), "b!");
    assert_eq!(n.changed_names(), ["title"]);
}

#[test]
fn a_change_in_place_is_normalized_by_validate() {
    let mut n = notice();
    n.title = Some("b".to_owned());
    assert_eq!(title(&n), "b");
    n.validate().unwrap();
    n.validate().unwrap();
    assert_eq!(title(&n), "b!");
    n.title = Some("long".to_owned());
    assert!(n.validate().is_err(), "the rules see the normalized value");
    n.restore(Notice::title);
    n.validate().unwrap();
    assert_eq!(title(&n), "a");
    n.normalize_attribute(Notice::title);
    assert_eq!(title(&n), "a!");
}

#[test]
fn normalize_value_for_needs_no_record() {
    let value = Notice::normalize_value_for(Notice::title, "x");
    assert_eq!(value.as_deref(), Some("x!"));
    assert_eq!(Notice::normalize_value_for(Notice::title, None), None);
    assert_eq!(Notice::normalize_value_for(Notice::size, 6), Some(6));
}

#[test]
fn attribute_methods_read_any_type_and_take_names_apart() {
    let methods = AttributeMethods::<Notice>::new()
        .suffix("_changed?", std::sync::Arc::new(|_, _| true.into()));
    let n = notice();
    assert_eq!(methods.call(&n, "size", &[]).unwrap(), 2);
    assert_eq!(methods.call(&n, "heading", &[]).unwrap(), "a");
    assert_eq!(methods.patterns(), [("", "_changed?")]);
    let found = methods.match_name("heading_changed?").unwrap();
    assert_eq!(found.attr_name, "title");
    assert_eq!(found.proxy_target, "attribute_changed?");
    assert_eq!(methods.match_name("title"), None);
}

#[test]
fn an_alias_declared_twice_is_one_alias() {
    assert_eq!(Notice::ALIASES, [("heading", "title")]);
}
