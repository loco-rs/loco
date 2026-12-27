// unsafe_raw_sql_test.rb:154 `Post.order(["author_id", "REPLACE(title, 'misc', 'zzzz')"])` raises `UnknownAttributeReference`. An order term is a typed column with a
// direction; a SQL string, a string direction or a list of strings is not an order term.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: Option<String>,
    pub body: Option<String>,
    pub author_id: Option<i64>,
}

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn order() -> Query<Post> {
    Post::query().order(["author_id", "REPLACE(title, 'misc', 'zzzz')"])
}

fn main() {}
