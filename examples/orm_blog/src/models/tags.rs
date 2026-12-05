use loco_rs::prelude::*;

use super::posts::{slugify, Post};

#[model]
#[has_and_belongs_to_many(posts: Post, join_table = "posts_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    #[validate(unique)]
    pub name: String,
    #[validate(unique)]
    pub slug: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Tag {
    pub async fn find_by_slug(slug: &str, db: &Db) -> orm::Result<Option<Tag>> {
        Self::find_by(Self::slug.eq(slug), db).await
    }

    /// The tags named `names`, created when missing. Joins the caller's transaction.
    pub async fn find_or_create_all<E>(names: &[String], tx: &E) -> orm::Result<Vec<Tag>>
    where
        E: orm::Primary + orm::InTransaction,
    {
        let mut tags: Vec<Tag> = Vec::new();
        for name in names {
            let slug = slugify(name);
            if slug.is_empty() || tags.iter().any(|t| t.slug == slug) {
                continue;
            }
            let tag = match Self::find_by(Self::slug.eq(&slug), tx).await? {
                Some(tag) => tag,
                None => Tag::new().name(name.trim()).slug(&slug).create(tx).await?,
            };
            tags.push(tag);
        }
        Ok(tags)
    }
}
