// serialized_attribute_test.rb:224 `Topic.serialize(:content, type: Hash); Topic.new(content: "string")`
// raises `SerializationTypeMismatch` at assignment. A `serialize ... type: Hash` column is a
// `Json<Hash>` field and its setter takes a `Json<Hash>`, so a String does not compile.

use std::collections::BTreeMap;

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub content: Option<Json<BTreeMap<String, String>>>,
}

fn build() {
    let _topic = Topic::new().set(Topic::content, "string");
}

fn main() {}
