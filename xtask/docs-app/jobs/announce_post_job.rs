use loco_rs::prelude::*;

use crate::models::post::Post;

pub struct AnnouncePostJob;

impl Job for AnnouncePostJob {
    type Args = Post;

    async fn perform(_ctx: &AppContext, _post: Post) -> Result<()> {
        Ok(())
    }
}
