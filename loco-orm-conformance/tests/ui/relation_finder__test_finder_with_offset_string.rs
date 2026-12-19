// finder_test.rb:1941 `Topic.offset("3")` casts the string to 3. `offset` takes a number, so a string does not type-check.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
}

fn offset() -> Query<Topic> {
    Topic::query().offset("3")
}

fn main() {}
