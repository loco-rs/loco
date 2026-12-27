use loco_rs::prelude::{Decimal, Timestamp};
use ts_rs::TS;

use crate::models::post::{self, Post};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, TS)]
#[ts(export, export_to = "../frontend/src/bindings/")]
#[serde(rename_all = "snake_case")]
pub enum PostStatus {
    Draft,
    Published,
    Archived,
}

impl From<post::PostStatus> for PostStatus {
    fn from(value: post::PostStatus) -> Self {
        match value {
            post::PostStatus::Draft => Self::Draft,
            post::PostStatus::Published => Self::Published,
            post::PostStatus::Archived => Self::Archived,
        }
    }
}

impl From<PostStatus> for post::PostStatus {
    fn from(value: PostStatus) -> Self {
        match value {
            PostStatus::Draft => Self::Draft,
            PostStatus::Published => Self::Published,
            PostStatus::Archived => Self::Archived,
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize, TS)]
#[ts(export, export_to = "../frontend/src/bindings/")]
pub struct PostView {
    #[ts(type = "number")]
    pub id: i64,
    pub title: String,
    pub content: String,
    pub status: PostStatus,
    #[ts(type = "string")]
    pub price: Decimal,
    #[ts(type = "string | null")]
    pub published_at: Option<Timestamp>,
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
            status: PostStatus::from(post.status),
            price: post.price,
            published_at: post.published_at,
            created_at: post.created_at,
            updated_at: post.updated_at,
        }
    }
}
