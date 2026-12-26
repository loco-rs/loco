//! `forbidden_attributes_protection_test.rb`: an attribute set takes the names it is given. What a request may assign is
//! the caller's choice, so there is no `permit!`.
use loco_orm::attributes::AttributeRegistration;
use loco_orm_conformance::prelude::*;
use serde_json::Value;

use super::am__attribute::json_of;

/// The attributes of an `Account` that was assigned `{ "a" => "b" }`, each name written by `key`.
fn assigned(key: impl Fn(&str) -> String) -> Value {
    let account = AttributeRegistration::new();
    account.attribute_untyped("a");
    let mut attributes = account.default_attributes();
    attributes.assign([("a", "b")]).unwrap();
    attributes
        .to_hash()
        .unwrap()
        .iter()
        .map(|(name, value)| (key(name), json_of(value)))
        .collect::<serde_json::Map<_, _>>()
        .into()
}

#[tokio::test]
async fn am__forbidden_attributes_protection__test_permitted_attributes_can_be_used_for_mass_updating(
) {
    let _cx = Cx::active_model().await;
    check("L38", &assigned(str::to_owned));
}

#[tokio::test]
async fn am__forbidden_attributes_protection__test_regular_attributes_should_still_be_allowed() {
    let _cx = Cx::active_model().await;
    // The hash has a symbol key, which the recorder writes with a colon.
    check("L42", &assigned(|name| format!(":{name}")));
}
