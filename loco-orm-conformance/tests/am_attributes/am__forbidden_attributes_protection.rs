//! `forbidden_attributes_protection_test.rb`: the attributes a builder names are the permitted ones.
use loco_orm::write::Build;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::bind;
use serde_json::Value;

/// An `Account` with the attribute the tests assign.
#[model(primary_key = none)]
struct Account {
    a: Option<String>,
}

/// The attributes of a builder, each name written by `key`.
fn attributes(account: &Build<Account>, key: impl Fn(&str) -> String) -> Value {
    Account::COLUMNS
        .iter()
        .zip(account.attribute_binds())
        .map(|(column, value)| (key(column.name), bind(&value)))
        .collect::<serde_json::Map<_, _>>()
        .into()
}

#[tokio::test]
async fn am__forbidden_attributes_protection__test_permitted_attributes_can_be_used_for_mass_updating(
) {
    let _cx = Cx::active_model().await;
    let account = Account::new().set(Account::a, "b");
    check("L38", &attributes(&account, str::to_owned));
}

#[tokio::test]
async fn am__forbidden_attributes_protection__test_regular_attributes_should_still_be_allowed() {
    let _cx = Cx::active_model().await;
    let account = Account::new().set(Account::a, "b");
    // The hash has a symbol key, which the recorder writes with a colon.
    check("L42", &attributes(&account, |name| format!(":{name}")));
}
