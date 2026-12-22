use loco_rs::prelude::*;
use serde::Deserialize;

use crate::views::posts::{CreatePost, UpdatePost};

#[model(crate = loco_rs::orm)]
#[derive(Deserialize)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub content: String,
    pub status: String,
    pub price: Decimal,
    pub published_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Post {
    /// Posts ordered by id, optionally narrowed to one `status`.
    pub fn listed(status: Option<&str>) -> ModelQuery<Post> {
        Post::filter(status.map(|status| Post::status.eq(status))).order(Post::id.asc())
    }

    pub async fn create_from(params: CreatePost) -> ModelResult<Self> {
        Ok(Self::new()
            .set(Post::title, params.title)
            .set(Post::content, params.content)
            .set(Post::status, params.status.as_str())
            .set(Post::price, params.price)
            .set(Post::published_at, None)
            .create()
            .await?)
    }

    pub async fn update_from(self, params: UpdatePost) -> ModelResult<Self> {
        Ok(self
            .change()
            .set(Post::title, params.title)
            .set(Post::content, params.content)
            .set(Post::status, params.status.as_str())
            .set(Post::price, params.price)
            .update()
            .await?)
    }
}
