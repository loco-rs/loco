use loco_rs::prelude::*;

use crate::{mailers::post_mailer::PostMailer, models::post::Post};

pub struct NotifyCommentersJob;

// new
impl Job for NotifyCommentersJob {
    type Args = Post; // new: queued as its id, found again when the job runs
    async fn perform(ctx: &AppContext, post: Post) -> Result<()> {
        for user in post.commenters().await? {
            PostMailer::updated(&post, &user).deliver_later(ctx).await?; // new
        }
        Ok(())
    }
}
