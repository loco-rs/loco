use loco_rs::prelude::*;
use serde::Serialize;
use ts_rs::TS;

use crate::models::post::Post;

#[derive(Serialize, TS)]
#[ts(export)]
pub struct PostView {
    #[ts(type = "number")]
    pub id: i64,
    pub title: String,
    pub body: String,
    #[ts(type = "string | null")]
    pub published_at: Option<Timestamp>,
}

impl PostView {
    pub fn new(post: &Post) -> Self {
        Self {
            id: post.id.into_inner(),
            title: post.title.clone(),
            body: post.body.clone(),
            published_at: post.published_at,
        }
    }
}
