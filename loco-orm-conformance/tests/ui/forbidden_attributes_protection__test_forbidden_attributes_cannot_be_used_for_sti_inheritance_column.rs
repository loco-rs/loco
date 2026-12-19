// forbidden_attributes_protection_test.rb:28 `Company.new(type: "Client")` from unpermitted params: the inheritance column is set through the typed builder, never from a hash.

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
