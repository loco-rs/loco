// forbidden_attributes_protection_test.rb:98 `Person.where.not(params)` with unpermitted params: a condition is built from columns, a hash is not one.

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
    let _ = Person::query().filter(!params()).all().on(db).await;
}

fn main() {}
