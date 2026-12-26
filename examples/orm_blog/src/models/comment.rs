use loco_rs::prelude::*;

use super::{post::Post, user::User};

#[model(crate = loco_rs::orm, timestamps)]
#[derive(serde::Deserialize)]
#[belongs_to(post: Post, counter_cache = comments_count, touch)]
#[belongs_to(author: User)]
pub struct Comment {
    pub id: Id<Comment>,
    pub body: String,
    #[column(default)]
    pub approved: bool,
}

impl Comment {
    pub async fn add(post: &Post, author: &User, body: &str) -> orm::Result<Comment> {
        Comment::new()
            .set(Comment::post_id, post.id)
            .set(Comment::author_id, author.id)
            .set(Comment::body, body)
            .create()
            .await
    }

    /// Moderation: only the post's author may approve. 403 for anybody else.
    pub async fn approve_as(self, moderator: &User) -> Result<Comment> {
        Post::find(self.post_id).await?.owned_by(moderator)?;
        Ok(self.approve().await?)
    }

    pub async fn approve(self) -> orm::Result<Comment> {
        self.change().set(Comment::approved, true).update().await
    }
}
