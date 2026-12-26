// store_test.rb:269 `json_data = "somedata"` (a String) is converted to a `HashWithIndifferentAccess`, losing the data.
// A store field has the document's type; a string cannot be assigned to it, and there is no conversion.

use loco_orm::prelude::*;
use loco_orm::Json;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<Json<serde_json::Map<String, serde_json::Value>>>,
}

fn probe() {
    let _ = Topic::new().set(Topic::title, "somedata");
}

fn main() {}
// probe-expects: E0277
