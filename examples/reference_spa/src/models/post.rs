use loco_rs::prelude::*;

#[db_enum(text, crate = loco_rs::orm)]
#[derive(serde::Deserialize)]
pub enum PostStatus {
    Draft,
    Published,
    Archived,
}

#[model(crate = loco_rs::orm, timestamps)]
#[derive(serde::Deserialize)]
pub struct Post {
    pub id: Id<Post>,
    #[validate(presence)]
    pub title: String,
    #[validate(presence)]
    pub content: String,
    pub status: PostStatus,
    #[column(decimal(16, 4))]
    pub price: Decimal,
    pub published_at: Option<Timestamp>,
}

impl Post {
    /// Posts ordered by id, optionally narrowed to one `status`.
    #[must_use]
    pub fn listed(status: Option<PostStatus>) -> ModelQuery<Post> {
        Post::filter(status.map(|status| Post::status.eq(status))).order(Post::id)
    }
}
