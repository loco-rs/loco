// forbidden_attributes_protection_test.rb:49 `person.assign_attributes(ProtectedParams.new({}))`: there is no assignment from an untyped hash, empty or not.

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

async fn f(person: Person, db: &Db) {
    let _ = person.change().assign_attributes(params()).update(db).await;
}

fn main() {}
// probe-expects: E0599
