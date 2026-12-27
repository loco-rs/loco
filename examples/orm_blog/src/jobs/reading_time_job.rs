use loco_rs::prelude::*;

use crate::models::post::Post;

pub struct ReadingTimeJob;

impl Job for ReadingTimeJob {
    type Args = Post;

    async fn perform(_ctx: &AppContext, post: Post) -> Result<()> {
        post.set_reading_time().await?;
        Ok(())
    }
}
