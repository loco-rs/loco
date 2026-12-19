use loco_rs::prelude::*;
use serde::Deserialize;

use crate::dtos::posts::{CreatePost, UpdatePost};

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
    /// The post with this id, `None` when there is none.
    pub async fn find_by_id(id: i64, db: &Db) -> orm::Result<Option<Self>> {
        Self::find_by(Self::id.eq(Id::new(id)), db).await
    }

    /// Posts ordered by id, optionally narrowed to one `status`.
    pub async fn list(
        status: Option<&str>,
        page: u64,
        page_size: u64,
        db: &Db,
    ) -> orm::Result<orm::Page<Self>> {
        Self::filter(status.map(|status| Self::status.eq(status)))
            .order(Self::id.asc())
            .paginate(page, page_size, db)
            .await
    }

    pub async fn create_from(params: CreatePost, db: &Db) -> ModelResult<Self> {
        Ok(Self::new()
            .set(Post::title, params.title)
            .set(Post::content, params.content)
            .set(Post::status, params.status.as_str())
            .set(Post::price, params.price)
            .set(Post::published_at, None)
            .create(db)
            .await?)
    }

    pub async fn update_from(self, params: UpdatePost, db: &Db) -> ModelResult<Self> {
        Ok(self
            .change()
            .set(Post::title, params.title)
            .set(Post::content, params.content)
            .set(Post::status, params.status.as_str())
            .set(Post::price, params.price)
            .update(db)
            .await?)
    }
}
