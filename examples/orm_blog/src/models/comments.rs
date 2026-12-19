use loco_rs::prelude::*;

use super::{posts::Post, users::User};

#[model(crate = loco_rs::orm)]
#[derive(serde::Deserialize)]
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
            .set(Comment::post_id, post.id)
            .set(Comment::author_id, author.id)
            .set(Comment::body, body)
            .create()
            .on(db)
            .await
    }

    /// Moderation: only the post's author may approve. 403 for anybody else.
    pub async fn approve_as(id: Id<Comment>, moderator: &User, db: &Db) -> Result<Comment> {
        let comment = Comment::find(id).on(db).await?;
        Post::find(comment.post_id)
            .on(db)
            .await?
            .ensure_author(moderator)?;
        Ok(comment.approve(db).await?)
    }

    pub async fn approve(self, db: &Db) -> orm::Result<Comment> {
        self.change()
            .set(Comment::approved, true)
            .update()
            .on(db)
            .await
    }
}
