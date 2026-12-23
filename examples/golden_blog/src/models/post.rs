use loco_rs::prelude::*;

use super::{comment::Comment, user::User};

#[model(crate = loco_rs::orm, timestamps)]
#[belongs_to(user: User)] // new: adds `pub user_id: Id<User>`
#[has_many(comments: Comment, dependent = delete)]
pub struct Post {
    pub id: Id<Post>,
    #[validate(presence)]
    pub title: String,
    pub body: String,
    pub published_at: Option<Timestamp>,
}

#[scopes(crate = loco_rs::orm)]
impl Post {
    #[scope]
    pub fn published(posts: ModelQuery<Self>) -> ModelQuery<Self> {
        posts
            .filter(Post::published_at.is_not_null())
            .order(Post::published_at.desc())
    }
}

impl Post {
    pub async fn draft(author: &User, title: &str, body: &str) -> orm::Result<Self> {
        let post = Post::new()
            .set(Post::user_id, author.id)
            .set(Post::title, title)
            .set(Post::body, body);
        post.create().await
    }

    pub async fn revise(self, title: &str, body: &str) -> orm::Result<Self> {
        self.change()
            .set(Post::title, title)
            .set(Post::body, body)
            .update()
            .await
    }

    pub async fn publish(self) -> orm::Result<Self> {
        self.change()
            .set(Post::published_at, Some(orm::now()?))
            .update()
            .await
    }

    pub async fn commenters(&self) -> orm::Result<Vec<User>> {
        let users = User::query()
            .joins(User::comments)
            .filter(Comment::post_id.eq(self.id));
        users.distinct().all().await
    }

    /// The post if `user` wrote it; someone else's answers 404.
    pub fn owned_by(self, user: &User) -> Result<Self> {
        if self.user_id == user.id {
            Ok(self)
        } else {
            Err(Error::NotFound)
        }
    }
}
