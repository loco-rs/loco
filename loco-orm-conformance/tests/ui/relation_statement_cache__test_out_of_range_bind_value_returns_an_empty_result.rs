// statement_cache_test.rb:115 a bind of `2 << 63` is out of the `bigint` range and finds nothing. A bind is an `i64`; a literal beyond
// its range is rejected by rustc.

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

fn bind() -> Query<Post> {
    Post::filter(Post::id.eq(Id::new(18446744073709551616)))
}

fn main() {}
