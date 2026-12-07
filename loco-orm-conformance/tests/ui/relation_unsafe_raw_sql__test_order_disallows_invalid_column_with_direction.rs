// unsafe_raw_sql_test.rb:128 `Post.order("REPLACE(title, 'misc', 'zzzz')" => :asc)` raises `UnknownAttributeReference`. An order term is a typed column with a
// direction; a SQL string, a string direction or a list of strings is not an order term.

use loco_orm::prelude::*;

#[model(table = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: Option<String>,
    pub body: Option<String>,
    pub author_id: Option<i64>,
}

#[model(table = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn order() -> Query<Post> {
    Post::query().order_by(("REPLACE(title, 'misc', 'zzzz')", "asc"))
}

fn main() {}
