use loco_rs::prelude::*;

use crate::models::{posts::Post, user::User};

pub struct NotifyCommentersJob;

impl Job for NotifyCommentersJob {
    type Args = Post;

    async fn perform(_ctx: &AppContext, _post: Post) -> Result<()> {
        Ok(())
    }
}

pub struct ReminderJob;

impl Job for ReminderJob {
    type Args = User;

    async fn perform(_ctx: &AppContext, _user: User) -> Result<()> {
        Ok(())
    }
}

pub struct OnboardingJob;

impl Job for OnboardingJob {
    type Args = User;

    async fn perform(_ctx: &AppContext, _user: User) -> Result<()> {
        Ok(())
    }
}
