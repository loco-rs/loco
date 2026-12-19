// default_scoping_test.rb:444 `unscope(:incorrect_value)` and `unscope(:includes, :select, :some_broken_value)` raise
// ArgumentError. What can be unscoped is a closed set (`Clause`, a column): a name outside it is
// not an `Unscope`, so rustc rejects it.

use loco_orm::prelude::*;
use loco_orm::Clause;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
    pub parent_id: Option<i32>,
}

fn bad(q: Query<Topic>) -> Query<Topic> {
    q.unscope("incorrect_value").unscope((Clause::Limit, "some_broken_value"))
}

fn main() {}
