// store_test.rb:34 a store read with string or symbol keys alike (`HashWithIndifferentAccess`).
// A store is a typed document; its keys are fields, not strings or symbols to look up either way.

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
