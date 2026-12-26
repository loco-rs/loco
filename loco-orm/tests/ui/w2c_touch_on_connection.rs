use loco_orm::prelude::*;
use loco_orm::Connection;

#[model]
pub struct Post {
    pub id: Id<Post>,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(post: Post, touch)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
}

// A touching write sends more than one statement; a `Connection` cannot begin the
// transaction it needs.
async fn case(conn: &Connection, post: Id<Post>) {
    let _ = Comment::new().set(Comment::post_id, post).create().on(conn).await;
}

fn main() {}
