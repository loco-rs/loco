use loco_rs::prelude::*;

use super::{comment::Comment, tag::Tag, user::User};
use crate::controllers::posts::{CreatePost, PostParams};

#[model(crate = loco_rs::orm, timestamps)]
#[derive(serde::Deserialize)]
#[belongs_to(user: User)]
#[has_many(comments: Comment, dependent = delete, counter_cache = comments_count)]
#[has_and_belongs_to_many(tags: Tag, join_table = "posts_tags")]
pub struct Post {
    pub id: Id<Post>,
    #[validate(presence)]
    pub title: String,
    #[validate(presence, uniqueness)]
    pub slug: String,
    #[validate(presence)]
    pub body: String,
    pub content: Option<String>,
    pub published: Option<bool>,
    pub published_at: Option<Timestamp>,
    pub views: Option<i64>,
    #[column(default)]
    pub status: PostStatus,
    #[column(default)]
    pub comments_count: i64,
}

#[db_enum(crate = loco_rs::orm)]
#[derive(serde::Deserialize)]
pub enum PostStatus {
    Draft,
    Published,
    Archived,
}

pub type CreateParams = PostParams;

/// What a form or a JSON body holds for a post.
pub trait Attributes {
    fn title(&self) -> &str;
}

impl Attributes for PostParams {
    fn title(&self) -> &str {
        &self.title
    }
}

impl Attributes for CreatePost {
    fn title(&self) -> &str {
        &self.title
    }
}

impl Post {
    pub async fn create_from(params: &impl Attributes) -> ModelResult<Self> {
        Ok(Self::new()
            .set(Self::title, params.title())
            .create()
            .await?)
    }

    pub async fn draft(author: &User, title: &str, content: &str) -> ModelResult<Self> {
        Ok(Self::new()
            .set(Self::user_id, author.id)
            .set(Self::title, title)
            .set(Self::content, content)
            .create()
            .await?)
    }

    /// The post, if it belongs to `user`; else the request answers 404.
    pub fn owned_by(self, user: &User) -> Result<Self> {
        if self.user_id == user.id {
            Ok(self)
        } else {
            Err(Error::NotFound)
        }
    }

    pub async fn commenters(&self) -> orm::Result<Vec<User>> {
        User::query().all().await
    }
}

#[scopes(crate = loco_rs::orm)]
impl Post {
    #[scope]
    pub fn visible(q: ModelQuery<Post>) -> ModelQuery<Post> {
        q.filter(Post::published.eq(true))
    }

    #[scope]
    pub fn newest(q: ModelQuery<Post>) -> ModelQuery<Post> {
        q.order(Post::created_at.desc())
    }
}
