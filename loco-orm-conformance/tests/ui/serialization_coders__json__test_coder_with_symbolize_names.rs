// coders/json_test.rb:18 `JSON.new(symbolize_names: true).load(..)`: object keys come back as Symbols.
// Rust has no Symbol type: a JSON object's keys are `String`s, and there is no `symbolize_names` option to turn on.

use loco_orm::prelude::*;
use loco_orm::Json;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    let _ = Json::<serde_json::Value>::load_symbolized("{}");
}

fn main() {}
// probe-expects: E0599
