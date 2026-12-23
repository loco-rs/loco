// attribute_assignment_test.rb:147 `model.assign_attributes(ProtectedParams.new({}))`.
// There is no assignment from an untyped hash, empty or not.

use loco_orm::prelude::*;
use std::collections::HashMap;

#[model(primary_key = none)]
pub struct Model {
    pub name: Option<String>,
    pub description: Option<String>,
}

fn params() -> HashMap<String, String> {
    HashMap::from([("name".to_owned(), "Guille".to_owned())])
}

fn probe() {
    let _ = Model::new().assign_attributes(params());
}

fn main() {}
// probe-expects: E0599
