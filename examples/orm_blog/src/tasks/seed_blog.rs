use std::path::Path;

use loco_rs::{db, environment::Environment, prelude::*};

use crate::models::{comment::Comment, post::Post, tag::Tag, user::User};

/// Two authors, a few posts, tags and a comment, from `db/seeds/*.yaml`.
/// `cargo loco task seed_blog`.
pub struct SeedBlog;

impl Task for SeedBlog {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "seed_blog".to_string(),
            detail: "Create sample users, posts, tags and comments.".to_string(),
        }
    }

    async fn run(&self, ctx: &AppContext, _vars: &task::Vars) -> Result<()> {
        seed(ctx, Path::new("db/seeds")).await
    }
}

/// Loads the yaml fixtures under `base` through `db::seed` (keys and timestamps as written),
/// then links each post to its tags with the habtm writer. Safe to run twice: a seeded database is left alone.
/// Production gets none of them.
pub async fn seed(ctx: &AppContext, base: &Path) -> Result<()> {
    // Sample users, whose password anyone can read in `db/seeds`.
    if ctx.environment == Environment::Production {
        tracing::warn!("the sample data of db/seeds is not loaded in production");
        return Ok(());
    }
    let db = &ctx.db;
    if User::query().count().await? > 0 {
        return Ok(());
    }
    db::seed::<User>(db, &base.join("users.yaml")).await?;
    db::seed::<Tag>(db, &base.join("tags.yaml")).await?;
    db::seed::<Post>(db, &base.join("posts.yaml")).await?;
    db::seed::<Comment>(db, &base.join("comments.yaml")).await?;
    // The first post of each author carries both tags, the second one `rust`.
    for (slug, tags) in [
        ("hello-from-the-orm-by-ada", &["rust", "orm"][..]),
        ("tags-and-transactions-by-ada", &["rust"]),
        ("hello-from-the-orm-by-grace", &["rust", "orm"]),
        ("tags-and-transactions-by-grace", &["rust"]),
    ] {
        let post = Post::find_by(Post::slug.eq(slug)).await.required()?;
        let tags = Tag::filter(Tag::slug.in_list(tags.iter().copied()))
            .all()
            .await?;
        post.assoc(Post::tags).replace(&tags).await?;
    }
    Ok(())
}
