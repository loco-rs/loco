// unsafe_raw_sql_test.rb:283 `Post.includes(:comments).pluck(:title, "REPLACE(title, 'misc', 'zzzz')")` raises `UnknownAttributeReference`. A plucked item is a typed column or expression; a SQL string
// is not a projection.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
#[has_many(comments: Comment)]
pub struct Post {
    pub id: Id<Post>,
    pub title: Option<String>,
    pub body: Option<String>,
    pub author_id: Option<i64>,
}

#[model(table_name = "comments")]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
}

fn pluck() {
    // With typed items the same call is accepted.
    let _ = Post::query()
        .includes(Post::comments)
        .select((Post::title, Post::body));
    let _ = Post::query()
        .includes(Post::comments)
        .select((Post::title, "REPLACE(title, 'misc', 'zzzz')"));
}

fn main() {}
