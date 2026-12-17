// relation/where_test.rb:417 `Post.where(title: BigDecimal(0))` casts the value to a string and finds nothing. A condition on a string column takes a
// string: a different type does not type-check.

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

fn by_title() -> Query<Post> {
    Post::filter(Post::title.eq(Decimal::ZERO))
}

fn main() {}
