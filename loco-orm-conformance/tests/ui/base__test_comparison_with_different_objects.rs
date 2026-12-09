// base_test.rb:693 `test_comparison_with_different_objects`: `topic <=> category` is nil, because a
// topic and a category are not comparable. Records of different models have different types, and
// no `PartialEq`/`PartialOrd` joins them, so the comparison does not compile.

use loco_orm::prelude::*;

#[model(table = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
}

#[model(table = "categories")]
pub struct Category {
    pub id: Id<Category>,
}

fn compare(topic: &Topic, category: &Category) -> bool {
    topic == category
}

fn main() {}
