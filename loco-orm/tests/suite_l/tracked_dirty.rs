//! `Tracked`: the changes of a record changed in place (Rails `ActiveModel::Dirty`), without a
//! database.
#![allow(
    clippy::unnecessary_wraps,
    reason = "the callback or column type gives the signature"
)]

use loco_orm::prelude::*;
use loco_orm::types::{Attr, AttributeInput, IntegerAttr};
use loco_orm::write::tracked::Tracked;

#[model(primary_key = none)]
pub struct Signup {
    pub name: Option<String>,
    pub color: Option<String>,
    pub size: Option<Attr<IntegerAttr<i64>>>,
    #[transient]
    pub note: Option<String>,
}

fn signup() -> Tracked<Signup> {
    Tracked::new(Signup {
        name: Some("Ann".to_owned()),
        color: None,
        size: None,
        note: None,
    })
}

fn text(value: &str) -> Option<String> {
    Some(value.to_owned())
}

#[test]
fn applied_changes_become_the_previous_ones() {
    let mut s = signup();
    assert!(!s.changed());
    assert!(s.previous_changes().is_empty());
    s.color = text("red");
    s.name = text("Bo");
    assert_eq!(s.changed_names(), ["name", "color"]);
    assert_eq!(
        s.attribute_change(Signup::name),
        Some((text("Ann"), text("Bo")))
    );
    s.changes_applied();
    assert!(!s.changed());
    assert_eq!(s.original().name, text("Bo"));

    s.name = text("Cy");
    assert_eq!(
        s.attribute_previous_change(Signup::name),
        Some((text("Ann"), text("Bo")))
    );
    assert!(s.attribute_previously_changed(Signup::color));
    assert!(!s.attribute_previously_changed(Signup::size));
    assert_eq!(
        s.attribute_change(Signup::name),
        Some((text("Bo"), text("Cy")))
    );

    s.clear_changes();
    assert!(!s.changed());
    assert!(s.previous_changes().is_empty());
    assert_eq!(s.name, text("Cy"));
}

#[test]
fn restore_puts_the_original_value_back() {
    let mut s = signup();
    s.name = text("Bo");
    s.color = text("red");
    s.note = text("later");
    assert!(s.attribute_changed(Signup::note));
    s.restore(Signup::name);
    s.restore(Signup::note);
    assert_eq!(s.name, text("Ann"));
    assert_eq!(s.note, None);
    assert_eq!(s.changed_names(), ["color"]);
    s.restore_all();
    assert_eq!(s.color, None);
    assert!(!s.changed());
}

#[test]
fn will_change_marks_an_unchanged_attribute() {
    let mut s = signup();
    s.will_change(Signup::name);
    assert_eq!(
        s.attribute_change(Signup::name),
        Some((text("Ann"), text("Ann")))
    );
    s.restore(Signup::name);
    assert!(!s.changed());
    s.will_change(Signup::name);
    s.changes_applied();
    assert!(!s.changed());
    assert!(s.attribute_previously_changed(Signup::name));
}

#[test]
fn a_cast_that_keeps_the_value_is_no_change() {
    let mut s = signup();
    s.size = Attr::cast(AttributeInput::from("2.3")).unwrap();
    s.changes_applied();
    s.size = Attr::cast(AttributeInput::from("2.1")).unwrap();
    assert!(!s.changed());
    s.size = Attr::cast(AttributeInput::from("5.1")).unwrap();
    assert!(s.attribute_changed(Signup::size));
}

#[test]
fn a_change_is_asked_for_its_two_sides() {
    let mut s = signup();
    assert!(!s.attribute_changed_from(Signup::name, "Ann"));
    s.name = text("Bo");
    s.note = text("new");
    assert!(s.attribute_changed_from(Signup::name, "Ann"));
    assert!(!s.attribute_changed_from(Signup::name, None));
    assert!(s.attribute_changed_into(Signup::name, "Bo"));
    assert!(!s.attribute_changed_into(Signup::name, "Ann"));
    assert!(!s.attribute_changed_into(Signup::color, None));
    assert!(s.attribute_changed_into(Signup::note, "new"));

    s.changes_applied();
    assert!(!s.attribute_changed_into(Signup::name, "Bo"));
    assert!(s.attribute_previously_changed_from(Signup::name, "Ann"));
    assert!(s.attribute_previously_changed_into(Signup::name, "Bo"));
    assert!(!s.attribute_previously_changed_into(Signup::name, None));
}
