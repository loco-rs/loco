// store_test.rb:226 `json_data.instance_of?(HashWithIndifferentAccess)`.
// A store is a typed document; there is no `HashWithIndifferentAccess` class to be an instance of.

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
