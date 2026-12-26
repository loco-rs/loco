// serialized_attribute_test.rb:384 `Topic.serialize(:content, type: Regexp)` raises ArgumentError ("Cannot serialize
// Regexp"): a class that cannot be loaded and dumped is refused. A `Json<T>` column holds a type that is `Serialize` and
// `DeserializeOwned`; a type that is neither does not type-check as a column.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub content: Option<Json<std::ops::Range<std::fs::File>>>,
}

fn main() {}
