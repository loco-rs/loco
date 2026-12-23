// forbidden_attributes_protection_test.rb:29 `sanitize_for_mass_assignment` raises ForbiddenAttributesError for unpermitted params.
// A model is assigned column by column (what the code names is permitted); there is no hash to sanitize.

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
    let _ = Model::new().sanitize_for_mass_assignment(params());
}

fn main() {}
// probe-expects: E0599
