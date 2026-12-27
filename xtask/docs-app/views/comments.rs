use crate::models::comment::Comment;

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
