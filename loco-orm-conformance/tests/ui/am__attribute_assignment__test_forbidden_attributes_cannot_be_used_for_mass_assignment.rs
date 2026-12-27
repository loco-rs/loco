// attribute_assignment_test.rb:123 `Model.new(params)` with unpermitted params raises ForbiddenAttributesError.
// A model is assigned column by column (what the code names is permitted); an untyped hash is not an argument.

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
    let _ = Model::new(params());
}

fn main() {}
// probe-expects: E0061
