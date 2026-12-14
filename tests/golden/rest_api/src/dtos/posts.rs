use loco_rs::prelude::Timestamp;
use ts_rs::TS;

#[derive(serde::Serialize, serde::Deserialize, TS)]
pub struct PostDto {
    #[ts(type = "number")]
    pub id: i64,
    pub title: String,
    pub content: Option<String>,
    #[ts(type = "string")]
    pub created_at: Timestamp,
    #[ts(type = "string")]
    pub updated_at: Timestamp,
}

impl From<crate::models::posts::Post> for PostDto {
    fn from(m: crate::models::posts::Post) -> Self {
        Self {
            id: m.id.into_inner(),
            title: m.title,
            content: m.content,
            created_at: m.created_at,
            updated_at: m.updated_at,
        }
    }
}

// What the model's own rules (`#[validate(..)]` on its fields) cannot say is
// not here either: presence and uniqueness are checked by the model when the
// row is written, and a failure comes back as a 422 with the field's messages.
#[derive(serde::Serialize, serde::Deserialize, TS)]
pub struct CreatePost {
    pub title: String,
    pub content: Option<String>,
}

#[derive(serde::Serialize, serde::Deserialize, TS)]
pub struct UpdatePost {
    pub title: String,
    pub content: Option<String>,
}
