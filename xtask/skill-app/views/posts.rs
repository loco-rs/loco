use serde::{Deserialize, Serialize};

use crate::models::post::Post;

#[derive(Debug, Deserialize, Serialize)]
pub struct PostView {
    pub id: i64,
    pub title: String,
}

impl From<&Post> for PostView {
    fn from(post: &Post) -> Self {
        Self {
            id: post.id.into_inner(),
            title: post.title.clone(),
        }
    }
}
