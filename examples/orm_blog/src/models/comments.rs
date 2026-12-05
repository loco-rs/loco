use loco_rs::prelude::*;

use super::{posts::Post, users::User};

#[model]
#[belongs_to(post: Post, counter_cache = comments_count, touch)]
#[belongs_to(author: User)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub author_id: Id<User>,
    pub body: String,
    #[column(default)]
    pub approved: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Comment {
    pub async fn add(post: &Post, author: &User, body: &str, db: &Db) -> orm::Result<Comment> {
        Comment::new()
            .post_id(post.id)
            .author_id(author.id)
            .body(body)
            .create(db)
            .await
    }

    pub async fn approve(self, db: &Db) -> orm::Result<Comment> {
        self.change().approved(true).update(db).await
    }
}
