use loco_rs::prelude::*;

use crate::models::posts::Post;

pub struct ReadingTimeJob;

impl Job for ReadingTimeJob {
    type Args = Post;

    async fn perform(ctx: &AppContext, post: Post) -> Result<()> {
        post.set_reading_time(&ctx.db).await?;
        Ok(())
    }
}
