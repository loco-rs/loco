// named_scoping_test.rb:406 `scope :"title containing space", ->(space: " ") { .. }`: a scope named with a space. A Rust function name
// is an identifier, so a space in it does not parse (D3116).
use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
}

impl Topic {
    pub fn title containing space() -> Query<Topic> {
        Topic::query()
    }
}

fn main() {}
