// `disable_joins` reads a `through` one statement per link; a plain relation has no join to disable.
use loco_orm::prelude::*;

#[model(table_name = "dj_posts")]
#[has_many(comments: Comment, foreign_key = post_id, disable_joins)]
pub struct Post {
    pub id: Id<Post>,
}

#[model(table_name = "dj_comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
}

fn main() {}
