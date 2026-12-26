use serde::{Deserialize, Serialize};

use crate::models::post::Post;

#[derive(Debug, Deserialize, Serialize)]
pub struct PostView {
    pub id: i64,
    pub title: String,
}

impl PostView {
    #[must_use]
    pub fn new(post: &Post) -> Self {
        Self {
            id: post.id.into_inner(),
            title: post.title.clone(),
        }
    }
}
