use loco_rs::prelude::*;

use crate::{mailers::post_mailer::PostMailer, models::post::Post};

pub struct NotifyCommentersJob;

impl Job for NotifyCommentersJob {
    type Args = Post;
    async fn perform(ctx: &AppContext, post: Post) -> Result<()> {
        for user in post.commenters().await? {
            PostMailer::updated(&post, &user).deliver_later(ctx).await?;
        }
        Ok(())
    }
}
