use loco_orm::prelude::*;

#[model]
pub struct Post {
    pub id: Id<Post>,
    pub updated_at: Timestamp,
}

// `touch` is a flag.
#[model]
#[belongs_to(post: Post, touch = 3)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
}

fn main() {}
