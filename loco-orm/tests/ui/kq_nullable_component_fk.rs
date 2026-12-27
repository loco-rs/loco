use loco_orm::prelude::*;

// The post's key is `(Option<i32>, i64)`: a foreign key whose first field is a plain `i32` cannot
// name it.
#[model(table_name = "ui_posts", primary_key = (blog_id, id))]
pub struct Post {
    pub blog_id: Option<i32>,
    pub id: i64,
}

#[model(table_name = "ui_comments")]
#[belongs_to(post: Post, foreign_key = (blog_id, post_id))]
pub struct Comment {
    pub id: Id<Comment>,
    pub blog_id: i32,
    pub post_id: Option<i64>,
}

fn main() {}
