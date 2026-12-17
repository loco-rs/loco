// relation/where_test.rb:513 `Author.where(id: [3, 9223372036854775808]).to_sql`. An id is an `i64`; 9223372036854775808 is one past its
// range and is rejected by rustc.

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

fn ids() -> Query<Post> {
    Post::filter(Post::id.in_list([Id::new(3), Id::new(9223372036854775808)]))
}

fn main() {}
