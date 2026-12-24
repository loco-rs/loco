use loco_rs::prelude::*;

use crate::models::comment::Comment;

pub async fn index(Path(_post_id): Path<i64>) -> Result<Response> {
    format::empty()
}
pub async fn create(Path(_post_id): Path<i64>) -> Result<Response> {
    format::empty()
}
pub async fn show(Path((_post_id, _id)): Path<(i64, i64)>) -> Result<Response> {
    format::empty()
}

/// What a comment looks like on the wire.
#[derive(serde::Serialize)]
pub struct CommentView {
    pub id: i64,
    pub content: Option<String>,
}

impl CommentView {
    pub fn new(comment: &Comment) -> Self {
        Self {
            id: comment.id.into_inner(),
            content: comment.content.clone(),
        }
    }
}
