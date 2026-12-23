use loco_rs::prelude::*;

use crate::{jobs::reading_time_job::ReadingTimeJob, models::posts::Post};

/// `cargo loco task reading_times`
pub struct ReadingTimes;

impl Task for ReadingTimes {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "reading_times".to_string(),
            detail: "Queue a job for every post that works out its reading time.".to_string(),
        }
    }

    async fn run(&self, ctx: &AppContext, _vars: &task::Vars) -> Result<()> {
        let posts = Post::all().on(&ctx.db).await?;
        ReadingTimeJob::perform_all_later(ctx, &posts).await?;
        println!("queued {} post(s)", posts.len());
        Ok(())
    }
}
