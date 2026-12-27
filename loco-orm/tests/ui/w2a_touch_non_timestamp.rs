use loco_orm::prelude::*;

#[model]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub read_at: Option<Timestamp>,
}

async fn go(post: Post, db: &Db) -> Result<Post> {
    post.touch_columns(Post::title).on(db).await
}

fn main() {}
