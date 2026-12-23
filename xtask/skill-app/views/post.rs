use serde::{Deserialize, Serialize};

use crate::models::posts::Post;

#[derive(Debug, Deserialize, Serialize)]
pub struct PostResponse {
    pub id: i64,
    pub title: String,
}

impl From<&Post> for PostResponse {
    fn from(post: &Post) -> Self {
        Self {
            id: post.id.into_inner(),
            title: post.title.clone(),
        }
    }
}
