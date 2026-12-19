use loco_rs::prelude::*;

#[model(crate = loco_rs::orm)]
#[derive(serde::Deserialize)]
pub struct Post {
    pub id: Id<Post>,
    #[validate(presence)]
    pub title: String,
    pub content: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
