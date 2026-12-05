use loco_rs::prelude::*;

use crate::models::posts::Post;

/// `cargo loco task prune_drafts days:30`
pub struct PruneDrafts;

#[async_trait]
impl Task for PruneDrafts {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "prune_drafts".to_string(),
            detail: "Delete drafts untouched for `days` days (default 30).\\nUsage: cargo loco task prune_drafts days:30".to_string(),
        }
    }

    async fn run(&self, ctx: &AppContext, vars: &task::Vars) -> Result<()> {
        let days: i64 = vars
            .cli_arg("days")
            .ok()
            .map(|d| d.parse())
            .transpose()
            .map_err(|_| Error::string("days must be a number"))?
            .unwrap_or(30);
        let pruned = Post::prune_drafts(days, &ctx.db).await?;
        println!("pruned {pruned} draft(s) older than {days} day(s)");
        Ok(())
    }
}
