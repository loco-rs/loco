// forbidden_attributes_protection_test.rb:29 `sanitize_for_mass_assignment` raises ForbiddenAttributesError for unpermitted params.
// `set` takes one column and its value: a hash of params is neither, permitted or not.
use loco_orm::prelude::*;
use std::collections::HashMap;

#[model(primary_key = none)]
pub struct Account {
    pub a: Option<String>,
}

fn probe(params: HashMap<String, String>) {
    let _ = Account::new().set(params);
}

fn main() {}
