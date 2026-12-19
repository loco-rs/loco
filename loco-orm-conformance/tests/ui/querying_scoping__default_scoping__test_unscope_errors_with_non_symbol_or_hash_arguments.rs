// default_scoping_test.rb:472 `unscope("limit")`, `unscope("select")` and `unscope(5)` raise ArgumentError:
// only a clause or a column is accepted, not a string or a number; rustc rejects both.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
    pub parent_id: Option<i32>,
}

fn bad(q: Query<Topic>) -> Query<Topic> {
    q.unscope("limit").unscope(5)
}

fn main() {}
