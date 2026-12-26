// store_test.rb:253 a plain Hash assigned to a store is converted to `HashWithIndifferentAccess`.
// A store is a typed document; nothing is converted, there is no indifferent-access class.

use loco_orm::prelude::*;
use loco_orm::Json;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    let _ = Json::<serde_json::Value>::with_indifferent_access();
}

fn main() {}
// probe-expects: E0599
