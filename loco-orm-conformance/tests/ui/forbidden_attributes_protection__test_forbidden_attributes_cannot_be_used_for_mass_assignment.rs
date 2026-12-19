// forbidden_attributes_protection_test.rb:12 `Person.new(params)` with unpermitted params raises ForbiddenAttributesError: a model is assigned through its typed builder (its fields are the permit list); an untyped hash is not an argument.

use loco_orm::prelude::*;
use std::collections::HashMap;

#[model(table_name = "people")]
pub struct Person {
    pub id: Id<Person>,
    pub first_name: Option<String>,
    pub gender: Option<String>,
}

fn params() -> HashMap<String, String> {
    HashMap::from([("first_name".to_owned(), "Guille".to_owned())])
}

async fn f(db: &Db) {
    let _ = Person::new(params()).create().on(db).await;
}

fn main() {}
