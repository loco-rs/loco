// default_scoping_test.rb:462 `unscope(limit: 4)` and `unscope("where" => :name)` raise ArgumentError:
// a clause that is not `where` takes no column. `Unscope` is implemented for a clause or a column,
// not for a pair of them, so rustc rejects the pair.

use loco_orm::prelude::*;
use loco_orm::Clause;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
    pub parent_id: Option<i32>,
}

fn bad(q: Query<Topic>) -> Query<Topic> {
    q.unscope((Clause::Limit, 4)).unscope((Clause::Where, Topic::title, 1))
}

fn main() {}
