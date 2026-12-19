// forbidden_attributes_protection_test.rb:54 `Person.create_with(params).create!` with unpermitted params: `create_with` takes a typed builder, not a hash.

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
    let _ = Person::query().create_with(params()).create(Person::new()).on(db).await;
}

fn main() {}
