// serialization_test.rb:90 `@user.serializable_hash(methods: [:nada])`: raises NoMethodError, for the user has no such method.
// A computed key is given as the method itself, so a method that does not exist is an unresolved name.

use loco_orm::prelude::*;
use loco_orm::Serializable;

#[derive(serde::Serialize, serde::Deserialize)]
#[model(primary_key = none)]
pub struct User {
    pub name: Option<String>,
}

fn probe(user: &User) {
    let _ = Serializable::new(user).computed("nada", User::nada);
}

fn main() {}
// probe-expects: E0599
