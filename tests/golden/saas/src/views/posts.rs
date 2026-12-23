use loco_rs::prelude::Timestamp;
use ts_rs::TS;

use crate::models::post::Post;

#[derive(serde::Serialize, serde::Deserialize, TS)]
pub struct PostView {
    #[ts(type = "number")]
    pub id: i64,
    pub title: String,
    pub content: Option<String>,
    #[ts(type = "string")]
    pub created_at: Timestamp,
    #[ts(type = "string")]
    pub updated_at: Timestamp,
}

impl PostView {
    #[must_use]
    pub fn new(post: &Post) -> Self {
        Self {
            id: post.id.into_inner(),
            title: post.title.clone(),
            content: post.content.clone(),
            created_at: post.created_at,
            updated_at: post.updated_at,
        }
    }
}
