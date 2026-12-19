use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

use crate::models::posts::Post;

pub struct ReadingTimeWorker {
    pub ctx: AppContext,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct PostArgs {
    pub id: i64,
}

#[async_trait]
impl BackgroundWorker<PostArgs> for ReadingTimeWorker {
    fn build(ctx: &AppContext) -> Self {
        Self { ctx: ctx.clone() }
    }

    async fn perform(&self, args: PostArgs) -> Result<()> {
        let post = Post::find(Id::new(args.id)).on(&self.ctx.db).await?;
        post.set_reading_time(&self.ctx.db).await?;
        Ok(())
    }
}
