use loco_rs::prelude::*;

use crate::models::post::Post;

pub struct PublishPost;

impl Task for PublishPost {
    // new
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "posts:publish".into(),
            detail: "cargo loco task posts:publish id:7".into(),
        }
    }

    async fn run(&self, _ctx: &AppContext, vars: &task::Vars) -> Result<()> {
        let id: i64 = vars.cli_arg("id")?.parse().or_err("id must be a number")?;
        let post = Post::find(id).await?.publish().await?;
        println!("published \"{}\"", post.title);
        Ok(())
    }
}
