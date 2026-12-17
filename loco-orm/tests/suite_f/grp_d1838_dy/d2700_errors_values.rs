//! D2700: `errors.details` records `value:` for inclusion, exclusion, format and numericality as Rails
//! does; a message catalog or a rule's own message fills `%{value}` / `%{count}` / `%{attribute}`;
//! `delete` keeps each remaining entry's value with it; `Messages::full_messages` uses custom names.
use loco_orm::error::ErrorKind;
use loco_orm::messages::Messages;
use loco_orm::prelude::*;
use serde_json::json;

fn shape(s: &str) -> bool {
    s.contains('@')
}

#[model(table_name = "d2700_members")]
pub struct Member {
    pub id: Id<Member>,
    #[validate(length(minimum = 3, message = "needs %{count}, got %{value}"))]
    pub name: String,
    #[validate(format = shape)]
    pub email: String,
    #[validate(numericality(greater_than = 17))]
    pub age: i32,
    #[validate(inclusion = ["admin".to_string(), "user".to_string()])]
    pub role: String,
}

fn bad() -> loco_orm::error::ValidationErrors {
    let r = Member::new()
        .set(Member::name, "ab")
        .set(Member::email, "nope")
        .set(Member::age, 5)
        .set(Member::role, "boss");
    r.validate().expect_err("the record is invalid")
}

#[test]
fn details_carry_the_refused_value() {
    let e = bad();
    let got: Vec<_> = e
        .details_valued()
        .map(|(n, k, _, v)| (n.to_string(), k.code(), v.cloned()))
        .collect();
    assert_eq!(
        got,
        [
            ("name".into(), "too_short", None),
            ("email".into(), "invalid", Some(json!("nope"))),
            ("age".into(), "greater_than", Some(json!(5))),
            ("role".into(), "inclusion", Some(json!("boss"))),
        ]
    );
}

#[test]
fn a_rules_own_message_is_interpolated() {
    assert_eq!(bad().on(Member::name).next().unwrap(), "needs 3, got ab");
}

#[test]
fn catalog_messages_read_value_for_every_kind() {
    let e = bad();
    let names = Messages::new()
        .message(&ErrorKind::Inclusion, "%{value} is not a %{attribute}")
        .message(
            &ErrorKind::GreaterThan {
                count: String::new(),
            },
            "%{value} is not above %{count}",
        )
        .attribute_name(Member::role, "Position");
    let t = names.translate::<Member>(&e);
    let text: Vec<_> = t.iter().map(|(_, m)| m.to_string()).collect();
    assert!(
        text.contains(&"boss is not a Position".to_string()),
        "{text:?}"
    );
    assert!(text.contains(&"5 is not above 17".to_string()), "{text:?}");
    assert!(names
        .full_messages::<Member>(&t)
        .contains(&"Position boss is not a Position".to_string()));
}

#[test]
fn delete_keeps_the_values_of_what_remains() {
    let mut e = bad();
    e.delete(Member::name);
    let got: Vec<_> = e
        .details_valued()
        .map(|(n, _, _, v)| (n.to_string(), v.cloned()))
        .collect();
    assert_eq!(got[0], ("email".into(), Some(json!("nope"))));
    assert_eq!(got[2], ("role".into(), Some(json!("boss"))));
}
