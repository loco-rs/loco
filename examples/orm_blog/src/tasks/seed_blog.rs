use loco_rs::prelude::*;

use crate::models::{
    posts::{CreateParams, Post},
    users::{RegisterParams, User},
};

/// Two authors, a few posts, tags and a comment. `cargo loco task seed_blog`.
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
        seed(ctx).await
    }
}

/// Sample data as code: `loco_rs::db::seed` (yaml fixtures) is an `Err` until ORM gap G4.
/// `Hooks::seed` calls this and ignores its fixtures path. Safe to run twice.
pub async fn seed(ctx: &AppContext) -> Result<()> {
    let db = &ctx.db;
    for (name, email) in [("Ada", "ada@example.com"), ("Grace", "grace@example.com")] {
        let params = RegisterParams {
            email: email.to_string(),
            password: "password".to_string(),
            name: name.to_string(),
        };
        let author = match User::find_by_email(email, db).await? {
            Some(user) => user,
            None => User::create_with_password(&params, db).await?,
        };
        for (title, tags) in [
            ("Hello from the ORM", vec!["rust", "orm"]),
            ("Tags and transactions", vec!["rust"]),
        ] {
            let title = format!("{title} by {name}");
            if Post::find_by_slug(&crate::models::posts::slugify(&title), db)
                .await?
                .is_some()
            {
                continue;
            }
            let params = CreateParams {
                title,
                body: "Some words about typed queries.".to_string(),
                tags: tags.into_iter().map(String::from).collect(),
            };
            let post = Post::create_draft(&author, &params, db).await?;
            post.publish(db).await?;
        }
    }
    Ok(())
}
