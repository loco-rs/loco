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
/// then links each post to its tags with the habtm writer. Safe to run twice: a seeded database is left alone.
pub async fn seed(ctx: &AppContext, base: &Path) -> Result<()> {
    let db = &ctx.db;
    if User::query().count().on(db).await? > 0 {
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
        let post = Post::find_by(Post::slug.eq(slug)).on(db).await.required()?;
        let tags = Tag::filter(Tag::slug.in_list(tags.iter().copied()))
            .all()
            .on(db)
            .await?;
        post.assoc(Post::tags).replace(&tags).on(db).await?;
    }
    Ok(())
}
