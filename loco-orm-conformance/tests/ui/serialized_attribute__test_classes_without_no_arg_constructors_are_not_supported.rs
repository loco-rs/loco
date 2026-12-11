// serialized_attribute_test.rb:`classes without no-arg constructors are not supported`: `serialize :content, type: Class`
// whose `new` takes arguments raises. A serialized column's value type must be `Default` (Rails' zero-argument
// constructor), so a type without one is not accepted.

use loco_orm::prelude::*;
use loco_orm::Serialized;

#[derive(serde::Serialize, serde::Deserialize)]
struct NoDefault(String);

#[model(table = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub content: Option<Serialized<NoDefault>>,
}

fn main() {}
