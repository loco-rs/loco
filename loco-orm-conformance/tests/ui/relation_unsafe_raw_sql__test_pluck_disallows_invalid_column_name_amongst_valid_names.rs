// unsafe_raw_sql_test.rb:277 `Post.pluck(:title, "REPLACE(title, 'misc', 'zzzz')")` raises `UnknownAttributeReference`. A plucked item is a typed column or expression; a SQL string
// is not a projection.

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

fn pluck() {
    let _ = Post::query().select((Post::title, "REPLACE(title, 'misc', 'zzzz')"));
}

fn main() {}
