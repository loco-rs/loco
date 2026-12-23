use loco_rs::prelude::*;

use super::post::{slugify, Post};

#[model(crate = loco_rs::orm, timestamps)]
#[derive(serde::Deserialize)]
#[has_and_belongs_to_many(posts: Post, join_table = "posts_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    #[validate(uniqueness)]
    pub name: String,
    #[validate(uniqueness)]
    pub slug: String,
}

impl Tag {
    pub async fn find_by_slug(slug: &str) -> orm::Result<Option<Tag>> {
        Self::find_by(Self::slug.eq(slug)).await
    }

    /// The tags named `names`, created when missing. Call it in a transaction.
    pub async fn find_or_create_all(names: &[String]) -> orm::Result<Vec<Tag>> {
        // One query for the tags that exist, then one insert per missing tag.
        let mut wanted: Vec<(String, String)> = Vec::new();
        for name in names {
            let slug = slugify(name);
            if !slug.is_empty() && !wanted.iter().any(|(_, s)| *s == slug) {
                wanted.push((name.trim().to_string(), slug));
            }
        }
        let slugs: Vec<String> = wanted.iter().map(|(_, s)| s.clone()).collect();
        let mut tags: Vec<Tag> = Self::filter(Self::slug.in_list(slugs)).all().await?;
        for (name, slug) in wanted {
            if !tags.iter().any(|t| t.slug == slug) {
                tags.push(
                    Tag::new()
                        .set(Tag::name, name)
                        .set(Tag::slug, slug)
                        .create()
                        .await?,
                );
            }
        }
        Ok(tags)
    }
}
