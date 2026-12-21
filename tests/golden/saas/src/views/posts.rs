use loco_rs::prelude::Timestamp;
use ts_rs::TS;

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
    /// The wire shape of one `Post`.
    #[must_use]
    pub fn new(m: &crate::models::posts::Post) -> Self {
        Self::from(m.clone())
    }
}

impl From<crate::models::posts::Post> for PostView {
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
