//! `#[derive(Validate)]` from the prelude: the rules of the `validator` crate,
//! in an app that does not depend on it.

use loco_rs::prelude::*;
use serde::Deserialize;

fn no_admin(name: &str) -> std::result::Result<(), loco_rs::validator::ValidationError> {
    if name == "admin" {
        return Err(loco_rs::validator::ValidationError::new("reserved"));
    }
    Ok(())
}

fn same(params: &SignUp<'_>) -> std::result::Result<(), loco_rs::validator::ValidationError> {
    if params.name == params.email {
        return Err(loco_rs::validator::ValidationError::new("same"));
    }
    Ok(())
}

#[derive(Debug, Clone, Deserialize, Validate)]
#[serde(rename_all = "camelCase")]
#[validate(schema(function = "same"))]
struct SignUp<'a> {
    #[serde(default)]
    #[validate(length(min = 2), custom(function = "no_admin"))]
    name: String,
    #[validate(email)]
    email: String,
    #[validate(range(min = 1))]
    age: u32,
    #[serde(skip)]
    note: Option<&'a str>,
}

/// Naming the crate, as the derive of `validator` itself needs, still works.
#[derive(Validate)]
#[validate(crate = "loco_rs::validator")]
struct Named {
    #[validate(length(min = 2))]
    name: String,
}

fn sign_up() -> SignUp<'static> {
    SignUp {
        name: "Ann".into(),
        email: "ann@example.com".into(),
        age: 1,
        note: None,
    }
}

#[test]
fn a_valid_struct_passes() {
    let params = sign_up();
    assert!(Validate::validate(&params).is_ok());
    assert!(params.note.is_none());
}

#[test]
fn every_kind_of_rule_is_checked() {
    let mut params = sign_up();
    params.name = "admin".into();
    params.email = "nobody".into();
    params.age = 0;
    let errors = Validate::validate(&params).unwrap_err();
    let mut fields: Vec<_> = errors.errors().keys().map(AsRef::as_ref).collect();
    fields.sort_unstable();
    assert_eq!(fields, ["age", "email", "name"]);

    let mut params = sign_up();
    params.name.clone_from(&params.email);
    let errors = Validate::validate(&params).unwrap_err();
    assert!(errors.errors().contains_key("__all__"));
}

#[test]
fn a_struct_may_name_the_crate() {
    let named = Named { name: "a".into() };
    assert!(Validate::validate(&named).is_err());
}

#[derive(Validate)]
struct Address {
    #[validate(length(min = 1))]
    street: String,
}

/// The prelude is imported whole here, so the call the derive writes for a
/// nested field finds one `validate` only.
#[derive(Validate)]
struct Order {
    #[validate(nested)]
    address: Address,
    #[validate(nested)]
    others: Vec<Address>,
}

#[test]
fn nested_structs_are_checked() {
    let address = |street: &str| Address {
        street: street.into(),
    };
    let order = Order {
        address: address(""),
        others: vec![address("Elm"), address("")],
    };
    let errors = Validate::validate(&order).unwrap_err();
    let errors = validation::ModelValidationErrors::from(errors).errors;
    let fields: Vec<_> = errors.keys().map(String::as_str).collect();
    assert_eq!(fields, ["address.street", "others[1].street"]);
}
