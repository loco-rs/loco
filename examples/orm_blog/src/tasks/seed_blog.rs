use std::path::Path;

use loco_rs::{db, prelude::*};

use crate::models::{comments::Comment, posts::Post, tags::Tag, users::User};

/// Two authors, a few posts, tags and a comment, from `src/fixtures/*.yaml`.
/// `cargo loco task seed_blog`.
pub struct SeedBlog;

#[async_trait]
impl Task for SeedBlog {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "seed_blog".to_string(),
            detail: "Create sample users, posts, tags and comments.".to_string(),
        }
    }

    async fn run(&self, ctx: &AppContext, _vars: &task::Vars) -> Result<()> {
        seed(ctx, Path::new("src/fixtures")).await
    }
}

/// Loads the yaml fixtures under `base` through `db::seed` (keys and timestamps as written),
/// then links each post to its tags. Safe to run twice: a seeded database is left alone.
pub async fn seed(ctx: &AppContext, base: &Path) -> Result<()> {
    let db = &ctx.db;
    if User::query().count(db).await? > 0 {
        return Ok(());
    }
    db::seed::<User>(db, &base.join("users.yaml")).await?;
    db::seed::<Tag>(db, &base.join("tags.yaml")).await?;
    db::seed::<Post>(db, &base.join("posts.yaml")).await?;
    db::seed::<Comment>(db, &base.join("comments.yaml")).await?;
    // The join table has no model: the first post of each author carries both tags, the
    // second one `rust`.
    for (post, tag) in [(1, 1), (1, 2), (2, 1), (3, 1), (3, 2), (4, 1)] {
        loco_rs::orm::raw::execute(&format!(
            "INSERT INTO posts_tags (post_id, tag_id) VALUES ({post}, {tag})"
        ))
        .run(db)
        .await?;
    }
    Ok(())
}
